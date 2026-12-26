// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Private, explicit sandbox profile. Legacy profiles must be migrated separately.
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

/// Read a bounded regular profile file. Reject Windows reparse points and Unix symlinks.
pub fn read_private_file(path: &Path, max: u64) -> io::Result<Vec<u8>> {
    let m = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("Invalid private profile file."));
        }
    }
    if !m.is_file() || m.len() > max {
        return Err(io::Error::other("Invalid private profile file."));
    }
    fs::read(path)
}
/// Generate a random RFC 4122 version 4 identifier.
fn uuid() -> io::Result<String> {
    let mut bytes = [0u8; 16];
    openssl::rand::rand_bytes(&mut bytes)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = hex::encode(bytes);
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    ))
}

/// Write and flush a sibling temporary file before replacing the destination.
pub(crate) fn replace(path: &Path, data: &str) -> io::Result<()> {
    replace_bytes(path, data.as_bytes())
}
/// Atomically replace profile-owned binary data after flushing the temporary file.
pub fn replace_bytes(path: &Path, data: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension(uuid()?);
    let mut options = File::options();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut f = options.open(&tmp)?;
    let result = (|| {
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Acquire the sandbox writer lock and validate the supported trust format.
pub fn open(dir: &Path) -> io::Result<(File, String, String)> {
    if !dir.exists() {
        fs::create_dir(dir)?;
    }
    let lock_path = dir.join("sunshine-sandbox-v1.lock");
    if !lock_path.exists() && dir.read_dir()?.next().is_some() {
        return Err(io::Error::other("expected an empty sandbox directory"));
    }
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;
    lock.try_lock()?;
    let config = dir.join("host.id");
    let trust = dir.join("trust.v1");
    if !config.exists() {
        if trust.exists() {
            return Err(io::Error::other("incomplete profile"));
        }
        replace(&dir.join("hostname"), "Sunshine Rust Sandbox")?;
        replace(&config, &uuid()?)?;
        replace(&trust, "[]\n")?;
    }
    if fs::read_to_string(trust)? != "[]\n" {
        return Err(io::Error::other("unsupported trust store"));
    }
    let id = fs::read_to_string(config)?;
    if id.len() != 36
        || !id.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
    {
        return Err(io::Error::other("invalid host identity"));
    }
    let name = fs::read_to_string(dir.join("hostname"))?;
    validate_name(&name)?;
    recover_name(dir, &name)?;
    Ok((lock, id, name))
}

/// Validate a hostname before storing or rendering it in discovery XML.
fn validate_name(name: &str) -> io::Result<()> {
    if name.is_empty()
        || name.len() > 63
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" .-_".contains(&b))
    {
        return Err(io::Error::other("invalid sandbox hostname"));
    }
    Ok(())
}

/// Finish rotating a committed generation, or discard an uncommitted edit.
fn recover_name(dir: &Path, current: &str) -> io::Result<()> {
    let journal = dir.join("hostname.pending");
    let entry = match fs::read_to_string(&journal) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    let (before, after) = entry
        .split_once('\n')
        .ok_or_else(|| io::Error::other("invalid hostname journal"))?;
    validate_name(before)?;
    validate_name(after)?;
    if current == after {
        replace(&dir.join("hostname.previous"), before)?;
    } else if current != before {
        return Err(io::Error::other("hostname differs from pending edit"));
    }
    fs::remove_file(journal)
}

/// Save or restore the hostname while holding the profile writer lock.
pub fn save_name(dir: &Path, value: Option<&str>) -> io::Result<()> {
    let name = dir.join("hostname");
    let before = fs::read_to_string(&name)?;
    validate_name(&before)?;
    recover_name(dir, &before)?;
    let Some(after) = value else {
        let previous = fs::read_to_string(dir.join("hostname.previous"))?;
        validate_name(&previous)?;
        return replace(&name, &previous);
    };
    validate_name(after)?;
    if before == after {
        return Ok(());
    }
    replace(&dir.join("hostname.pending"), &format!("{before}\n{after}"))?;
    replace(&name, after)?;
    // The hostname rename commits the edit. Recovery retries deferred cleanup.
    let _ = recover_name(dir, after);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn storage_failures_preserve_original() {
        let dir = std::env::temp_dir().join(uuid().unwrap());
        let (lock, id, _) = open(&dir).unwrap();
        assert!(open(&dir).is_err());
        drop(lock);
        assert_eq!(open(&dir).unwrap().1, id);
        assert!(replace(&dir, "overwrite").is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);
        #[cfg(windows)]
        {
            let dest = dir.join("host.id");
            let mut p = fs::metadata(&dest).unwrap().permissions();
            let original = p.clone();
            p.set_readonly(true);
            fs::set_permissions(&dest, p).unwrap();
            assert!(replace(&dest, "bad").is_err());
            assert_eq!(fs::read_to_string(&dest).unwrap(), id);
            fs::set_permissions(dest, original).unwrap();
        }
        assert!(save_name(&dir, None).is_err());
        assert!(save_name(&dir, Some("<bad>")).is_err());
        save_name(&dir, Some("Fixture")).unwrap();
        assert_eq!(open(&dir).unwrap().2, "Fixture");
        save_name(&dir, Some("Fixture")).unwrap();
        fs::write(dir.join("hostname.pending"), "Fixture\nInterrupted").unwrap();
        assert_eq!(open(&dir).unwrap().2, "Fixture");
        assert_eq!(
            fs::read_to_string(dir.join("hostname.previous")).unwrap(),
            "Sunshine Rust Sandbox"
        );
        fs::write(
            dir.join("hostname.pending"),
            "Sunshine Rust Sandbox\nFixture",
        )
        .unwrap();
        fs::write(dir.join("hostname.previous"), "Older").unwrap();
        assert_eq!(open(&dir).unwrap().2, "Fixture");
        save_name(&dir, None).unwrap();
        assert_eq!(open(&dir).unwrap().2, "Sunshine Rust Sandbox");
        let name = dir.join("hostname");
        fs::write(&name, "invalid<tag>").unwrap();
        assert!(open(&dir).is_err());
        replace(&name, "Lab Host").unwrap();
        assert_eq!(open(&dir).unwrap().2, "Lab Host");
        fs::write(dir.join("trust.v1"), "broken").unwrap();
        assert!(open(&dir).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
