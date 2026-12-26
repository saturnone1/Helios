// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Render a short 440 Hz signal in this process for a process-loopback fixture.
#[cfg(windows)]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat, initialize_mta};
    initialize_mta().ok()?;
    let devices = DeviceEnumerator::new()?;
    let device = match std::env::var("SUNSHINE_TEST_RENDER") {
        Ok(name) => devices
            .get_device_collection(Direction::Render)?
            .get_device_with_name(&name)?,
        Err(_) => devices.get_default_device(Direction::Render)?,
    };
    eprintln!(
        "Render endpoint {} state {:?}",
        device.get_friendlyname()?,
        device.get_state()?
    );
    let endpoint_meter = device.get_audiometerinformation()?;
    let mut client = device.get_iaudioclient()?;
    let rate = std::env::var("SUNSHINE_TEST_RATE")
        .ok()
        .map(|s| s.parse::<u32>())
        .transpose()?
        .unwrap_or(48000);
    if ![44100, 48000].contains(&rate) {
        return Err("unsupported fixture rate".into());
    }
    let format = WaveFormat::new(32, 32, SampleType::Float, rate as usize, 2, None);
    let (period, _) = client.get_device_period()?;
    client.initialize_client(
        &format,
        Direction::Render,
        StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: period,
        },
        None,
    )?;
    let event = client.set_get_eventhandle()?;
    let render = client.get_audiorenderclient()?;
    let meter = client
        .get_audiosessioncontrol()?
        .get_audiometerinformation()?;
    let clock = client.get_audioclock()?;
    client.start_stream()?;
    let initial = clock.get_position()?.0;
    let tap = std::env::var_os("SUNSHINE_TEST_RENDER_TAP").is_some();
    if !tap {
        println!("{}", std::process::id());
    }
    let alternate = std::env::var_os("SUNSHINE_TEST_ALTERNATE_TONE").is_some();
    let mut counter = 0u32;
    while counter < rate * 10 {
        event.wait_for_event(1500)?;
        let frames = client.get_available_space_in_frames()?;
        let mut samples = Vec::with_capacity(frames as usize * 8);
        for _ in 0..frames {
            let hz = if alternate && (counter / rate) % 2 == 1 {
                880.0
            } else {
                440.0
            };
            let value = (0.05
                * (f64::from(counter) * std::f64::consts::TAU * hz / f64::from(rate)).sin())
                as f32;
            samples.extend(value.to_le_bytes());
            samples.extend(value.to_le_bytes());
            counter += 1;
        }
        if frames > 0 {
            render.write_to_device(&samples, None)?;
            if tap {
                use std::io::Write;
                std::io::stdout().lock().write_all(&samples)?;
            }
            if counter >= 24000 && counter - frames < 24000 {
                eprintln!(
                    "Tone session peak {:.4}, endpoint peak {:.4}, render clock {} to {} at {} units per second",
                    meter.get_peak_value()?,
                    endpoint_meter.get_peak_value()?,
                    initial,
                    clock.get_position()?.0,
                    clock.get_frequency()?
                );
            }
        }
    }
    client.stop_stream()?;
    Ok(())
}
/// The test uses Windows shared-mode rendering.
#[cfg(not(windows))]
fn main() {
    std::process::exit(1);
}
