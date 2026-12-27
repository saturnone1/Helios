// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Loopback-only Sunshine discovery and pairing admission sandbox.
mod admin;
mod app_editor;
mod capabilities;
mod catalog;
mod codec;
mod events;
#[cfg(windows)]
mod frame_pacer;
mod granted;
mod hardware;
mod launch;
#[cfg(windows)]
mod lifetime;
mod locale;
mod managed_app;
mod network;
#[cfg(windows)]
mod outputs;
mod packet;
mod pairing;
mod preferences;
mod preparation;
mod profile;
mod releases;
mod streaming;
mod target;
mod text_clipboard;
mod transfer;
mod workbench;
#[cfg(target_os = "linux")]
mod x_selection;
use pairing::Pairing;
use std::{
    collections::BTreeMap,
    env,
    io::{self, Read, Write},
    net::TcpStream,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

/// Console decisions never confer certificate trust.
#[derive(Clone, Copy)]
enum Decision {
    Cancel,
    Approve,
    Pin([u8; 4]),
    Shutdown,
}
/// Device details reported alongside a host-assigned, single-use pairing request.
#[derive(Clone, Default)]
struct PeerDetails {
    name: String,
    address: String,
    fingerprint: Option<String>,
}
impl std::fmt::Display for PeerDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "device={:?} peer={} certificate={}",
            self.name,
            self.address,
            self.fingerprint.as_deref().unwrap_or("invalid")
        )
    }
}
/// Serializes pending pair ownership, expiry and shutdown.
#[derive(Default)]
struct State {
    next: u64,
    last_seen: BTreeMap<String, Instant>,
    pending: BTreeMap<u64, (Instant, mpsc::Sender<Decision>, PeerDetails)>,
    stopping: bool,
    restart: bool,
    launches: launch::Launches,
    listeners: network::Listeners,
    next_listeners: network::Listeners,
}
impl State {
    /// Reserve a unique pending request until its deadline.
    fn register(
        &mut self,
        deadline: Instant,
        identity: PeerDetails,
    ) -> Option<(u64, mpsc::Receiver<Decision>)> {
        if self.stopping || self.pending.len() >= 8 {
            return None;
        }
        self.next = self.next.checked_add(1)?;
        let (tx, rx) = mpsc::channel();
        self.pending.insert(self.next, (deadline, tx, identity));
        Some((self.next, rx))
    }
    /// Consume a single unexpired request.
    fn decide(&mut self, id: u64, decision: Decision) -> bool {
        self.pending
            .remove(&id)
            .is_some_and(|(end, tx, _)| Instant::now() < end && tx.send(decision).is_ok())
    }
    /// Wake every waiting HTTP worker before joining it.
    fn stop(&mut self) {
        self.stopping = true;
        for (_, (_, tx, _)) in std::mem::take(&mut self.pending) {
            let _ = tx.send(Decision::Shutdown);
        }
    }
}
/// Send a GameStream XML status independently of the HTTP transport status.
fn xml(s: &mut impl Write, code: u16, body: &str) -> io::Result<()> {
    let body = format!("<?xml version=\"1.0\"?><root status_code=\"{code}\">{body}</root>");
    write!(
        s,
        "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}
/// Listener-specific authentication state for one accepted connection.
#[derive(Clone, Copy)]
enum Transport {
    Http,
    Tls,
    Authenticated([u8; 32]),
    Rtsp,
}
/// Write a response that may be produced after media children started, then signal EOF immediately.
///
/// Children spawned while this connection is alive can inherit the accepted socket handle on Windows,
/// so closing the host's handle alone would not send FIN until those children exit. Receivers such as
/// Moonlight read an RTSP response through EOF, so the write side is shut down explicitly.
fn complete_response(s: &mut impl Write, socket: &TcpStream, bytes: &[u8]) -> io::Result<()> {
    s.write_all(bytes)?;
    s.flush()?;
    socket.shutdown(std::net::Shutdown::Write)
}
/// Parse one bounded request then close the transport.
fn serve(
    mut s: impl Read + Write,
    socket: &TcpStream,
    transport: Transport,
    base: u16,
    (id, hostname): (&str, &str),
    state: &Mutex<State>,
    pairing: &Mutex<Pairing>,
) -> io::Result<()> {
    socket.set_nonblocking(false)?;
    let deadline = Instant::now() + Duration::from_secs(2);
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut buf = Vec::new();
    let mut chunk = [0; 1024];
    while !buf.windows(4).any(|v| v == b"\r\n\r\n")
        || (matches!(transport, Transport::Rtsp) && buf.first().is_some_and(|b: &u8| b & 0x80 != 0))
    {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || buf.len() >= 32768 {
            return Ok(());
        }
        socket.set_read_timeout(Some(left))?;
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if matches!(transport, Transport::Rtsp) && buf[0] & 0x80 != 0 {
            if buf.len() < 4 {
                continue;
            }
            let expected =
                (u32::from_be_bytes(buf[..4].try_into().unwrap()) & 0x7fff_ffff) as usize;
            if expected == 0 || expected > 32000 || buf.len() > expected + 24 {
                return Ok(());
            }
            if buf.len() == expected + 24 {
                let response = state.lock().unwrap().launches.reply(&buf);
                let bytes = match response {
                    None => return Ok(()),
                    Some(launch::Reply::Bytes(bytes)) => bytes,
                    Some(launch::Reply::Wait(play)) => loop {
                        let mut st = state.lock().unwrap();
                        let stopping = st.stopping;
                        if let std::task::Poll::Ready(bytes) = play.poll(&mut st.launches, stopping)
                        {
                            break bytes.ok_or_else(|| {
                                io::Error::other("Could not encode PLAY response")
                            })?;
                        }
                        drop(st);
                        thread::sleep(Duration::from_millis(25));
                    },
                };
                complete_response(&mut s, socket, &bytes)?;
                return Ok(());
            }
            continue;
        }
    }
    let header_end = buf.windows(4).position(|v| v == b"\r\n\r\n").unwrap() + 4;
    let Ok(headers) = std::str::from_utf8(&buf[..header_end]) else {
        return Ok(());
    };
    let mut lines = headers.split("\r\n");
    let mut line = lines.next().unwrap_or_default().split_whitespace();
    let (method, target, version) = (line.next(), line.next(), line.next());
    if matches!(transport, Transport::Rtsp) {
        let seq = lines.find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case("CSeq")
                .then(|| v.trim().parse::<u32>().ok())
                .flatten()
        });
        let status = if seq.is_some() && version == Some("RTSP/1.0") {
            "454 Session Not Found"
        } else {
            "400 Bad Request"
        };
        return write!(
            s,
            "RTSP/1.0 {status}\r\nCSeq: {}\r\nContent-Length: 0\r\n\r\n",
            seq.unwrap_or(0)
        );
    }
    if let Some(route) = target.and_then(|p| p.strip_prefix("/transfer/v1/")) {
        let mut result = Err("forbidden");
        if let Transport::Authenticated(peer) = transport
            && method == Some("POST")
            && version == Some("HTTP/1.1")
            && let Some((command, query)) = route.split_once('?')
        {
            let mut fields = BTreeMap::new();
            let valid = query.split('&').all(|p| {
                p.split_once('=')
                    .is_some_and(|(k, v)| fields.insert(k, v).is_none())
            });
            let lengths: Vec<_> = headers
                .lines()
                .filter_map(|l| l.split_once(':'))
                .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                .collect();
            result = Err("invalid");
            if valid
                && lengths.len() == 1
                && !headers.lines().any(|l| {
                    l.split_once(':')
                        .is_some_and(|(k, _)| k.eq_ignore_ascii_case("transfer-encoding"))
                })
                && let Ok(n) = lengths[0].1.trim().parse::<usize>()
                && n <= transfer::CHUNK
                && buf.len() - header_end <= n
            {
                let mut body = vec![0; n];
                let had = buf.len() - header_end;
                body[..had].copy_from_slice(&buf[header_end..]);
                let mut pos = had;
                while pos < n {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Ok(());
                    }
                    socket.set_read_timeout(Some(left))?;
                    let got = s.read(&mut body[pos..])?;
                    if got == 0 {
                        return Ok(());
                    }
                    pos += got;
                }
                let transfer = {
                    let mut st = state.lock().unwrap();
                    if st.stopping || !pairing.lock().unwrap().enabled(peer) {
                        None
                    } else {
                        st.launches
                            .transfers(fields.get("session").copied().unwrap_or(""), Some(peer))
                    }
                };
                result = transfer
                    .ok_or("forbidden")
                    .and_then(|t| t.lock().unwrap().run(command, &fields, &body));
            }
        }
        let (status, bytes) = match result {
            Ok(b) => ("200 OK", b),
            Err(e) => (
                match e {
                    "forbidden" => "403 Forbidden",
                    "invalid" => "400 Bad Request",
                    _ => "409 Conflict",
                },
                e.as_bytes().to_vec(),
            ),
        };
        write!(
            s,
            "HTTP/1.1 {status}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        )?;
        return s.write_all(&bytes);
    }
    if method != Some("GET") || !matches!(version, Some("HTTP/1.0" | "HTTP/1.1")) {
        return xml(&mut s, 400, "");
    }
    let target = target.unwrap_or_default();
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if state.lock().unwrap().stopping {
        return xml(&mut s, 503, "");
    }
    let args: BTreeMap<_, _> = query
        .split('&')
        .filter_map(|arg| arg.split_once('='))
        .collect();
    let value = |key: &str| args.get(key).copied().unwrap_or("");
    let owner = if let Transport::Authenticated(id) = transport
        && pairing.lock().unwrap().enabled(id)
    {
        Some(id)
    } else {
        None
    };
    let protected = owner.is_some();
    let local = socket.local_addr()?.ip();
    match path {
        "/pair" if protected && value("phrase") == "pairchallenge" => {
            println!("authenticated pairchallenge");
            xml(&mut s, 200, "<paired>1</paired>")
        }
        "/cancel" if let Some(owner) = owner => {
            state.lock().unwrap().launches.cancel(owner);
            xml(&mut s, 200, "<cancel>1</cancel>")
        }
        "/launch" if let Some(owner) = owner => {
            let app_id = value("appid").parse::<u32>().unwrap_or(0);
            let valid = app_id != 0
                && value("corever").parse::<u32>().is_ok_and(|v| v >= 1)
                && value("rikeyid")
                    .parse::<i64>()
                    .is_ok_and(|n| (-2147483648..=4294967295).contains(&n));
            let mut host_state = state.lock().unwrap();
            let started = valid
                && pairing.lock().unwrap().enabled(owner)
                && host_state
                    .launches
                    .start(
                        app_id,
                        value("rikey"),
                        owner,
                        value("rikeyid").parse::<i64>().unwrap_or_default() as u32,
                        (local, socket.peer_addr()?.ip()),
                        launch::client_environment(&args),
                    )
                    .inspect_err(|error| {
                        println!("launch failed device={} error={error}", hex::encode(owner))
                    })
                    .is_ok();
            events::record_at(
                if started { 2 } else { 4 },
                if started {
                    "Application started"
                } else {
                    "Application launch failed"
                },
                None,
            );
            println!("launch {}", if started { 200 } else { 503 });
            if started {
                xml(
                    &mut s,
                    200,
                    &format!(
                        "<gamesession>1</gamesession><sessionUrl0>rtspenc://{}</sessionUrl0>",
                        std::net::SocketAddr::new(local, base + 21)
                    ),
                )
            } else {
                xml(&mut s, 503, "<gamesession>0</gamesession>")
            }
        }
        "/appasset" if protected => {
            let app = value("appid").parse().ok().and_then(|id: u32| {
                state
                    .lock()
                    .unwrap()
                    .launches
                    .catalog
                    .entries
                    .get(&id)
                    .cloned()
            });
            if let Some(bytes) = app.and_then(|a| a.cover_png().ok()) {
                write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                )?;
                s.write_all(&bytes)
            } else {
                xml(&mut s, 404, "")
            }
        }
        "/applist" if protected => xml(&mut s, 200, &state.lock().unwrap().launches.catalog.xml()),
        "/serverinfo" => {
            let external = state
                .lock()
                .unwrap()
                .launches
                .media
                .external_ip
                .map(|ip| format!("<ExternalIP>{ip}</ExternalIP>"))
                .unwrap_or_default();
            let support = state.lock().unwrap().launches.codecs;
            let mask = support.mask();
            let pixels = if support.hevc { 1920 * 1080 } else { 0 };
            println!("serverinfo");
            xml(
                &mut s,
                200,
                &format!(
                    "<hostname>{hostname}</hostname><uniqueid>{id}</uniqueid><appversion>7.1.431.-1</appversion><GfeVersion>3.23.0.74</GfeVersion><HttpsPort>{}</HttpsPort><ExternalPort>{base}</ExternalPort>{external}<LocalIP>{local}</LocalIP><mac>00:00:00:00:00:00</mac><PairStatus>{}</PairStatus><currentgame>0</currentgame><state>SUNSHINE_SERVER_FREE</state><MaxLumaPixelsHEVC>{pixels}</MaxLumaPixelsHEVC><ServerCodecModeSupport>{mask}</ServerCodecModeSupport>",
                    base - 5,
                    u8::from(protected)
                ),
            )
        }
        "/pair" if query.split('&').any(|arg| arg == "phrase=getservercert") => {
            let end = Instant::now() + Duration::from_secs(30);
            let identity = PeerDetails {
                name: value("uniqueid").to_owned(),
                address: socket.peer_addr()?.to_string(),
                fingerprint: pairing::fingerprint(value("clientcert")),
            };
            let Some((key, rx)) = state.lock().unwrap().register(end, identity.clone()) else {
                return xml(&mut s, 503, "<paired>0</paired>");
            };
            events::record("Pairing requested", Some(key));
            println!("pending {key} {identity} expires_in=30s");
            let result = rx.recv_timeout(end.saturating_duration_since(Instant::now()));
            state.lock().unwrap().pending.remove(&key);
            let code = match result {
                Ok(Decision::Pin(pin)) => {
                    let response = pairing.lock().unwrap().begin(
                        key,
                        value("uniqueid"),
                        value("clientcert"),
                        value("salt"),
                        pin,
                    );
                    return match response {
                        Ok(body) => xml(&mut s, 200, &body),
                        Err(_) => {
                            println!("pair {key} {identity} rejected invalid registration");
                            xml(&mut s, 403, "<paired>0</paired>")
                        }
                    };
                }
                Ok(Decision::Approve) => 501,
                Ok(Decision::Cancel) => 403,
                Ok(Decision::Shutdown) => 503,
                Err(_) => 408,
            };
            let outcome = match code {
                408 => "expired",
                403 => "declined",
                501 => "PIN required; enrollment declined",
                _ => "host stopped",
            };
            events::record(outcome, Some(key));
            println!("pair {key} {identity} {outcome} status={code}");
            xml(&mut s, code, "<paired>0</paired>")
        }
        "/pair" => {
            let mut p = pairing.lock().unwrap();
            let result = [
                "clientchallenge",
                "serverchallengeresp",
                "clientpairingsecret",
            ]
            .iter()
            .find_map(|step| {
                args.get(step)
                    .map(|input| p.advance(value("uniqueid"), step, input))
            });
            drop(p);
            match result {
                Some(Ok(body)) => xml(&mut s, 200, &body),
                _ => xml(&mut s, 403, "<paired>0</paired>"),
            }
        }
        _ => xml(&mut s, 403, ""),
    }
}
/// Start both listeners before admitting traffic. EOF drains the sandbox.
fn main() -> io::Result<()> {
    #[cfg(windows)]
    {
        if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--owned-application")) {
            return managed_app::run_child();
        }
        if env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--window-frame-pacer")) {
            return frame_pacer::run();
        }
        lifetime::own_process_tree()?;
    }
    let mut next = 0;
    let mut management = None;
    let mut reserved = Vec::new();
    while run(&mut next, &mut management, &mut reserved)? {}
    Ok(())
}

