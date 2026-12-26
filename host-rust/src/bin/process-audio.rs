// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Pipe 48 kHz stereo PCM from an owned Windows process or explicitly selected render endpoint.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use wasapi::{Direction, initialize_mta};
    let mut args = std::env::args().skip(1);
    let scope = args.next().ok_or("missing target PID")?;
    initialize_mta().ok()?;
    if scope == "--check-endpoint" {
        let id = std::env::var("SUNSHINE_AUDIO_ENDPOINT")?;
        let device = wasapi::DeviceEnumerator::new()?.get_device(&id)?;
        if !matches!(device.get_direction(), Direction::Render) {
            return Err("endpoint must be a render device".into());
        }
        return Ok(());
    }
    if scope == "--endpoints" {
        let devices = wasapi::DeviceEnumerator::new()?.get_device_collection(Direction::Render)?;
        for i in 0..devices.get_nbr_devices()? {
            let device = devices.get_device_at_index(i)?;
            println!(
                "{}\t{}\t{}",
                device.get_id()?,
                unrelated(&device, u32::MAX)?,
                device.get_friendlyname()?
            );
        }
        return Ok(());
    }
    let pid: u32 = scope.parse()?;
    let length = args.next().ok_or("missing duration")?;
    let seconds = if length == "stream" {
        None
    } else {
        Some(length.parse::<u32>()?)
    };
    if pid == 0 || seconds.is_some_and(|n| !(1..=60).contains(&n)) || args.next().is_some() {
        return Err("invalid capture scope".into());
    }
    let id = std::env::var("SUNSHINE_AUDIO_ENDPOINT").ok();
    let mut remaining = seconds.map(|s| s * 48000);
    for attempt in 0..3 {
        let result = capture(pid, id.as_deref(), seconds, &mut remaining);
        if let Err(ref err) = result
            && id.is_some()
            && attempt < 2
            && recoverable(err.as_ref())
        {
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }
        return result;
    }
    unreachable!()
}

/// Retry only invalidated resources or a stalled endpoint using the same operator-selected ID.
#[cfg(windows)]
fn recoverable(err: &(dyn std::error::Error + 'static)) -> bool {
    match err.downcast_ref::<wasapi::WasapiError>() {
        Some(wasapi::WasapiError::EventTimeout) => true,
        Some(wasapi::WasapiError::Windows(e)) => {
            matches!(e.code().0 as u32, 0x88890004 | 0x88890026)
        }
        _ => false,
    }
}

#[cfg(windows)]
fn capture(
    pid: u32,
    id: Option<&str>,
    seconds: Option<u32>,
    remaining: &mut Option<u32>,
) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{self, Write};
    use std::time::{Duration, Instant};
    use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat};
    let endpoint = id
        .map(|id| wasapi::DeviceEnumerator::new()?.get_device(id))
        .transpose()?;
    if endpoint
        .as_ref()
        .is_some_and(|d| !matches!(d.get_direction(), Direction::Render))
    {
        return Err("endpoint must be a render device".into());
    }
    let owner = std::env::var("SUNSHINE_AUDIO_OWNER_PID")
        .ok()
        .map(|s| s.parse::<u32>())
        .transpose()?
        .unwrap_or(pid);
    let check = || -> Result<(), Box<dyn std::error::Error>> {
        if let Some(device) = &endpoint
            && unrelated(device, owner)? != 0
        {
            return Err("selected endpoint has another active render session".into());
        }
        Ok(())
    };
    check()?;
    let format = WaveFormat::new(32, 32, SampleType::Float, 48000, 2, None);
    let mut audio = if let Some(device) = &endpoint {
        device.get_iaudioclient()?
    } else {
        AudioClient::new_application_loopback_client(pid, true)?
    };
    let native = endpoint
        .as_ref()
        .map(|_| audio.get_mixformat())
        .transpose()?;
    let matched = native.as_ref().filter(|f| {
        f.get_samplespersec() == 48000
            && f.get_nchannels() == 2
            && f.get_bitspersample() == 32
            && matches!(f.get_subformat(), Ok(SampleType::Float))
    });
    if seconds.is_some()
        && let Some(ref f) = native
    {
        eprintln!("Endpoint mix {f:?}");
    }
    audio.initialize_client(
        matched.unwrap_or(&format),
        Direction::Capture,
        StreamMode::EventsShared {
            autoconvert: matched.is_none(),
            buffer_duration_hns: 0,
        },
        None,
    )?;
    let event = audio.set_get_eventhandle()?;
    let capture = audio.get_audiocaptureclient()?;
    let mut pcm = vec![0; 192000];
    let mut out = io::stdout().lock();
    audio.start_stream()?;
    let deadline = seconds.map(|s| Instant::now() + Duration::from_secs(u64::from(s) + 3));
    let mut flags = [0u64; 4];
    while *remaining != Some(0) {
        if deadline.is_some_and(|end| Instant::now() >= end) {
            return Err("process loopback capture timed out".into());
        }
        event.wait_for_event(1500)?;
        check()?;
        while capture.get_next_packet_size()?.unwrap_or(0) > 0 && *remaining != Some(0) {
            let (frames, info) = capture.read_from_device(&mut pcm)?;
            flags[0] += 1;
            flags[1] += u64::from(info.flags.silent);
            flags[2] += u64::from(info.flags.data_discontinuity);
            flags[3] += u64::from(info.flags.timestamp_error);
            if frames == 0 {
                break;
            }
            let n = remaining.map_or(frames, |left| frames.min(left));
            check()?;
            out.write_all(&pcm[..n as usize * 8])?;
            if let Some(left) = remaining.as_mut() {
                *left -= n;
            }
        }
    }
    audio.stop_stream()?;
    if seconds.is_some() {
        eprintln!(
            "Capture PID {} target {pid}, packets {}, silent flags {}, discontinuities {}, timestamp errors {}",
            std::process::id(),
            flags[0],
            flags[1],
            flags[2],
            flags[3]
        );
    }
    Ok(())
}

/// Count active render sessions outside the explicitly selected local source.
#[cfg(windows)]
fn unrelated(device: &wasapi::Device, owner: u32) -> Result<usize, Box<dyn std::error::Error>> {
    let sessions = device
        .get_iaudiosessionmanager()?
        .get_audiosessionenumerator()?;
    let mut count = 0;
    for i in 0..sessions.get_count()? {
        let session = sessions.get_session(i)?;
        if matches!(session.get_state()?, wasapi::SessionState::Active) {
            let pid = session.get_process_id()?;
            if pid != owner && pid != std::process::id() {
                count += 1;
            }
        }
    }
    Ok(count)
}

/// Process loopback is specific to Windows.
#[cfg(not(windows))]
fn main() {
    eprintln!("process loopback requires Windows");
    std::process::exit(1);
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    #[test]
    fn permission_or_selection_failure_never_reopens_capture() {
        assert!(recoverable(&wasapi::WasapiError::EventTimeout));
        assert!(!recoverable(&wasapi::WasapiError::UnsupportedFormat));
        assert!(!recoverable(&std::io::Error::other(
            "another active render session"
        )));
    }
}
