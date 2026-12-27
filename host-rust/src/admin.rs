// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Browser management for a single loopback host generation.
use super::{Decision, Pairing, State, profile};
use openssl::{hash::MessageDigest, memcmp, pkcs5, rand};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server};

pub(crate) const NAV: &[(&str, &str)] = &[
    ("/", "Home"),
    ("/pin", "PIN pairing"),
    ("/apps", "Applications"),
    ("/clients", "Devices"),
    ("/grants", "File grants"),
    ("/config", "Settings"),
    ("/troubleshooting", "Diagnostics"),
];
const NEW: &str = "<label>Username<input name=user required autocomplete=username maxlength=64></label><p>Use at least 12 characters and enter the same password twice.</p><label>New password<input name=password required type=password autocomplete=new-password minlength=12 maxlength=256></label><label>Confirm password<input name=confirm required type=password autocomplete=new-password></label>";
type Fields = BTreeMap<String, String>;

/// Generate an unpredictable single-generation browser capability.
fn secret() -> io::Result<String> {
    let mut bytes = [0; 32];
    rand::rand_bytes(&mut bytes)?;
    Ok(hex::encode(bytes))
}
/// Escape untrusted values in HTML text and quoted attributes.
pub(crate) fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
/// Create a parameterized password verifier.
fn derive(pass: &str, salt: &str) -> io::Result<String> {
    let mut hash = [0; 32];
    pkcs5::pbkdf2_hmac(
        pass.as_bytes(),
        salt.as_bytes(),
        600000,
        MessageDigest::sha256(),
        &mut hash,
    )?;
    Ok(hex::encode(hash))
}
/// Return a header only when supplied exactly once.
fn header<'a>(r: &'a Request, key: &'static str) -> Option<&'a str> {
    let mut it = r.headers().iter().filter(|h| h.field.equiv(key));
    let v = it.next()?;
    it.next().is_none().then_some(v.value.as_str())
}
/// Read the single file part emitted by the browser, ignoring the untrusted supplied filename.
fn uploaded_png<'a>(data: &'a [u8], boundary: &str) -> io::Result<&'a [u8]> {
    let bad = || io::Error::other("Invalid cover form.");
    let data = data
        .strip_prefix(format!("--{boundary}\r\n").as_bytes())
        .ok_or_else(bad)?;
    let i = data
        .windows(4)
        .take(2048)
        .position(|s| s == b"\r\n\r\n")
        .ok_or_else(bad)?;
    let headers = std::str::from_utf8(&data[..i]).map_err(|_| bad())?;
    if !headers
        .lines()
        .any(|line| line.starts_with("Content-Disposition: form-data; name=\"cover\"; filename=\""))
    {
        return Err(bad());
    }
    let payload = &data[i + 4..];
    let suffix = format!("\r\n--{boundary}--");
    payload
        .strip_suffix(b"\r\n")
        .unwrap_or(payload)
        .strip_suffix(suffix.as_bytes())
        .ok_or_else(bad)
}
/// Identifiers from the legacy theme menu, kept stable for browser-local preferences.
pub(crate) const THEMES: &[&str] = &[
    "auto",
    "dark",
    "ember",
    "midnight",
    "moonlight",
    "nord",
    "slate",
    "dracula",
    "mocha",
    "rose-pine",
    "light",
    "forest",
    "indigo",
    "lavender",
    "monochrome",
    "ocean",
    "rose",
    "sunshine",
    "alucard",
    "latte",
    "ember-light",
    "rose-pine-dawn",
];
fn theme(value: &str) -> Option<&'static str> {
    THEMES.iter().copied().find(|&id| id == value)
}
use crate::workbench::page;
/// Keep local display names separate from the certificate trust store.
/// Callers pass only fingerprints returned by the pairing inventory.
fn alias_path(dir: &Path, fingerprint: &str) -> PathBuf {
    dir.join(format!("device-{fingerprint}.alias"))
}

/// A missing or unreadable nickname must never hide the certificate identity.
fn device_alias(dir: &Path, fingerprint: &str) -> String {
    profile::read_private_file(&alias_path(dir, fingerprint), 256)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default()
}

/// Count reservations, playback and unexpired requests immediately before restart.
fn restart_impact(state: &mut State) -> (usize, usize) {
    let now = Instant::now();
    let sessions = state.launches.active_count();
    let requests = state
        .pending
        .values()
        .filter(|(end, _, _)| *end > now)
        .count();
    (sessions, requests)
}

/// Require explicit confirmation when the host has outstanding work.
fn restart_form(name: &str, sessions: usize, requests: usize) -> String {
    let confirm = if sessions + requests > 0 {
        format!(
            "<label><input required type=checkbox name=impact value='{sessions}/{requests}'> End these connections and restart {}</label>",
            esc(name)
        )
    } else {
        String::new()
    };
    format!(
        "<form class=restart method=post action=/config><h2>Apply saved settings</h2><p>Restarting ends all sessions (including reservations): {sessions}. Pending pairing requests cancelled: {requests}. Sign in again after restart.</p>{confirm}<button class=danger name=action value=restart>Restart host</button></form>"
    )
}

