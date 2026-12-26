// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Capture a locally selected HWND to Annex B H.264 on stdout using WGC and FFmpeg.
use std::{
    env, io,
    process::{Command, ExitCode, Stdio},
};

/// Build a bounded window capture with explicit encoder selection.
fn arguments(hwnd: u64, frames: u32, encoder: &str) -> io::Result<Vec<String>> {
    if hwnd == 0 || !(1..=3600).contains(&frames) || !matches!(encoder, "h264_amf" | "libx264") {
        return Err(io::Error::other("invalid window, frame count or encoder"));
    }
    let graph = format!(
        "gfxcapture=hwnd={hwnd}:capture_cursor=0:display_border=1:max_framerate=30:width=320:height=180:resize_mode=scale,hwdownload,format=bgra,format=yuv420p"
    );
    let mut args = [
        "-nostdin",
        "-hide_banner",
        "-loglevel",
        "verbose",
        "-init_hw_device",
        "d3d11va=scope:0",
        "-filter_hw_device",
        "scope",
        "-filter_complex_threads",
        "1",
        "-filter_complex",
        &graph,
        "-frames:v",
        &frames.to_string(),
        "-c:v",
        encoder,
        "-bf",
        "0",
        "-g",
        "30",
    ]
    .map(String::from)
    .to_vec();
    if encoder == "libx264" {
        args.extend(["-preset", "ultrafast", "-tune", "zerolatency"].map(String::from));
    }
    args.extend(["-f", "h264", "pipe:1"].map(String::from));
    Ok(args)
}
/// Execute FFmpeg with the caller's private stdout pipe and propagate capture failure.
fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let [ffmpeg, hwnd, frames, encoder] = args.as_slice() else {
        return Err("usage: window-video FFMPEG HWND FRAMES ENCODER".into());
    };
    let status = Command::new(ffmpeg)
        .args(arguments(hwnd.parse()?, frames.parse()?, encoder)?)
        .stdin(Stdio::null())
        .status()?;
    Ok(if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Every accepted request uses the selected window, including the software encoding path.
    #[test]
    fn requires_explicit_capture_scope() {
        assert!(arguments(0, 30, "h264_amf").is_err());
        assert!(arguments(1, 0, "libx264").is_err());
        assert!(arguments(1, 1, "other").is_err());
        for encoder in ["libx264", "h264_amf"] {
            assert!(
                arguments(7, 2, encoder)
                    .unwrap()
                    .iter()
                    .any(|arg| arg.starts_with("gfxcapture=hwnd=7:"))
            );
        }
    }
}
