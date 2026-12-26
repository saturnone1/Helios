// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Repeat the last complete owned-window frame when capture is quieter than the requested minimum.
use std::{
    io::{self, Read, Write},
    sync::mpsc,
    time::Duration,
};

/// Send complete BGRA frames, with bounded buffering and no output before the first real frame.
fn pace(
    mut input: impl Read + Send + 'static,
    mut output: impl Write,
    size: usize,
    period: Duration,
) -> io::Result<()> {
    let (tx, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        loop {
            let mut frame = vec![0; size];
            if input.read_exact(&mut frame).is_err() || tx.send(frame).is_err() {
                break;
            }
        }
    });
    let Ok(mut frame) = rx.recv() else {
        return Ok(());
    };
    loop {
        output.write_all(&frame)?;
        output.flush()?;
        match rx.recv_timeout(period) {
            Ok(next) => frame = next,
            Err(mpsc::RecvTimeoutError::Timeout) => (),
            Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}
/// Private media pipeline subprocess. Only bounded frame dimensions and cadence are accepted.
pub fn run() -> io::Result<()> {
    let bad = || io::Error::other("Invalid frame timing parameters.");
    let args: Vec<_> = std::env::args().skip(2).collect();
    let [w, h, hz] = args.as_slice() else {
        return Err(bad());
    };
    let w = w
        .parse::<usize>()
        .ok()
        .filter(|w| (160..=1920).contains(w))
        .ok_or_else(bad)?;
    let h = h
        .parse::<usize>()
        .ok()
        .filter(|h| (90..=1080).contains(h))
        .ok_or_else(bad)?;
    let hz = hz
        .parse::<f64>()
        .ok()
        .filter(|v| (0.1..=60.0).contains(v))
        .ok_or_else(bad)?;
    pace(
        io::stdin(),
        io::stdout().lock(),
        w * h * 4,
        Duration::from_secs_f64(1. / hz),
    )
}
