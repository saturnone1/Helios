//! Loopback-only Sunshine discovery and pairing admission sandbox.
mod pairing;
mod profile;
use pairing::Pairing;
use std::{
    collections::BTreeMap,
    env,
    io::{self, BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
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
/// Serializes pending pair ownership, expiry and shutdown.
#[derive(Default)]
struct State {
    next: u64,
    pending: BTreeMap<u64, (Instant, mpsc::Sender<Decision>)>,
    stopping: bool,
}
impl State {
    /// Reserve a unique pending request until its deadline.
    fn register(&mut self, deadline: Instant) -> Option<(u64, mpsc::Receiver<Decision>)> {
        if self.stopping || self.pending.len() >= 8 {
            return None;
        }
        self.next = self.next.checked_add(1)?;
        let (tx, rx) = mpsc::channel();
        self.pending.insert(self.next, (deadline, tx));
        Some((self.next, rx))
    }
    /// Consume a single unexpired request.
    fn decide(&mut self, id: u64, decision: Decision) -> bool {
        self.pending
            .remove(&id)
            .is_some_and(|(end, tx)| Instant::now() < end && tx.send(decision).is_ok())
    }
    /// Wake every waiting HTTP worker before joining it.
    fn stop(&mut self) {
        self.stopping = true;
        for (_, (_, tx)) in std::mem::take(&mut self.pending) {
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
    Rtsp,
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
    while !buf.ends_with(b"\r\n\r\n") {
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
    }
    let Ok(headers) = std::str::from_utf8(&buf) else {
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
    let protected = matches!(transport, Transport::Tls);
    match path {
        "/pair" if protected && value("phrase") == "pairchallenge" => {
            println!("authenticated pairchallenge");
            xml(&mut s, 200, "<paired>1</paired>")
        }
        "/applist" if protected => xml(
            &mut s,
            200,
            "<App><AppTitle>Desktop</AppTitle><ID>1</ID><IsHdrSupported>0</IsHdrSupported></App>",
        ),
        "/serverinfo" => {
            println!("serverinfo");
            xml(
                &mut s,
                200,
                &format!(
                    "<hostname>{hostname}</hostname><uniqueid>{id}</uniqueid><appversion>7.1.431.-1</appversion><GfeVersion>3.23.0.74</GfeVersion><HttpsPort>{}</HttpsPort><ExternalPort>{base}</ExternalPort><LocalIP>127.0.0.1</LocalIP><mac>00:00:00:00:00:00</mac><PairStatus>{}</PairStatus><currentgame>0</currentgame><state>SUNSHINE_SERVER_FREE</state><MaxLumaPixelsHEVC>0</MaxLumaPixelsHEVC><ServerCodecModeSupport>0</ServerCodecModeSupport>",
                    base - 5,
                    u8::from(protected)
                ),
            )
        }
        "/pair" if query.split('&').any(|arg| arg == "phrase=getservercert") => {
            let end = Instant::now() + Duration::from_secs(30);
            let Some((key, rx)) = state.lock().unwrap().register(end) else {
                return xml(&mut s, 503, "<paired>0</paired>");
            };
            println!("pending {key}");
            let result = rx.recv_timeout(end.saturating_duration_since(Instant::now()));
            state.lock().unwrap().pending.remove(&key);
            let code = match result {
                Ok(Decision::Pin(pin)) => {
                    let response = pairing.lock().unwrap().begin(
                        value("uniqueid"),
                        value("clientcert"),
                        value("salt"),
                        pin,
                    );
                    return match response {
                        Ok(body) => xml(&mut s, 200, &body),
                        Err(_) => xml(&mut s, 403, "<paired>0</paired>"),
                    };
                }
                Ok(Decision::Approve) => 501,
                Ok(Decision::Cancel) => 403,
                Ok(Decision::Shutdown) => 503,
                Err(_) => 408,
            };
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
    let args: Vec<_> = env::args().collect();
    if args.len() != 3 {
        return Err(io::Error::other("usage: sunshine-host SANDBOX BASE_PORT"));
    }
    let port = args[2]
        .parse::<u16>()
        .ok()
        .filter(|p| (1029..=65514).contains(p))
        .ok_or(io::Error::other("invalid base port"))?;
    let (_lock, id, hostname) = profile::open(Path::new(&args[1]))?;
    let http = TcpListener::bind(("127.0.0.1", port))?;
    let rtsp = TcpListener::bind(("127.0.0.1", port + 21))?;
    let pairing = Arc::new(Mutex::new(Pairing::open(Path::new(&args[1]))?));
    let tls = TcpListener::bind(("127.0.0.1", port - 5))?;
    for l in [&http, &rtsp, &tls] {
        l.set_nonblocking(true)?
    }
    let state = Arc::new(Mutex::new(State::default()));
    let control = state.clone();
    thread::spawn(move || {
        for line in BufReader::new(io::stdin()).lines().map_while(Result::ok) {
            if line == "quit" {
                break;
            }
            if let Some(args) = line.strip_prefix("pin ") {
                if let Some((id, pin)) = args.split_once(' ')
                    && let Ok(id) = id.parse()
                    && pin.len() == 4
                    && pin.bytes().all(|b| b.is_ascii_digit())
                {
                    println!(
                        "decision {}",
                        control
                            .lock()
                            .unwrap()
                            .decide(id, Decision::Pin(pin.as_bytes().try_into().unwrap()))
                    );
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
                println!("decision {}", control.lock().unwrap().decide(k, d));
            }
        }
        control.lock().unwrap().stop();
    });
    println!("ready 127.0.0.1:{port} rtsp {}", port + 21);
    let mut workers: Vec<thread::JoinHandle<()>> = Vec::new();
    while !state.lock().unwrap().stopping {
        workers.retain(|w| !w.is_finished());
        for (l, transport) in [
            (&http, Transport::Http),
            (&rtsp, Transport::Rtsp),
            (&tls, Transport::Tls),
        ] {
            match l.accept() {
                Ok((s, _)) if workers.len() < 16 => {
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
                                if !stream
                                    .ssl()
                                    .peer_certificate()
                                    .is_some_and(|cert| pairing.lock().unwrap().trusted(&cert))
                                {
                                    return Ok(());
                                }
                                serve(
                                    stream,
                                    &raw,
                                    transport,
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
    for w in workers {
        let _ = w.join();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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
                    let r = state.register(Instant::now() + Duration::from_secs(30));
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
            assert!(state.register(Instant::now()).is_none());
        }
    }
    #[test]
    fn late_approval() {
        let mut s = State::default();
        let (k, _rx) = s.register(Instant::now()).unwrap();
        assert!(!s.decide(k, Decision::Approve));
    }
}
