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
#[serde(default)]
pub struct Media {
    /// Explicit H.264 AMF options; absent keys retain the encoder default.
    pub amd: std::collections::BTreeMap<String, String>,
    /// Video bitrate ceiling in kbit/s. Zero keeps the negotiated rate.
    pub max_bitrate: u32,
    /// Threads requested from the software encoder.
    pub min_threads: u8,
    /// Profile override, or automatic selection via the host environment.
    pub encoder: String,
    /// Zero preserves the negotiated packet size.
    pub packetsize: u16,
    /// Maximum interval between client media pings, in milliseconds.
    pub ping_timeout: u32,
    /// Flat source and destination virtual-key pairs, as in the legacy editor.
    pub keybindings: Vec<u8>,
    pub preset: String,
    pub tune: String,
    pub keyboard: bool,
    pub mouse: bool,
}
/// Explicit allowlist shared by the editor, profile validator and H.264 encoder arguments.
pub const AMD_OPTIONS: &[(&str, &str, &[&str])] = &[
    (
        "amd_usage",
        "usage",
        &[
            "transcoding",
            "webcam",
            "lowlatency_high_quality",
            "lowlatency",
            "ultralowlatency",
        ],
    ),
    ("amd_rc", "rc", &["cbr", "cqp", "vbr_latency", "vbr_peak"]),
    ("amd_quality", "quality", &["speed", "balanced", "quality"]),
    ("amd_enforce_hrd", "enforce_hrd", &["enabled", "disabled"]),
    ("amd_preanalysis", "preanalysis", &["enabled", "disabled"]),
    ("amd_vbaq", "vbaq", &["enabled", "disabled"]),
    ("amd_coder", "coder", &["auto", "cabac", "cavlc"]),
    ("amd_max_au_size", "max_au_size", &[]),
];
/// Translate a supported preference to a discrete FFmpeg option and value.
pub fn amd_option<'a>(key: &str, value: &'a str) -> Option<(&'static str, &'a str)> {
    let (_, flag, choices) = AMD_OPTIONS.iter().find(|row| row.0 == key)?;
    let valid = choices.contains(&value)
        || (choices.is_empty() && value.parse::<i32>().is_ok_and(|n| n >= -1));
    valid.then_some((
        *flag,
        match value {
            "enabled" => "1",
            "disabled" => "0",
            other => other,
        },
    ))
}
impl Default for Media {
    fn default() -> Self {
        Self {
            amd: Default::default(),
            packetsize: 0,
            ping_timeout: 10000,
            keybindings: vec![],
            max_bitrate: 0,
            min_threads: 2,
            encoder: "auto".into(),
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
        self.amd.iter().all(|(k, v)| amd_option(k, v).is_some())
            && (self.packetsize == 0 || self.packetsize >= 256)
            && (100..=600000).contains(&self.ping_timeout)
            && self.keybindings.len().is_multiple_of(2)
            && self.keybindings.len() <= 512
            && self
                .keybindings
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| pair[0])
                .collect::<std::collections::HashSet<_>>()
                .len()
                == self.keybindings.len() / 2
            && (self.max_bitrate == 0 || (100..=30000).contains(&self.max_bitrate))
            && (1..=64).contains(&self.min_threads)
            && (matches!(self.encoder.as_str(), "auto" | "software")
                || cfg!(windows) && self.encoder == "amdvce")
            && PRESETS.contains(&self.preset.as_str())
            && TUNES.contains(&self.tune.as_str())
    }
    /// Translate a key consistently for press and release while preserving pointer events.
    pub fn map_input(&self, event: crate::target::Input) -> crate::target::Input {
        if let crate::target::Input::Key(code, down) = event
            && let Some(pair) = self
                .keybindings
                .as_chunks::<2>()
                .0
                .iter()
                .find(|pair| pair[0] == code)
        {
            crate::target::Input::Key(pair[1], down)
        } else {
            event
        }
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
    /// Old profiles gain conservative defaults and input remapping preserves press/release direction.
    #[test]
    fn migrate_and_validate_media() {
        let mut m: Media = serde_json::from_str(
            r#"{"preset":"fast","tune":"zerolatency","mouse":true,"keyboard":true}"#,
        )
        .unwrap();
        assert_eq!(m.ping_timeout, 10000);
        m.keybindings = vec![65, 66];
        for down in [true, false] {
            assert!(
                m.map_input(crate::target::Input::Key(65, down))
                    == crate::target::Input::Key(66, down)
            );
        }
        m.keybindings.extend([65, 67]);
        assert!(!m.valid());
        m.keybindings.clear();
        m.packetsize = 1;
        assert!(!m.valid());
        assert_eq!(amd_option("amd_vbaq", "enabled"), Some(("vbaq", "1")));
        assert!(amd_option("amd_max_au_size", "-2").is_none());
        assert!(amd_option("amd_quality", "invalid").is_none());
    }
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
