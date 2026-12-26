// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Copy protocol state lives in the authenticated launch and expires with its generation.
use crate::granted::{Directory, Stage};
use openssl::sha::Sha256;
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
};
#[cfg(test)]
mod tests;
pub const CHUNK: usize = 65536;
const LIMIT: u64 = 1 << 30;
type Fields<'a> = BTreeMap<&'a str, &'a str>;
type Reply = Result<Vec<u8>, &'static str>;
/// Operator-approved file identity, retained by handle.
struct Source {
    name: String,
    path: std::path::PathBuf,
    file: File,
    removable: bool,
}
enum Data {
    Put(Stage, String),
    Get(File, bool),
}
/// Ordered chunks retain a bounded retry window.
struct Active {
    id: String,
    name: String,
    size: u64,
    pos: u64,
    hash: Sha256,
    data: Data,
    digest_issued: bool,
    last: Option<(u64, Vec<u8>)>,
}
struct Receipt {
    command: String,
    reply: Vec<u8>,
}
#[derive(Default)]
pub struct Transfers {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    dir: Option<Directory>,
    destination_path: Option<std::path::PathBuf>,
    source: Option<Source>,
    active: Option<Active>,
    done: BTreeMap<String, Receipt>,
}
fn basename(s: &str) -> Option<String> {
    let name = String::from_utf8(hex::decode(s).ok()?).ok()?;
    let stem = name.split('.').next()?.trim_end().to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "NUL" | "AUX" | "PRN" | "CLOCK$")
        || ["COM", "LPT"].iter().any(|p| {
            stem.strip_prefix(p).is_some_and(|n| {
                matches!(n, "¹" | "²" | "³") || n.len() == 1 && n.as_bytes()[0].is_ascii_digit()
            })
        });
    (!reserved
        && !name.starts_with('.')
        && !name.ends_with([' ', '.'])
        && !name.is_empty()
        && name.len() <= 200
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || " _.-".contains(c)))
    .then_some(name)
}
impl Transfers {
    /// Retain the generation's revocation signal while a bounded request is in flight.
    pub fn for_stream(stop: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        Self {
            stop,
            ..Default::default()
        }
    }

