// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Per-launch UDP endpoints, encrypted ENet control, and scoped capture workers.
use crate::{
    packet::{Counters, VideoFrame},
    target::{Input, Target},
};
use openssl::{
    rand::rand_bytes,
    symm::{Cipher, decrypt_aead},
};
use rusty_enet::{Event, Host, HostSettings};
use std::{
    env, io,
    net::{IpAddr, SocketAddr, UdpSocket},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

fn invalid() -> io::Error {
    io::Error::other("invalid streaming negotiation")
}
/// The accepted modes bound device and encoder workload.
#[derive(Clone, Copy)]
struct Format {
    width: u16,
    height: u16,
    fps: u16,
    size: usize,
    bitrate: u32,
    audio_ms: u32,
    min_fec: u8,
    codec: crate::codec::Codec,
    slow_hevc: bool,
    encryption: u8,
}

impl Format {
    fn parse(
        body: &str,
        fec_enabled: bool,
        codecs: crate::codec::Support,
        policy: MediaPolicy,
    ) -> Option<Self> {
        let value = |name: &str| {
            body.lines()
                .filter_map(|s| s.trim_end().strip_prefix("a=")?.split_once(':'))
                .find(|(k, _)| *k == name)
                .map(|(_, v)| v)
        };
        let attr = |name: &str| value(name)?.parse::<u32>().ok();
        println!(
            "announce channels={:?} packet_ms={:?} encryption={:?} control={:?} width={:?} height={:?} fps={:?} packet={:?} kbps={:?}",
            attr("x-nv-audio.surround.numChannels"),
            attr("x-nv-aqos.packetDuration"),
            attr("x-ss-general.encryptionEnabled"),
            attr("x-nv-general.useReliableUdp"),
            attr("x-nv-video[0].clientViewportWd"),
            attr("x-nv-video[0].clientViewportHt"),
            attr("x-nv-video[0].maxFPS"),
            attr("x-nv-video[0].packetSize"),
            attr("x-nv-vqos[0].bw.maximumBitrateKbps")
        );
        let audio_ms = attr("x-nv-aqos.packetDuration")?;
        let encryption = u8::try_from(attr("x-ss-general.encryptionEnabled")?).ok()?;
        if attr("x-nv-audio.surround.numChannels") != Some(2)
            || !matches!(audio_ms, 5 | 10)
            || !policy.accepts(encryption)
            || attr("x-nv-general.useReliableUdp") != Some(13)
        {
            return None;
        }
        let w = attr("x-nv-video[0].clientViewportWd")?;
        let h = attr("x-nv-video[0].clientViewportHt")?;
        let fps = attr("x-nv-video[0].maxFPS")?;
        let size = attr("x-nv-video[0].packetSize")?;
        let bitrate = attr("x-nv-vqos[0].bw.maximumBitrateKbps")?;
        if w % 2 != 0
            || h % 2 != 0
            || !(160..=1920).contains(&w)
            || !(90..=1080).contains(&h)
            || !(1..=60).contains(&fps)
            || !(256..=1416).contains(&size)
            || !(100..=30000).contains(&bitrate)
        {
            return None;
        }
        let optional = |key: &str| value(key).unwrap_or("0").parse::<u32>().ok();
        if optional("x-nv-video[0].dynamicRangeMode")? != 0
            || optional("x-ss-video[0].chromaSamplingType")? != 0
        {
            return None;
        }
        Some(Self {
            slow_hevc: codecs.slow_hevc,
            encryption,
            codec: codecs.negotiate(optional("x-nv-vqos[0].bitStreamFormat")?)?,
            width: w as u16,
            height: h as u16,
            fps: fps as u16,
            size: size as usize,
            bitrate,
            audio_ms,
            min_fec: if fec_enabled {
                attr("x-nv-vqos[0].fec.minRequiredFecPackets")
                    .unwrap_or(0)
                    .try_into()
                    .ok()
                    .filter(|n| *n <= 2)?
            } else {
                0
            },
        })
    }
}
/// Legacy DESCRIBE flags for control (1), video (2) and audio (4).
#[derive(Clone, Copy)]
struct MediaPolicy {
    supported: u8,
    requested: u8,
}
impl MediaPolicy {
    fn for_peer(mode: u8, peer: IpAddr) -> Self {
        let (supported, requested) = match (peer.is_loopback(), mode) {
            (true, 0) => (5, 1),
            (true, 1) => (7, 1),
            _ => (7, 7),
        };
        Self {
            supported,
            requested,
        }
    }
    fn accepts(self, flags: u8) -> bool {
        flags & !self.supported == 0 && flags & self.requested == self.requested
    }
}
#[cfg(test)]
mod policy_tests {
    use super::*;
    #[test]
    fn description_and_announce_agree_for_every_media_combination() {
        for (mode, valid) in [(0, &[1, 5][..]), (1, &[1, 3, 5, 7][..]), (2, &[7][..])] {
            let policy = MediaPolicy::for_peer(mode, "::1".parse().unwrap());
            for value in 0..=15 {
                assert_eq!(policy.accepts(value), valid.contains(&value));
            }
            let remote = MediaPolicy::for_peer(mode, "192.0.2.1".parse().unwrap());
            assert_eq!((remote.supported, remote.requested), (7, 7));
        }
    }
}
/// Each handshake gets independent media sockets, control connect data and an opaque RTSP session.
pub struct Streams {
    codecs: crate::codec::Support,
    media: crate::preferences::Media,
    ports: [UdpSocket; 3],
    peer_ip: IpAddr,
    token: String,
    id: String,
    connect: u32,
    setup: [bool; 3],
    format: Option<Format>,
    worker: Option<thread::JoinHandle<io::Result<()>>>,
    pub(crate) stop: Arc<AtomicBool>,
}
impl Streams {
    pub fn new(
        (ip, peer_ip): (IpAddr, IpAddr),
        media: crate::preferences::Media,
        codecs: crate::codec::Support,
    ) -> io::Result<Self> {
        let mut random = [0; 20];
        rand_bytes(&mut random)?;
        Ok(Self {
            codecs,
            media,
            ports: crate::network::bind_udp(ip, crate::network::pinned_udp_ports())?,
            peer_ip,
            token: hex::encode(&random[..8]),
            id: hex::encode(&random[8..16]),
            connect: u32::from_le_bytes(random[16..].try_into().unwrap()),
            setup: [false; 3],
            format: None,
            worker: None,
            stop: Default::default(),
        })
    }
    /// Advertise the same session policy that is checked during ANNOUNCE.
    pub fn encryption_description(&self) -> String {
        let policy = MediaPolicy::for_peer(self.media.network.lan_encryption_mode, self.peer_ip);
        format!(
            "a=x-ss-general.encryptionSupported:{}\r\na=x-ss-general.encryptionRequested:{}\r\n",
            policy.supported, policy.requested
        )
    }
    /// Return real bound ports and authentication data within the encrypted RTSP response.
    pub fn setup(&mut self, target: &str, session: Option<&str>) -> io::Result<String> {
        let stream = target
            .strip_prefix("streamid=")
            .and_then(|s| s.split('/').next())
            .ok_or_else(invalid)?;
        let i = match stream {
            "audio" => 0,
            "video" => 1,
            "control" => 2,
            _ => return Err(invalid()),
        };
        if (self.setup.iter().any(|v| *v) && session != Some(&self.id)) || self.worker.is_some() {
            return Err(invalid());
        }
        self.setup[i] = true;
        let auth = if i == 2 {
            format!("X-SS-Connect-Data: {}", self.connect)
        } else {
            format!("X-SS-Ping-Payload: {}", self.token)
        };
        Ok(format!(
            "Session: {};timeout=90\r\nTransport: server_port={}\r\n{auth}\r\n",
            self.id,
            self.ports[i].local_addr()?.port()
        ))
    }
    pub fn announce(&mut self, session: Option<&str>, body: &str) -> io::Result<()> {
        if session != Some(&self.id) || self.setup != [true; 3] || self.worker.is_some() {
            return Err(invalid());
        }
        self.format = Some(
            Format::parse(
                body,
                self.media.fec_percentage != 0,
                self.codecs,
                MediaPolicy::for_peer(self.media.network.lan_encryption_mode, self.peer_ip),
            )
            .ok_or_else(invalid)?,
        );
        Ok(())
    }
    /// Indicate whether a streaming worker currently owns the capture processes.
    pub fn playing(&self) -> bool {
        self.worker.is_some()
    }
    /// A stopped worker releases its launch reservation.
    pub fn finished(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.is_finished())
    }
    /// A PLAY reservation must refer to this negotiated session exactly once.
    pub fn can_play(&self, session: Option<&str>) -> bool {
        session == Some(&self.id) && self.worker.is_none() && self.format.is_some()
    }
    /// Start capture against the window just resolved from this reservation's owned process group.
    pub fn play(&mut self, target: Target, key: [u8; 16], keyid: u32) -> io::Result<()> {
        let format = self.format.ok_or_else(invalid)?;
        let mut runtime = Runtime::new(self, format, target, key, keyid)?;
        let stop = self.stop.clone();
        self.worker = Some(thread::spawn(move || {
            let result = runtime.run(&stop);
            stop.store(true, Ordering::Release);
            result
        }));
        Ok(())
    }
}
impl Drop for Streams {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
struct Children(Vec<Child>);
impl Drop for Children {
    fn drop(&mut self) {
        for child in &mut self.0 {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
/// Build a Windows capture graph while retaining the launcher's authorized capture scope.
#[cfg(any(windows, test))]
fn capture_graph(
    method: &str,
    window: usize,
    monitor: Option<u32>,
    guarded: bool,
    width: u16,
    height: u16,
    fps: u16,
) -> io::Result<String> {
    match (method, monitor) {
        ("ddx", Some(index)) if guarded => Ok(format!(
            "ddagrab=output_idx={index}:draw_mouse=0:framerate={fps},hwdownload,format=bgra,scale={width}:{height}:flags=neighbor"
        )),
        ("auto" | "wgc", index) => {
            let source = index.map_or_else(
                || format!("hwnd={window}"),
                |id| format!("monitor_idx={id}"),
            );
            Ok(format!(
                "gfxcapture={source}:capture_cursor=0:display_border=1:max_framerate={fps}:width={width}:height={height}:resize_mode=scale:scale_mode=point,hwdownload,format=bgra"
            ))
        }
        _ => Err(io::Error::other(
            "Desktop Duplication requires the launcher's isolated pattern monitor.",
        )),
    }
}
#[cfg(test)]
mod capture_tests {
    use super::capture_graph;
    #[test]
    fn capture_selection_preserves_launcher_scope() {
        let graph =
            |method, monitor, guarded| capture_graph(method, 17, monitor, guarded, 640, 360, 30);
        for method in ["auto", "wgc"] {
            assert!(graph(method, None, false).unwrap().contains("hwnd=17"));
        }
        assert!(graph("ddx", None, true).is_err());
        assert!(graph("ddx", Some(1), false).is_err());
        assert!(
            graph("ddx", Some(1), true)
                .unwrap()
                .starts_with("ddagrab=output_idx=1:")
        );
        assert!(graph("other", Some(1), true).is_err());
    }
}
/// Bind internal RTP readers before starting FFmpeg. Local operator configuration selects capture devices.
fn producers(
    format: Format,
    target: Target,
    inputs: &[UdpSocket; 2],
    media: &crate::preferences::Media,
) -> io::Result<Children> {
    let ffmpeg =
        env::var_os("SUNSHINE_FFMPEG").ok_or(io::Error::other("configure SUNSHINE_FFMPEG"))?;
    let mut children = Children(vec![]);
    let mut audio = Command::new(&ffmpeg);
    let mut video = Command::new(&ffmpeg);
    for cmd in [&mut audio, &mut video] {
        cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .stdin(Stdio::null());
    }
    let dims = format!("{}x{}", format.width, format.height);
    #[cfg(windows)]
    {
        if env::var_os("SUNSHINE_TEST_PATTERN_ONLY").is_some() && !target.exposed() {
            return Err(io::Error::other(
                "test pattern does not cover the visible display",
            ));
        }
        if media.stream_audio {
            let helper = env::current_exe()?.with_file_name("process-audio.exe");
            let mut source = Command::new(&helper);
            if let Some(id) = media.audio_route()? {
                if !Command::new(&helper)
                    .arg("--check-endpoint")
                    .env("SUNSHINE_AUDIO_ENDPOINT", &id)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()?
                    .success()
                {
                    return Err(io::Error::other(
                        "The selected render endpoint is unavailable.",
                    ));
                }
                source.env("SUNSHINE_AUDIO_ENDPOINT", id);
            }
            children.0.push(
                source
                    .args([&target.pid.to_string(), "stream"])
                    .stdin(Stdio::null())
                    .stderr(Stdio::null())
                    .stdout(Stdio::piped())
                    .spawn()?,
            );
            audio
                .stdin(Stdio::from(children.0[0].stdout.take().unwrap()))
                .args([
                    "-f",
                    "f32le",
                    "-ar",
                    "48000",
                    "-ac",
                    "2",
                    "-probesize",
                    "32",
                    "-i",
                    "pipe:0",
                ]);
        }
        let monitor = env::var("SUNSHINE_MONITOR_INDEX")
            .ok()
            .map(|s| s.parse::<u32>().map_err(|_| invalid()))
            .transpose()?;
        let guarded = monitor.is_some() && env::var_os("SUNSHINE_TEST_PATTERN_ONLY").is_some();
        let mut graph = capture_graph(
            &media.capture,
            target.window,
            monitor,
            guarded,
            format.width,
            format.height,
            format.fps,
        )?;
        if !media.output_name.is_empty() || media.fp16_sdr_gamma_encoded {
            if monitor.is_some() {
                return Err(io::Error::other(
                    "Output-specific preferences require an owned window.",
                ));
            }
            crate::outputs::check(
                target.window,
                &media.output_name,
                media.fp16_sdr_gamma_encoded,
            )?;
            if media.fp16_sdr_gamma_encoded {
                // Preserve component values through the FP16 download, with no linear-to-sRGB transform.
                graph = graph
                    .strip_suffix(",hwdownload,format=bgra")
                    .ok_or_else(invalid)?
                    .to_owned()
                    + ":output_fmt=rgbaf16,hwdownload,format=rgbaf16le,format=bgra";
                super::events::record("WGC FP16 SDR gamma-encoded capture", None);
            }
        }
        super::events::record(
            if media.capture == "ddx" {
                "Desktop Duplication pattern monitor capture"
            } else {
                "Windows.Graphics.Capture selected"
            },
            None,
        );
        let mut acquisition = Command::new(&ffmpeg);
        let paced = media.minimum_fps_target > 0.;
        if paced && monitor.is_some() {
            return Err(io::Error::other(
                "Minimum frame rate requires an owned window capture.",
            ));
        }
        let capture = if guarded || paced {
            &mut acquisition
        } else {
            &mut video
        };
        let adapter = crate::preferences::adapter_index(&media.adapter_name)?;
        capture.args([
            "-init_hw_device",
            &format!("d3d11va=scope:{adapter}"),
            "-filter_hw_device",
            "scope",
            "-filter_complex_threads",
            "1",
            "-filter_complex",
            &graph,
        ]);
        if !media.adapter_name.is_empty() {
            super::events::record(
                &format!("WGC capture adapter {adapter}: {}", media.adapter_name),
                None,
            );
        }
        if guarded || paced {
            acquisition
                .args([
                    "-nostdin", "-v", "error", "-f", "rawvideo", "-pix_fmt", "bgra", "pipe:1",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null());
            children.0.push(acquisition.spawn()?);
            let reader = children.0.last_mut().unwrap().stdout.take().unwrap();
            let mut filter = if guarded {
                Command::new(env::current_exe()?.with_file_name("pattern-gate.exe"))
            } else {
                let mut cmd = Command::new(env::current_exe()?);
                cmd.arg("--window-frame-pacer");
                cmd
            };
            filter.args([format.width.to_string(), format.height.to_string()]);
            if paced {
                let hz = media.minimum_fps_target.min(f64::from(format.fps));
                filter.arg(hz.to_string());
                super::events::record(&format!("Owned window minimum cadence {hz} fps"), None);
                video.args(["-use_wallclock_as_timestamps", "1"]);
            }
            children
                .0
                .push(filter.stdin(reader).stdout(Stdio::piped()).spawn()?);
            video
                .stdin(children.0.last_mut().unwrap().stdout.take().unwrap())
                .args([
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "bgra",
                    "-s",
                    &dims,
                    "-framerate",
                    &format.fps.to_string(),
                    "-i",
                    "pipe:0",
                ]);
        }
    }
    #[cfg(not(windows))]
    {
        if media.stream_audio {
            let server = env::var("PULSE_SERVER").map_err(io::Error::other)?;

            let sink = env::var("SUNSHINE_CAPTURE_SINK").map_err(io::Error::other)?;
            if !server.starts_with("unix:/")
                || sink.is_empty()
                || !sink.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err(invalid());
            }
            audio.args([
                "-f",
                "pulse",
                "-probesize",
                "32",
                "-i",
                &format!("{sink}.monitor"),
            ]);
        }
        let display = env::var("SUNSHINE_CAPTURE_DISPLAY").map_err(io::Error::other)?;
        video.args([
            "-f",
            "x11grab",
            "-draw_mouse",
            "0",
            "-window_id",
            &target.window.to_string(),
            "-framerate",
            &format.fps.to_string(),
            "-i",
            &display,
            "-vf",
            &format!("scale={}:{}", format.width, format.height),
        ]);
    }
    audio.args([
        "-vn",
        "-ar",
        "48000",
        "-ac",
        "2",
        "-c:a",
        "libopus",
        "-application",
        "lowdelay",
        "-frame_duration",
        &format.audio_ms.to_string(),
        "-b:a",
        "96k",
    ]);
    let selected = match media.encoder.as_str() {
        "software" => Ok("libx264".into()),
        "amdvce" => Ok("h264_amf".into()),
        _ => env::var("SUNSHINE_VIDEO_ENCODER"),
    };
    let vendor = crate::hardware::encoder(&media.encoder, format.codec);
    let hardware = vendor.is_some()
        || cfg!(windows)
            && (format.codec == crate::codec::Codec::H264 || media.encoder == "amdvce")
            && match selected.as_deref() {
                Ok("libx264") => false,
                Ok("h264_amf") => true,
                Err(env::VarError::NotPresent) => Command::new(&ffmpeg)
                    .args([
                        "-v",
                        "error",
                        "-nostdin",
                        "-f",
                        "lavfi",
                        "-i",
                        &format!("color=size={dims}"),
                        "-frames:v",
                        "1",
                        "-c:v",
                        "h264_amf",
                        "-f",
                        "null",
                        "-",
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()?
                    .success(),
                _ => return Err(invalid()),
            };
    let encoder = if let Some(enc) = vendor {
        enc
    } else if hardware {
        format.codec.amf_encoder()
    } else {
        format.codec.encoder()
    };
    let bitrate = if media.max_bitrate == 0 {
        format.bitrate
    } else {
        format.bitrate.min(media.max_bitrate)
    };
    if vendor.is_some() {
        media.hardware.configure(
            &media.encoder,
            format.codec,
            format.slow_hevc,
            &mut video,
            bitrate,
            format.fps,
        );
        if format.codec == crate::codec::Codec::Av1 {
            video.args(["-strict", "experimental"]);
        }
    } else if hardware {
        if media.amd.get("amd_rc").is_some_and(|mode| mode == "cqp") {
            super::events::record(&format!("AMF constant-QP I/P {}", media.qp), None);
        }
        format.codec.configure_amf(&mut video, media)?;
    } else if format.codec == crate::codec::Codec::H264 {
        video.args(["-preset", &media.preset, "-tune", &media.tune]);
    } else {
        format.codec.configure(&mut video, media.min_threads);
    }
    let threads = if hardware { 2 } else { media.min_threads };
    super::events::record(
        &format!("Video encoder {encoder}, {bitrate} kbit/s, {threads} threads"),
        None,
    );
    println!("encoder {encoder}");
    video.args([
        "-an",
        "-s",
        &dims,
        "-pix_fmt",
        if media.encoder == "quicksync" {
            "nv12"
        } else {
            "yuv420p"
        },
        "-c:v",
        encoder,
        "-threads:v",
        &threads.to_string(),
        "-b:v",
        &format!("{bitrate}k"),
        "-bf",
        "0",
        "-g",
        &format.fps.to_string(),
    ]);
    for (i, cmd) in [&mut audio, &mut video].into_iter().enumerate() {
        if i == 0 && !media.stream_audio {
            continue;
        }
        // RTCP uses a separate discarded local port provided by the OS.
        let to = format!(
            "rtp://127.0.0.1:{}?pkt_size=1200",
            inputs[i].local_addr()?.port()
        );
        cmd.args([
            "-f",
            "rtp",
            "-rtpflags",
            "skip_rtcp",
            "-payload_type",
            if i == 0 { "97" } else { "96" },
            &to,
        ]);
        children.0.push(cmd.spawn()?);
    }
    Ok(children)
}
/// Remember only successfully delivered transitions so an owned window can receive its releases.
#[cfg(any(windows, test))]
#[derive(Default)]
struct FocusInput(Vec<Input>);
#[cfg(any(windows, test))]
impl FocusInput {
    fn send(
        &mut self,
        event: Input,
        mut deliver: impl FnMut(Input) -> io::Result<()>,
    ) -> io::Result<()> {
        let release = match event {
            Input::Key(k, pressed) => Some((Input::Key(k, false), pressed)),
            Input::Button(b, pressed) => Some((Input::Button(b, false), pressed)),
            #[cfg(windows)]
            Input::Wheel(..) => None,
            Input::Position(..) => None,
        };
        if let Some((up, false)) = release
            && !self.0.contains(&up)
        {
            return Ok(());
        }
        deliver(event)?;
        if let Some((up, pressed)) = release {
            self.0.retain(|held| *held != up);
            if pressed {
                self.0.push(up);
            }
        }
        Ok(())
    }
    fn release(&mut self, mut deliver: impl FnMut(Input) -> io::Result<()>) -> io::Result<()> {
        while let Some(&event) = self.0.last() {
            deliver(event)?;
            self.0.pop();
        }
        Ok(())
    }
}
#[cfg(windows)]
impl Drop for Runtime {
    fn drop(&mut self) {
        if let Some(held) = &mut self.monitor_input {
            let _ = held.release(|e| self.target.deliver(e, self.media.always_send_scancodes));
        }
        self.target.reset_input();
    }
}
/// Accumulate independent Windows wheel axes when a target expects traditional 120-unit steps.
#[cfg(windows)]
#[derive(Default)]
struct Wheel([i32; 2]);
#[cfg(windows)]
impl Wheel {
    fn translate(&mut self, event: Input, high_res: bool) -> Option<Input> {
        if let Input::Wheel(amount, horizontal) = event {
            let accumulated = &mut self.0[usize::from(horizontal)];
            if !high_res {
                *accumulated += i32::from(amount);
                let steps = (*accumulated / 120).clamp(-273, 273) * 120;
                *accumulated -= steps;
                return (steps != 0).then_some(Input::Wheel(steps as i16, horizontal));
            }
        }
        Some(event)
    }
}
/// Repeat the last pressed key for this authenticated stream until release or loss of focus.
#[derive(Default)]
struct Repeat(Option<(u8, Instant)>);
impl Repeat {
    fn observe(&mut self, event: Input, now: Instant, delay: u32) {
        match event {
            Input::Key(code, true) if delay > 0 && self.0.is_none_or(|(key, _)| key != code) => {
                self.0 = Some((code, now + Duration::from_millis(delay.into())))
            }
            Input::Key(code, false) if self.0.is_some_and(|(key, _)| key == code) => self.0 = None,
            _ => {}
        }
    }
    fn due(&mut self, now: Instant, hz: f64) -> Option<Input> {
        let (code, next) = self.0.as_mut()?;
        if now < *next {
            return None;
        }
        *next = now + Duration::from_secs_f64(1.0 / hz);
        Some(Input::Key(*code, true))
    }
}
#[cfg(test)]
#[test]
fn repeats_stop_on_release_and_switch_to_new_key() {
    let start = Instant::now();
    let mut repeat = Repeat::default();
    repeat.observe(Input::Key(10, true), start, 0);
    assert!(repeat.due(start, 10.0).is_none());
    repeat.observe(Input::Key(10, true), start, 40);
    let first = start + Duration::from_millis(40);
    assert!(repeat.due(start, 10.0).is_none());
    assert!(repeat.due(first, 10.0) == Some(Input::Key(10, true)));
    assert!(
        repeat
            .due(first + Duration::from_millis(99), 10.0)
            .is_none()
    );
    repeat.observe(Input::Key(11, true), first, 10);
    repeat.observe(Input::Key(10, false), first, 10);
    assert!(repeat.due(first + Duration::from_millis(10), 10.0) == Some(Input::Key(11, true)));
    repeat.observe(Input::Key(11, false), first, 10);
    assert!(repeat.due(first + Duration::from_secs(1), 10.0).is_none());
}
struct Runtime {
    media: crate::preferences::Media,
    children: Children,
    inputs: [UdpSocket; 2],
    outputs: [UdpSocket; 2],
    peers: [Option<SocketAddr>; 2],
    peer_ip: IpAddr,
    token: [u8; 16],
    enet: Host<UdpSocket>,
    connect: u32,
    target: Target,
    key: [u8; 16],
    keyid: u32,
    format: Format,
    control_count: Option<u32>,
    #[cfg(windows)]
    monitor_input: Option<FocusInput>,
}

impl Runtime {
    fn new(
        s: &Streams,
        format: Format,
        target: Target,
        key: [u8; 16],
        keyid: u32,
    ) -> io::Result<Self> {
        #[cfg(windows)]
        if !s.peer_ip.is_loopback()
            && (env::var_os("SUNSHINE_MONITOR_INDEX").is_some() || s.media.audio_route()?.is_some())
        {
            return Err(invalid());
        }
        let inputs = [
            UdpSocket::bind(("127.0.0.1", 0))?,
            UdpSocket::bind(("127.0.0.1", 0))?,
        ];
        let outputs = [s.ports[0].try_clone()?, s.ports[1].try_clone()?];
        for sock in inputs.iter().chain(&outputs) {
            sock.set_nonblocking(true)?;
        }
        let enet = Host::new(
            s.ports[2].try_clone()?,
            HostSettings {
                peer_limit: 1,
                channel_limit: 255,
                ..Default::default()
            },
        )
        .map_err(io::Error::other)?;
        let children = producers(format, target, &inputs, &s.media)?;
        Ok(Self {
            media: s.media.clone(),
            children,
            inputs,
            outputs,
            peers: [None; 2],
            peer_ip: s.peer_ip,
            token: s.token.as_bytes().try_into().unwrap(),
            enet,
            connect: s.connect,
            target,
            key,
            keyid,
            format,
            control_count: None,
            #[cfg(windows)]
            monitor_input: env::var_os("SUNSHINE_MONITOR_INDEX").map(|_| FocusInput::default()),
        })
    }
    fn run(&mut self, stop: &AtomicBool) -> io::Result<()> {
        let mut repeat = Repeat::default();
        #[cfg(windows)]
        let mut wheel = Wheel::default();
        let mut counters = Counters::with_encryption(self.format.encryption);
        counters.configure_fec(self.media.fec_percentage, self.format.min_fec);
        let mut frame = VideoFrame::new(self.format.codec);
        let mut buf = [0u8; 2048];
        let mut last = [Instant::now(); 2];
        let mut connected = false;
        let mut last_ping = [Instant::now(); 2];
        #[cfg(windows)]
        let mut checked_output = Instant::now();
        while !stop.load(Ordering::Acquire) {
            #[cfg(windows)]
            if (!self.media.output_name.is_empty() || self.media.fp16_sdr_gamma_encoded)
                && checked_output.elapsed() >= Duration::from_secs(1)
            {
                crate::outputs::check(
                    self.target.window,
                    &self.media.output_name,
                    self.media.fp16_sdr_gamma_encoded,
                )?;
                checked_output = Instant::now();
            }
            #[cfg(windows)]
            if let Some(held) = &mut self.monitor_input
                && !self.target.focused()
            {
                repeat.0 = None;
                wheel.0 = [0; 2];
                held.release(|e| self.target.deliver(e, self.media.always_send_scancodes))?;
            }
            for child in &mut self.children.0 {
                if child.try_wait()?.is_some() {
                    return Err(io::Error::other("capture process stopped"));
                }
            }
            if let Some(ev) = self.enet.service()? {
                match ev {
                    Event::Connect { peer, data } => {
                        if data == self.connect
                            && peer.address().is_some_and(|p| p.ip() == self.peer_ip)
                        {
                            connected = true;
                        } else {
                            peer.disconnect_now(0);
                        }
                    }
                    Event::Disconnect { .. } if connected => return Ok(()),
                    Event::Receive { packet, .. } if connected => {
                        if let Some(event) =
                            input(&self.key, &mut self.control_count, packet.data())
                                .filter(|event| self.media.permits(event))
                                .map(|event| self.media.map_input(event))
                        {
                            #[cfg(windows)]
                            let Some(event) =
                                wheel.translate(event, self.media.high_resolution_scrolling)
                            else {
                                continue;
                            };
                            #[cfg(windows)]
                            if let Some(held) = &mut self.monitor_input {
                                if self.target.focused() {
                                    repeat.observe(
                                        event,
                                        Instant::now(),
                                        self.media.key_repeat_delay,
                                    );
                                    held.send(event, |e| {
                                        self.target.deliver(e, self.media.always_send_scancodes)
                                    })?;
                                }
                            } else {
                                repeat.observe(event, Instant::now(), self.media.key_repeat_delay);
                                self.target
                                    .deliver(event, self.media.always_send_scancodes)?;
                            }
                            #[cfg(not(windows))]
                            {
                                repeat.observe(event, Instant::now(), self.media.key_repeat_delay);
                                self.target
                                    .deliver(event, self.media.always_send_scancodes)?;
                            }
                        }
                    }
                    _ => {}
                }
            }
            if let Some(event) = repeat.due(Instant::now(), self.media.key_repeat_frequency) {
                self.target
                    .deliver(event, self.media.always_send_scancodes)?;
            }
            for i in 0..2 {
                if i == 0 && !self.media.stream_audio {
                    continue;
                }
                if let Ok((20, addr)) = self.outputs[i].recv_from(&mut buf)
                    && addr.ip() == self.peer_ip
                    && buf[..16] == self.token
                    && self.peers[i].is_none_or(|p| p == addr)
                {
                    self.peers[i] = Some(addr);
                    last_ping[i] = Instant::now();
                }
                for _ in 0..32 {
                    let n = match self.inputs[i].recv(&mut buf) {
                        Ok(n) => n,
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                        Err(e) => return Err(e),
                    };
                    if n <= 12 || buf[0] != 0x80 {
                        continue;
                    }
                    last[i] = Instant::now();
                    let Some(dest) = self.peers[i] else { continue };
                    let route = |p: &[u8]| self.outputs[i].send_to(p, dest);
                    if i == 0 && buf[1] & 127 == 97 {
                        counters.audio(
                            route,
                            &self.key,
                            self.keyid,
                            self.format.audio_ms,
                            &buf[12..n],
                        )?;
                    }
                    if i == 1
                        && let Some((ts, idr, unit)) = frame.push(&buf[..n])
                    {
                        let size = if self.media.packetsize == 0 {
                            self.format.size
                        } else {
                            self.format.size.min(self.media.packetsize as usize)
                        };
                        counters.video(route, &self.key, size, ts, idr, &unit)?;
                    }
                }
                if last_ping[i].elapsed() > Duration::from_millis(self.media.ping_timeout.into()) {
                    return Err(io::Error::other("media peer disconnected"));
                }
                if last[i].elapsed() > Duration::from_secs(7) {
                    return Err(io::Error::other("capture stalled"));
                }
            }
            thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }
}
/// Authenticate and replay-check control records before parsing keyboard/button data.
fn input(key: &[u8; 16], previous: &mut Option<u32>, data: &[u8]) -> Option<Input> {
    if data.len() < 28
        || data[..2] != [1, 0]
        || usize::from(u16::from_le_bytes(data[2..4].try_into().ok()?)) + 4 != data.len()
    {
        return None;
    }
    let seq = u32::from_le_bytes(data[4..8].try_into().ok()?);
    if previous.is_some_and(|n| seq <= n) {
        return None;
    }
    let mut iv = [0; 12];
    iv[..4].copy_from_slice(&seq.to_le_bytes());
    iv[10..].copy_from_slice(b"CC");
    let p = decrypt_aead(
        Cipher::aes_128_gcm(),
        key,
        Some(&iv),
        &[],
        &data[24..],
        &data[8..24],
    )
    .ok()?;
    *previous = Some(seq);

    if p.len() < 12
        || p[..2] != [6, 2]
        || u16::from_le_bytes(p[2..4].try_into().ok()?) as usize != p.len() - 4
        || u32::from_be_bytes(p[4..8].try_into().ok()?) as usize != p.len() - 8
    {
        return None;
    }
    match u32::from_le_bytes(p[8..12].try_into().ok()?) {
        k @ (3 | 4) if p.len() == 18 => Some(Input::Key(p[13], k == 3)),
        5 if p.len() == 22 => {
            let field = |i: usize| u16::from_be_bytes([p[i], p[i + 1]]);
            let (x, y, w, h) = (field(12), field(14), field(18), field(20));
            (w > 0 && h > 0 && x <= w && y <= h).then_some(Input::Position(x, y, w, h))
        }
        #[cfg(windows)]
        10 if p.len() == 18 && p[12..14] == p[14..16] && p[16..] == [0, 0] => {
            Some(Input::Wheel(i16::from_be_bytes([p[12], p[13]]), false))
        }
        #[cfg(windows)]
        0x55000001 if p.len() == 14 => Some(Input::Wheel(i16::from_be_bytes([p[12], p[13]]), true)),
        k @ (8 | 9) if p.len() == 13 => Some(Input::Button(p[12], k == 8)),
        _ => None,
    }
}

#[cfg(test)]
mod focus_tests {
    use super::*;
    #[test]
    #[cfg(windows)]
    fn wheel_reaches_only_the_owned_message_window() {
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let mut wheel = Wheel::default();
        assert!(wheel.translate(Input::Wheel(60, false), false).is_none());
        assert!(wheel.translate(Input::Wheel(-40, true), false).is_none());
        assert!(wheel.translate(Input::Wheel(60, false), false) == Some(Input::Wheel(120, false)));
        // The test owns a message-only HWND; delivery never touches the desktop input queue.
        unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!hwnd.is_null());
            let target = Target {
                pid: std::process::id(),
                window: hwnd as usize,
            };
            target
                .deliver(
                    wheel.translate(Input::Wheel(-37, true), true).unwrap(),
                    false,
                )
                .unwrap();
            let mut msg = std::mem::zeroed();
            let received = PeekMessageW(&mut msg, hwnd, WM_MOUSEHWHEEL, WM_MOUSEHWHEEL, PM_REMOVE);
            target.deliver(Input::Key(0x6f, true), true).unwrap();
            let mut key = std::mem::zeroed();
            assert_ne!(
                PeekMessageW(&mut key, hwnd, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE),
                0
            );
            assert_ne!(key.lParam & 0xff0000, 0);
            assert_ne!(key.lParam & (1 << 24), 0);
            target.deliver(Input::Key(0x6f, false), false).unwrap();
            assert_ne!(
                PeekMessageW(&mut key, hwnd, WM_KEYUP, WM_KEYUP, PM_REMOVE),
                0
            );
            assert_eq!(key.lParam & 0xff0000, 0);
            DestroyWindow(hwnd);
            assert_ne!(received, 0);
            assert_eq!((msg.wParam >> 16) as i16, -37);
        }
    }
    #[test]
    #[cfg(windows)]
    fn ctrl_state_child_routing_and_cleanup() {
        use std::ptr::{null, null_mut};
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetKeyState(key: i32) -> i16;
        }
        const VK_CONTROL: i32 = 0x11;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let make = |style, x, y, w, h, parent| {
                CreateWindowExW(
                    0,
                    class.as_ptr(),
                    null(),
                    style,
                    x,
                    y,
                    w,
                    h,
                    parent,
                    null_mut(),
                    null_mut(),
                    null(),
                )
            };
            // Invisible top-level (never shown on the desktop) with a visible child at 50,50.
            let top = make(WS_POPUP, 0, 0, 101, 101, null_mut());
            let child = make(WS_CHILD | WS_VISIBLE, 50, 50, 40, 40, top);
            let other = make(WS_POPUP, 0, 0, 10, 10, null_mut());
            assert!(!top.is_null() && !child.is_null() && !other.is_null());
            let target = Target {
                pid: std::process::id(),
                window: top as usize,
            };
            let pump = |hwnd, lo, hi| {
                let mut msg = std::mem::zeroed();
                (PeekMessageW(&mut msg, hwnd, lo, hi, PM_REMOVE) != 0).then_some(msg)
            };
            // Pointer at (60,70) of 100 wide: lands in the child at client (10,20).
            target
                .deliver(Input::Position(60, 70, 100, 100), false)
                .unwrap();
            let moved = pump(child, WM_MOUSEMOVE, WM_MOUSEMOVE).expect("move reaches child");
            assert_eq!(moved.lParam, (20 << 16) | 10);
            target.deliver(Input::Button(1, true), false).unwrap();
            let down = pump(child, WM_LBUTTONDOWN, WM_LBUTTONDOWN).expect("click reaches child");
            assert_eq!(down.lParam, (20 << 16) | 10);
            assert_eq!(down.wParam, 1);
            // The release follows the press even if the pointer left the child.
            target
                .deliver(Input::Position(5, 5, 100, 100), false)
                .unwrap();
            assert!(pump(child, WM_MOUSEMOVE, WM_MOUSEMOVE).is_some());
            target.deliver(Input::Button(1, false), false).unwrap();
            assert!(pump(child, WM_LBUTTONUP, WM_LBUTTONUP).is_some());
            assert!(pump(top, 0x200, 0x202).is_none());
            // Ctrl is visible to GetKeyState before C is posted and gone after cleanup.
            target.deliver(Input::Key(0xa2, true), false).unwrap();
            assert!(GetKeyState(VK_CONTROL) < 0);
            target.deliver(Input::Key(b'C', true), false).unwrap();
            target.deliver(Input::Key(b'C', false), false).unwrap();
            let mut order = Vec::new();
            while let Some(m) = pump(top, WM_KEYDOWN, WM_KEYUP) {
                order.push((m.message, m.wParam));
            }
            assert_eq!(
                order,
                [(WM_KEYDOWN, 0xa2), (WM_KEYDOWN, 0x43), (WM_KEYUP, 0x43)]
            );
            target.deliver(Input::Key(0xa2, false), false).unwrap();
            assert!(GetKeyState(VK_CONTROL) >= 0);
            // A still-held Ctrl is released with a break and cleared on disconnect.
            target.deliver(Input::Key(0xa2, true), false).unwrap();
            while pump(top, WM_KEYDOWN, WM_KEYUP).is_some() {}
            target.reset_input();
            assert!(GetKeyState(VK_CONTROL) >= 0);
            assert_eq!(pump(top, WM_KEYUP, WM_KEYUP).map(|m| m.wParam), Some(0xa2));
            // Unrelated windows receive nothing.
            assert!(pump(other, 0, 0).is_none());
            // A foreign owner is refused.
            let wrong = Target {
                pid: 1,
                window: top as usize,
            };
            assert!(wrong.deliver(Input::Key(b'C', true), false).is_err());
            DestroyWindow(other);
            DestroyWindow(top);
        }
    }
    #[test]
    #[cfg(windows)]
    fn ctrl_state_stays_visible_to_another_thread_while_held() {
        use std::ptr::{null, null_mut};
        use std::sync::mpsc::channel;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetKeyState(key: i32) -> i16;
        }
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let (window_tx, window_rx) = channel();
        let (key_tx, key_rx) = channel();
        let owner = std::thread::spawn(move || unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                10,
                10,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            window_tx.send(hwnd as usize).unwrap();
            let mut msg = std::mem::zeroed();
            // The state is sampled by the target thread when it handles each key, as an accelerator would.
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                if msg.message == WM_KEYDOWN {
                    key_tx.send((msg.wParam, GetKeyState(0x11) < 0)).unwrap();
                    if msg.wParam == usize::from(b'Z') {
                        break;
                    }
                }
            }
            DestroyWindow(hwnd);
        });
        let target = Target {
            pid: std::process::id(),
            window: window_rx.recv().unwrap(),
        };
        let wait = std::time::Duration::from_secs(5);
        target.deliver(Input::Key(0xa2, true), false).unwrap();
        assert_eq!(key_rx.recv_timeout(wait).unwrap(), (0xa2, true));
        std::thread::sleep(std::time::Duration::from_millis(100));
        target.deliver(Input::Key(b'C', true), false).unwrap();
        assert_eq!(key_rx.recv_timeout(wait).unwrap(), (0x43, true));
        target.deliver(Input::Key(0xa2, false), false).unwrap();
        target.deliver(Input::Key(b'Z', true), false).unwrap();
        assert_eq!(key_rx.recv_timeout(wait).unwrap(), (0x5a, false));
        target.reset_input();
        owner.join().unwrap();
    }
    #[test]
    fn focus_loss_releases_only_delivered_events_once() {
        let mut held = FocusInput::default();
        held.send(Input::Key(65, true), |_| Ok(())).unwrap();
        held.send(Input::Key(65, true), |_| Ok(())).unwrap();
        held.send(Input::Button(1, true), |_| Ok(())).unwrap();
        assert!(
            held.send(Input::Key(66, true), |_| Err(io::Error::other("gone")))
                .is_err()
        );
        let mut seen = Vec::new();
        held.release(|e| {
            seen.push(e);
            Ok(())
        })
        .unwrap();
        held.send(Input::Key(65, false), |_| panic!("duplicate release"))
            .unwrap();
        held.release(|_| panic!("already released")).unwrap();
        assert!(seen == [Input::Button(1, false), Input::Key(65, false)]);
    }
}