/// Generate a same-origin form.
fn form(path: &str, fields: &str, label: &str) -> String {
    format!("<form method=post action='{path}'>{fields}<button>{label}</button></form>")
}
/// Keep browser credentials and state scoped to this profile and host generation.
struct Admin {
    palette: &'static str,
    locale: crate::locale::Catalog,
    host: String,
    account: PathBuf,
    dir: PathBuf,
    name: String,
    port: u16,
    state: Arc<Mutex<State>>,
    pairs: Arc<Mutex<Pairing>>,
    bootstrap: Option<String>,
    setup: Option<String>,
    session: Option<(String, Instant)>,
    retry: Instant,
}
/// Validate the selected private verifier before opening management or accepting a settings edit.
pub fn account_record(path: &Path) -> io::Result<String> {
    let bad = || io::Error::other("Invalid browser account file.");
    let record = String::from_utf8(profile::read_private_file(path, 512)?).map_err(|_| bad())?;
    let rows: Vec<_> = record.lines().collect();
    if rows.len() != 3
        || rows[0].is_empty()
        || rows[0].len() > 64
        || rows[0].chars().any(char::is_control)
        || !rows[1..]
            .iter()
            .all(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(bad());
    }
    Ok(record)
}
/// Production management always uses the legacy TLS entry. The explicit preview is loopback-only.
pub fn management_tls() -> bool {
    std::env::var("SUNSHINE_WEB_PREVIEW").as_deref() != Ok("1")
}
/// Browsers scope cookies by host rather than port. Keep each local management port on its own host.
fn management_host(base: u16) -> String {
    let port = base + 1;
    format!("sunshine-{port}.localhost:{port}")
}
/// Bind before announcing readiness. The private bootstrap file gates first-account creation.
pub fn start(
    server: Arc<Server>,
    port: u16,
    name: String,
    dir: &Path,
    state: Arc<Mutex<State>>,
    pairs: Arc<Mutex<Pairing>>,
) -> io::Result<thread::JoinHandle<()>> {
    let host = management_host(port);
    let scheme = if management_tls() { "https" } else { "http" };
    let locale = crate::locale::Catalog::load(&state.lock().unwrap().launches.media.locale);
    let mut bootstrap = None;
    let account_name = state
        .lock()
        .unwrap()
        .launches
        .media
        .credentials_file
        .clone();
    let account = dir.join(&account_name);
    if account_name != "web-account" || account.try_exists()? {
        account_record(&account)?;
    } else {
        let nonce = secret()?;
        let body = form(
            &format!("{scheme}://{host}/setup"),
            &format!("<input type=hidden name=bootstrap value='{nonce}'>"),
            "Set up Sunshine",
        );
        profile::replace(
            &dir.join("open-sunshine.html"),
            &page(&locale, "auto", "Welcome", "", &body, false, None),
        )?;
        bootstrap = Some(nonce);
    }
    if management_tls() {
        println!("management https://localhost:{}/", port + 1);
    } else {
        println!("management http://{host}/");
    }
    let mut admin = Admin {
        palette: "auto",
        locale,
        host,
        account,
        dir: dir.into(),
        name,
        port,
        state,
        pairs,
        bootstrap,
        setup: None,
        session: None,
        retry: Instant::now(),
    };
    Ok(thread::spawn(move || {
        while !admin.state.lock().unwrap().stopping {
            if let Ok(Some(r)) = server.recv_timeout(Duration::from_millis(100)) {
                let _ = admin.request(r);
            }
        }
    }))
}
/// Render or mutate the authenticated host. Form values are never logged.
impl Admin {
    fn page(&self, title: &str, path: &str, body: &str, authenticated: bool) -> String {
        let host = (authenticated && path == "/" && title == "Home").then(|| {
            let paired = self
                .pairs
                .lock()
                .unwrap()
                .devices()
                .ok()
                .map(|devices| devices.len());
            let mut state = self.state.lock().unwrap();
            let now = Instant::now();
            crate::workbench::HostSnapshot {
                name: self.name.clone(),
                ready: !state.listeners.is_empty(),
                sessions: state.launches.active_count(),
                apps: state.launches.catalog.entries.len(),
                pending: state
                    .pending
                    .values()
                    .filter(|(end, _, _)| *end > now)
                    .count(),
                paired,
            }
        });
        page(
            &self.locale,
            self.palette,
            title,
            path,
            body,
            authenticated,
            host,
        )
    }
    fn request(&mut self, mut r: Request) -> io::Result<()> {
        let (path, query) = r.url().split_once('?').unwrap_or((r.url(), ""));
        let path = path.to_owned();
        let query: Fields = form_urlencoded::parse(query.as_bytes())
            .into_owned()
            .collect();
        let post = r.method() == &Method::Post;
        let mut status = 200;
        let mut cookie = None;
        let mut location = None;
        let cookies = header(&r, "Cookie")
            .unwrap_or("")
            .split(';')
            .map(str::trim)
            .collect::<Vec<_>>();
        let owns = |name: &str, v: &str| cookies.contains(&format!("__Host-{name}={v}").as_str());
        self.palette = cookies
            .iter()
            .find_map(|entry| theme(entry.strip_prefix("__Host-palette=")?))
            .unwrap_or("auto");
        let signed = self
            .session
            .as_ref()
            .is_some_and(|(v, end)| *end > Instant::now() && owns("sunshine", v));
        let setup = self.setup.as_ref().is_some_and(|v| owns("setup", v));
        let mut fields = Fields::new();
        let scheme = if management_tls() { "https" } else { "http" };
        let origin = format!("{scheme}://{}", self.host);
        if management_tls()
            && [
                format!("localhost:{}", self.port + 1),
                format!("127.0.0.1:{}", self.port + 1),
            ]
            .iter()
            .any(|h| Some(h.as_str()) == header(&r, "Host"))
        {
            if r.method() != &Method::Get || !r.url().starts_with('/') {
                return r.respond(Response::empty(403));
            }
            let target = format!("{origin}{}", r.url());
            let loc = Header::from_bytes("Location", target.as_bytes())
                .map_err(|_| io::Error::other("Invalid management path"))?;
            return r.respond(Response::empty(302).with_header(loc));
        }
        // Upload forms have a dedicated bounded body and carry no management credentials in their URL.
        if post && path.starts_with("/cover-upload/") {
            let authorized = signed
                && header(&r, "Host") == Some(self.host.as_str())
                && header(&r, "Origin") == Some(&origin);
            let scope = path
                .strip_prefix("/cover-upload/")
                .and_then(|p| p.split_once('/'))
                .and_then(|(id, rev)| Some((id.parse::<u32>().ok()?, rev.parse::<u64>().ok()?)));
            let boundary = header(&r, "Content-Type")
                .and_then(|v| v.strip_prefix("multipart/form-data; boundary="))
                .filter(|b| {
                    !b.is_empty()
                        && b.len() <= 70
                        && b.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                })
                .map(str::to_owned);
            let (code, note) = if !authorized {
                (403, "Please sign in and upload from the application page.")
            } else if let (Some((id, rev)), Some(boundary), Some(length)) =
                (scope, boundary, r.body_length())
            {
                if length > 4196352 {
                    (413, "Choose a PNG of at most 4 MiB.")
                } else {
                    let mut bytes = Vec::new();
                    r.as_reader().take(4196353).read_to_end(&mut bytes)?;
                    let result = uploaded_png(&bytes, &boundary).and_then(|png| {
                        self.state
                            .lock()
                            .unwrap()
                            .launches
                            .catalog
                            .upload_cover(&self.dir, rev, id, png)
                    });
                    if result.is_ok() {
                        (200, "Application cover saved.")
                    } else {
                        (
                            409,
                            "Could not save cover. Reload the application and choose a valid PNG.",
                        )
                    }
                }
            } else {
                (400, "Choose a PNG file. Upload form is invalid.")
            };
            let body = self.page(
                "Application cover",
                "/apps",
                &format!("<p role=status>{note}</p><a href=/apps>View applications</a>"),
                signed,
            );
            let reply=Response::from_string(body).with_status_code(code).with_header(Header::from_bytes("Content-Type","text/html; charset=utf-8").unwrap()).with_header(Header::from_bytes("Cache-Control","no-store").unwrap()).with_header(Header::from_bytes("Content-Security-Policy","default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'").unwrap());
            return r.respond(reply);
        }
        let valid = header(&r, "Host") == Some(self.host.as_str())
            && (r.method() == &Method::Get
                || (post
                    && (header(&r, "Origin") == Some(&origin)
                        || (path == "/setup" && header(&r, "Origin") == Some("null")))
                    && header(&r, "Content-Type") == Some("application/x-www-form-urlencoded")
                    && r.body_length().is_some_and(|n| n <= 8192)));
        if valid && !post && path == "/images/logo-sunshine-45.png" {
            let logo = include_bytes!(
                "../../src_assets/common/assets/web/public/images/logo-sunshine-45.png"
            );
            return r.respond(
                Response::from_data(&logo[..])
                    .with_header(Header::from_bytes("Content-Type", "image/png").unwrap()),
            );
        }
        if valid
            && signed
            && !post
            && let Some(id) = path
                .strip_prefix("/covers/")
                .and_then(|s| s.parse::<u32>().ok())
        {
            let app = self
                .state
                .lock()
                .unwrap()
                .launches
                .catalog
                .entries
                .get(&id)
                .cloned();
            let image = app.and_then(|a| a.cover_png().ok());
            let status = if image.is_some() { 200 } else { 404 };
            let mut reply = Response::from_data(image.unwrap_or_default()).with_status_code(status);
            for (k, v) in [
                ("Content-Type", "image/png"),
                ("Cache-Control", "no-store"),
                ("X-Content-Type-Options", "nosniff"),
                ("Cross-Origin-Resource-Policy", "same-origin"),
            ] {
                reply.add_header(Header::from_bytes(k, v).unwrap());
            }
            return r.respond(reply);
        }
        if valid && post {
            let mut data = Vec::new();
            r.as_reader().take(8193).read_to_end(&mut data)?;
            fields = form_urlencoded::parse(&data).into_owned().collect();
        }
        let val = |k: &str| fields.get(k).map(String::as_str).unwrap_or("");
        let redirect = |dest: &'static str, loc: &mut Option<&str>| {
            *loc = Some(dest);
            String::new()
        };
        let body = if !valid {
            status = 403;
            String::from("Request rejected")
        } else if post
            && path == "/setup"
            && self
                .bootstrap
                .as_deref()
                .is_some_and(|v| v == val("bootstrap"))
        {
            let v = secret()?;
            cookie = Some(format!("__Host-setup={v}"));
            self.setup = Some(v);
            self.page(
                "Welcome",
                "",
                "<p><a href=/welcome>Create your administrator account</a></p>",
                false,
            )
        } else if self.bootstrap.is_some() {
            if setup && path == "/welcome" {
                if post && self.save(&fields)? {
                    self.bootstrap = None;
                    self.setup = None;
                    let _ = fs::remove_file(self.dir.join("open-sunshine.html"));
                    redirect("/login", &mut location)
                } else {
                    self.page(
                        "Create administrator",
                        "",
                        &format!(
                            "{}{}",
                            if post {
                                "<p>Enter a username and matching passwords of at least 12 characters.</p>"
                            } else {
                                ""
                            },
                            form("/welcome", NEW, "Create account")
                        ),
                        false,
                    )
                }
            } else {
                status = 403;
                self.page(
                    "Welcome",
                    "",
                    "<p>Open open-sunshine.html in your private host profile to create the first account.</p>",
                    false,
                )
            }
        } else if !signed {
            if post && path != "/login" {
                status = 403;
                "Sign in required".into()
            } else if post
                && Instant::now() >= self.retry
                && self.check(val("user"), val("password"))?
            {
                let v = secret()?;
                cookie = Some(format!("__Host-sunshine={v}"));
                self.session = Some((v, Instant::now() + Duration::from_secs(1800)));
                redirect(
                    NAV.iter()
                        .find(|(url, _)| *url == val("return_to"))
                        .map(|(url, _)| *url)
                        .unwrap_or("/"),
                    &mut location,
                )
            } else {
                if post {
                    status = 403;
                    if Instant::now() >= self.retry {
                        self.retry = Instant::now() + Duration::from_secs(1);
                    }
                }
                self.page(
                    "Sign in",
                    "",
                    &crate::workbench::sign_in(
                        &self.locale,
                        if post { val("return_to") } else { &path },
                        post,
                    ),
                    false,
                )
            }
        } else if path == "/appearance" && post {
            let selected = if val("palette") == "random" {
                let choices: Vec<_> = THEMES
                    .iter()
                    .copied()
                    .filter(|id| *id != "auto" && *id != self.palette)
                    .collect();
                let mut byte = [0; 1];
                rand::rand_bytes(&mut byte).map_err(io::Error::other)?;
                Some(choices[usize::from(byte[0]) % choices.len()])
            } else {
                theme(val("palette"))
            };
            if let Some(id) = selected {
                cookie = Some(format!("__Host-palette={id}; Max-Age=31536000"));
                let dest = val("return_to");
                let target = NAV
                    .iter()
                    .find(|(url, _)| *url == dest)
                    .map(|(url, _)| *url)
                    .unwrap_or(match dest {
                        "/password" => "/password",
                        "/logout" => "/logout",
                        _ => "/",
                    });
                redirect(target, &mut location)
            } else {
                status = 400;
                self.page("Appearance", "/", "<p>Choose a listed theme.</p>", true)
            }
        } else if path == "/featured" && !post {
            redirect("/", &mut location)
        } else if path == "/logout" && post {
            self.session = None;
            cookie = Some("__Host-sunshine=".into());
            redirect("/login", &mut location)
        } else {
            self.view(
                &path,
                post,
                if post { &fields } else { &query },
                &mut status,
            )?
        };
        if location.is_some() {
            status = 303;
        }
        let mut reply = Response::from_string(body).with_status_code(status);
        for (k, v) in [
            ("Content-Type", "text/html; charset=utf-8"),
            ("Cache-Control", "no-store"),
            ("Referrer-Policy", "same-origin"),
            (
                "Content-Security-Policy",
                "default-src 'none'; img-src 'self'; style-src 'unsafe-inline'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'",
            ),
            ("X-Content-Type-Options", "nosniff"),
        ] {
            reply.add_header(Header::from_bytes(k, v).unwrap());
        }
        if let Some(loc) = location {
            reply.add_header(Header::from_bytes("Location", loc).unwrap());
        }
        if let Some(c) = cookie {
            reply.add_header(
                Header::from_bytes(
                    "Set-Cookie",
                    format!("{c}; Secure; HttpOnly; SameSite=Strict; Path=/"),
                )
                .unwrap(),
            );
        }
        r.respond(reply)
    }
    /// Persist a salted password verifier after validating both entries.
    fn save(&self, f: &Fields) -> io::Result<bool> {
        let (Some(user), Some(pass)) = (f.get("user"), f.get("password")) else {
            return Ok(false);
        };
        if user.is_empty()
            || user.len() > 64
            || user.chars().any(char::is_control)
            || !(12..=256).contains(&pass.len())
            || f.get("confirm") != Some(pass)
        {
            return Ok(false);
        }
        let salt = secret()?;
        profile::replace(
            &self.account,
            &format!("{user}\n{salt}\n{}", derive(pass, &salt)?),
        )?;
        Ok(true)
    }
    /// Verify the account and compare equal-length hashes in constant time.
    fn check(&self, user: &str, pass: &str) -> io::Result<bool> {
        let record = account_record(&self.account)?;
        let fields: Vec<_> = record.lines().collect();
        Ok(fields.len() == 3
            && fields[0] == user
            && fields[2].len() == 64
            && memcmp::eq(derive(pass, fields[1])?.as_bytes(), fields[2].as_bytes()))
    }
    fn view(&mut self, path: &str, post: bool, f: &Fields, status: &mut u16) -> io::Result<String> {
        let val = |k: &str| f.get(k).map(String::as_str).unwrap_or("");
        if post && let Some(key) = path.strip_prefix("/browse/") {
            let body = match crate::app_editor::browse(key, f, &self.dir, &self.locale) {
                Ok(body) => body,
                Err(_) => {
                    *status = 400;
                    format!(
                        "<p role=status>Folder or selection unavailable. Choose a local folder or enter a path directly.</p>{}",
                        crate::app_editor::editor(f, &self.locale)
                    )
                }
            };
            return Ok(self.page("Application editor", "/apps", &body, true));
        }
        let mut note = String::new();
        if post {
            note = match path {
                "/apps" => {
                    if matches!(val("action"),"reuse-cover"|"clear-cover"){
                        let result=self.state.lock().unwrap().launches.catalog.change_cover(&self.dir,val("revision").parse().unwrap_or(u64::MAX),val("id").parse().unwrap_or(0),(val("action")=="reuse-cover").then(||val("source").parse().unwrap_or(0)));
                        if result.is_err(){*status=409;}
                        return Ok(self.page("Application cover",path,if result.is_ok(){"<p role=status>Application cover saved.</p><a href=/apps>View applications</a>"}else{"<p role=status>Application or cover unavailable. Reload the catalog.</p><a href=/apps>View applications</a>"},true));
                    }
                    if val("action")=="restore"{let result=self.state.lock().unwrap().launches.catalog.restore(&self.dir,val("revision").parse().unwrap_or(u64::MAX));if result.is_err(){*status=409;}return Ok(self.page("Applications",path,if result.is_ok(){"<p role=status>Previous application list restored.</p><a href=/apps>View applications</a>"}else{"<p role=status>Restore failed. Reload the catalog.</p><a href=/apps>View applications</a>"},true));}
                    let id = if f.contains_key("id") {
                        Some(val("id").parse().unwrap_or(0))
                    } else {
                        None
                    };
                    let invalid = |field: &str, row: usize| {
                        let example = if cfg!(windows) { r#"["C:\\Tools\\app.exe", "--start"]"# } else { r#"["/usr/bin/app", "--start"]"# };
                        let editor = crate::workbench::command_editor(f, &self.locale, field);
                        self.page("Applications", path, &format!("<p role=alert>Invalid {field} command on row {row}. Use up to four paired rows, each with an existing absolute executable. Example: <code>{example}</code></p>{editor}"), true)
                    };
                    let steps = match crate::preparation::parse_rows(val("prepare"), val("undo")) {
                        Ok(steps) => steps,
                        Err((field, row)) => {
                            *status = 400;
                            return Ok(invalid(field, row));
                        }
                    };
                    let detached = match crate::preparation::parse_rows(val("detached"), "") {
                        Ok(rows) => rows.into_iter().map(|s| s.prepare).collect(),
                        Err((_, row)) => {
                            *status = 400;
                            return Ok(invalid("detached", row));
                        }
                    };
                    let app = (val("action") != "delete").then(|| crate::catalog::App {
                        wait_all:f.contains_key("wait_all"),auto_detach:f.contains_key("auto_detach"),exit_timeout:if val("exit_timeout").is_empty(){0}else{val("exit_timeout").parse().unwrap_or(255)},detached,name: val("name").into(),
                        directory: val("directory").into(),
                        exclude_global:f.contains_key("exclude_global"),cover:val("cover").into(),output: val("output").into(),steps,
                        command: std::iter::once(val("program").to_owned())
                            .chain(val("args").lines().map(str::to_owned))
                            .collect(),
                    });
                    match self.state.lock().unwrap().launches.catalog.edit(
                        &self.dir,
                        val("revision").parse().unwrap_or(u64::MAX),
                        id,
                        app,
                    ) {
                        Ok(()) => "Application list saved.",
                        Err(e) => {
                            *status = 409;
                            return Ok(self.page(
                                "Applications",
                                path,
                                &format!(
                                    "<p role=status>{}</p><a href=/apps target=_blank rel=noopener>Compare latest applications in a new tab</a>{}",
                                    esc(&e.to_string()),
                                    if val("action") == "delete" { String::new() } else { crate::app_editor::editor(f, &self.locale) }
                                ),
                                true,
                            ));
                        }
                    }
                }
                "/close-apps"=>{
                    let n=self.state.lock().unwrap().launches.close_all();
                    return Ok(self.page("Close applications",path,&format!("<p role=status>{n} active application sessions closed.</p><a href=/troubleshooting>Return to diagnostics</a>"),true));
                }
                "/stop" => {
                    self.state.lock().unwrap().stop();
                    "Shutdown requested."
                }
                "/config" => match val("action") {
                    "media" | "undo-media" => {
                        let (global_prep,external_ip)=if val("action")=="media"{
                            let addr=val("external_ip").trim();
                            match (crate::preparation::parse(val("global_prepare"),val("global_undo")),if addr.is_empty(){Ok(None)}else{addr.parse::<std::net::IpAddr>().map(Some)}) {
                                (Ok(steps),Ok(ip))=>(steps,ip),
                                _=>{*status=400;return Ok(self.page("Settings",path,"<p>Check the advertised IP address and global command arrays.</p><a href=/config>Return to settings</a>",true));}
                            }
                        }else{(vec![],None)};
                        let mut hardware=crate::preferences::Saved::load(&self.dir)?.current.hardware;
                        if val("action")=="media"{
                            for &(id,available) in crate::codec::vendors(){
                                if !available {continue;}
                                if id=="nvenc"{
                                    hardware.nvenc_preset=val("nvenc_preset").parse().unwrap_or(0);
                                    hardware.nvenc_split_encode=val("nvenc_split_encode").into();
                                    hardware.nvenc_twopass=val("nvenc_twopass").into();
                                    hardware.nvenc_vbv_increase=val("nvenc_vbv_increase").parse().unwrap_or(u16::MAX);
                                    hardware.nvenc_spatial_aq=f.contains_key("nvenc_spatial_aq");
                                    hardware.nvenc_h264_cavlc=f.contains_key("nvenc_h264_cavlc");
                                }else{
                                    hardware.qsv_preset=val("qsv_preset").into();
                                    hardware.qsv_slow_hevc=f.contains_key("qsv_slow_hevc");
                                    hardware.qsv_coder=val("qsv_coder").into();
                                }
                            }
                        }
                        let media = (val("action") == "media").then(|| crate::preferences::Media {
                            hardware,notify_pre_releases:f.contains_key("notify_pre_releases"),output_name:val("output_name").into(),fp16_sdr_gamma_encoded:f.contains_key("fp16_sdr_gamma_encoded"),locale:val("locale").into(),network:crate::network::Network{lan_encryption_mode:val("lan_encryption_mode").parse().unwrap_or(u8::MAX),port:val("port").parse().unwrap_or(u16::MAX),bind_address:val("bind_address").trim().into(),address_family:val("address_family").into()},key_repeat_delay:val("key_repeat_delay").parse().unwrap_or(u32::MAX),key_repeat_frequency:val("key_repeat_frequency").parse().unwrap_or(0.0),file_state:val("file_state").into(),credentials_file:val("credentials_file").into(),pkey:val("pkey").into(),cert:val("cert").into(),file_apps:val("file_apps").into(),min_log_level:val("min_log_level").parse().unwrap_or(255),log_path:val("log_path").into(),global_prep,external_ip,audio_sink:val("audio_sink").into(),external_audio:f.contains_key("external_audio"),stream_audio:f.contains_key("stream_audio"),always_send_scancodes:f.contains_key("always_send_scancodes"),high_resolution_scrolling:f.contains_key("high_resolution_scrolling"),rightalt_to_win:f.contains_key("rightalt"),
                            amd: f
                                .iter()
                                .filter(|(k, v)| {
                                    cfg!(windows) && k.starts_with("amd_") && !v.is_empty()
                                })
                                .map(|(k, v)| (k.clone(), v.clone()))
                                .collect(),
                            packetsize:val("packetsize").parse().unwrap_or(1),ping_timeout:val("ping_timeout").parse().unwrap_or(0), keybindings:serde_json::from_str(val("keybindings")).unwrap_or_else(|_|vec![0]),
                            fec_percentage:val("fec_percentage").parse().unwrap_or(255),qp:if cfg!(windows){val("qp").parse().unwrap_or(255)}else{28},max_bitrate: val("max_bitrate").parse().unwrap_or(u32::MAX),
                            min_threads: val("min_threads").parse().unwrap_or(0),
                            capture:if cfg!(windows){val("capture").into()}else{"auto".into()},hevc_mode:val("hevc_mode").parse().unwrap_or(255),av1_mode:val("av1_mode").parse().unwrap_or(255),encoder: val("encoder").into(),adapter_name:val("adapter_name").into(),minimum_fps_target:if cfg!(windows){val("minimum_fps_target").parse().unwrap_or(-1.)}else{0.},
                            preset: val("sw_preset").into(),
                            tune: val("sw_tune").into(),
                            keyboard: f.contains_key("keyboard"),
                            mouse: f.contains_key("mouse"),
                        });
                        match crate::preferences::Saved::update(
                            &self.dir,
                            val("revision").parse().unwrap_or(u64::MAX),
                            media,
                        ) {
                            Ok(()) => "Saved. Restart to apply.",
                            Err(_) => {
                                *status = 409;
                                "Settings changed or are invalid. Reload settings and retry."
                            }
                        }
                    }
                    "restart" => {
                        let mut st = self.state.lock().unwrap();
                        let (sessions, requests) = restart_impact(&mut st);
                        if sessions + requests > 0 && val("impact") != format!("{sessions}/{requests}") {
                            *status = 409;
                            return Ok(self.page("Settings", path, &restart_form(&self.name, sessions, requests), true));
                        }
                        let next=crate::preferences::Saved::load(&self.dir)?.current.network;
                        match crate::network::reserve(&st.listeners,&next.addresses()?,next.base(self.port)){
                            Ok(sockets)=>st.next_listeners=sockets,
                            Err(_)=>{*status=409;return Ok(self.page("Settings",path,"<p role=status>Restart could not reserve the requested loopback listeners. The current host is still running.</p><a href=/config>Return to settings</a>",true));}
                        }
                        super::events::record("Restart requested", None);
                        st.restart = true;
                        st.stop();
                        "Restart requested. Sign in again to check the active hostname."
                    }
                    "save" | "restore" => match profile::save_name(
                        &self.dir,
                        (val("action") == "save").then_some(val("name")),
                    ) {
                        Ok(()) => {
                            super::events::record("Hostname saved", None);
                            "Saved. Restart to apply."
                        }
                        Err(_) => "Save failed. Check the hostname and try again.",
                    },
                    _ => "Unknown action.",
                },
                "/pin" => {
                    let pin = val("pin");
                    let id = val("request").parse().ok();
                    let decision = match val("action") {
                        "decline" => Some(Decision::Cancel),
                        "verify" if pin.len() == 4 && pin.bytes().all(|b| b.is_ascii_digit()) => {
                            Some(Decision::Pin(pin.as_bytes().try_into().unwrap()))
                        }
                        _ => None,
                    };
                    match (id, decision) {
                        (Some(id), Some(d)) => {
                            if self.state.lock().unwrap().decide(id, d) {
                                if matches!(d, Decision::Cancel) {
                                    "Request declined."
                                } else {
                                    "PIN submitted. Waiting for device proof."
                                }
                            } else {
                                *status = 409;
                                "Request expired or already decided. Select a pending device."
                            }
                        }
                        _ => {
                            *status = 400;
                            "Select a device and enter its four-digit PIN to verify."
                        }
                    }
                }
                "/clients" => {
                    if val("action") == "rename" {
                        let alias = val("alias").trim();
                        let devices = self.pairs.lock().unwrap().devices()?;
                        let device = devices.iter().find(|(id, _)| id == val("device"));
                        if let Some((id, _)) = device
                            && alias.chars().count() <= 64
                            && !alias.chars().any(char::is_control)
                            && profile::replace(&alias_path(&self.dir, id), alias).is_ok()
                        {
                            "Device name saved."
                        } else {
                            *status = 400;
                            "Could not save this device name. Use up to 64 characters."
                        }
                    } else {
                        let mut host = self.state.lock().unwrap();
                        if val("action") == "disable" {
                            let count = host.launches.activity().iter().filter(|(owner, _, _)| owner == val("device")).count();
                            if count > 0 && val("impact") != count.to_string() {
                                *status = 409;
                                return Ok(self.page("Paired devices", path, "<p role=alert>Session activity changed. <a href=/clients>Review devices before disabling.</a></p>", true));
                            }
                        }
                        match self
                            .pairs
                            .lock()
                            .unwrap()
                            .change_device(val("device"), val("action"), val("revision"))
                        {
                            Ok(owners) => {
                                if val("action") != "enable" {
                                    for owner in owners {
                                        host.launches.cancel(owner);
                                        if matches!(val("action"), "forget" | "forget-all") {
                                            let id = hex::encode(owner);
                                            host.last_seen.remove(&id);
                                            let _ = fs::remove_file(alias_path(&self.dir, &id));
                                        }
                                    }
                                }
                                "Device list updated."
                            }
                            Err(_) => {
                                *status = 409;
                                "Unable to update this device. Refresh the list."
                            }
                        }
                    }
                }
                "/grants" => {
                    let kind = val("scope");
                    let key = val("session");
                    let t = if key.starts_with('S')
                        && matches!(
                            kind,
                            "grant-source" | "grant-move-source" | "grant-destination"
                        ) {
                        self.state.lock().unwrap().launches.transfers(key, None)
                    } else {
                        None
                    };
                    if t.is_some_and(|t| {
                        t.lock()
                            .unwrap()
                            .grant(kind, Path::new(val("path")))
                            .is_ok()
                    }) {
                        "Access granted until session end."
                    } else {
                        *status = 409;
                        "Grant failed. Check the playing session and absolute path."
                    }
                }
                "/password" => {
                    if self.check(val("current_user"), val("current_password"))? && self.save(f)? {
                        self.session = None;
                        "Account updated. Sign in again."
                    } else {
                        "Check current credentials and both new password entries."
                    }
                }
                _ => {
                    *status = 405;
                    "Unsupported action."
                }
            }
            .into();
        }
        let mut body = if note.is_empty() {
            String::new()
        } else {
            crate::workbench::feedback(&note, *status)
        };
        let title = match path {
            "/" => {
                let previews = self
                    .state
                    .lock()
                    .unwrap()
                    .launches
                    .media
                    .notify_pre_releases;
                match crate::releases::latest(&self.dir, previews) {
                    Ok(Some(tag)) => {
                        body += &format!(
                            "<section><h2>Release available</h2><p>Local release catalog: {}</p></section>",
                            esc(&tag)
                        )
                    }
                    Err(_) => {
                        body += "<p role=status>The local release catalog could not be read.</p>"
                    }
                    Ok(None) => (),
                }
                if !self.state.lock().unwrap().listeners.is_empty() {
                    body += "<p>Add this PC in Moonlight, then open PIN pairing to approve the connection.</p>";
                }
                let activity = self.state.lock().unwrap().launches.activity();
                let playing = activity.iter().filter(|(_, _, live)| *live).count();
                body += &format!(
                    "<section><h2>Playback</h2><p>Playing: {playing} · Reserved: {}</p>",
                    activity.len() - playing
                );
                for (owner, app, live) in activity {
                    body += &format!(
                        "<p>{} · {} · <a href=/clients>{} …{}</a></p>",
                        esc(&app),
                        if live { "Playing" } else { "Reserved" },
                        esc(&device_alias(&self.dir, &owner)),
                        &owner[56..]
                    );
                }
                if self.state.lock().unwrap().launches.codecs.h264_unavailable {
                    body += "<p>H.264 is unavailable with the selected encoder.</p>";
                }
                body += "<a href=/troubleshooting>Check video formats and diagnostics</a></section><details><summary>Licenses and notices</summary>";
                body += &format!(
                    "<section><details><summary>GNU General Public License v3</summary><pre class=legal>{}</pre></details><details><summary>Third-party notices</summary><pre class=legal>{}</pre></details></section></details>",
                    esc(include_str!("../../LICENSE")),
                    esc(include_str!("../../NOTICE"))
                );
                "Home"
            }
            "/pin" => {
                if post && val("action") == "verify" && *status == 200 {
                    body += "<p><a href=/clients>Check paired devices after verification</a></p>";
                }
                let st = self.state.lock().unwrap();
                let mut rows = String::new();
                let mut panels = String::new();
                let mut styles = String::new();
                for (id, (end, _, device)) in &st.pending {
                    if *end <= Instant::now() {
                        continue;
                    }
                    let label = if device.name.is_empty() {
                        self.locale.text("pin", "unknown_device", "Unnamed device")
                    } else {
                        &device.name
                    };
                    rows += &format!(
                        "<label class=request><input id=request-{id} type=radio name=selection value='{id}'><span><strong>{}</strong><br><span class=device>{}</span><br>Request {id} · {} seconds remaining at refresh</span></label>",
                        esc(label),
                        esc(&device.address),
                        end.saturating_duration_since(Instant::now()).as_secs()
                    );
                    panels += &crate::workbench::approval(
                        *id,
                        label,
                        &device.address,
                        self.locale
                            .text("pin", "cancel_pairing", "Decline selected device"),
                    );
                    styles +=
                        &format!("main:has(#request-{id}:checked) #pin-{id}{{display:block}}");
                }
                if rows.is_empty() {
                    if !post && val("watch") == "1" {
                        let pending = esc(self.locale.text(
                            "pin",
                            "no_pending_pairings",
                            "No pending requests.",
                        ));
                        let html = self.page("PIN pairing",path,&format!("<p>{pending}</p><p>Checking every five seconds. <a href='/pin'>Stop checking</a></p>"),true);
                        return Ok(html.replacen(
                            "<title>",
                            "<meta http-equiv=refresh content='5;url=/pin?watch=1'><title>",
                            1,
                        ));
                    }
                    body += "<section><h2>Pending devices</h2><p>Start pairing in Moonlight to see the requesting device here.</p><a href='/pin?watch=1'>Watch for pairing requests</a></section>";
                    body += &format!(
                        "<p>{}</p>",
                        esc(self.locale.text(
                            "pin",
                            "no_pending_pairings",
                            "No pending requests. Start pairing in Moonlight, then refresh."
                        ))
                    );
                } else {
                    let choose =
                        esc(self
                            .locale
                            .text("pin", "select_pairing", "Choose a pending device"));
                    body += &format!(
                        "<style>{styles}</style><div class=pair-work><fieldset><legend>{choose}</legend>{rows}</fieldset><section><h2>Approve request</h2><p>Select the requesting device, then enter its PIN.</p>{panels}</section></div>"
                    );
                }
                body += "<p><a href='/pin'>Refresh requests</a></p>";
                "PIN pairing"
            }
            "/clients" => {
                let devices = self.pairs.lock().unwrap().devices()?;
                if devices.is_empty() {
                    body += &format!(
                        "<p>{}</p>",
                        esc(self.locale.text(
                            "troubleshooting",
                            "unpair_single_no_devices",
                            "No devices have completed pairing."
                        ))
                    );
                }
                if !devices.is_empty() {
                    body += &format!(
                        "<details><summary>{}</summary>{}</details>",
                        esc(self.locale.text(
                            "troubleshooting",
                            "unpair_all",
                            "Unpair all devices"
                        )),
                        form(
                            "/clients",
                            &format!(
                                "<input type=hidden name=action value=forget-all><input type=hidden name=revision value='{}'>",
                                crate::pairing::Pairing::inventory_revision(&devices)
                            ),
                            "Confirm unpair all devices"
                        )
                    );
                }
                let (activity, last_seen) = {
                    let mut state = self.state.lock().unwrap();
                    (state.launches.activity(), state.last_seen.clone())
                };
                for (d, enabled) in devices {
                    let count = activity.iter().filter(|(owner, _, _)| owner == &d).count();
                    let playing = activity.iter().any(|(owner, _, live)| owner == &d && *live);
                    let alias = device_alias(&self.dir, &d);
                    let seen = last_seen.get(&d).map(Instant::elapsed);
                    body += &crate::workbench::device(&d, &alias, enabled, count, playing, seen);
                }
                "Paired devices"
            }
            "/apps" => {
                let st = self.state.lock().unwrap();
                let catalog = &st.launches.catalog;
                let query = val("q").trim().to_lowercase();
                let sort = match val("sort") {
                    "asc" => "asc",
                    "desc" => "desc",
                    _ => "default",
                };
                let search_label =
                    esc(self
                        .locale
                        .text("apps", "search_placeholder", "Search applications"));
                let sort_label = esc(self.locale.text("apps", "sort_by_name", "Sort by name"));
                body += &format!(
                    "<form class=filterbar method=get><label>{search_label}<input type=search name=q value='{}'></label><label>{sort_label}<select name=sort>",
                    esc(val("q"))
                );
                for (id, key, fallback) in [
                    ("default", "sort_default", "Catalog order"),
                    ("asc", "sort_ascending", "Ascending"),
                    ("desc", "sort_descending", "Descending"),
                ] {
                    let label = esc(self.locale.text("apps", key, fallback));
                    let selected = if id == sort { "selected" } else { "" };
                    body += &format!("<option value='{id}' {selected}>{label}</option>");
                }
                body += "</select></label><button>Search</button></form>";
                if !query.is_empty() {
                    body += &format!("<a href='/apps?sort={sort}'>Clear search</a>");
                }
                let mut matches: Vec<_> = catalog
                    .entries
                    .iter()
                    .filter(|(_, app)| app.name.to_lowercase().contains(&query))
                    .collect();
                if sort != "default" {
                    matches.sort_by(|(_, a), (_, b)| {
                        let order = crate::locale::compare_names(&a.name, &b.name);
                        if sort == "desc" {
                            order.reverse()
                        } else {
                            order
                        }
                    });
                }
                body += &format!(
                    "<p>{} of {} applications</p>",
                    matches.len(),
                    catalog.entries.len()
                );
                if matches.is_empty() {
                    body += "<p>No matching applications.</p>";
                }
                let add = esc(self.locale.text("apps", "add_new", "Add application"));
                let edit = esc(self.locale.text("apps", "edit", "Edit application"));
                let delete = esc(self
                    .locale
                    .text("apps", "delete_title", "Delete application"));
                let editor = |id, app: &crate::catalog::App| {
                    crate::app_editor::editor(
                        &crate::app_editor::draft(id, catalog.revision, app),
                        &self.locale,
                    )
                };
                body += &format!(
                    "<section><details{}><summary>{add}</summary>{}</details></section>",
                    if catalog.entries.is_empty() {
                        " open"
                    } else {
                        ""
                    },
                    editor(
                        None,
                        &crate::catalog::App {
                            wait_all: cfg!(windows),
                            auto_detach: cfg!(windows),
                            exit_timeout: if cfg!(windows) { 5 } else { 0 },
                            ..Default::default()
                        }
                    )
                );
                for (id, app) in matches {
                    let choices = catalog
                        .entries
                        .iter()
                        .filter(|(k, a)| *k != id && !a.cover.is_empty())
                        .map(|(k, a)| format!("<option value='{k}'>{}</option>", esc(&a.name)))
                        .collect::<String>();
                    let context = format!(
                        "<input type=hidden name=id value='{id}'><input type=hidden name=revision value='{}'>",
                        catalog.revision
                    );
                    let mut library = String::new();
                    if !choices.is_empty() {
                        library += &form(
                            "/apps",
                            &format!(
                                "{context}<input type=hidden name=action value=reuse-cover><label>Cover from another application<select name=source>{choices}</select></label>"
                            ),
                            "Use catalog cover",
                        );
                    }
                    if !app.cover.is_empty() {
                        library += &form(
                            "/apps",
                            &format!("{context}<input type=hidden name=action value=clear-cover>"),
                            "Remove cover",
                        );
                    }
                    let cover = if app.cover.is_empty() {
                        String::new()
                    } else {
                        format!("<img alt='' width=80 src='/covers/{id}'>")
                    };
                    body += &format!(
                        "<section>{cover}<h2>{}</h2><p>Application ID {id}</p><details><summary>{edit}</summary>{}</details><details><summary>Upload cover</summary><form method=post enctype=multipart/form-data action=/cover-upload/{id}/{}><label>PNG cover file (up to 4 MiB)<input required type=file accept=image/png name=cover></label><button>Upload PNG</button></form>{library}</details><details><summary>{delete}</summary>{}</details></section>",
                        esc(&app.name),
                        editor(Some(*id), app),
                        catalog.revision,
                        form(
                            "/apps",
                            &format!(
                                "<input type=hidden name=id value='{id}'><input type=hidden name=revision value='{}'><input type=hidden name=action value=delete>",
                                catalog.revision
                            ),
                            "Confirm deletion"
                        )
                    );
                }
                if catalog.previous.is_some() {
                    body += &form(
                        "/apps",
                        &format!(
                            "<input type=hidden name=action value=restore><input type=hidden name=revision value='{}'>",
                            catalog.revision
                        ),
                        "Restore previous application list",
                    );
                }
                body += "<details><summary>Application environment variables</summary><p>Programs, companion commands, preparation and cleanup receive the application ID and name in <code>SUNSHINE_APP_ID</code> and <code>SUNSHINE_APP_NAME</code>. Requested stream values use the <code>SUNSHINE_CLIENT_</code> prefix with WIDTH, HEIGHT, FPS, HDR, GCMAP, HOST_AUDIO, ENABLE_SOPS and AUDIO_CONFIGURATION.</p></details>";
                body += "<details><summary>Unavailable application options</summary><p>The legacy cover search in this build returns no online results. Elevating applications requires a separate privilege boundary.</p></details>";
                "Applications"
            }
            "/config" => {
                let saved = crate::preferences::Saved::load(&self.dir)?;
                let mut sinks = std::collections::BTreeSet::new();
                for key in ["SUNSHINE_ALLOWED_AUDIO_ENDPOINT", "SUNSHINE_AUDIO_ENDPOINT"] {
                    if let Ok(id) = std::env::var(key)
                        && !id.is_empty()
                    {
                        sinks.insert(id);
                    }
                }
                if !saved.current.audio_sink.is_empty() {
                    sinks.insert(saved.current.audio_sink.clone());
                }
                let search = val("q").to_lowercase();
                body += &crate::workbench::search("Find a setting", "Search settings", val("q"));
                let unavailable =
                    crate::capabilities::settings(&search, cfg!(windows), &self.locale);
                if !search.is_empty() {
                    let mut found = 0;
                    let mut controls = vec![
                        ("sunshine_name", "Discovery hostname", "hostname"),
                        ("external_ip", "Advertised external IP", "external_ip"),
                        ("pkey", "Host private key filename", "pkey"),
                        ("cert", "Host certificate filename", "cert"),
                        (
                            "credentials_file",
                            "Browser account filename",
                            "credentials_file",
                        ),
                        ("port", "Streaming base port", "port"),
                        (
                            "lan_encryption_mode",
                            "Loopback media encryption",
                            "lan_encryption_mode",
                        ),
                        ("bind_address", "Streaming bind address", "bind_address"),
                        (
                            "address_family",
                            "Streaming address family",
                            "address_family",
                        ),
                        ("locale", "Management language", "locale"),
                        ("hevc_mode", "HEVC support", "hevc_mode"),
                        ("av1_mode", "AV1 support", "av1_mode"),
                        ("file_state", "Paired device state filename", "file_state"),
                        ("file_apps", "Application catalog filename", "file_apps"),
                        ("log_path", "Event log filename", "log_path"),
                        ("min_log_level", "Minimum event level", "min_log_level"),
                        (
                            "global_prep_cmd",
                            "Global preparation commands",
                            "global_prepare",
                        ),
                        ("stream_audio", "Stream audio", "stream_audio"),
                        (
                            "key_rightalt_to_key_win",
                            "Map right Alt to Windows",
                            "rightalt",
                        ),
                        ("keyboard", "Keyboard", "keyboard"),
                        ("mouse", "Mouse", "mouse"),
                        (
                            "notify_pre_releases",
                            "PreRelease Notifications",
                            "notify_pre_releases",
                        ),
                        ("sw_preset", "Software preset", "sw_preset"),
                        ("sw_tune", "Software tuning", "sw_tune"),
                        ("encoder", "Video encoder", "encoder"),
                        ("max_bitrate", "Maximum bitrate", "max_bitrate"),
                        ("min_threads", "Software encoding threads", "min_threads"),
                        ("keybindings", "Virtual key pairs", "keybindings"),
                        (
                            "key_repeat_frequency",
                            "Key repeat frequency",
                            "key_repeat_frequency",
                        ),
                        ("key_repeat_delay", "Key repeat delay", "key_repeat_delay"),
                        ("fec_percentage", "Video FEC redundancy", "fec_percentage"),
                        ("packetsize", "Maximum packet size", "packetsize"),
                        ("ping_timeout", "Media ping timeout", "ping_timeout"),
                    ];
                    if cfg!(windows) {
                        controls.extend([
                            ("capture", "Capture method", "capture"),
                            (
                                "always_send_scancodes",
                                "Native keyboard scan codes",
                                "always_send_scancodes",
                            ),
                            (
                                "minimum_fps_target",
                                "Minimum owned-window frame rate",
                                "minimum_fps_target",
                            ),
                            ("adapter_name", "Graphics adapter", "adapter_name"),
                            ("output_name", "Owned window display", "output_name"),
                            (
                                "fp16_sdr_gamma_encoded",
                                "FP16 SDR gamma encoding",
                                "fp16_sdr_gamma_encoded",
                            ),
                            ("audio_sink", "Audio sink", "audio_sink"),
                            ("external_audio", "External audio", "external_audio"),
                            (
                                "high_resolution_scrolling",
                                "High-resolution scrolling",
                                "high_resolution_scrolling",
                            ),
                            ("qp", "Constant-QP quantizer", "qp"),
                        ]);
                        controls.extend(
                            crate::preferences::AMD_OPTIONS
                                .iter()
                                .map(|(key, _, _)| (*key, *key, *key)),
                        );
                    }
                    for &(id, available) in crate::codec::vendors() {
                        if available {
                            controls.extend(
                                crate::hardware::keys(id).iter().map(|&key| (key, key, key)),
                            );
                        }
                    }
                    for (key, english, section) in controls {
                        let label = self.locale.text("config", key, english);
                        if [key, english, label]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&search))
                        {
                            if matches!(key, "audio_sink" | "external_audio") && sinks.is_empty() {
                                body += &format!(
                                    "<p class=unavailable-audio>{} ({key}) requires a launcher-authorized audio endpoint.</p>",
                                    esc(label)
                                );
                            } else {
                                body += &format!(
                                    "<p><a href='#{section}'>{} ({key})</a></p>",
                                    esc(label)
                                );
                            }
                            found += 1;
                        }
                    }
                    if found == 0 && unavailable.is_empty() {
                        body += "<p>No matching settings.</p>";
                    }
                }
                body += "<div class=setting-jumps aria-label='Setting groups'><a href='#hostname'>Hostname</a><a href='#file_state'>Profile files</a><a href='#input'>Input</a><a href='#software'>Software encoder</a><a href='#address_family'>Network</a></div>";
                let hostname = fs::read_to_string(self.dir.join("hostname"))?;
                body += &format!(
                    "<section><p>Active hostname: <strong>{}</strong></p><form method=post><label>Discovery hostname<input required maxlength=63 id=hostname name=name value='{}'></label><button name=action value=save>Save hostname</button></form>",
                    esc(&self.name),
                    esc(&hostname)
                );
                if self.dir.join("hostname.previous").is_file() {
                    body += &form(
                        "/config",
                        "<input type=hidden name=action value=restore>",
                        "Restore previous hostname",
                    );
                }
                body += "</section>";
                let active = self.state.lock().unwrap().launches.media.clone();
                let options = |values: &[&str], current: &str| {
                    values
                        .iter()
                        .map(|v| {
                            format!(
                                "<option {}>{v}</option>",
                                if *v == current { "selected" } else { "" }
                            )
                        })
                        .collect::<String>()
                };
                let setting_label =
                    |key: &str, fallback: &str| esc(self.locale.text("config", key, fallback));
                let mut general = format!(
                    "<h2>Profile files</h2><label>Paired device state filename<input id=file_state name=file_state value='{}'></label><p>Each .devices.json file has its own enrollment list. A new filename starts empty. Leave blank to use the original list.</p><label>Browser account filename<input id=credentials_file name=credentials_file value='{}'></label><p>Select an existing private profile .account verifier or the original web-account file. Sign in with that account after restarting.</p><p>To change the streaming identity, place a matching 2048-bit RSA key and current certificate in the private profile. Paired clients may require enrollment again. Leave both filenames empty to use the original identity.</p><label>Host private key filename (.key.pem)<input id=pkey name=pkey value='{}'></label><label>Host certificate filename (.cert.pem)<input id=cert name=cert value='{}'></label><label>Application catalog filename in this profile<input id=file_apps name=file_apps value='{}'></label><h2>Host and session defaults</h2><label>Minimum event level (0–6)<input type=number min=0 max=6 id=min_log_level name=min_log_level value={}></label><label>Event log filename in this profile<input id=log_path name=log_path placeholder=host.log value='{}'></label><label>Advertised external IP<input id=external_ip name=external_ip value='{}'></label><details><summary>Global preparation commands</summary><p>One JSON argument array per line. Global steps run before application steps and clean up afterward.</p><label>Global before launch<textarea id=global_prepare name=global_prepare>{}</textarea></label><label>Global cleanup<textarea name=global_undo>{}</textarea></label></details><label><input type=checkbox id=stream_audio name=stream_audio {}> Stream audio</label><label><input type=checkbox id=rightalt name=rightalt {}> Map right Alt to Windows</label><label>Key repeat delay (milliseconds, 0 disables)<input type=number id=key_repeat_delay name=key_repeat_delay min=0 max=60000 value={}></label><label>Key repeat frequency (Hz)<input type=number step=any min=0.1 max=120 id=key_repeat_frequency name=key_repeat_frequency value={}></label>",
                    esc(&saved.current.file_state),
                    esc(&saved.current.credentials_file),
                    esc(&saved.current.pkey),
                    esc(&saved.current.cert),
                    esc(&saved.current.file_apps),
                    saved.current.min_log_level,
                    esc(&saved.current.log_path),
                    saved
                        .current
                        .external_ip
                        .map(|ip| ip.to_string())
                        .unwrap_or_default(),
                    esc(&crate::preparation::rows(&saved.current.global_prep, false)),
                    esc(&crate::preparation::rows(&saved.current.global_prep, true)),
                    if saved.current.stream_audio {
                        "checked"
                    } else {
                        ""
                    },
                    if saved.current.rightalt_to_win {
                        "checked"
                    } else {
                        ""
                    },
                    saved.current.key_repeat_delay,
                    saved.current.key_repeat_frequency
                );
                general += &format!(
                    "<label><input id=notify_pre_releases name=notify_pre_releases type=checkbox {}> {}</label><p>Include newer release candidates on Home when your administrator supplies releases.json in this profile.</p>",
                    if saved.current.notify_pre_releases {
                        "checked"
                    } else {
                        ""
                    },
                    setting_label("notify_pre_releases", "PreRelease Notifications")
                );
                if cfg!(windows) {
                    if sinks.is_empty() {
                        general += "<p id=audio_sink>Audio uses the application process tree. Selecting an external render endpoint requires a launcher-authorized endpoint.</p>";
                    } else {
                        general += "<label>Audio sink<select id=audio_sink name=audio_sink><option value=''>Launcher default</option>";
                        for id in sinks {
                            let selected = if id == saved.current.audio_sink {
                                "selected"
                            } else {
                                ""
                            };
                            general += &format!(
                                "<option value='{}' {selected}>{}</option>",
                                esc(&id),
                                esc(&id)
                            );
                        }
                        general += &format!(
                            "</select></label><label><input type=checkbox id=external_audio name=external_audio {}> Require explicit external audio sink</label><p>Availability is checked when a session opens the render endpoint. Audio capture stops if an unrelated process uses it.</p>",
                            if saved.current.external_audio {
                                "checked"
                            } else {
                                ""
                            }
                        );
                    }
                }
                general += &format!(
                    "<label>{}<select id=locale name=locale>{}</select></label>",
                    esc(self.locale.text("config", "locale", "Management language")),
                    crate::locale::CHOICES
                        .iter()
                        .map(|(id, label)| format!(
                            "<option value='{id}' {}>{}</option>",
                            if *id == saved.current.locale {
                                "selected"
                            } else {
                                ""
                            },
                            esc(label)
                        ))
                        .collect::<String>()
                );
                general += "<label>Loopback media encryption<select id=lan_encryption_mode name=lan_encryption_mode>";
                for (value, label) in [
                    (2, "Require encrypted audio and video"),
                    (1, "Allow the client to choose"),
                    (0, "Disable video encryption"),
                ] {
                    let selected = if saved.current.network.lan_encryption_mode == value {
                        "selected"
                    } else {
                        ""
                    };
                    general += &format!("<option value='{value}' {selected}>{label}</option>");
                }
                general += "</select></label><p>Applies to paired loopback streaming. Session setup and input controls always require encryption.</p>";
                general += "<h2>Software video formats</h2><p>Software and AMD AMF can provide 8-bit 4:2:0 HEVC and AV1. Restart tests each selected format. Diagnostics shows which formats the host advertises.</p>";
                for (key, label, value) in [
                    ("hevc_mode", "HEVC support", saved.current.hevc_mode),
                    ("av1_mode", "AV1 support", saved.current.av1_mode),
                ] {
                    let label = setting_label(key, label);
                    general +=
                        &format!("<label for={key}>{label}</label><select id={key} name={key}>");
                    for (v, name) in [(0, "Automatic"), (1, "Disabled"), (2, "Enable 8-bit SDR")] {
                        general += &format!(
                            "<option value={v} {}>{name}</option>",
                            if v == value { "selected" } else { "" }
                        );
                    }
                    general += "</select>";
                }
                general += &format!(
                    "<h2>Streaming listeners</h2><label>Streaming address family<select id=address_family name=address_family>{}</select></label><label>Streaming bind address<input id=bind_address name=bind_address value='{}'></label><p>Leave blank to use the loopback address for each selected family, or enter a single loopback IP.</p><label>Streaming base port<input type=number id=port name=port min=0 max=65514 value={}></label><p>Zero uses the launcher port. Management stays at its original browser address.</p>",
                    options(&["ipv4", "both"], &saved.current.network.address_family),
                    esc(&saved.current.network.bind_address),
                    saved.current.network.port
                );
                #[cfg(windows)]
                {
                    let has_monitor = crate::preferences::pattern_monitor();
                    let capture_label = setting_label("capture", "Capture method");
                    general += &format!(
                        "<label for=capture>{capture_label}</label><select id=capture name=capture>"
                    );
                    for (id, label) in [
                        ("auto", "Automatic"),
                        ("wgc", "Windows.Graphics.Capture"),
                        ("ddx", "Desktop Duplication (isolated pattern monitor)"),
                    ] {
                        let enabled = id != "ddx" || has_monitor;
                        // A saved monitor preference can be replaced after moving to a window-only profile.
                        general += &format!(
                            "<option value='{id}' {} {}>{label}</option>",
                            if id == saved.current.capture {
                                "selected"
                            } else {
                                ""
                            },
                            if enabled || id == saved.current.capture {
                                ""
                            } else {
                                "disabled"
                            }
                        );
                    }
                    general += "</select><p>Window capture stays within the launched application. Desktop Duplication requires a launcher-provided pattern monitor.</p>";
                    general += "<h2>Capture device</h2><label>Graphics adapter<select id=adapter_name name=adapter_name><option value=''>Automatic</option>";
                    let available = crate::preferences::adapters().unwrap_or_default();
                    if !saved.current.adapter_name.is_empty()
                        && !available
                            .iter()
                            .any(|(_, n)| n == &saved.current.adapter_name)
                    {
                        general += &format!(
                            "<option selected value='{}'>{} (unavailable)</option>",
                            esc(&saved.current.adapter_name),
                            esc(&saved.current.adapter_name)
                        );
                    }
                    for (_, n) in available {
                        general += &format!(
                            "<option value='{}' {}>{}</option>",
                            esc(&n),
                            if n == saved.current.adapter_name {
                                "selected"
                            } else {
                                ""
                            },
                            esc(&n)
                        );
                    }
                    general += &format!(
                        "</select></label><label>Minimum owned-window frame rate (fps)<input type=number min=0 max=60 step=any id=minimum_fps_target name=minimum_fps_target value={}></label><p>Zero uses capture timing. A positive value repeats the last complete window frame during pauses, up to the client frame rate.</p>",
                        saved.current.minimum_fps_target
                    );
                    general += "<label>Owned window display<select id=output_name name=output_name><option value=''>Any display</option>";
                    let outputs = crate::outputs::active().unwrap_or_default();
                    if !saved.current.output_name.is_empty()
                        && !outputs
                            .iter()
                            .any(|o| o.id.eq_ignore_ascii_case(&saved.current.output_name))
                    {
                        general += &format!(
                            "<option selected value='{}'>{} (unavailable)</option>",
                            esc(&saved.current.output_name),
                            esc(&saved.current.output_name)
                        );
                    }
                    for output in outputs {
                        let selected = if output.id.eq_ignore_ascii_case(&saved.current.output_name)
                        {
                            "selected"
                        } else {
                            ""
                        };
                        general += &format!(
                            "<option {selected} value='{}'>{}</option>",
                            esc(&output.id),
                            esc(&output.name)
                        );
                    }
                    general += &format!(
                        "</select></label><p>Restricts capture to application windows on the selected Windows display.</p><label><input type=checkbox id=fp16_sdr_gamma_encoded name=fp16_sdr_gamma_encoded {}> Treat FP16 SDR samples as gamma encoded</label><p>Requires an SDR display and Windows.Graphics.Capture. The default uses the 8-bit SDR capture path.</p>",
                        if saved.current.fp16_sdr_gamma_encoded {
                            "checked"
                        } else {
                            ""
                        }
                    );
                }
                if cfg!(windows) {
                    general += &format!(
                        "<label><input id=always_send_scancodes type=checkbox name=always_send_scancodes {}> Include native keyboard scan codes</label><p>Uses the keyboard layout of the application window.</p>",
                        if saved.current.always_send_scancodes {
                            "checked"
                        } else {
                            ""
                        }
                    );
                    general += &format!(
                        "<label><input id=high_resolution_scrolling type=checkbox name=high_resolution_scrolling {}> High-resolution scrolling</label><p>Disabling this sends whole wheel notches to the application.</p>",
                        if saved.current.high_resolution_scrolling {
                            "checked"
                        } else {
                            ""
                        }
                    );
                }
                let mut amd = String::new();
                if cfg!(windows) {
                    amd.push_str(
                        if search.starts_with("amd") || search == "qp" || search.contains("quant") {
                            "<details open>"
                        } else {
                            "<details>"
                        },
                    );
                    amd.push_str("<summary>AMD AMF encoder</summary><p>These settings apply when AMD AMF is selected. Entropy coding applies to H.264. VBAQ and maximum access unit size apply to H.264 and HEVC. AMF can exceed the requested access unit size on individual frames.</p>");
                    amd += &format!(
                        "<label>Constant-QP quantizer (0–51)<input id=qp type=number name=qp min=0 max=51 value={}></label><p>Applies when AMF rate control is cqp.</p>",
                        saved.current.qp
                    );
                    for (key, _, values) in crate::preferences::AMD_OPTIONS {
                        let current = saved
                            .current
                            .amd
                            .get(*key)
                            .map(String::as_str)
                            .unwrap_or("");
                        let label = key.trim_start_matches("amd_").replace('_', " ");
                        let label = setting_label(key, &label);
                        amd += &format!("<label for='{key}'>{label} ({key})</label>");
                        if values.is_empty() {
                            amd += &format!(
                                "<input type=number id='{key}' name='{key}' min=-1 max=2147483647 value='{}'>",
                                esc(current)
                            );
                        } else {
                            amd += &format!(
                                "<select id='{key}' name='{key}'><option value=''>Encoder default</option>{}</select>",
                                options(values, current)
                            );
                        }
                    }
                    amd.push_str("</details>");
                }
                let mut encoders = vec!["auto", "software"];
                if cfg!(windows) {
                    encoders.push("amdvce");
                }
                for &(id, available) in crate::codec::vendors() {
                    if available || saved.current.encoder == id {
                        encoders.push(id);
                    }
                    if !available {
                        continue;
                    }
                    let header = if id == "nvenc" {
                        "NVIDIA NVENC"
                    } else {
                        "Intel Quick Sync"
                    };
                    amd += &format!("<details><summary>{header}</summary>");
                    let hw = &saved.current.hardware;
                    for &key in crate::hardware::keys(id) {
                        let label = setting_label(key, crate::capabilities::label(key));
                        amd += &format!("<label for='{key}'>{label}</label>");
                        match key {
                            "nvenc_preset" => {
                                amd += &format!(
                                    "<input id={key} name={key} type=number min=1 max=7 value={}>",
                                    hw.nvenc_preset
                                )
                            }
                            "nvenc_vbv_increase" => {
                                amd += &format!(
                                    "<input id={key} name={key} type=number min=0 max=400 value={}>",
                                    hw.nvenc_vbv_increase
                                )
                            }
                            "nvenc_spatial_aq" | "nvenc_h264_cavlc" | "qsv_slow_hevc" => {
                                let checked = if key == "nvenc_spatial_aq" {
                                    hw.nvenc_spatial_aq
                                } else if key == "qsv_slow_hevc" {
                                    hw.qsv_slow_hevc
                                } else {
                                    hw.nvenc_h264_cavlc
                                };
                                amd += &format!(
                                    "<input id={key} name={key} type=checkbox {}>",
                                    if checked { "checked" } else { "" }
                                );
                            }
                            _ => {
                                let (items, selected) = match key {
                                    "qsv_preset" => {
                                        (crate::hardware::INTEL_PRESETS, &hw.qsv_preset)
                                    }
                                    "nvenc_split_encode" => {
                                        (crate::hardware::SPLITS, &hw.nvenc_split_encode)
                                    }
                                    "qsv_coder" => (crate::hardware::INTEL_CODERS, &hw.qsv_coder),
                                    _ => (crate::hardware::PASSES, &hw.nvenc_twopass),
                                };
                                amd += &format!(
                                    "<select id={key} name={key}>{}</select>",
                                    options(items, selected)
                                );
                            }
                        }
                    }
                    amd += "</details>";
                }
                let input_label = setting_label("category_input", "Input");
                let software_label = setting_label("category_software_encoder", "Software encoder");
                let network_label = setting_label("category_network", "Network");
                let keyboard_label = setting_label("keyboard", "Keyboard");
                let mouse_label = setting_label("mouse", "Mouse");
                let preset_label = setting_label("sw_preset", "Preset");
                let tune_label = setting_label("sw_tune", "Tuning");
                let encoder_label = setting_label("encoder", "Video encoder");
                body += &format!(
                    "<section><form method=post><input type=hidden name=revision value='{}'>{general}<h2 tabindex=-1 id=input>{input_label}</h2><label><input type=checkbox id=keyboard name=keyboard {}> {keyboard_label}</label><label><input type=checkbox id=mouse name=mouse {}> {mouse_label}</label><h2 tabindex=-1 id=software>{software_label}</h2><label for=sw_preset>{preset_label}</label><select id=sw_preset name=sw_preset>{}</select><label for=sw_tune>{tune_label}</label><select id=sw_tune name=sw_tune>{}</select><label>Virtual key pairs (JSON array)<input id=keybindings name=keybindings value='{}'></label><h2>{network_label}</h2><label>Video FEC redundancy (%)<input id=fec_percentage type=number min=0 max=100 name=fec_percentage value={}></label><label>Maximum packet size (bytes, 0 for negotiated)<input id=packetsize type=number min=0 max=65535 name=packetsize value={}></label><label>Media ping timeout (milliseconds)<input id=ping_timeout type=number min=100 max=600000 name=ping_timeout value={}></label><h2>Video</h2><label>Maximum bitrate (kbit/s, 0 for negotiated)<input id=max_bitrate type=number name=max_bitrate min=0 max=30000 value={}></label><label>Software encoding threads<input id=min_threads type=number min=1 max=64 name=min_threads value={}></label><label for=encoder>{encoder_label}</label><select name=encoder id=encoder>{}</select>{amd}<button name=action value=media>Save stream settings</button></form>",
                    saved.revision,
                    if saved.current.keyboard {
                        "checked"
                    } else {
                        ""
                    },
                    if saved.current.mouse { "checked" } else { "" },
                    options(crate::preferences::PRESETS, &saved.current.preset),
                    options(crate::preferences::TUNES, &saved.current.tune),
                    serde_json::to_string(&saved.current.keybindings).unwrap(),
                    saved.current.fec_percentage,
                    saved.current.packetsize,
                    saved.current.ping_timeout,
                    saved.current.max_bitrate,
                    saved.current.min_threads,
                    options(&encoders, &saved.current.encoder)
                );
                if saved.previous.is_some() {
                    body += &form(
                        "/config",
                        &format!(
                            "<input type=hidden name=action value=undo-media><input type=hidden name=revision value='{}'>",
                            saved.revision
                        ),
                        "Restore previous stream settings",
                    );
                }
                if active != saved.current {
                    body += "<p>Saved stream settings are waiting for a restart.</p>";
                }
                let (sessions, requests) = restart_impact(&mut self.state.lock().unwrap());
                body += &restart_form(&self.name, sessions, requests);
                body += "</section>";
                body += &unavailable;
                "Settings"
            }
            "/grants" => {
                let sessions = self.state.lock().unwrap().launches.playing();
                if sessions.is_empty() {
                    body += "<p>No playing sessions. Start playback to grant file access.</p>";
                }
                for (id, device, scope) in sessions {
                    body += &crate::workbench::grant(id, &device, &scope);
                }
                "File grants"
            }
            "/troubleshooting" => {
                let st = self.state.lock().unwrap();
                let mut formats = vec![];
                if !st.launches.codecs.h264_unavailable {
                    formats.push("H.264");
                } else {
                    body += "<p>Selected hardware encoder could not produce H.264.</p>";
                }
                if st.launches.codecs.hevc {
                    formats.push("HEVC (8-bit SDR)");
                }
                if st.launches.codecs.av1 {
                    formats.push("AV1 (8-bit SDR)");
                }
                body += &format!(
                    "<section><h2>Advertised video formats</h2><p>{}</p></section>",
                    if st.listeners.is_empty() {
                        "Streaming is offline.".into()
                    } else if formats.is_empty() {
                        "No video formats available.".into()
                    } else {
                        formats.join(", ")
                    }
                );
                let port = st.launches.media.network.base(self.port);
                let mut bound = st
                    .listeners
                    .iter()
                    .filter_map(|(s, _)| s.local_addr().ok())
                    .map(|a| a.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                drop(st);
                if bound.is_empty() {
                    bound =
                        "Streaming is offline. The requested listener group could not be reserved."
                            .into();
                }
                body += &format!(
                    "<section><h2>Loopback listeners</h2><p>{bound}</p><p>Configured ports · Discovery {} · TLS {} · RTSP {}</p><p>Configured FFmpeg file: {}</p></section>",
                    port,
                    port - 5,
                    port + 21,
                    if std::env::var_os("SUNSHINE_FFMPEG").is_some_and(|p| Path::new(&p).is_file())
                    {
                        "present"
                    } else {
                        "not found"
                    }
                );
                body += "<section><h2>Recent host events</h2>";
                body += &crate::workbench::search("Search log", "Search", val("q"));
                let events = super::events::recent(val("q"));
                if events.is_empty() {
                    body += "<p>No matching events.</p>";
                }
                for (time, event) in events {
                    body += &format!(
                        "<p>{} seconds ago · {}</p>",
                        time.elapsed().unwrap_or_default().as_secs(),
                        esc(&event)
                    );
                }
                body += "</section>";
                body += "<p><a href=/stop>Stop host…</a></p>";
                if crate::events::file_failed() {
                    body += "<p role=status>Event log file is unavailable. Recent events are retained in memory.</p>";
                }
                body += &crate::capabilities::repairs(std::env::consts::OS);
                body += "<p><a href=/close-apps>Close running applications…</a></p>";
                "Diagnostics"
            }
            "/close-apps" => {
                body += &form(
                    "/close-apps",
                    "<p>All applications started by this host and their session grants will end.</p>",
                    "Confirm close applications",
                );
                "Close applications"
            }
            "/stop" => {
                if !post {
                    body += &form("/stop", "<p>Active sessions will end.</p>", "Stop host");
                }
                "Stop host"
            }
            "/logout" => {
                body += &form("/logout", "", "Sign out");
                "Sign out"
            }
            "/password" => {
                body += &form(
                    "/password",
                    &format!(
                        "<label>Current username<input name=current_user required></label><label>Current password<input name=current_password type=password required autocomplete=current-password></label>{NEW}"
                    ),
                    "Update account",
                );
                "Account"
            }
            _ => {
                *status = 404;
                "Page unavailable"
            }
        };
        Ok(self.page(title, path, &body, true))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn device_names_are_local_to_the_profile_and_certificate() {
        let dir = std::env::temp_dir().join(super::secret().unwrap());
        std::fs::create_dir(&dir).unwrap();
        let file = super::alias_path(&dir, "abc");
        super::profile::replace(&file, "Office").unwrap();
        assert_eq!(super::device_alias(&dir, "abc"), "Office");
        assert!(super::device_alias(&dir, "def").is_empty());
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn restart_confirmation_tracks_live_counts() {
        let idle = super::restart_form("Desk", 0, 0);
        assert!(idle.contains("Sign in again") && !idle.contains("name=impact"));
        for (sessions, requests) in [(1, 0), (0, 2), (1, 2)] {
            let html = super::restart_form("<Desk>", sessions, requests);
            assert!(html.contains("required") && html.contains("&lt;Desk&gt;"));
            assert!(html.contains(&format!("value='{sessions}/{requests}'")));
        }
    }
}
