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

const NAV: &[(&str, &str)] = &[
    ("/", "Home"),
    ("/pin", "PIN pairing"),
    ("/apps", "Applications"),
    ("/clients", "Devices"),
    ("/grants", "File grants"),
    ("/config", "Settings"),
    ("/troubleshooting", "Diagnostics"),
];
const LOGIN: &str = "<label>Username<input name=user required autocomplete=username maxlength=64></label><label>Password<input name=password required type=password autocomplete=current-password maxlength=256></label>";
const NEW: &str = "<label>Username<input name=user required autocomplete=username maxlength=64></label><label>New password<input name=password required type=password autocomplete=new-password minlength=12 maxlength=256></label><label>Confirm password<input name=confirm required type=password autocomplete=new-password></label>";
type Fields = BTreeMap<String, String>;

/// Generate an unpredictable single-generation browser capability.
fn secret() -> io::Result<String> {
    let mut bytes = [0; 32];
    rand::rand_bytes(&mut bytes)?;
    Ok(hex::encode(bytes))
}
/// Escape untrusted values in HTML text and quoted attributes.
fn esc(s: &str) -> String {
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
/// Frame the page using stable routes and a keyboard-accessible navigation bar.
fn page(title: &str, path: &str, body: &str, authenticated: bool) -> String {
    let mut nav = String::new();
    if authenticated {
        for (url, label) in NAV {
            let current = if *url == path {
                " aria-current=page"
            } else {
                ""
            };
            nav.push_str(&format!("<a href='{url}'{current}>{label}</a>"));
        }
        nav.push_str("<a href='/password'>Account</a><a href='/logout'>Sign out</a>");
    }
    format!(
        "<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>{title} · Sunshine</title><style>{}</style><header><div><strong>Sunshine</strong><nav aria-label='Host management'>{nav}</nav></div></header><main><h1>{title}</h1>{body}</main></html>",
        include_str!("admin.css")
    )
}
/// Generate a same-origin form.
fn form(path: &str, fields: &str, label: &str) -> String {
    format!("<form method=post action='{path}'>{fields}<button>{label}</button></form>")
}
/// Keep browser credentials and state scoped to this profile and host generation.
struct Admin {
    host: String,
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
/// Bind before announcing readiness. The private bootstrap file gates first-account creation.
pub fn start(
    server: Arc<Server>,
    port: u16,
    id: &str,
    name: String,
    dir: &Path,
    state: Arc<Mutex<State>>,
    pairs: Arc<Mutex<Pairing>>,
) -> io::Result<thread::JoinHandle<()>> {
    let host = format!("{id}.localhost:{}", port + 1);
    let mut bootstrap = None;
    if !dir.join("web-account").try_exists()? {
        let nonce = secret()?;
        let body = form(
            &format!("http://{host}/setup"),
            &format!("<input type=hidden name=bootstrap value='{nonce}'>"),
            "Set up Sunshine",
        );
        profile::replace(
            &dir.join("open-sunshine.html"),
            &page("Welcome", "", &body, false),
        )?;
        bootstrap = Some(nonce);
    }
    println!("management http://{host}/");
    let mut admin = Admin {
        host,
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
    fn request(&mut self, mut r: Request) -> io::Result<()> {
        let path = r.url().to_string();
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
        let signed = self
            .session
            .as_ref()
            .is_some_and(|(v, end)| *end > Instant::now() && owns("sunshine", v));
        let setup = self.setup.as_ref().is_some_and(|v| owns("setup", v));
        let mut fields = Fields::new();
        let origin = format!("http://{}", self.host);
        let valid = header(&r, "Host") == Some(self.host.as_str())
            && (r.method() == &Method::Get
                || (post
                    && (header(&r, "Origin") == Some(&origin)
                        || (path == "/setup" && header(&r, "Origin") == Some("null")))
                    && header(&r, "Content-Type") == Some("application/x-www-form-urlencoded")
                    && r.body_length().is_some_and(|n| n <= 8192)));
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
            page(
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
                    page(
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
                page(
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
                redirect("/", &mut location)
            } else {
                if post {
                    status = 403;
                    if Instant::now() >= self.retry {
                        self.retry = Instant::now() + Duration::from_secs(1);
                    }
                }
                page(
                    "Sign in",
                    "",
                    &format!(
                        "{}{}",
                        if post {
                            "<p>Sign-in failed. Wait a moment and try again.</p>"
                        } else {
                            ""
                        },
                        form("/login", LOGIN, "Sign in")
                    ),
                    false,
                )
            }
        } else if path == "/logout" && post {
            self.session = None;
            cookie = Some("__Host-sunshine=".into());
            redirect("/login", &mut location)
        } else {
            self.view(&path, post, &fields, &mut status)?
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
                "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; form-action 'self'; base-uri 'none'",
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
            &self.dir.join("web-account"),
            &format!("{user}\n{salt}\n{}", derive(pass, &salt)?),
        )?;
        Ok(true)
    }
    /// Verify the account and compare equal-length hashes in constant time.
    fn check(&self, user: &str, pass: &str) -> io::Result<bool> {
        let record = fs::read_to_string(self.dir.join("web-account"))?;
        let fields: Vec<_> = record.lines().collect();
        Ok(fields.len() == 3
            && fields[0] == user
            && fields[2].len() == 64
            && memcmp::eq(derive(pass, fields[1])?.as_bytes(), fields[2].as_bytes()))
    }
    fn view(&mut self, path: &str, post: bool, f: &Fields, status: &mut u16) -> io::Result<String> {
        let val = |k: &str| f.get(k).map(String::as_str).unwrap_or("");
        let mut note = String::new();
        if post {
            note = match path {
                "/stop" => {
                    self.state.lock().unwrap().stop();
                    "Host stopped."
                }
                "/config" => match val("action") {
                    "restart" => {
                        let mut st = self.state.lock().unwrap();
                        st.restart = true;
                        st.stop();
                        "Restart requested. Sign in again to check the active hostname."
                    }
                    "save" | "restore" => match profile::save_name(
                        &self.dir,
                        (val("action") == "save").then_some(val("name")),
                    ) {
                        Ok(()) => "Saved. Restart to apply.",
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
            format!("<p role=status>{note}</p>")
        };
        let title = match path {
            "/" => {
                body += &format!(
                    "<section><h2>{}</h2><p>Host listeners ready · Rust host {}</p><a href='/pin'>Pair a device</a></section>",
                    esc(&self.name),
                    env!("CARGO_PKG_VERSION")
                );
                "Home"
            }
            "/pin" => {
                let st = self.state.lock().unwrap();
                let mut rows = String::new();
                for (id, (end, _, device)) in &st.pending {
                    if *end > Instant::now() {
                        rows += &format!(
                            "<label class=device><input required type=radio name=request value='{id}'> {} · request {id}</label>",
                            esc(device)
                        );
                    }
                }
                if rows.is_empty() {
                    body += "<p>No pending requests. Start pairing in Moonlight, then refresh.</p>";
                } else {
                    body += &format!(
                        "<form method=post><fieldset><legend>Choose a pending device</legend>{rows}</fieldset><label>Four-digit PIN<input type=password name=pin inputmode=numeric maxlength=4 autocomplete=off></label><button name=action value=verify>Verify PIN</button><button name=action value=decline>Decline selected device</button></form>"
                    );
                }
                body += "<p><a href='/pin'>Refresh requests</a></p>";
                "PIN pairing"
            }
            "/clients" => {
                let devices = self.pairs.lock().unwrap().devices()?;
                if devices.is_empty() {
                    body += "<p>No devices have completed pairing.</p>";
                }
                for d in devices {
                    body +=
                        &format!("<section class=device>Certificate fingerprint<br>{d}</section>");
                }
                "Paired devices"
            }
            "/apps" => {
                let st = self.state.lock().unwrap();
                let target = st
                    .launches
                    .command
                    .first()
                    .map(|s| esc(s))
                    .unwrap_or_else(|| "No launch target configured".into());
                body += &format!(
                    "<section><h2>Desktop</h2><p>Application ID 1</p><p>{target}</p></section>"
                );
                "Applications"
            }
            "/config" => {
                let saved = fs::read_to_string(self.dir.join("hostname"))?;
                body += &format!(
                    "<section><p>Active hostname: <strong>{}</strong></p><form method=post><label>Discovery hostname<input required maxlength=63 name=name value='{}'></label><button name=action value=save>Save hostname</button></form>",
                    esc(&self.name),
                    esc(&saved)
                );
                if self.dir.join("hostname.previous").is_file() {
                    body += &form(
                        "/config",
                        "<input type=hidden name=action value=restore>",
                        "Restore previous hostname",
                    );
                }
                body += &form(
                    "/config",
                    "<input type=hidden name=action value=restart>",
                    "Restart host",
                );
                body += "</section>";
                "Settings"
            }
            "/grants" => {
                let sessions = self.state.lock().unwrap().launches.playing();
                if sessions.is_empty() {
                    body += "<p>No playing sessions.</p>";
                }
                for (id, device) in sessions {
                    body += &format!(
                        "<section><h2>Session S{id}</h2><p class=device>Device {device}</p>{}</section>",
                        form(
                            "/grants",
                            &format!(
                                "<input type=hidden name=session value='S{id}'><label>Access until session ends<select name=scope><option value=grant-source>Read a file</option><option value=grant-destination>Write to a folder</option><option value=grant-move-source>Move a file after verified receipt</option></select></label><label>Absolute path<input required name=path></label>"
                            ),
                            "Grant access"
                        )
                    );
                }
                "File grants"
            }
            "/troubleshooting" => {
                body += &format!(
                    "<section><h2>Loopback listeners</h2><p>Discovery {} · TLS {} · RTSP {}</p><p>Configured FFmpeg file: {}</p></section>",
                    self.port,
                    self.port - 5,
                    self.port + 21,
                    if std::env::var_os("SUNSHINE_FFMPEG").is_some_and(|p| Path::new(&p).is_file())
                    {
                        "present"
                    } else {
                        "not found"
                    }
                );
                body += "<p><a href=/stop>Stop host…</a></p>";
                "Diagnostics"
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
        Ok(page(title, path, &body, true))
    }
}