    /// Describe only the current operator-authorized transfer paths.
    pub fn scope(&self) -> String {
        let source = self.source.as_ref().map_or_else(
            || "no access".to_owned(),
            |s| {
                format!(
                    "{} {:?}",
                    if s.removable { "read and move" } else { "read" },
                    s.path
                )
            },
        );
        let destination = self
            .destination_path
            .as_ref()
            .map_or_else(|| "no access".to_owned(), |p| format!("write {p:?}"));
        format!("host-to-client: {source}; client-to-host: {destination}; expires=session-end")
    }
    /// Install a local console grant only while no operation is active.
    pub fn grant(&mut self, kind: &str, path: &Path) -> std::io::Result<()> {
        if self.active.is_some() {
            return Err(std::io::Error::other("busy"));
        }
        match kind {
            "grant-destination" => {
                self.dir = Some(Directory::open(path)?);
                self.destination_path = Some(path.into());
            }
            "grant-source" | "grant-move-source" => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or(std::io::Error::other("invalid name"))?;
                let removable = kind == "grant-move-source";
                self.source = Some(Source {
                    path: path.into(),
                    name: name.into(),
                    file: Directory::source(path, removable)?,
                    removable,
                });
            }
            _ => return Err(std::io::Error::other("invalid grant")),
        }
        Ok(())
    }
    /// Dispatch one bounded authenticated command. Completion receipts survive retries within this launch.
    pub fn run(&mut self, cmd: &str, q: &Fields, body: &[u8]) -> Reply {
        if self.stop.load(std::sync::atomic::Ordering::Acquire) {
            return Err("stopped");
        }
        let id = *q.get("op").ok_or("invalid")?;
        if id.len() != 32
            || !id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || body.len() > CHUNK
        {
            return Err("invalid");
        }
        if cmd == "capabilities" {
            let mut caps = Vec::new();
            if cfg!(target_os = "linux") && self.dir.is_some() {
                caps.push("durable-put");
            }
            if cfg!(windows) && self.source.as_ref().is_some_and(|s| s.removable) {
                caps.push("removable-get");
            }
            return Ok(caps.join(" ").into_bytes());
        }
        if cmd == "put-begin" && q.get("mode") == Some(&"move") && !cfg!(target_os = "linux") {
            return Err("move-unavailable");
        }
        if let Some(r) = self.done.get(id) {
            return if r.command == cmd {
                Ok(r.reply.clone())
            } else {
                Err("operation-ended")
            };
        }
        if self.done.len() >= 256 && !self.active.as_ref().is_some_and(|a| a.id == id) {
            return Err("generation-limit");
        }
        if cmd.starts_with("text-") {
            if self.active.as_ref().is_some_and(|a| a.id == id) {
                return Err("busy");
            }
            let response = crate::text_clipboard::command(cmd, body)?;
            self.done.insert(
                id.into(),
                Receipt {
                    command: cmd.into(),
                    reply: response.clone(),
                },
            );
            return Ok(response);
        }
        if matches!(cmd, "put-begin" | "get-begin") {
            let name = basename(q.get("name").ok_or("invalid")?).ok_or("invalid")?;
            let (size, digest) = if cmd == "put-begin" {
                let n = q
                    .get("size")
                    .and_then(|s| s.parse::<u64>().ok())
                    .filter(|n| *n <= LIMIT)
                    .ok_or("size-limit")?;
                let h = *q
                    .get("sha256")
                    .filter(|h| {
                        h.len() == 64
                            && h.bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                    })
                    .ok_or("invalid")?;
                (n, h)
            } else {
                let src = self
                    .source
                    .as_ref()
                    .filter(|s| s.name == name)
                    .ok_or("forbidden")?;
                let n = src.file.metadata().map_err(|_| "source-error")?.len();
                if n > LIMIT {
                    return Err("size-limit");
                }
                (n, "")
            };
            if let Some(a) = &self.active {
                if a.id != id
                    || a.name != name
                    || a.size != size
                    || !match &a.data {
                        Data::Put(_, h) => h == digest,
                        Data::Get(_, m) => {
                            digest.is_empty() && *m == (q.get("mode") == Some(&"move"))
                        }
                    }
                {
                    return Err("busy");
                }
            } else {
                let data = if cmd == "put-begin" {
                    Data::Put(
                        self.dir
                            .as_ref()
                            .ok_or("forbidden")?
                            .stage()
                            .map_err(|_| "stage-error")?,
                        digest.into(),
                    )
                } else {
                    let s = self.source.as_ref().unwrap();
                    let moving = q.get("mode") == Some(&"move");
                    if moving && !s.removable {
                        return Err("move-unavailable");
                    }
                    Data::Get(s.file.try_clone().map_err(|_| "source-error")?, moving)
                };
                self.active = Some(Active {
                    id: id.into(),
                    name,
                    size,
                    pos: 0,
                    hash: Sha256::new(),
                    last: None,
                    digest_issued: false,
                    data,
                });
            }
            return Ok(if cmd == "get-begin" {
                size.to_string().into_bytes()
            } else {
                vec![]
            });
        }
        let a = self
            .active
            .as_mut()
            .filter(|a| a.id == id)
            .ok_or("unknown-operation")?;
        let reply = match cmd {
            "cancel" => vec![],
            "put-chunk" | "get-chunk" => {
                let offset = q
                    .get("offset")
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or("invalid")?;
                let uploading = matches!(a.data, Data::Put(..));
                if uploading != (cmd == "put-chunk") {
                    return Err("wrong-direction");
                }
                if let Some((prev, bytes)) = &a.last
                    && *prev == offset
                {
                    if uploading && bytes != body {
                        return Err("retry-mismatch");
                    }
                    return Ok(if uploading { vec![] } else { bytes.clone() });
                }
                if offset != a.pos {
                    return Err("offset");
                }
                let bytes = match &mut a.data {
                    Data::Put(stage, _) => {
                        if body.is_empty() || body.len() as u64 > a.size - a.pos {
                            return Err("size");
                        }
                        stage
                            .file
                            .seek(SeekFrom::Start(offset))
                            .and_then(|_| stage.file.write_all(body))
                            .map_err(|_| "write-error")?;
                        let mut verified = vec![0; body.len()];
                        stage
                            .file
                            .seek(SeekFrom::Start(offset))
                            .and_then(|_| stage.file.read_exact(&mut verified))
                            .map_err(|_| "readback-error")?;
                        if verified != body {
                            return Err("integrity");
                        }
                        verified
                    }
                    Data::Get(file, _) => {
                        let mut bytes = vec![0; (a.size - a.pos).min(CHUNK as u64) as usize];
                        file.seek(SeekFrom::Start(offset))
                            .and_then(|_| file.read_exact(&mut bytes))
                            .map_err(|_| "source-changed")?;
                        bytes
                    }
                };
                a.hash.update(&bytes);
                a.pos += bytes.len() as u64;
                a.last = Some((offset, bytes.clone()));
                return Ok(if uploading { vec![] } else { bytes });
            }
            "put-commit" | "get-finish" => {
                if a.pos != a.size {
                    return Err("incomplete");
                }
                let digest = hex::encode(a.hash.clone().finish());
                match &mut a.data {
                    Data::Put(stage, expected) if cmd == "put-commit" => {
                        if digest != *expected {
                            return Err("integrity");
                        }
                        if stage.published {
                            return Err("publication-uncertain");
                        }
                        self.dir
                            .as_ref()
                            .unwrap()
                            .publish(stage, &a.name)
                            .map_err(|e| {
                                if stage.published {
                                    "publication-uncertain"
                                } else if e.kind() == std::io::ErrorKind::AlreadyExists {
                                    "conflict"
                                } else {
                                    "publication-error"
                                }
                            })?;
                    }
                    Data::Get(_, removable) if cmd == "get-finish" => {
                        if *removable {
                            a.digest_issued = true;
                            return Ok(digest.into_bytes());
                        }
                    }
                    _ => return Err("wrong-direction"),
                }
                digest.into_bytes()
            }
            #[cfg(windows)]
            "move-ack" => {
                let Data::Get(file, true) = &mut a.data else {
                    return Err("forbidden");
                };
                let digest = hex::encode(a.hash.clone().finish());
                if !a.digest_issued
                    || a.size != a.pos
                    || q.get("sha256") != Some(&digest.as_str())
                    || body != b"durably-committed-delete-source"
                {
                    return Err("receipt-mismatch");
                }
                if file.metadata().map_err(|_| "source-error")?.len() != a.size {
                    return Err("source-changed");
                }
                // Re-read the exact share-denied handle before acting on a receipt.
                file.seek(SeekFrom::Start(0)).map_err(|_| "preserved")?;
                let mut buffer = [0u8; CHUNK];
                let mut checked = Sha256::new();
                loop {
                    let count = file.read(&mut buffer).map_err(|_| "preserved")?;
                    if count == 0 {
                        break;
                    }
                    checked.update(&buffer[..count]);
                }
                if hex::encode(checked.finish()) != digest {
                    return Err("source-changed");
                }
                if self.stop.load(std::sync::atomic::Ordering::Acquire) {
                    return Err("stopped");
                }
                crate::granted::dispose(file).map_err(|_| "preserved")?;
                self.source.take();
                digest.into_bytes()
            }
            _ => return Err("invalid"),
        };
        self.active.take();
        self.done.insert(
            id.into(),
            Receipt {
                command: cmd.into(),
                reply: reply.clone(),
            },
        );
        Ok(reply)
    }
}
