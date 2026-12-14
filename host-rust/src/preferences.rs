//! Versioned stream preferences shared by the browser and the media pipeline.
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};
pub const PRESETS: &[&str] = &[
    "ultrafast",
    "superfast",
    "veryfast",
    "faster",
    "fast",
    "medium",
    "slow",
    "slower",
    "veryslow",
];
pub const TUNES: &[&str] = &[
    "film",
    "animation",
    "grain",
    "stillimage",
    "fastdecode",
    "zerolatency",
];
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Media {
    pub preset: String,
    pub tune: String,
    pub keyboard: bool,
    pub mouse: bool,
}
impl Default for Media {
    fn default() -> Self {
        Self {
            preset: "ultrafast".into(),
            tune: "zerolatency".into(),
            keyboard: true,
            mouse: true,
        }
    }
}
/// Store the current and previous preference set together for atomic restore.
#[derive(Default, Serialize, Deserialize)]
pub struct Saved {
    pub current: Media,
    pub previous: Option<Media>,
    pub revision: u64,
}
impl Saved {
    pub fn load(dir: &Path) -> io::Result<Self> {
        match fs::read(dir.join("stream-settings.json")) {
            Ok(bytes) => {
                let result: Self = serde_json::from_slice(&bytes)?;
                if !result.current.valid() || result.previous.as_ref().is_some_and(|p| !p.valid()) {
                    return Err(io::Error::other("Invalid stream preferences"));
                }
                Ok(result)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }
    /// Reject stale editors and commit the previous settings with their replacement.
    pub fn update(dir: &Path, rev: u64, new: Option<Media>) -> io::Result<()> {
        let mut saved = Self::load(dir)?;
        let next = new
            .or_else(|| saved.previous.clone())
            .ok_or(io::Error::other("No previous settings"))?;
        if !next.valid() || rev != saved.revision {
            return Err(io::Error::other("Invalid or stale settings"));
        }
        saved.previous = Some(std::mem::replace(&mut saved.current, next));
        saved.revision = saved
            .revision
            .checked_add(1)
            .ok_or(io::Error::other("Revision exhausted"))?;
        super::profile::replace(
            &dir.join("stream-settings.json"),
            &serde_json::to_string(&saved)?,
        )
    }
}
impl Media {
    fn valid(&self) -> bool {
        PRESETS.contains(&self.preset.as_str()) && TUNES.contains(&self.tune.as_str())
    }
    /// Apply operator input permissions only to decoded events.
    pub fn permits(&self, event: &crate::target::Input) -> bool {
        match event {
            crate::target::Input::Key(..) => self.keyboard,
            _ => self.mouse,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Verify active permissions, persisted revisions, invalid input and atomic restore.
    #[test]
    fn change_and_restore() {
        let mut nonce = [0; 16];
        openssl::rand::rand_bytes(&mut nonce).unwrap();
        let dir = std::env::temp_dir().join(hex::encode(nonce));
        fs::create_dir(&dir).unwrap();
        assert!(Saved::update(&dir, 0, None).is_err());
        let config = Media {
            keyboard: false,
            mouse: true,
            preset: "fast".into(),
            ..Default::default()
        };
        assert!(!config.permits(&crate::target::Input::Key(65, true)));
        assert!(config.permits(&crate::target::Input::Button(1, true)));
        Saved::update(&dir, 0, Some(config.clone())).unwrap();
        assert!(Saved::update(&dir, 0, None).is_err());
        assert_eq!(Saved::load(&dir).unwrap().current, config);
        assert!(
            Saved::update(
                &dir,
                1,
                Some(Media {
                    preset: "unknown".into(),
                    ..config
                })
            )
            .is_err()
        );
        Saved::update(&dir, 1, None).unwrap();
        assert_eq!(Saved::load(&dir).unwrap().current, Media::default());
        fs::remove_dir_all(dir).unwrap();
    }
}
