//! Optional SDR software encoders are advertised only after producing a real loopback RTP packet.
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
    pub hevc: bool,
    pub av1: bool,
}
impl Support {
    pub fn probe(media: &Media) -> Self {
        if !matches!(media.encoder.as_str(), "auto" | "software") {
            return Self::default();
        }
        let probe = |mode: u8, codec: Codec| mode != 1 && trial(codec).unwrap_or(false);
        Self {
            hevc: probe(media.hevc_mode, Codec::Hevc),
            av1: probe(media.av1_mode, Codec::Av1),
        }
    }
    pub fn negotiate(self, value: u32) -> Option<Codec> {
        match value {
            0 => Some(Codec::H264),
            1 if self.hevc => Some(Codec::Hevc),
            2 if self.av1 => Some(Codec::Av1),
            _ => None,
        }
    }
    pub fn mask(self) -> u32 {
        1 | if self.hevc { 0x100 } else { 0 } | if self.av1 { 0x10000 } else { 0 }
    }
}
fn trial(codec: Codec) -> io::Result<bool> {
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
    cmd.args([
        "-v",
        "error",
        "-nostdin",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "yuv420p",
        "-s",
        "160x96",
        "-i",
        "pipe:0",
        "-frames:v",
        "1",
        "-b:v",
        "1000k",
        "-c:v",
        codec.encoder(),
    ]);
    codec.configure(&mut cmd, 2);
    let mut child = cmd
        .args(["-f", "rtp", "-payload_type", "96", &dest])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || input.write_all(&[0; 160 * 96 * 3 / 2]));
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
