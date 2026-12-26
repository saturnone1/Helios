// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Disposable grants and copy lifecycle tests on the actual host filesystem.
use super::*;
use std::fs;
struct Fixture(std::path::PathBuf);
impl Fixture {
    fn new() -> Self {
        let mut token = [0; 16];
        openssl::rand::rand_bytes(&mut token).unwrap();
        let p = std::env::temp_dir().join(hex::encode(token));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}
/// Four sessions can reuse an operation ID without sharing grants, data, cancellation or completion receipts.
#[test]
fn four_destinations() {
    let fixture = Fixture::new();
    let name = "검증.bin";
    let wire = hex::encode(name);
    let id = "00112233445566778899aabbccddeeff";
    let mut sessions: Vec<_> = (0..4)
        .map(|i| {
            let path = fixture.0.join(i.to_string());
            fs::create_dir(&path).unwrap();
            let mut t = Transfers::default();
            t.grant("grant-destination", &path).unwrap();
            t
        })
        .collect();
    for (i, t) in sessions.iter_mut().enumerate() {
        let bytes = vec![i as u8; CHUNK + 3];
        let hash = hex::encode(openssl::sha::sha256(&bytes));
        let size = bytes.len().to_string();
        let mut q = Fields::from([
            ("op", id),
            ("name", wire.as_str()),
            ("size", size.as_str()),
            ("sha256", hash.as_str()),
            ("offset", "0"),
        ]);
        let call = |t: &mut Transfers, c, q: &Fields, b: &[u8]| t.run(c, q, b);
        call(t, "put-begin", &q, &[]).unwrap();
        call(t, "put-begin", &q, &[]).unwrap();
        call(t, "put-chunk", &q, &bytes[..CHUNK]).unwrap();
        call(t, "put-chunk", &q, &bytes[..CHUNK]).unwrap();
        assert_eq!(call(t, "put-chunk", &q, b"x"), Err("retry-mismatch"));
        assert_eq!(call(t, "put-commit", &q, &[]), Err("incomplete"));
        q.insert("offset", "65536");
        call(t, "put-chunk", &q, &bytes[CHUNK..]).unwrap();
        let path = fixture.0.join(i.to_string()).join(name);
        assert!(!path.exists());
        assert_eq!(call(t, "put-commit", &q, &[]).unwrap(), hash.as_bytes());
        assert_eq!(call(t, "put-commit", &q, &[]).unwrap(), hash.as_bytes());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        q.insert("op", "10112233445566778899aabbccddeeff");
        q.insert("offset", "0");
        t.grant("grant-source", &path).unwrap();
        assert_eq!(call(t, "get-begin", &q, &[]).unwrap(), size.as_bytes());
        assert_eq!(call(t, "get-chunk", &q, &[]).unwrap(), bytes[..CHUNK]);
        assert_eq!(call(t, "get-chunk", &q, &[]).unwrap(), bytes[..CHUNK]);
        q.insert("offset", "65536");
        assert_eq!(call(t, "get-chunk", &q, &[]).unwrap(), bytes[CHUNK..]);
        assert_eq!(call(t, "get-finish", &q, &[]).unwrap(), hash.as_bytes());
        q.insert("op", "20112233445566778899aabbccddeeff");
        q.insert("offset", "0");
        call(t, "put-begin", &q, &[]).unwrap();
        call(t, "put-chunk", &q, &bytes[..CHUNK]).unwrap();
        call(t, "cancel", &q, &[]).unwrap();
        call(t, "cancel", &q, &[]).unwrap();
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        q.insert("op", "30112233445566778899aabbccddeeff");
        call(t, "put-begin", &q, &[]).unwrap();
        call(t, "put-chunk", &q, &bytes[..CHUNK]).unwrap();
        q.insert("offset", "65536");
        call(t, "put-chunk", &q, &bytes[CHUNK..]).unwrap();
        assert!(call(t, "put-commit", &q, &[]).is_err());
        call(t, "cancel", &q, &[]).unwrap();
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}
/// Session teardown revokes a queued operation and drops its unpublished staging file.
#[test]
fn generation_revocation() {
    let f = Fixture::new();
    let signal = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut t = Transfers::for_stream(signal.clone());
    t.grant("grant-destination", &f.0).unwrap();
    let hash = hex::encode(openssl::sha::sha256(b"a"));
    let q = Fields::from([
        ("op", "00112233445566778899aabbccddeeff"),
        ("size", "1"),
        ("name", "61"),
        ("sha256", &hash),
        ("offset", "0"),
    ]);
    t.run("put-begin", &q, &[]).unwrap();
    t.run("put-chunk", &q, b"a").unwrap();
    signal.store(true, std::sync::atomic::Ordering::Release);
    assert_eq!(t.run("put-commit", &q, &[]), Err("stopped"));
    drop(t);
    assert_eq!(fs::read_dir(&f.0).unwrap().count(), 0);
}
/// Reject paths, streams, aliases and Windows device names across both hosts.
#[test]
fn unsafe_names() {
    for n in [
        "",
        "../target",
        "folder/file",
        r"d:\one",
        "COM1.txt",
        "NUL",
        "lpt².doc",
        "a:b",
        "a.",
        "aux .txt",
        ".hidden",
    ] {
        assert!(basename(&hex::encode(n)).is_none(), "accepted {n}");
    }
}
/// A held Linux grant remains relative to its directory after local namespace changes.
#[cfg(target_os = "linux")]
#[test]
fn path_replacement() {
    use std::os::unix::fs::symlink;
    let f = Fixture::new();
    let original = f.0.join("original");
    let moved = f.0.join("moved");
    let other = f.0.join("other");
    fs::create_dir(&original).unwrap();
    fs::create_dir(&other).unwrap();
    let root = Directory::open(&original).unwrap();
    fs::rename(&original, &moved).unwrap();
    symlink(&other, &original).unwrap();
    assert!(Directory::open(&original).is_err());
    let mut s = root.stage().unwrap();
    s.file.write_all(b"one").unwrap();
    root.publish(&mut s, "inside").unwrap();
    assert_eq!(fs::read(moved.join("inside")).unwrap(), b"one");
    assert!(!other.join("inside").exists());
}
#[cfg(windows)]
#[test]
fn move_requires_verified_completion_and_grant() {
    let f = Fixture::new();
    let path = f.0.join("one");
    fs::write(&path, b"sample").unwrap();
    let mut t = Transfers::default();
    t.grant("grant-source", &path).unwrap();
    let h = hex::encode(openssl::sha::sha256(b"sample"));
    let mut q = Fields::from([
        ("op", "00112233445566778899aabbccddeeff"),
        ("name", "6f6e65"),
        ("mode", "move"),
        ("offset", "0"),
        ("sha256", &h[..]),
    ]);
    assert_eq!(t.run("get-begin", &q, &[]), Err("move-unavailable"));
    t.source.take();
    t.grant("grant-move-source", &path).unwrap();
    t.run("get-begin", &q, &[]).unwrap();
    t.run("get-chunk", &q, &[]).unwrap();
    let ack = b"durably-committed-delete-source";
    assert_eq!(t.run("move-ack", &q, ack), Err("receipt-mismatch"));
    t.run("get-finish", &q, &[]).unwrap();
    q.insert("sha256", "bad");
    assert_eq!(t.run("move-ack", &q, ack), Err("receipt-mismatch"));
    assert!(path.exists());
    assert!(fs::write(&path, b"replace").is_err());
    q.insert("sha256", &h);
    assert_eq!(t.run("move-ack", &q, ack).unwrap(), h.as_bytes());
    assert!(!path.exists());
    assert_eq!(t.run("move-ack", &q, ack).unwrap(), h.as_bytes());
}
