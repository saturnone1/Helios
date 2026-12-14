//! Locally configured application launches and per-launch encrypted RTSP handshakes.
use openssl::symm::{Cipher, decrypt_aead, encrypt_aead};
use std::{
    collections::HashSet,
    io,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};

/// Fixed per-launch metadata shared by the app, companions, preparation and cleanup.
pub type LaunchEnvironment = std::collections::BTreeMap<&'static str, String>;

/// Populate only documented scalar fields from the authenticated launch request.
pub fn client_environment(args: &std::collections::BTreeMap<&str, &str>) -> LaunchEnvironment {
    let mut env = LaunchEnvironment::new();
    let number = |key: &str, default: u32| {
        args.get(key)
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(default)
    };
    let dims = args
        .get("mode")
        .and_then(|mode| {
            let mut parts = mode.split('x');
            let result = [
                parts.next()?.parse::<u32>().ok()?,
                parts.next()?.parse().ok()?,
                parts.next()?.parse().ok()?,
            ];
            parts.next().is_none().then_some(result)
        })
        .unwrap_or([0; 3]);
    for (key, value) in [
        "SUNSHINE_CLIENT_WIDTH",
        "SUNSHINE_CLIENT_HEIGHT",
        "SUNSHINE_CLIENT_FPS",
    ]
    .into_iter()
    .zip(dims)
    {
        env.insert(key, value.to_string());
    }
    for (key, wire) in [
        ("SUNSHINE_CLIENT_HDR", "hdrMode"),
        ("SUNSHINE_CLIENT_ENABLE_SOPS", "sops"),
        ("SUNSHINE_CLIENT_HOST_AUDIO", "localAudioPlayMode"),
    ] {
        env.insert(key, (number(wire, 0) != 0).to_string());
    }
    env.insert("SUNSHINE_CLIENT_GCMAP", number("gcmap", 0).to_string());
    let layout = match number("surroundAudioInfo", 196610) & 0xffff {
        2 => "2.0",
        6 => "5.1",
        8 => "7.1",
        _ => "",
    };
    env.insert("SUNSHINE_CLIENT_AUDIO_CONFIGURATION", layout.into());
    env
}
/// An uncompleted setup owns its process for a bounded interval.
struct Session {
    app: Option<(crate::managed_app::Managed, crate::preparation::Prepared)>,
    retired: Retired,
    alias: u64,
    transfers: std::sync::Arc<std::sync::Mutex<crate::transfer::Transfers>>,
    owner: [u8; 32],
    key: [u8; 16],

