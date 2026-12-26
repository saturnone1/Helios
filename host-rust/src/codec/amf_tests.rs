// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Real AMD comparison with identical generated YUV frames and the host encoder configuration.
use super::*;
use std::fs;
use std::path::Path;

const WIDTH: usize = 640;
const HEIGHT: usize = 360;
const FRAMES: usize = 72;

/// Move a reproducible luma texture over a changing chroma background without capturing the desktop.
fn write_scene(path: &Path) {
    let mut seed = 105u32;
    let pixels: Vec<_> = (0..WIDTH * HEIGHT)
        .map(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as u8
        })
        .collect();
    let mut out = std::io::BufWriter::new(fs::File::create_new(path).unwrap());
    for n in 0..FRAMES {
        let offset = n * 31;
        out.write_all(&pixels[offset..]).unwrap();
        out.write_all(&pixels[..offset]).unwrap();
        out.write_all(&vec![96 + n as u8; WIDTH * HEIGHT / 4])
            .unwrap();
        out.write_all(&vec![160 - n as u8; WIDTH * HEIGHT / 4])
            .unwrap();
    }
}

/// Measure only coded picture slices, excluding headers, timing data and optional encoder messages.
fn encode(scene: &Path, media: &Media) -> (usize, usize, String) {
    let mut cmd =
        Command::new(std::env::var_os("SUNSHINE_FFMPEG").expect("provide the staged FFmpeg path"));
    cmd.args([
        "-v", "error", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-s", "640x360", "-r", "30", "-i",
    ])
    .arg(scene)
    .args(["-c:v", "h264_amf", "-b:v", "1000k", "-bf", "0", "-g", "30"]);
    Codec::H264.configure_amf(&mut cmd, media).unwrap();
    let out = cmd.args(["-f", "h264", "pipe:1"]).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let data = out.stdout;
    let mut starts: Vec<_> = data
        .windows(3)
        .enumerate()
        .filter_map(|(i, b)| (b == [0, 0, 1]).then_some(i))
        .collect();
    starts.push(data.len());
    let mut picture = Vec::new();
    let mut max = 0;
    let mut slices = 0;
    for pair in starts.windows(2) {
        let bytes = &data[pair[0] + 3..pair[1]];
        if bytes.first().is_some_and(|n| matches!(n & 31, 1 | 5)) {
            let end = bytes.iter().rposition(|b| *b != 0).unwrap() + 1;
            max = max.max(end);
            picture.extend_from_slice(&bytes[..end]);
            slices += 1;
        }
    }
    assert_eq!(slices, FRAMES);
    (
        picture.len(),
        max,
        hex::encode(openssl::sha::sha256(&picture)),
    )
}

/// Real AMF output must carry SPS and PPS before every IDR, not only the first one.
#[test]
#[ignore = "requires a Windows AMD encoder and the staged FFmpeg executable"]
fn amf_idr_frames_carry_parameter_sets() {
    let mut id = [0u8; 8];
    openssl::rand::rand_bytes(&mut id).unwrap();
    let dir = std::env::temp_dir().join(format!("sun105-amf-hdr-{}", hex::encode(id)));
    fs::create_dir(&dir).unwrap();
    let scene = dir.join("scene.yuv");
    write_scene(&scene);
    let mut cmd =
        Command::new(std::env::var_os("SUNSHINE_FFMPEG").expect("provide the staged FFmpeg path"));
    cmd.args([
        "-v", "error", "-f", "rawvideo", "-pix_fmt", "yuv420p", "-s", "640x360", "-r", "30", "-i",
    ])
    .arg(&scene)
    .args(["-c:v", "h264_amf", "-b:v", "1000k", "-bf", "0", "-g", "30"]);
    Codec::H264
        .configure_amf(&mut cmd, &Media::default())
        .unwrap();
    let out = cmd.args(["-f", "h264", "pipe:1"]).output().unwrap();
    assert!(out.status.success());
    let idr = super::idr_has_parameter_sets(&out.stdout);
    assert!(idr.len() >= 2, "{idr:?}");
    assert!(idr.iter().all(|has| *has), "{idr:?}");
    fs::remove_file(scene).unwrap();
    fs::remove_dir(dir).unwrap();
}

/// Run explicitly on an authorized AMD encoder. Change one saved option per run.
#[test]
#[ignore = "requires a Windows AMD encoder and the staged FFmpeg executable"]
fn individual_amf_effects() {
    let mut id = [0u8; 8];
    openssl::rand::rand_bytes(&mut id).unwrap();
    let dir = std::env::temp_dir().join(format!("sun105-amf-{}", hex::encode(id)));
    fs::create_dir(&dir).unwrap();
    let scene = dir.join("scene.yuv");
    write_scene(&scene);
    let mut media = Media::default();
    for (key, value) in [
        ("amd_usage", "ultralowlatency"),
        ("amd_rc", "cbr"),
        ("amd_enforce_hrd", "disabled"),
        ("amd_preanalysis", "disabled"),
        ("amd_vbaq", "disabled"),
    ] {
        media.amd.insert(key.into(), value.into());
    }
    let baseline = encode(&scene, &media);
    let mut results = std::collections::BTreeMap::from([("baseline", baseline.clone())]);
    for (key, value) in [
        ("amd_usage", "transcoding"),
        ("amd_rc", "cqp"),
        ("amd_enforce_hrd", "enabled"),
        ("amd_max_au_size", "32000"),
        ("amd_preanalysis", "enabled"),
        ("amd_vbaq", "enabled"),
    ] {
        let mut next = media.clone();
        next.amd.insert(key.into(), value.into());
        let result = encode(&scene, &next);
        assert_ne!(result.2, baseline.2, "{key} had no measured slice effect");
        results.insert(key, result);
    }
    assert_eq!(baseline, encode(&scene, &media));
    println!(
        "AMF picture slice measurements {}",
        serde_json::to_string(&results).unwrap()
    );
    fs::remove_file(scene).unwrap();
    fs::remove_dir(dir).unwrap();
}
