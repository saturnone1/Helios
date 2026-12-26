// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Video settings for explicit NVENC and Intel Quick Sync encoder selection.
use crate::codec::Codec;
use serde::{Deserialize, Serialize};
use std::process::Command;

/// Legacy field names are retained for old profile data and settings searches.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hardware {
    pub nvenc_preset: u8,
    pub nvenc_twopass: String,
    pub nvenc_spatial_aq: bool,
    pub nvenc_vbv_increase: u16,
    pub nvenc_h264_cavlc: bool,
    pub qsv_preset: String,
    pub qsv_coder: String,
    pub qsv_slow_hevc: bool,
    pub nvenc_split_encode: String,
}
pub const INTEL_PRESETS: &[&str] = &[
    "veryfast", "faster", "fast", "medium", "slow", "slower", "slowest",
];
pub const INTEL_CODERS: &[&str] = &["auto", "cabac", "cavlc"];
pub const SPLITS: &[&str] = &["disabled", "driver_decides", "enabled"];
pub const PASSES: &[&str] = &["disabled", "quarter_res", "full_res"];
pub fn keys(id: &str) -> &'static [&'static str] {
    match id {
        "nvenc" => &[
            "nvenc_preset",
            "nvenc_twopass",
            "nvenc_spatial_aq",
            "nvenc_vbv_increase",
            "nvenc_h264_cavlc",
            "nvenc_split_encode",
        ],
        "quicksync" => &["qsv_preset", "qsv_coder", "qsv_slow_hevc"],
        _ => &[],
    }
}
impl Default for Hardware {
    fn default() -> Self {
        Self {
            nvenc_preset: 1,
            nvenc_twopass: "quarter_res".into(),
            nvenc_spatial_aq: false,
            nvenc_vbv_increase: 0,
            nvenc_h264_cavlc: false,
            qsv_preset: "medium".into(),
            qsv_coder: "auto".into(),
            qsv_slow_hevc: false,
            nvenc_split_encode: "driver_decides".into(),
        }
    }
}
impl Hardware {
    pub fn valid(&self) -> bool {
        (1..=7).contains(&self.nvenc_preset)
            && self.nvenc_vbv_increase <= 400
            && SPLITS.contains(&self.nvenc_split_encode.as_str())
            && PASSES.contains(&self.nvenc_twopass.as_str())
            && INTEL_PRESETS.contains(&self.qsv_preset.as_str())
            && INTEL_CODERS.contains(&self.qsv_coder.as_str())
    }
    /// Configure the same executable invocation for discovery probes and paired capture.
    pub fn configure(
        &self,
        encoder: &str,
        codec: Codec,
        slow_hevc: bool,
        cmd: &mut Command,
        bitrate: u32,
        fps: u16,
    ) {
        if encoder == "quicksync" {
            cmd.args([
                "-preset",
                &self.qsv_preset,
                "-async_depth",
                "1",
                "-low_power",
                if slow_hevc && codec == Codec::Hevc {
                    "0"
                } else {
                    "1"
                },
                "-forced_idr",
                "1",
            ]);
            if codec == Codec::H264 && self.qsv_coder != "auto" {
                cmd.args(["-cavlc", if self.qsv_coder == "cavlc" { "1" } else { "0" }]);
            }
        } else {
            let pass = match self.nvenc_twopass.as_str() {
                "quarter_res" => "qres",
                "full_res" => "fullres",
                _ => "disabled",
            };
            // The legacy VBV base is one frame of the negotiated bitrate, enlarged by the configured percentage.
            let buffer = (u64::from(bitrate) * 1000 / u64::from(fps))
                * (100 + u64::from(self.nvenc_vbv_increase))
                / 100;
            cmd.args([
                "-preset",
                &format!("p{}", self.nvenc_preset),
                "-tune",
                "ull",
                "-rc",
                "cbr",
                "-zerolatency",
                "1",
                "-multipass",
                pass,
                "-spatial-aq",
                if self.nvenc_spatial_aq { "1" } else { "0" },
                "-bufsize",
                &buffer.to_string(),
            ]);
            if codec == Codec::H264 {
                cmd.args([
                    "-coder",
                    if self.nvenc_h264_cavlc {
                        "cavlc"
                    } else {
                        "cabac"
                    },
                ]);
            } else {
                cmd.args([
                    "-split_encode_mode",
                    match self.nvenc_split_encode.as_str() {
                        "disabled" => "disabled",
                        "enabled" => "forced",
                        _ => "auto",
                    },
                ]);
            }
        }
    }
}
/// Each value must also pass an actual local H.264 encode before the web operator offers it.
pub fn encoder(id: &str, codec: Codec) -> Option<&'static str> {
    match (id, codec) {
        ("quicksync", Codec::H264) => Some("h264_qsv"),
        ("quicksync", Codec::Hevc) => Some("hevc_qsv"),
        ("quicksync", Codec::Av1) => Some("av1_qsv"),
        ("nvenc", Codec::H264) => Some("h264_nvenc"),
        ("nvenc", Codec::Hevc) => Some("hevc_nvenc"),
        ("nvenc", Codec::Av1) => Some("av1_nvenc"),
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_validate_and_reach_discrete_encoder_arguments() {
        let mut h = Hardware {
            nvenc_vbv_increase: 100,
            nvenc_preset: 7,
            nvenc_h264_cavlc: true,
            nvenc_spatial_aq: true,
            nvenc_twopass: "full_res".into(),
            qsv_preset: "fast".into(),
            qsv_coder: "cavlc".into(),
            qsv_slow_hevc: true,
            nvenc_split_encode: "enabled".into(),
        };
        assert!(h.valid());
        for (id, expected) in [
            ("nvenc", vec!["p7", "fullres", "cavlc", "200000"]),
            ("quicksync", vec!["fast", "-cavlc", "1"]),
        ] {
            let mut cmd = Command::new("fixture");
            h.configure(id, Codec::H264, false, &mut cmd, 3000, 30);
            for arg in expected {
                assert!(cmd.get_args().any(|actual| actual == arg));
            }
        }
        for (id, flag, value) in [
            ("quicksync", "-low_power", "0"),
            ("nvenc", "-split_encode_mode", "forced"),
        ] {
            let mut cmd = Command::new("fixture");
            h.configure(id, Codec::Hevc, true, &mut cmd, 3000, 30);
            let args = cmd.get_args().collect::<Vec<_>>();
            assert!(args.windows(2).any(|a| a[0] == flag && a[1] == value));
            assert!(!args.iter().any(|a| *a == "-coder" || *a == "-cavlc"));
        }
        h.nvenc_vbv_increase = 401;
        assert!(!h.valid());
        h.nvenc_vbv_increase = 0;
        h.qsv_coder = "unknown".into();
        assert!(!h.valid());
    }
}
