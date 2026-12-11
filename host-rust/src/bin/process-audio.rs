//! Pipe audio from a locally selected Windows process tree as 48 kHz stereo float PCM.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::{self, Write};
    use std::time::{Duration, Instant};
    use wasapi::{AudioClient, Direction, SampleType, StreamMode, WaveFormat, initialize_mta};
    let mut args = std::env::args().skip(1);
    let pid: u32 = args.next().ok_or("missing target PID")?.parse()?;
    let length = args.next().ok_or("missing duration")?;
    let seconds = if length == "stream" {
        None
    } else {
        Some(length.parse::<u32>()?)
    };
    if pid == 0 || seconds.is_some_and(|n| !(1..=60).contains(&n)) || args.next().is_some() {
        return Err("invalid capture scope".into());
    }
    initialize_mta().ok()?;
    let format = WaveFormat::new(32, 32, SampleType::Float, 48000, 2, None);
    let mut audio = AudioClient::new_application_loopback_client(pid, true)?;
    audio.initialize_client(
        &format,
        Direction::Capture,
        StreamMode::EventsShared {
            autoconvert: true,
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
    let mut remaining = seconds.map(|s| s * 48000);
    while remaining != Some(0) {
        if deadline.is_some_and(|end| Instant::now() >= end) {
            return Err("process loopback capture timed out".into());
        }
        event.wait_for_event(1500)?;
        while capture.get_next_packet_size()?.unwrap_or(0) > 0 && remaining != Some(0) {
            let (frames, info) = capture.read_from_device(&mut pcm)?;
            flags[0] += 1;
            flags[1] += u64::from(info.flags.silent);
            flags[2] += u64::from(info.flags.data_discontinuity);
            flags[3] += u64::from(info.flags.timestamp_error);
            if frames == 0 {
                break;
            }
            let n = remaining.map_or(frames, |left| frames.min(left));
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

/// Process loopback is specific to Windows.
#[cfg(not(windows))]
fn main() {
    eprintln!("process loopback requires Windows");
    std::process::exit(1);
}
