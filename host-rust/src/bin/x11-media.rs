// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Record a short private Xvfb display and PulseAudio monitor to Matroska on stdout.
use std::{
    env, io,
    process::{Command, ExitCode, Stdio},
};

/// Require an explicit local display and private PulseAudio Unix socket before opening devices.
fn scoped_inputs(display: &str, server: &str, sink: &str) -> io::Result<()> {
    let display_no = display
        .strip_prefix(':')
        .and_then(|n| n.parse::<u16>().ok());
    if display_no.is_none()
        || !server.starts_with("unix:/")
        || sink.is_empty()
        || !sink.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(io::Error::other(
            "expected explicit local display, Unix audio socket, and named sink",
        ));
    }
    Ok(())
}
/// Capture two seconds from the supplied 320x180 test display and explicit monitor source.
fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let [ffmpeg, display, server, sink] = args.as_slice() else {
        return Err("usage: x11-media FFMPEG DISPLAY PULSE_SERVER SINK".into());
    };
    scoped_inputs(display, server, sink)?;
    let status = Command::new(ffmpeg)
        .env("DISPLAY", display)
        .env("PULSE_SERVER", server)
        .args([
            "-nostdin",
            "-v",
            "error",
            "-f",
            "pulse",
            "-probesize",
            "32",
            "-thread_queue_size",
            "128",
            "-i",
            &format!("{sink}.monitor"),
            "-f",
            "x11grab",
            "-probesize",
            "32",
            "-thread_queue_size",
            "128",
            "-draw_mouse",
            "0",
            "-video_size",
            "320x180",
            "-framerate",
            "30",
            "-i",
            display,
            "-vf",
            "setpts=N/(30*TB)",
            "-af",
            "asetpts=N/SR/TB",
            "-t",
            "2",
            "-c:v",
            "libx264",
            "-threads:v",
            "1",
            "-preset",
            "ultrafast",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "libopus",
            "-ac",
            "2",
            "-ar",
            "48000",
            "-f",
            "matroska",
            "pipe:1",
        ])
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
    #[test]
    fn explicit_local_devices() {
        assert!(scoped_inputs(":172", "unix:/tmp/test", "tone").is_ok());
        assert!(scoped_inputs("remote:1", "unix:/tmp/test", "tone").is_err());
        assert!(scoped_inputs(":172", "tcp:localhost", "tone").is_err());
        assert!(scoped_inputs(":172", "unix:/tmp/test", "").is_err());
    }
}
