// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Optional SDR encoders are advertised only after producing a real loopback RTP packet.
use crate::preferences::Media;
use std::{
    io::{self, Write},
    net::UdpSocket,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub enum Codec {
    #[default]
    H264,
    Hevc,
    Av1,
}
impl Codec {
    pub fn encoder(self) -> &'static str {
        match self {
            Self::H264 => "libx264",
            Self::Hevc => "libx265",
            Self::Av1 => "libsvtav1",
        }
    }
    /// Select the AMF implementation for the negotiated bitstream.
    pub fn amf_encoder(self) -> &'static str {
        match self {
            Self::H264 => "h264_amf",
            Self::Hevc => "hevc_amf",
            Self::Av1 => "av1_amf",
        }
    }
    /// Apply only the AMF options that FFmpeg exposes for this specific codec.
    pub fn configure_amf(self, cmd: &mut Command, media: &Media) -> io::Result<()> {
        if media.amd.get("amd_rc").is_some_and(|mode| mode == "cqp") {
            let qp = media.qp.to_string();
            cmd.args(["-qp_i", &qp, "-qp_p", &qp]);
        }
        for (key, value) in &media.amd {
            if (key == "amd_coder" && self != Self::H264)
                || (self == Self::Av1 && matches!(key.as_str(), "amd_vbaq" | "amd_max_au_size"))
            {
                continue;
            }
            // AMF can retain CABAC in the high profile even with an explicit CAVLC request.
            if key == "amd_coder" && value == "cavlc" {
                cmd.args(["-profile", "constrained_baseline"]);
            }
            let (flag, arg) = crate::preferences::amd_option(key, value)
                .ok_or_else(|| io::Error::other("Invalid AMF option"))?;
            cmd.arg(format!("-{flag}")).arg(arg);
        }
        if self == Self::Av1 {
            cmd.args(["-strict", "experimental"]);
        } else if self == Self::H264 {
            // AMF H.264 emits parameter sets only in the first access unit. Receivers such as Moonlight
            // recognise a later IDR by its in-band parameter sets, so repeat them at every keyframe.
            // HEVC output already carries VPS/SPS/PPS at every IRAP, and this filter would prepend
            // them in SPS, PPS, VPS order ahead of the access unit delimiter, so it is not applied.
            cmd.args(["-bsf:v", "dump_extra=freq=keyframe"]);
        }
        Ok(())
    }
    /// Configure bounded low-latency 8-bit software output.
    pub fn configure(self, cmd: &mut Command, threads: u8) {
        match self {
            Self::Hevc => {
                cmd.args([
                    "-preset",
                    "ultrafast",
                    "-tune",
                    "zerolatency",
                    "-x265-params",
                    &format!("pools={threads}:repeat-headers=1"),
                ]);
            }
            Self::Av1 => {
                cmd.args([
                    "-preset",
                    "10",
                    "-svtav1-params",
                    &format!("lp={threads}:pred-struct=1:lookahead=0:rc=2"),
                    "-strict",
                    "experimental",
                ]);
            }
            Self::H264 => (),
        }
    }
}
#[derive(Clone, Copy, Default)]
pub struct Support {
    pub h264_unavailable: bool,
    pub slow_hevc: bool,
    pub hevc: bool,
    pub av1: bool,
}
impl Support {
    pub fn probe(media: &Media) -> Self {
        let vendor = crate::hardware::encoder(&media.encoder, Codec::H264).is_some();
        let h264_unavailable = vendor && !h264_available(media);
        let probe = |mode: u8, codec: Codec, slow: bool| {
            mode != 1 && trial(codec, media, slow).unwrap_or(false)
        };
        let hevc = probe(media.hevc_mode, Codec::Hevc, false);
        let slow_hevc = !hevc
            && media.encoder == "quicksync"
            && media.hardware.qsv_slow_hevc
            && probe(media.hevc_mode, Codec::Hevc, true);
        Self {
            h264_unavailable,
            slow_hevc,
            hevc: hevc || slow_hevc,
            av1: probe(media.av1_mode, Codec::Av1, false),
        }
    }
    pub fn negotiate(self, value: u32) -> Option<Codec> {
        match value {
            0 if !self.h264_unavailable => Some(Codec::H264),
            1 if self.hevc => Some(Codec::Hevc),
            2 if self.av1 => Some(Codec::Av1),
            _ => None,
        }
    }
    pub fn mask(self) -> u32 {
        u32::from(!self.h264_unavailable)
            | if self.hevc { 0x100 } else { 0 }
            | if self.av1 { 0x10000 } else { 0 }
    }
}
/// Probe explicitly requested H.264 vendor settings without capturing a screen or transmitting off-host.
pub fn h264_available(media: &Media) -> bool {
    cfg!(windows) && trial(Codec::H264, media, false).unwrap_or(false)
}
/// Cache availability for browser navigation. Saving custom encoder settings probes their exact arguments again.
pub fn vendors() -> &'static [(&'static str, bool); 2] {
    static AVAILABLE: std::sync::OnceLock<[(&str, bool); 2]> = std::sync::OnceLock::new();
    AVAILABLE.get_or_init(|| {
        ["nvenc", "quicksync"].map(|id| {
            let media = Media {
                encoder: id.into(),
                ..Media::default()
            };
            (id, h264_available(&media))
        })
    })
}
fn trial(codec: Codec, media: &Media, slow_hevc: bool) -> io::Result<bool> {
    let Some(exe) = std::env::var_os("SUNSHINE_FFMPEG") else {
        return Ok(false);
    };
    let socket = UdpSocket::bind(("127.0.0.1", 0))?;
    let rtcp = UdpSocket::bind(("127.0.0.1", 0))?;
    let dest = format!(
        "rtp://{}?pkt_size=1200&rtcpport={}",
        socket.local_addr()?,
        rtcp.local_addr()?.port()
    );
    let mut cmd = Command::new(exe);
    let hardware = media.encoder == "amdvce";
    cmd.args([
        "-v",
        "error",
        "-nostdin",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "yuv420p",
        "-s",
        "640x360",
        "-i",
        "pipe:0",
        "-frames:v",
        "1",
        "-b:v",
        "1000k",
        "-c:v",
        if let Some(name) = crate::hardware::encoder(&media.encoder, codec) {
            name
        } else if hardware {
            codec.amf_encoder()
        } else {
            codec.encoder()
        },
    ]);
    if crate::hardware::encoder(&media.encoder, codec).is_some() {
        if media.encoder == "quicksync" {
            cmd.args(["-pix_fmt", "nv12"]);
        }
        media
            .hardware
            .configure(&media.encoder, codec, slow_hevc, &mut cmd, 1000, 25);
        if codec == Codec::Av1 {
            cmd.args(["-strict", "experimental"]);
        }
    } else if hardware {
        codec.configure_amf(&mut cmd, media)?;
    } else {
        codec.configure(&mut cmd, 2);
    }
    let mut child = cmd
        .args(["-f", "rtp", "-payload_type", "96", &dest])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || input.write_all(&vec![0; 640 * 360 * 3 / 2]));
    let deadline = Instant::now() + Duration::from_secs(4);
    let ok = loop {
        if let Some(status) = child.try_wait()? {
            break status.success();
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            break false;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let _ = writer.join();
    socket.set_nonblocking(true)?;
    let mut packet = [0; 1500];
    Ok(ok
        && socket
            .recv(&mut packet)
            .is_ok_and(|n| n > 12 && packet[0] == 0x80 && packet[1] & 127 == 96))
}

/// Report, for each IDR slice in an Annex B stream, whether SPS and PPS precede it since the last
/// coded slice.
#[cfg(test)]
fn idr_has_parameter_sets(data: &[u8]) -> Vec<bool> {
    let (mut sps, mut pps, mut found) = (false, false, Vec::new());
    for window in data.windows(4) {
        if window[..3] != [0, 0, 1] {
            continue;
        }
        match window[3] & 31 {
            7 => sps = true,
            8 => pps = true,
            5 => {
                found.push(sps && pps);
                (sps, pps) = (false, false);
            }
            1 => (sps, pps) = (false, false),
            _ => {}
        }
    }
    found
}

#[cfg(test)]
mod header_tests {
    use super::*;

    /// A stream whose later IDR slices lack parameter sets is what AMF produced without the filter.
    #[test]
    fn later_idr_without_parameter_sets_is_detected() {
        let bare = [
            &[0, 0, 1, 7][..],
            &[0, 0, 1, 8],
            &[0, 0, 1, 5],
            &[0, 0, 1, 1],
            &[0, 0, 1, 5],
        ]
        .concat();
        assert_eq!(idr_has_parameter_sets(&bare), [true, false]);
        let repeated = [
            &[0, 0, 1, 7][..],
            &[0, 0, 1, 8],
            &[0, 0, 1, 5],
            &[0, 0, 1, 1],
            &[0, 0, 1, 7],
            &[0, 0, 1, 8],
            &[0, 0, 1, 5],
        ]
        .concat();
        assert_eq!(idr_has_parameter_sets(&repeated), [true, true]);
    }

    /// Only AMF H.264 needs the repeat filter; HEVC already repeats parameter sets and AV1 uses OBUs.
    #[test]
    fn amf_repeats_parameter_sets_at_every_keyframe() {
        let media = Media::default();
        for (codec, repeats) in [
            (Codec::H264, true),
            (Codec::Hevc, false),
            (Codec::Av1, false),
        ] {
            let mut cmd = Command::new("ffmpeg");
            codec.configure_amf(&mut cmd, &media).unwrap();
            let args: Vec<_> = cmd
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            let at = args.iter().position(|a| a == "-bsf:v");
            assert_eq!(at.is_some(), repeats, "{codec:?}");
            if let Some(at) = at {
                assert_eq!(args[at + 1], "dump_extra=freq=keyframe");
            }
        }
    }
}

#[cfg(all(windows, test))]
mod amf_tests;
