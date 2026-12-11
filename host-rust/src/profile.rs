//! Private, explicit sandbox profile. Legacy profiles must be migrated separately.
use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

/// Windows creates an opaque UUID for each new sandbox.
fn uuid() -> io::Result<String> {
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoCreateGuid(guid: *mut [u32; 4]) -> i32;
    }
    let mut words = [0u32; 4];
    // SAFETY: GUID is 16 bytes with 4-byte alignment. The output lives across the call.
    if unsafe { CoCreateGuid(&mut words) } < 0 {
        return Err(io::Error::other("UUID allocation failed"));
    }
    let bytes = words.map(u32::to_ne_bytes).concat();
    Ok(format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{}",
        words[0],
        words[1] as u16,
        words[1] >> 16,
        bytes[8],
        bytes[9],
        bytes[10..]
            .iter()
            .map(|v| format!("{v:02x}"))
            .collect::<String>()
    ))
}

/// Write and flush a sibling temporary file before replacing the destination.
pub(crate) fn replace(path: &Path, data: &str) -> io::Result<()> {
    let tmp = path.with_extension(uuid()?);
    let mut f = File::create_new(&tmp)?;
    let result = (|| {
        f.write_all(data.as_bytes())?;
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
    if name.is_empty()
        || name.len() > 63
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b" .-_".contains(&b))
    {
        return Err(io::Error::other("invalid sandbox hostname"));
    }
    Ok((lock, id, name))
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
        let dest = dir.join("host.id");
        let mut p = fs::metadata(&dest).unwrap().permissions();
        let original = p.clone();
        p.set_readonly(true);
        fs::set_permissions(&dest, p).unwrap();
        assert!(replace(&dest, "bad").is_err());
        assert_eq!(fs::read_to_string(&dest).unwrap(), id);
        fs::set_permissions(dest, original).unwrap();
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