/// Serve one host generation and drain every listener before reloading a saved profile.
fn run(
    next: &mut u64,
    management: &mut Option<Arc<tiny_http::Server>>,
    reserved: &mut network::Listeners,
) -> io::Result<bool> {
    let mut args: Vec<_> = env::args().collect();
    let web = args.get(1).is_some_and(|arg| arg == "--web");
    if web {
        args.remove(1);
    }
    if web && env::var_os("SUNSHINE_SSH_FIXTURE").is_some() {
        return Err(io::Error::other("web management requires loopback"));
    }
    if args.len() < 3 {
        return Err(io::Error::other(
            "usage: sunshine-host SANDBOX BASE_PORT [PROGRAM ARG ...]",
        ));
    }
    let launcher = args[2]
        .parse::<u16>()
        .ok()
        .filter(|p| (1029..=65514).contains(p))
        .ok_or(io::Error::other("invalid base port"))?;
    let (_lock, id, hostname) = profile::open(Path::new(&args[1]))?;
    if web && env::var_os("SUNSHINE_LAN_FIXTURE").is_some() {
        return Err(io::Error::other("web management requires loopback"));
    }
    let (fixture_ip, peer) = network::fixture_endpoints(
        env::var("SUNSHINE_SSH_FIXTURE").ok().as_deref(),
        env::var("SSH_CONNECTION").ok().as_deref(),
        env::var("SUNSHINE_LAN_FIXTURE").ok().as_deref(),
        launcher,
    )?;
    if env::var_os("SUNSHINE_LAN_FIXTURE").is_some() {
        network::pin_udp_ports(launcher);
    }
    let media = preferences::Saved::load(Path::new(&args[1]))?.current;
    let port = if web {
        media.network.base(launcher)
    } else {
        launcher
    };
    let ips = if web {
        media.network.addresses()?
    } else {
        vec![std::net::IpAddr::V4(fixture_ip)]
    };
    let bind = ips[0];
    let listeners = match network::reserve(reserved, &ips, port) {
        Ok(sockets) => sockets,
        Err(e)
            if web
                && matches!(
                    e.kind(),
                    io::ErrorKind::AddrInUse
                        | io::ErrorKind::AddrNotAvailable
                        | io::ErrorKind::PermissionDenied
                ) =>
        {
            Vec::new()
        }
        Err(e) => return Err(e),
    };
    reserved.clear();
    let pairing = Arc::new(Mutex::new(Pairing::open(Path::new(&args[1]), &media)?));
    let state = Arc::new(Mutex::new(State {
        next: *next,
        listeners: listeners.clone(),
        ..State::default()
    }));
    state.lock().unwrap().launches.console = !web;
    {
        let catalog =
            catalog::Catalog::open_file(Path::new(&args[1]), &args[3..], &media.file_apps)?;
        let mut st = state.lock().unwrap();
        st.launches.catalog = catalog;
        st.launches.codecs = codec::Support::probe(&media);
        st.launches.media = media;
    }
    if web {
        let st = state.lock().unwrap();
        events::configure(
            Path::new(&args[1]),
            st.launches.media.min_log_level,
            &st.launches.media.log_path,
        );
    }
    let admin = if web {
        if management.is_none() {
            let bind = ("127.0.0.1", launcher + 1);
            let server = if admin::management_tls() {
                let st = state.lock().unwrap();
                let (key, cert) =
                    pairing::configured_identity(Path::new(&args[1]), &st.launches.media)?;
                tiny_http::Server::https(
                    bind,
                    tiny_http::SslConfig {
                        certificate: cert.to_pem()?,
                        private_key: key.private_key_to_pem_pkcs8()?,
                    },
                )
            } else {
                tiny_http::Server::http(bind)
            };
            *management = Some(Arc::new(server.map_err(io::Error::other)?));
        }
        Some(admin::start(
            management.as_ref().unwrap().clone(),
            launcher,
            hostname.clone(),
            Path::new(&args[1]),
            state.clone(),
            pairing.clone(),
        )?)
    } else {
        None
    };
    let control = state.clone();
    if !web {
        thread::spawn(move || {
            for line in io::stdin().lines().map_while(Result::ok) {
                if line == "restart" {
                    control.lock().unwrap().restart = true;
                    println!("restart requested; closing sessions");
                    break;
                }
                if line == "help" {
                    println!(
                        "diagnostics | pending | pin REQUEST FOUR_DIGITS | cancel REQUEST | sessions | grant-source SESSION FILE | grant-move-source SESSION FILE | grant-destination SESSION DIRECTORY | hostname NAME | rollback-hostname | restart | quit"
                    );
                    continue;
                }
                if line == "pending" {
                    let st = control.lock().unwrap();
                    println!("requests {}", st.pending.len());
                    for (id, (end, _, device)) in &st.pending {
                        println!(
                            "request {id} {device} expires_in={}s",
                            end.saturating_duration_since(Instant::now()).as_secs()
                        );
                    }
                    continue;
                }
                if line == "diagnostics" {
                    let configured = env::var_os("SUNSHINE_FFMPEG");
                    let encoder =
                        env::var("SUNSHINE_VIDEO_ENCODER").unwrap_or_else(|_| "automatic".into());
                    println!(
                        "diagnostics http={bind}:{port} tls={} rtsp={} ffmpeg={configured:?} file_present={} configured_encoder={encoder:?} target={:?}",
                        port - 5,
                        port + 21,
                        configured.as_ref().is_some_and(|p| Path::new(p).is_file()),
                        args.get(3)
                    );
                    #[cfg(windows)]
                    println!(
                        "diagnostics audio=process-loopback helper_present={} endpoint_override={}",
                        env::current_exe()
                            .is_ok_and(|p| p.with_file_name("process-audio.exe").is_file()),
                        env::var_os("SUNSHINE_AUDIO_ENDPOINT").is_some()
                    );
                    control.lock().unwrap().launches.describe();
                    continue;
                }
                if line == "sessions" {
                    control.lock().unwrap().launches.describe();
                    continue;
                }
                if line.starts_with("hostname ") || line == "rollback-hostname" {
                    match profile::save_name(Path::new(&args[1]), line.strip_prefix("hostname ")) {
                        Ok(()) => println!("settings saved; restart to apply"),
                        Err(e) => println!("settings failed: {e}"),
                    }
                    continue;
                }
                if line == "quit" {
                    break;
                }
                if let Some((kind, rest)) = line.split_once(' ')
                    && matches!(
                        kind,
                        "grant-source" | "grant-destination" | "grant-move-source"
                    )
                    && let Some((session, path)) = rest.split_once(' ')
                {
                    let result = control
                        .lock()
                        .unwrap()
                        .launches
                        .transfers(session, None)
                        .ok_or(io::Error::other("unknown, inactive or expired session"))
                        .and_then(|t| t.lock().unwrap().grant(kind, Path::new(path)));
                    match result {
                        Ok(()) => println!(
                            "transfer-grant true session={session} {kind} path={path:?} expires=session-end"
                        ),
                        Err(e) => println!(
                            "transfer-grant false session={session} {kind} path={path:?} error={e}"
                        ),
                    }
                    continue;
                }
                if let Some(args) = line.strip_prefix("pin ") {
                    if let Some((id, pin)) = args.split_once(' ')
                        && let Ok(id) = id.parse()
                        && pin.len() == 4
                        && pin.bytes().all(|b| b.is_ascii_digit())
                    {
                        let accepted = control
                            .lock()
                            .unwrap()
                            .decide(id, Decision::Pin(pin.as_bytes().try_into().unwrap()));
                        let outcome = if accepted {
                            "PIN submitted; waiting for proof"
                        } else {
                            "stale request; select a pending device"
                        };
                        println!("decision {accepted} request={id} {outcome}");
                    } else {
                        println!("invalid PIN command: pin REQUEST FOUR_DIGITS");
                    }
                    continue;
                }
                if let Some((cmd, k)) = line.split_once(' ')
                    && let Ok(k) = k.parse()
                {
                    let d = match cmd {
                        "cancel" => Decision::Cancel,
                        "approve" => Decision::Approve,
                        _ => continue,
                    };
                    let accepted = control.lock().unwrap().decide(k, d);
                    let outcome = match (accepted, cmd) {
                        (false, _) => "stale request",
                        (true, "cancel") => "declined",
                        _ => "PIN required; enrollment declined",
                    };
                    println!("decision {accepted} request={k} {outcome}");
                }
            }
            control.lock().unwrap().stop();
        });
    }
    if listeners.is_empty() {
        events::record("Streaming listeners unavailable; management is ready", None);
        println!("management-only ready");
    } else {
        events::record("Host listeners ready", None);
        println!(
            "ready {} rtsp {} host={hostname:?}; enter help for commands",
            std::net::SocketAddr::new(bind, port),
            port + 21
        );
    }
    let mut workers: Vec<thread::JoinHandle<()>> = Vec::new();
    while !state.lock().unwrap().stopping {
        pairing.lock().unwrap().expire();
        state.lock().unwrap().launches.reap();
        workers.retain(|w| !w.is_finished());
        for (l, kind) in &listeners {
            let transport = *kind;
            match l.accept() {
                Ok((s, addr))
                    if (if web {
                        addr.ip().is_loopback()
                    } else {
                        addr.ip() == std::net::IpAddr::V4(peer)
                    }) && workers.len() < 16 =>
                {
                    let st = state.clone();
                    let id = id.clone();
                    let hostname = hostname.clone();
                    let pairing = pairing.clone();
                    workers.push(thread::spawn(move || {
                        let run = || -> io::Result<()> {
                            let raw = s.try_clone()?;
                            if matches!(transport, Transport::Tls) {
                                s.set_nonblocking(false)?;
                                s.set_read_timeout(Some(Duration::from_secs(2)))?;
                                s.set_write_timeout(Some(Duration::from_secs(2)))?;
                                let acceptor = pairing.lock().unwrap().tls()?;
                                let stream = acceptor
                                    .accept(s)
                                    .map_err(|_| io::Error::other("TLS handshake failed"))?;
                                let cert = stream
                                    .ssl()
                                    .peer_certificate()
                                    .ok_or(io::Error::other("missing client certificate"))?;
                                if !pairing.lock().unwrap().trusted(&cert) {
                                    return Ok(());
                                }
                                let owner = openssl::sha::sha256(&cert.to_der()?);
                                st.lock()
                                    .unwrap()
                                    .last_seen
                                    .insert(hex::encode(owner), Instant::now());
                                serve(
                                    stream,
                                    &raw,
                                    Transport::Authenticated(owner),
                                    port,
                                    (&id, &hostname),
                                    &st,
                                    &pairing,
                                )
                            } else {
                                serve(s, &raw, transport, port, (&id, &hostname), &st, &pairing)
                            }
                        };
                        let _ = run();
                    }));
                }
                Err(e) if e.kind() != io::ErrorKind::WouldBlock => return Err(e),
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(5));
    }
    if let Some(admin) = admin {
        let _ = admin.join();
    }
    for w in workers {
        let _ = w.join();
    }
    let mut st = state.lock().unwrap();
    *reserved = std::mem::take(&mut st.next_listeners);
    *next = st.next;
    Ok(st.restart)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::process::{Command, Stdio};

    /// Serve one response while a child that inherited the accepted socket is still alive, and
    /// return how long a client that reads through EOF waited.
    fn eof_delay(shutdown: bool) -> (Vec<u8>, Duration) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = thread::spawn(move || {
            let mut c = TcpStream::connect(addr).unwrap();
            let start = Instant::now();
            let mut got = Vec::new();
            // A reset when the inheriting child finally exits still ends the wait.
            let _ = c.read_to_end(&mut got);
            (got, start.elapsed())
        });
        let (mut s, _) = listener.accept().unwrap();
        let raw = s.try_clone().unwrap();
        // Stands in for the capture children started while PLAY is pending.
        let mut child = Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "tests::sleeping_child",
                "--ignored",
                "--nocapture",
            ])
            .env("SUNSHINE_TEST_SLEEP", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        if shutdown {
            complete_response(&mut s, &raw, b"RTSP/1.0 200 OK\r\n\r\n").unwrap();
        } else {
            s.write_all(b"RTSP/1.0 200 OK\r\n\r\n").unwrap();
        }
        drop((s, raw));
        let result = client.join().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        result
    }
    /// Helper process body for `eof_delay`; it only sleeps when launched by that test.
    #[test]
    #[ignore]
    fn sleeping_child() {
        if env::var_os("SUNSHINE_TEST_SLEEP").is_some() {
            thread::sleep(Duration::from_secs(30));
        }
    }
    #[test]
    fn response_reaches_eof_while_children_run() {
        let (body, waited) = eof_delay(true);
        assert!(body.starts_with(b"RTSP/1.0 200 OK"));
        assert!(waited < Duration::from_secs(2), "{waited:?}");
    }
    /// Documents the platform behaviour that motivates the explicit shutdown.
    #[test]
    #[ignore]
    fn plain_drop_waits_for_inheriting_children() {
        let (_, waited) = eof_delay(false);
        println!("plain drop EOF delay: {waited:?}");
    }
    /// Seeded admission sequences check unique consumption, bounded ownership and shutdown.
    #[test]
    fn admission_sequences() {
        for seed in 1..=64u64 {
            let mut x = seed;
            let mut state = State::default();
            let mut requests = BTreeMap::new();
            for _ in 0..256 {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1);
                if x >> 63 == 0 {
                    let r = state.register(
                        Instant::now() + Duration::from_secs(30),
                        PeerDetails::default(),
                    );
                    assert_eq!(r.is_some(), requests.len() < 8);
                    if let Some((k, rx)) = r {
                        assert!(requests.insert(k, rx).is_none())
                    }
                } else if let Some(k) = requests.keys().next().copied() {
                    assert!(state.decide(k, Decision::Cancel));
                    assert!(matches!(
                        requests.remove(&k).unwrap().recv(),
                        Ok(Decision::Cancel)
                    ));
                    assert!(!state.decide(k, Decision::Approve))
                }
            }
            state.stop();
            for rx in requests.into_values() {
                assert!(matches!(rx.recv(), Ok(Decision::Shutdown)))
            }
            assert!(
                state
                    .register(Instant::now(), PeerDetails::default())
                    .is_none()
            );
        }
    }
    #[test]
    fn late_approval() {
        let mut s = State::default();
        let (k, _rx) = s.register(Instant::now(), PeerDetails::default()).unwrap();
        assert!(!s.decide(k, Decision::Approve));
    }
}
