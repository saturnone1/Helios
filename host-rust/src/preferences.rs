// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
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
    /// Include release candidates from the operator-provided offline release catalog.
    pub notify_pre_releases: bool,
    #[serde(flatten)]
    pub hardware: crate::hardware::Hardware,
    pub locale: String,
    #[serde(flatten)]
    pub network: crate::network::Network,
    /// Operator event log severity threshold and optional profile-relative destination.
    pub min_log_level: u8,
    pub log_path: String,
    /// Profile-local JSON application catalog selected for the next host generation.
    pub file_apps: String,
    /// Existing browser verifier stored under a private profile filename.
    pub credentials_file: String,
    /// Optional separate profile-local device trust state.
    pub file_state: String,
    /// Optional existing RSA private key and its matching certificate in this profile.
    pub pkey: String,
    pub cert: String,
    /// Global steps precede application-specific steps unless excluded by the application.
    pub global_prep: Vec<crate::preparation::Step>,
    /// Optional informational address in discovery XML.
    pub external_ip: Option<std::net::IpAddr>,
    /// Disable audio capture and transmission for sessions started with these preferences.
    pub stream_audio: bool,
    /// Exact Windows render endpoint explicitly permitted by the host launcher.
    pub audio_sink: String,
    /// Require an explicit external sink for this profile.
    pub external_audio: bool,
    /// Map right Alt to left Windows when an explicit binding does not supersede it.
    pub rightalt_to_win: bool,
    /// Send sub-notch mouse wheel deltas to Windows applications.
    pub high_resolution_scrolling: bool,
    /// Include target-layout scan codes in keyboard messages delivered to the owned HWND.
    pub always_send_scancodes: bool,
    /// Delay in milliseconds, with zero disabling host-generated key repeats.
    pub key_repeat_delay: u32,
    /// Maximum number of host-generated repeats per second.
    pub key_repeat_frequency: f64,
    /// Explicit H.264 AMF options; absent keys retain the encoder default.
    pub amd: std::collections::BTreeMap<String, String>,
    /// Video bitrate ceiling in kbit/s. Zero keeps the negotiated rate.
    pub max_bitrate: u32,
    /// I/P quantization for an explicitly selected AMF constant-QP session.
    pub qp: u8,
    /// Extra video recovery packets per hundred data packets.
    pub fec_percentage: u8,
    /// Threads requested from the software encoder.
    pub min_threads: u8,
    /// Profile override, or automatic selection via the host environment.
    pub encoder: String,
    /// Optional 8-bit software codec modes: auto (0), off (1), or enabled after probe (2).
    pub hevc_mode: u8,
    pub av1_mode: u8,
    /// Optional exact DXGI hardware adapter description for Windows.Graphics.Capture.
    pub adapter_name: String,
    /// Optional current Windows output name for owned-window capture.
    pub output_name: String,
    /// Read FP16 samples on an SDR screen as already gamma encoded.
    pub fp16_sdr_gamma_encoded: bool,
    /// Windows owned-window capture or explicitly isolated monitor acquisition.
    pub capture: String,
    /// Minimum requested cadence for WGC window capture (0 preserves the capture clock).
    pub minimum_fps_target: f64,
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
/// Enumerate hardware adapters in the D3D11 order used by the capture filter.
#[cfg(windows)]
pub fn adapters() -> io::Result<Vec<(u32, String)>> {
    use windows::Win32::Graphics::Dxgi::*;
    let mut rows = Vec::new();
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(io::Error::other)?;
        for index in 0.. {
            let adapter = match factory.EnumAdapters1(index) {
                Ok(a) => a,
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(e) => return Err(io::Error::other(e)),
            };
            let desc = adapter.GetDesc1().map_err(io::Error::other)?;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let end = desc
                .Description
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(desc.Description.len());
            rows.push((index, String::from_utf16_lossy(&desc.Description[..end])));
        }
    }
    Ok(rows)
}
/// Resolve an explicit hardware description again at launch in case adapter ordering changed.
#[cfg(windows)]
pub fn adapter_index(name: &str) -> io::Result<u32> {
    if name.is_empty() {
        return Ok(0);
    }
    adapters()?
        .into_iter()
        .find(|(_, n)| n == name)
        .map(|(i, _)| i)
        .ok_or_else(|| io::Error::other("Selected graphics adapter is unavailable."))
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
            network: Default::default(),
            notify_pre_releases: false,
            hardware: Default::default(),
            locale: "en".into(),
            min_log_level: 2,
            log_path: String::new(),
            file_apps: "web-apps.json".into(),
            credentials_file: "web-account".into(),
            file_state: String::new(),
            pkey: String::new(),
            cert: String::new(),
            global_prep: vec![],
            external_ip: None,
            stream_audio: true,
            audio_sink: String::new(),
            external_audio: false,
            rightalt_to_win: false,
            high_resolution_scrolling: true,
            always_send_scancodes: false,
            key_repeat_delay: 500,
            key_repeat_frequency: 24.9,
            amd: Default::default(),
            packetsize: 0,
            ping_timeout: 10000,
            keybindings: vec![],
            max_bitrate: 0,
            qp: 28,
            fec_percentage: 0,
            min_threads: 2,
            encoder: "auto".into(),
            hevc_mode: 1,
            av1_mode: 1,
            adapter_name: String::new(),
            output_name: String::new(),
            fp16_sdr_gamma_encoded: false,
            capture: "auto".into(),
            minimum_fps_target: 0.,
            preset: "ultrafast".into(),
            tune: "zerolatency".into(),
            keyboard: true,
            mouse: true,
        }
    }
}
/// Monitor acquisition is available only when an operator granted the pattern-only fixture explicitly.
pub fn pattern_monitor() -> bool {
    cfg!(windows)
        && std::env::var("SUNSHINE_MONITOR_INDEX")
            .ok()
            .and_then(|index| index.parse::<u32>().ok())
            .is_some()
        && std::env::var_os("SUNSHINE_TEST_PATTERN_ONLY").is_some()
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
        if !next.valid()
            || rev != saved.revision
            || (next.capture == "ddx" && saved.current.capture != "ddx" && !pattern_monitor())
        {
            return Err(io::Error::other("Invalid or stale settings"));
        }
        if crate::hardware::encoder(&next.encoder, crate::codec::Codec::H264).is_some()
            && (saved.current.encoder != next.encoder || saved.current.hardware != next.hardware)
            && !crate::codec::h264_available(&next)
        {
            return Err(io::Error::other(
                "Selected H.264 hardware settings failed the local encode probe.",
            ));
        }
        if next.audio_sink != saved.current.audio_sink
            || next.external_audio != saved.current.external_audio
        {
            next.audio_route()?;
        }
        if !next.file_state.is_empty() && next.file_state != saved.current.file_state {
            crate::pairing::read_device_state(dir, &next.file_state)?;
        }
        #[cfg(windows)]
        if !next.adapter_name.is_empty() && next.adapter_name != saved.current.adapter_name {
            adapter_index(&next.adapter_name)?;
        }
        #[cfg(windows)]
        if !next.output_name.is_empty()
            && next.output_name != saved.current.output_name
            && !crate::outputs::active()?
                .iter()
                .any(|o| o.id.eq_ignore_ascii_case(&next.output_name))
        {
            return Err(io::Error::other("Selected capture output is unavailable."));
        }
        if next.credentials_file != saved.current.credentials_file {
            crate::admin::account_record(&dir.join(&next.credentials_file))?;
        }
        if next.pkey != saved.current.pkey || next.cert != saved.current.cert {
            crate::pairing::configured_identity(dir, &next)?;
        }
        if next.file_apps != saved.current.file_apps {
            crate::catalog::Catalog::open_file(dir, &[], &next.file_apps)?;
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
/// Restrict writable paths to ordinary private-profile files, including Windows device-name rules.
fn safe_filename(name: &str, suffix: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    !stem.is_empty()
        && name.len() <= 80
        && name.ends_with(suffix)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
        && !matches!(stem.as_str(), "CON" | "NUL" | "PRN" | "AUX")
        && !["COM", "LPT"].iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|n| n.len() == 1 && n.bytes().all(|b| b.is_ascii_digit()))
        })
}
impl Media {
    /// Check launcher authorization again for each session, including profiles moved between hosts.
    pub fn audio_route(&self) -> io::Result<Option<String>> {
        let permitted = std::env::var("SUNSHINE_ALLOWED_AUDIO_ENDPOINT").ok();
        let previous = std::env::var("SUNSHINE_AUDIO_ENDPOINT").ok();
        self.resolve_audio(permitted.as_deref(), previous.as_deref())
    }
    fn resolve_audio(
        &self,
        permitted: Option<&str>,
        previous: Option<&str>,
    ) -> io::Result<Option<String>> {
        if self.audio_sink.is_empty() && !self.external_audio {
            return Ok(previous.map(str::to_owned));
        }
        let sink = self.audio_sink.as_str();
        if cfg!(windows) && !sink.is_empty() && (Some(sink) == permitted || Some(sink) == previous)
        {
            // A launcher-assigned sink takes precedence until external routing is requested.
            let active = if self.external_audio {
                sink
            } else {
                previous.unwrap_or(sink)
            };
            return Ok(Some(active.to_owned()));
        }
        Err(io::Error::other(
            "Selected render endpoint is unavailable to this host.",
        ))
    }
    fn valid(&self) -> bool {
        (self.pkey.is_empty() && self.cert.is_empty()
            || safe_filename(&self.pkey, ".key.pem") && safe_filename(&self.cert, ".cert.pem"))
            && (self.credentials_file == "web-account"
                || safe_filename(&self.credentials_file, ".account"))
            && (self.file_state.is_empty() || safe_filename(&self.file_state, ".devices.json"))
            && (self.minimum_fps_target == 0. || (0.1..=60.).contains(&self.minimum_fps_target))
            && crate::locale::CHOICES
                .iter()
                .any(|(id, _)| *id == self.locale)
            && self.audio_sink.len() <= 512
            && !self.audio_sink.chars().any(char::is_control)
            && (!self.external_audio || !self.audio_sink.is_empty())
            && (cfg!(windows) || self.audio_sink.is_empty())
            && self.hevc_mode <= 2
            && self.av1_mode <= 2
            && self.network.valid()
            && self.hardware.valid()
            && (self.capture == "auto"
                || cfg!(windows) && matches!(self.capture.as_str(), "wgc" | "ddx"))
            && (self.output_name.is_empty()
                || cfg!(windows)
                    && self.output_name.len() <= 64
                    && !self.output_name.chars().any(char::is_control))
            && (!self.fp16_sdr_gamma_encoded || cfg!(windows))
            && (self.capture != "ddx"
                || self.output_name.is_empty() && !self.fp16_sdr_gamma_encoded)
            && self.adapter_name.len() <= 256
            && !self.adapter_name.chars().any(char::is_control)
            && self.key_repeat_delay <= 60000
            && (0.1..=120.0).contains(&self.key_repeat_frequency)
            && self.fec_percentage <= 100
            && self.qp <= 51
            && self.min_log_level <= 6
            && (self.log_path.is_empty() || safe_filename(&self.log_path, ".log"))
            && (self.file_apps == "web-apps.json" || safe_filename(&self.file_apps, ".apps.json"))
            && self.global_prep.len() <= 4
            && self.global_prep.iter().all(|s| s.valid())
            && self.amd.iter().all(|(k, v)| amd_option(k, v).is_some())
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
                || cfg!(windows)
                    && (self.encoder == "amdvce"
                        || crate::hardware::encoder(&self.encoder, crate::codec::Codec::H264)
                            .is_some()))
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
        } else if let crate::target::Input::Key(0xa5, down) = event
            && self.rightalt_to_win
        {
            crate::target::Input::Key(0x5b, down)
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
    fn endpoint_selection_requires_current_launcher_authorization() {
        let mut media = Media::default();
        assert_eq!(media.resolve_audio(Some("A"), None).unwrap(), None);
        assert_eq!(
            media.resolve_audio(None, Some("B")).unwrap().as_deref(),
            Some("B")
        );
        media.external_audio = true;
        assert!(!media.valid());
        assert!(media.resolve_audio(Some("A"), None).is_err());
        media.audio_sink = "A".into();
        assert!(media.resolve_audio(None, Some("B")).is_err());
        if cfg!(windows) {
            assert!(media.valid());
            assert_eq!(
                media.resolve_audio(Some("A"), None).unwrap().as_deref(),
                Some("A")
            );
            assert_eq!(
                media.resolve_audio(None, Some("A")).unwrap().as_deref(),
                Some("A")
            );
        }
        if cfg!(windows) {
            assert_eq!(
                media
                    .resolve_audio(Some("A"), Some("assigned"))
                    .unwrap()
                    .as_deref(),
                Some("A")
            );
            media.external_audio = false;
            assert_eq!(
                media
                    .resolve_audio(Some("A"), Some("assigned"))
                    .unwrap()
                    .as_deref(),
                Some("assigned")
            );
        }
        media.audio_sink.push('\n');
        assert!(!media.valid());
    }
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
        m.rightalt_to_win = true;
        for down in [true, false] {
            assert!(
                m.map_input(crate::target::Input::Key(0xa5, down))
                    == crate::target::Input::Key(0x5b, down)
            );
        }
        m.keybindings = vec![0xa5, 0x41];
        assert!(
            m.map_input(crate::target::Input::Key(0xa5, true))
                == crate::target::Input::Key(0x41, true)
        );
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
            hardware: crate::hardware::Hardware {
                nvenc_preset: 6,
                nvenc_vbv_increase: 25,
                nvenc_spatial_aq: true,
                nvenc_split_encode: "enabled".into(),
                qsv_slow_hevc: true,
                qsv_preset: "slow".into(),
                ..Default::default()
            },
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