    streams: crate::streaming::Streams,
    keyid: u32,
    expires: Instant,
    received: Option<u32>,
    sent: u32,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.streams
            .stop
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some((mut app, prepared)) = self.app.take() {
            if app.has_grace() {
                self.retired
                    .lock()
                    .unwrap()
                    .push(std::thread::spawn(move || {
                        app.close();
                        drop(prepared);
                    }));
            } else {
                app.close();
                drop(prepared);
            }
        }
    }
}
/// Companion processes are detached from their streaming session and owned until host shutdown.
#[derive(Default)]
struct Companions(Vec<Child>);
impl Drop for Companions {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
type Retired = std::sync::Arc<std::sync::Mutex<Vec<std::thread::JoinHandle<()>>>>;
/// Only the local operator selects an executable and its arguments.
#[derive(Default)]
pub struct Launches {
    /// Emit the legacy stdin operator session selector only in console mode.
    pub console: bool,
    pub media: crate::preferences::Media,
    pub codecs: crate::codec::Support,
    pub catalog: crate::catalog::Catalog,
    sessions: Vec<Session>,
    companions: Companions,
    used: HashSet<[u8; 32]>,
    retired: Retired,
}
impl Drop for Launches {
    fn drop(&mut self) {
        self.sessions.clear();
        for worker in self.retired.lock().unwrap().drain(..) {
            let _ = worker.join();
        }
    }
}
impl Launches {
    /// Release expired reservations and exited children.
    pub fn reap(&mut self) {
        self.retired.lock().unwrap().retain(|w| !w.is_finished());
        self.companions
            .0
            .retain_mut(|c| !matches!(c.try_wait(), Ok(Some(_))));
        self.sessions.retain_mut(|s| {
            (s.streams.playing() || s.expires > Instant::now())
                && !s.streams.finished()
                && s.app
                    .as_mut()
                    .is_some_and(|(app, _)| app.running().unwrap_or(false))
        });
    }
    /// Stop the owned application processes and revoke their session grants.
    pub fn close_all(&mut self) -> usize {
        self.reap();
        let n = self.sessions.len();
        self.sessions.clear();
        n
    }
    /// Count only live application reservations and playing sessions.
    pub fn active_count(&mut self) -> usize {
        self.reap();
        self.sessions.len()
    }
    /// End only sessions owned by this mutually authenticated client.
    pub fn cancel(&mut self, owner: [u8; 32]) {
        self.sessions.retain(|s| s.owner != owner);
    }
    /// Start the configured target and reserve a fresh traffic key for encrypted RTSP.
    pub fn start(
        &mut self,
        app_id: u32,
        encoded: &str,
        owner: [u8; 32],
        keyid: u32,
        route: (std::net::IpAddr, std::net::IpAddr),
        mut env: LaunchEnvironment,
    ) -> io::Result<()> {
        let key: [u8; 16] = hex::decode(encoded)
            .ok()
            .and_then(|v| v.try_into().ok())
            .ok_or(io::Error::other("invalid key"))?;
        let fingerprint = openssl::sha::sha256(&key);
        self.reap();
        if !self.retired.lock().unwrap().is_empty()
            || self.sessions.len() >= 4
            || self.used.len() >= 65536
            || self.used.contains(&fingerprint)
        {
            return Err(io::Error::other("reservation unavailable"));
        }
        let app = self
            .catalog
            .entries
            .get(&app_id)
            .ok_or(io::Error::other("unknown application"))?;
        let (program, args) = app
            .command
            .split_first()
            .ok_or(io::Error::other("no configured target"))?;
        let streams = crate::streaming::Streams::new(route, self.media.clone(), self.codecs)?;
        env.insert("SUNSHINE_APP_ID", app_id.to_string());
        env.insert("SUNSHINE_APP_NAME", app.name.clone());
        let mut command = Command::new(program);
        command.envs(&env);
        if !app.directory.is_empty() {
            command.current_dir(&app.directory);
        }
        let (stdout, stderr) = if app.output.is_empty() || app.output == "null" {
            (Stdio::null(), Stdio::null())
        } else {
            let file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&app.output)?;
            (Stdio::from(file.try_clone()?), Stdio::from(file))
        };
        let mut steps = if app.exclude_global {
            vec![]
        } else {
            self.media.global_prep.clone()
        };
        steps.extend_from_slice(&app.steps);
        if self.companions.0.len() + app.detached.len() > 16 {
            return Err(io::Error::other("Too many active companion processes."));
        }
        let prepared = crate::preparation::Prepared::start(&steps, &app.directory, &env)?;
        let mut pending = Companions::default();
        for args in &app.detached {
            let (exe, argv) = args
                .split_first()
                .ok_or(io::Error::other("Invalid companion command."))?;
            let mut cmd = Command::new(exe);
            cmd.envs(&env)
                .args(argv)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            if !app.directory.is_empty() {
                cmd.current_dir(&app.directory);
            }
            pending.0.push(cmd.spawn()?);
        }
        let child =
            crate::managed_app::Managed::spawn(command, program, args, stdout, stderr, app)?;
        self.companions.0.append(&mut pending.0);
        self.used.insert(fingerprint);
        if self.console {
            println!("transfer-session {}", hex::encode(fingerprint));
        }
        static NEXT_SESSION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.sessions.push(Session {
            app: Some((child, prepared)),
            retired: self.retired.clone(),
            alias: NEXT_SESSION.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            transfers: std::sync::Arc::new(std::sync::Mutex::new(
                crate::transfer::Transfers::for_stream(streams.stop.clone()),
            )),
            owner,
            streams,
            keyid,
            key,
            expires: Instant::now() + Duration::from_secs(30),
            received: None,
            sent: 0,
        });
        Ok(())
    }
    /// Return aliases and device fingerprints for live grant destinations.
    pub fn playing(&mut self) -> Vec<(u64, String, String)> {
        self.reap();
        self.sessions
            .iter()
            .filter(|session| session.streams.playing())
            .map(|session| {
                (
                    session.alias,
                    hex::encode(session.owner),
                    session.transfers.lock().unwrap().scope(),
                )
            })
            .collect()
    }
    /// List exact owners and scopes available to the local operator.
    pub fn describe(&mut self) {
        self.reap();
        println!(
            "sessions {} (file grants expire when session ends; text clipboard is separate)",
            self.sessions.len()
        );
        for s in &self.sessions {
            println!(
                "session {} device={} playing={} alias=S{} {}",
                hex::encode(openssl::sha::sha256(&s.key)),
                hex::encode(s.owner),
                s.streams.playing(),
                s.alias,
                s.transfers.lock().unwrap().scope()
            );
        }
    }
    /// Resolve a live generation and, for network commands, the paired peer.
    pub fn transfers(
        &mut self,
        id: &str,
        peer: Option<[u8; 32]>,
    ) -> Option<std::sync::Arc<std::sync::Mutex<crate::transfer::Transfers>>> {
        self.reap();
        self.sessions
            .iter_mut()
            .find(|s| {
                s.streams.playing()
                    && peer.is_none_or(|p| p == s.owner)
                    && (hex::encode(openssl::sha::sha256(&s.key)) == id
                        || (peer.is_none() && id == format!("S{}", s.alias)))
            })
            .map(|s| s.transfers.clone())
    }
    /// Authenticate a record before dispatch and never share counters across reservations.
    pub fn reply(&mut self, data: &[u8]) -> Option<Vec<u8>> {
        if data.len() < 24 {
            return None;
        }
        let count = u32::from_be_bytes(data[4..8].try_into().ok()?);
        for s in &mut self.sessions {
            if s.expires <= Instant::now() || s.received.is_some_and(|old| count <= old) {
                continue;
            }
            let Ok(plain) = decrypt_aead(
                Cipher::aes_128_gcm(),
                &s.key,
                Some(&iv(count, b'C')),
                &[],
                &data[24..],
                &data[8..24],
            ) else {
                continue;
            };
            s.received = Some(count);
            let request = std::str::from_utf8(&plain).ok()?;
            let (head, sdp) = request.split_once("\r\n\r\n")?;
            let mut lines = head.split("\r\n");
            let mut line = lines.next()?.split_ascii_whitespace();
            let method = line.next()?;
            let target = line.next()?;
            if line.next() != Some("RTSP/1.0") {
                return None;
            }
            let seq = lines.find_map(|h| {
                let (k, v) = h.split_once(':')?;
                k.eq_ignore_ascii_case("cseq")
                    .then(|| v.trim().parse::<u32>().ok())
                    .flatten()
            })?;
            let session = head
                .lines()
                .filter_map(|l| l.split_once(':'))
                .find(|(k, _)| k.eq_ignore_ascii_case("session"))
                .map(|(_, v)| v.trim());
            let mut extra = String::new();
            let mut description = format!(
                "v=0\r\na=x-ss-general.featureFlags:0\r\n{}a=fmtp:97 surround-params=21101\r\n",
                s.streams.encryption_description()
            );
            if self.codecs.hevc {
                description += "sprop-parameter-sets=AAAAAU\r\n";
            }
            if self.codecs.av1 {
                description += "a=rtpmap:98 AV1/90000\r\n";
            }
            let (status, body) = match method {
                "SETUP" => match s.streams.setup(target, session) {
                    Ok(headers) => {
                        extra = headers;
                        ("200 OK", "")
                    }
                    Err(_) => ("400 Bad Request", ""),
                },
                "ANNOUNCE" => {
                    if s.streams.announce(session, sdp).is_ok() {
                        ("200 OK", "")
                    } else {
                        ("400 Bad Request", "")
                    }
                }
                "PLAY" => {
                    if s.streams
                        .play(session, &mut s.app.as_mut().unwrap().0, s.key, s.keyid)
                        .is_ok()
                    {
                        ("200 OK", "")
                    } else {
                        ("503 Service Unavailable", "")
                    }
                }
                "OPTIONS" => ("200 OK", ""),
                "DESCRIBE" => ("200 OK", description.as_str()),
                _ => ("501 Not Implemented", ""),
            };
            let route = match method {
                "OPTIONS" | "DESCRIBE" | "SETUP" | "ANNOUNCE" | "PLAY" => method,
                _ => "other",
            };
            println!("rtsp {route} {status}");
            let reply = format!(
                "RTSP/1.0 {status}\r\nCSeq: {seq}\r\n{extra}Content-Length: {}\r\n\r\n{body}",
                body.len()
            );
            s.sent = s.sent.checked_add(1)?;
            return encrypt_record(&s.key, s.sent, b'H', reply.as_bytes());
        }
        None
    }
}
/// Moonlight places the little-endian counter first and the message domain last.
fn iv(counter: u32, origin: u8) -> [u8; 12] {
    let mut iv = [0; 12];
    iv[..4].copy_from_slice(&counter.to_le_bytes());
    iv[10] = origin;
    iv[11] = b'R';
    iv
}
/// Encode a length-marked record with its GCM tag preceding the ciphertext.
fn encrypt_record(key: &[u8; 16], count: u32, origin: u8, plain: &[u8]) -> Option<Vec<u8>> {
    let mut tag = [0; 16];
    let payload = encrypt_aead(
        Cipher::aes_128_gcm(),
        key,
        Some(&iv(count, origin)),
        &[],
        plain,
        &mut tag,
    )
    .ok()?;
    let mut out = ((payload.len() as u32) | 0x80000000).to_be_bytes().to_vec();
    out.extend(count.to_be_bytes());
    out.extend(tag);
    out.extend(payload);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Only complete numeric modes and recognized channel counts reach application processes.
    #[test]
    fn client_metadata_defaults_and_surround() {
        for (wire, layout) in [("6", "5.1"), ("8", "7.1"), ("1", ""), ("bad", "2.0")] {
            let args = [
                ("surroundAudioInfo", wire),
                ("mode", "1600x900x60x1"),
                ("hdrMode", "1"),
            ]
            .into();
            let env = client_environment(&args);
            assert_eq!(env["SUNSHINE_CLIENT_AUDIO_CONFIGURATION"], layout);
            assert_eq!(env["SUNSHINE_CLIENT_WIDTH"], "0");
            assert_eq!(env["SUNSHINE_CLIENT_HDR"], "true");
            assert_eq!(env["SUNSHINE_CLIENT_HOST_AUDIO"], "false");
        }
    }
    /// Verify routing by key, rejection of forgery and replay, and direction-specific reply decryption.
    #[test]
    fn encrypted_exchange() {
        let mut launches = Launches::default();
        launches.catalog = crate::catalog::Catalog::open(
            std::path::Path::new("unused-test-directory"),
            &[
                std::env::current_exe().unwrap().to_str().unwrap().into(),
                "--list".into(),
            ],
        )
        .unwrap();
        let key = [3; 16];
        let route = (
            std::net::Ipv4Addr::LOCALHOST.into(),
            std::net::Ipv4Addr::LOCALHOST.into(),
        );
        launches
            .start(1, &hex::encode(key), [1; 32], 0, route, Default::default())
            .unwrap();
        let request =
            encrypt_record(&key, 1, b'C', b"OPTIONS * RTSP/1.0\r\nCSeq: 9\r\n\r\n").unwrap();
        let mut bad = request.clone();
        bad[8] ^= 1;
        assert!(launches.reply(&bad).is_none());
        let reply = launches.reply(&request).unwrap();
        let plain = decrypt_aead(
            Cipher::aes_128_gcm(),
            &key,
            Some(&iv(1, b'H')),
            &[],
            &reply[24..],
            &reply[8..24],
        )
        .unwrap();
        assert!(plain.starts_with(b"RTSP/1.0 200 OK\r\nCSeq: 9"));
        assert!(launches.reply(&request).is_none());
        launches.cancel([2; 32]);
        assert_eq!(launches.sessions.len(), 1);
        launches.cancel([1; 32]);
        assert!(launches.sessions.is_empty());
        assert!(
            launches
                .start(1, &hex::encode(key), [1; 32], 0, route, Default::default())
                .is_err()
        );
    }
}
