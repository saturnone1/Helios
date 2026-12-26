// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! GameStream encrypted audio and H.264 datagrams for an authenticated launch.
use openssl::symm::{Cipher, encrypt, encrypt_aead};
use std::io;

/// Per-session counters are private to one traffic key and wire direction.
#[derive(Default)]
pub struct Counters {
    audio: u16,
    video: u32,
    frame: u32,
    nonce: u64,
    audio_count: u32,
    plain_audio: bool,
    plain_video: bool,
    dropped: u64,
    fec: usize,
    min_fec: usize,
    parity_sent: u64,
}
impl Counters {
    /// Choose the RTP wire format only after the host has accepted the media flags.
    pub fn with_encryption(flags: u8) -> Self {
        Self {
            plain_audio: flags & 4 == 0,
            plain_video: flags & 2 == 0,
            ..Self::default()
        }
    }
    /// Configure the negotiated session recovery policy. Zero disables parity.
    pub fn configure_fec(&mut self, percent: u8, min: u8) {
        self.fec = usize::from(percent);
        self.min_fec = usize::from(min);
    }
    /// Advance the stream after a congested datagram so stale media cannot accumulate.
    fn sent(&mut self, result: io::Result<usize>) -> io::Result<()> {
        match result {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                self.dropped += 1;
                Ok(())
            }
            Err(e) => Err(e),
        }
    }

    /// Send one Opus packet with the sequence-dependent CBC IV.
    pub fn audio(
        &mut self,
        mut send: impl FnMut(&[u8]) -> io::Result<usize>,
        key: &[u8; 16],
        keyid: u32,
        duration_ms: u32,
        payload: &[u8],
    ) -> io::Result<()> {
        if !self.plain_audio && self.audio_count >= 65536 {
            return Err(io::Error::other("audio key exhausted"));
        }
        let mut iv = [0; 16];
        iv[..4].copy_from_slice(&keyid.wrapping_add(self.audio as u32).to_be_bytes());

        let mut pkt = vec![0; 12];
        pkt[0] = 0x80;
        pkt[1] = 97;
        pkt[2..4].copy_from_slice(&self.audio.to_be_bytes());
        pkt[4..8].copy_from_slice(&(self.audio_count.wrapping_mul(duration_ms)).to_be_bytes());
        if self.plain_audio {
            pkt.extend_from_slice(payload);
        } else {
            pkt.extend(encrypt(Cipher::aes_128_cbc(), key, Some(&iv), payload)?);
        }
        self.sent(send(&pkt))?;
        self.audio = self.audio.wrapping_add(1);
        self.audio_count = self.audio_count.wrapping_add(1);
        Ok(())
    }
    /// Fragment one Annex B access unit using the negotiated packet size and encrypt each shard.
    pub fn video(
        &mut self,
        mut send: impl FnMut(&[u8]) -> io::Result<usize>,
        key: &[u8; 16],
        size: usize,
        ts: u32,
        idr: bool,
        unit: &[u8],
    ) -> io::Result<()> {
        let width = size
            .checked_sub(16)
            .filter(|v| (240..=1400).contains(v))
            .ok_or(io::Error::other("packet size"))?;
        let length = unit.len() + 8;
        let count = length.div_ceil(width);
        if count > 4 * 255 {
            return Err(io::Error::other("access unit exceeds four FEC blocks"));
        }
        let mut header = [0u8; 8];
        header[0] = 1;
        header[3] = if idr { 2 } else { 1 };
        header[4..6].copy_from_slice(&(((length - 1) % width + 1) as u16).to_le_bytes());
        let content = [header.as_slice(), unit].concat();
        self.frame = self
            .frame
            .checked_add(1)
            .ok_or(io::Error::other("frame counter exhausted"))?;
        let mut percent = self.fec;
        let mut block_size = (25500 / (100 + percent)).min(255 - self.min_fec);
        if count.div_ceil(block_size) > 4 {
            percent = 0;
            block_size = 255;
        }
        let block_count = count.div_ceil(block_size);
        for (block, slice) in content.chunks(width * block_size).enumerate() {
            let data_count = slice.len().div_ceil(width);
            let mut parity = (data_count * percent).div_ceil(100);
            let mut advertised = percent;
            if percent != 0 && parity < self.min_fec {
                parity = self.min_fec;
                advertised = 100 * parity / data_count;
            }
            let block_flags = ((block as u8) << 4) | (((block_count - 1) as u8) << 6);
            let mut packets = Vec::with_capacity(data_count + parity);
            for (within, chunk) in slice.chunks(width).enumerate() {
                let mut pkt = vec![0; 32 + width];
                pkt[16..20]
                    .copy_from_slice(&(self.video.wrapping_add(within as u32) << 8).to_le_bytes());
                pkt[20..24].copy_from_slice(&self.frame.to_le_bytes());
                pkt[24] = 1
                    | if within == 0 { 4 } else { 0 }
                    | if within + 1 == data_count { 2 } else { 0 };
                pkt[26] = 0x10;
                pkt[27] = block_flags;
                pkt[32..32 + chunk.len()].copy_from_slice(chunk);
                packets.push(pkt);
            }
            let recovery = recovery_shards(&packets, parity);
            for (within, mut pkt) in packets.into_iter().chain(recovery).enumerate() {
                pkt[0] = 0x90;
                pkt[2..4].copy_from_slice(&(self.video as u16).to_be_bytes());
                pkt[4..8].copy_from_slice(&ts.to_be_bytes());
                pkt[20..24].copy_from_slice(&self.frame.to_le_bytes());
                pkt[27] = block_flags;
                pkt[28..32].copy_from_slice(
                    &(((within as u32) << 12)
                        | ((data_count as u32) << 22)
                        | ((advertised as u32) << 4))
                        .to_le_bytes(),
                );
                let result = if self.plain_video {
                    send(&pkt)
                } else {
                    let mut iv = [0u8; 12];
                    iv[..8].copy_from_slice(&self.nonce.to_le_bytes());
                    iv[11] = b'V';
                    self.nonce = self
                        .nonce
                        .checked_add(1)
                        .ok_or(io::Error::other("nonce exhausted"))?;
                    let mut tag = [0; 16];
                    let cipher =
                        encrypt_aead(Cipher::aes_128_gcm(), key, Some(&iv), &[], &pkt, &mut tag)?;
                    send(&[iv.as_slice(), &self.frame.to_le_bytes(), &tag, &cipher].concat())
                };
                let sent = result.is_ok();
                self.sent(result)?;
                self.video = self.video.wrapping_add(1);
                if within >= data_count && sent {
                    self.parity_sent += 1;
                    if self.parity_sent == 1 {
                        super::events::record("Video FEC recovery packet emitted", None);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Build the Cauchy recovery matrix used by GameStream's nanors encoder over GF(256).
fn recovery_shards(data: &[Vec<u8>], count: usize) -> Vec<Vec<u8>> {
    if count == 0 {
        return Vec::new();
    }
    static TABLES: std::sync::LazyLock<(Vec<[u8; 256]>, [u8; 256])> =
        std::sync::LazyLock::new(|| {
            let mut mul = vec![[0; 256]; 256];
            let mut inverse = [0; 256];
            for a in 1..256 {
                for (b, product) in mul[a].iter_mut().enumerate().skip(1) {
                    let mut x = a as u8;
                    let mut y = b;
                    let mut value = 0;
                    while y != 0 {
                        if y & 1 != 0 {
                            value ^= x;
                        }
                        x = (x << 1) ^ if x & 128 != 0 { 0x1d } else { 0 };
                        y >>= 1;
                    }
                    *product = value;
                    if value == 1 {
                        inverse[a] = b as u8;
                    }
                }
            }
            (mul, inverse)
        });
    let (mul, inverse) = &*TABLES;
    (0..count)
        .map(|row| {
            let mut output = vec![0; data[0].len()];
            for (column, shard) in data.iter().enumerate() {
                let table = &mul[inverse[(count + column) ^ row] as usize];
                for (out, byte) in output.iter_mut().zip(shard) {
                    *out ^= table[*byte as usize];
                }
            }
            output
        })
        .collect()
}

/// Reassemble FFmpeg's loopback RTP sender into one bounded Annex B access unit.
#[derive(Default)]
pub struct VideoFrame {
    codec: crate::codec::Codec,
    fragment: Vec<u8>,
    open: bool,
    unit: Vec<u8>,
    next: Option<u16>,
    timestamp: Option<u32>,
    idr: bool,
    broken: bool,
}
impl VideoFrame {
    pub fn new(codec: crate::codec::Codec) -> Self {
        Self {
            codec,
            ..Self::default()
        }
    }
    /// Discard incomplete access units after local packet loss.
    pub fn push(&mut self, p: &[u8]) -> Option<(u32, bool, Vec<u8>)> {
        if p.len() <= 12 || p[0] != 0x80 {
            return None;
        }
        let ts = u32::from_be_bytes(p[4..8].try_into().ok()?);
        let seq = u16::from_be_bytes(p[2..4].try_into().ok()?);
        if self.timestamp != Some(ts) {
            self.timestamp = Some(ts);
            self.fragment.clear();
            self.open = false;
            self.unit.clear();
            self.idr = false;
            self.broken = false;
        }
        if self.next.is_some_and(|s| s != seq) {
            self.broken = true;
        }
        self.next = Some(seq.wrapping_add(1));
        let data = &p[12..];
        if !self.broken {
            self.broken = match self.codec {
                crate::codec::Codec::H264 => self.h264(data),
                crate::codec::Codec::Hevc => self.hevc(data),
                crate::codec::Codec::Av1 => self.av1(data),
            }
            .is_none();
        }
        if self.unit.len() + self.fragment.len() > 2 * 1024 * 1024 {
            self.broken = true;
            self.unit.clear();
        }
        if !self.broken && !self.open && !self.unit.is_empty() && p[1] & 0x80 != 0 {
            Some((ts, self.idr, std::mem::take(&mut self.unit)))
        } else {
            None
        }
    }
    fn h264(&mut self, data: &[u8]) -> Option<()> {
        match data[0] & 31 {
            1..=23 => self.nal(data),
            24 => {
                let mut rest = &data[1..];
                while !rest.is_empty() {
                    let n = u16::from_be_bytes(rest.get(..2)?.try_into().ok()?) as usize;
                    let nal = rest.get(2..2 + n)?;
                    if nal.is_empty() {
                        return None;
                    }
                    self.nal(nal);
                    rest = &rest[n + 2..];
                }
            }
            28 if data.len() >= 3 => {
                if data[1] & 0x80 != 0 {
                    self.nal(&[(data[0] & 0xe0) | (data[1] & 31)]);
                }
                self.unit.extend(&data[2..]);
            }
            _ => return None,
        }
        Some(())
    }
    /// Reassemble HEVC single NAL, aggregation and fragmentation packets without decoding-order fields.
    fn hevc(&mut self, data: &[u8]) -> Option<()> {
        let kind = (data.first()? >> 1) & 63;
        let second = *data.get(1)?;
        match kind {
            0..=47 if !self.open => self.nal(data),
            48 if !self.open => {
                let mut rest = &data[2..];
                while !rest.is_empty() {
                    let size = u16::from_be_bytes(rest.get(..2)?.try_into().ok()?) as usize;
                    if size < 2 {
                        return None;
                    }
                    self.nal(rest.get(2..2 + size)?);
                    rest = &rest[2 + size..];
                }
            }
            49 if data.len() > 3 => {
                let fu = data[2];
                let start = fu & 128 != 0;
                if start == self.open {
                    return None;
                }
                if start {
                    self.nal(&[(data[0] & 0x81) | ((fu & 63) << 1), second]);
                }
                self.open = fu & 64 == 0;
                self.unit.extend_from_slice(&data[3..]);
            }
            _ => return None,
        }
        Some(())
    }
    /// Convert AV1 RTP aggregation elements into a low-overhead OBU stream with explicit lengths.
    fn av1(&mut self, data: &[u8]) -> Option<()> {
        let flags = data[0];
        if (flags & 128 != 0) != self.open {
            return None;
        }
        self.idr |= flags & 8 != 0;
        let count = usize::from((flags >> 4) & 3);
        let mut rest = &data[1..];
        let mut index = 0;
        while !rest.is_empty() {
            index += 1;
            let size = if index == count {
                rest.len()
            } else {
                leb_size(&mut rest)?
            };
            if size == 0 {
                return None;
            }
            self.fragment.extend_from_slice(rest.get(..size)?);
            rest = &rest[size..];
            self.open = rest.is_empty() && flags & 64 != 0;
            if !self.open {
                let header = *self.fragment.first()?;
                let offset = 1 + usize::from(header & 4 != 0);
                let payload = self.fragment.get(offset..)?;
                self.idr |= (header >> 3) & 15 == 1;
                // RFC 9364 omits temporal delimiters from RTP. Restore one for the elementary stream.
                if self.unit.is_empty() && (header >> 3) & 15 != 2 {
                    self.unit.extend([0x12, 0]);
                }
                self.unit.push(header | 2);
                self.unit.extend_from_slice(&self.fragment[1..offset]);
                if header & 2 == 0 {
                    let mut n = payload.len();
                    while n >= 128 {
                        self.unit.push((n as u8 & 127) | 128);
                        n >>= 7;
                    }
                    self.unit.push(n as u8);
                }
                self.unit.extend_from_slice(payload);
                self.fragment.clear();
            }
        }
        (index != 0 && (count == 0 || index == count)).then_some(())
    }
    fn nal(&mut self, data: &[u8]) {
        self.unit.extend([0, 0, 0, 1]);
        self.idr |= match self.codec {
            crate::codec::Codec::Hevc => (16..=21).contains(&((data[0] >> 1) & 63)),
            _ => data[0] & 31 == 5,
        };
        self.unit.extend(data);
    }
}

/// Read a bounded OBU element length and advance over its encoded prefix.
fn leb_size(bytes: &mut &[u8]) -> Option<usize> {
    let mut size = 0;
    for shift in [0, 7, 14, 21] {
        let (&b, rest) = bytes.split_first()?;
        *bytes = rest;
        size |= usize::from(b & 127) << shift;
        if b & 128 == 0 {
            return Some(size);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_matches_nanors_and_recovers_an_erased_byte() {
        // Inverse of 2 is 142 and inverse of 3 is 244 in the reference GF(256) table.
        assert_eq!(
            recovery_shards(&[vec![1, 0], vec![0, 1]], 2),
            [vec![142, 244], vec![244, 142]]
        );
        let recovered = recovery_shards(&[vec![7, 9], vec![2, 4]], 1);
        assert_eq!(
            recovered[0]
                .iter()
                .zip([1, 2])
                .map(|(p, half)| p ^ half)
                .collect::<Vec<_>>(),
            [7, 9]
        );
    }
    #[test]
    fn congestion_drops_media_and_advances_crypto_counters() {
        let key = [9; 16];
        let mut state = Counters::default();
        let busy = |_: &[u8]| Err(io::ErrorKind::WouldBlock.into());
        state.audio(busy, &key, 8, 10, &[1]).unwrap();
        state
            .audio(
                |p| {
                    assert_eq!(&p[2..8], &[0, 1, 0, 0, 0, 10]);
                    let mut iv = [0; 16];
                    iv[3] = 9;
                    assert_eq!(
                        openssl::symm::decrypt(Cipher::aes_128_cbc(), &key, Some(&iv), &p[12..])
                            .unwrap(),
                        [2]
                    );
                    Ok(p.len())
                },
                &key,
                8,
                10,
                &[2],
            )
            .unwrap();
        state.video(busy, &key, 256, 0, false, &[3]).unwrap();
        let mut index = 0;
        state
            .video(
                |p| {
                    assert_eq!(u64::from_le_bytes(p[..8].try_into().unwrap()), index + 1);
                    let plain = openssl::symm::decrypt_aead(
                        Cipher::aes_128_gcm(),
                        &key,
                        Some(&p[..12]),
                        &[],
                        &p[32..],
                        &p[16..32],
                    )
                    .unwrap();
                    assert_eq!(plain[27], if index < 255 { 0x40 } else { 0x50 });
                    index += 1;
                    Ok(p.len())
                },
                &key,
                256,
                90,
                true,
                &vec![4; 255 * 240],
            )
            .unwrap();
        assert_eq!(index, 256);
        assert_eq!(state.dropped, 2);
    }

    #[test]
    fn hevc_fragments_and_aggregation_rebuild_annex_b() {
        let mut frame = VideoFrame::new(crate::codec::Codec::Hevc);
        assert!(frame.hevc(&[98, 1, 0x80 | 19, 0x20]).is_some());
        assert!(frame.open);
        assert!(frame.hevc(&[98, 1, 0x40 | 19, 0x30]).is_some());
        assert!(frame.idr && !frame.open);
        assert_eq!(frame.unit, [0, 0, 0, 1, 38, 1, 0x20, 0x30]);
        assert!(frame.hevc(&[96, 1, 0, 2, 64, 1]).is_some());
        assert!(frame.hevc(&[98, 1, 19, 4]).is_none());
        assert!(frame.hevc(&[96, 1, 0, 3, 1]).is_none());
    }

    #[test]
    fn av1_fragments_restore_temporal_delimiter_and_lengths() {
        let mut frame = VideoFrame::new(crate::codec::Codec::Av1);
        assert!(frame.av1(&[0x58, 8, 42]).is_some());
        assert!(frame.open);
        assert!(frame.av1(&[0xa0, 1, 43, 0x30, 44]).is_some());
        assert_eq!(frame.unit, [0x12, 0, 10, 2, 42, 43, 0x32, 1, 44]);
        assert!(frame.idr && !frame.open);
        assert!(frame.av1(&[0x90, 42]).is_none());
        assert!(frame.av1(&[0, 0x80]).is_none());
    }

    #[test]
    fn incomplete_access_unit_is_discarded_and_next_frame_recovers() {
        let mut h = VideoFrame::default();
        let mut p = vec![0x80, 96, 0, 1, 0, 0, 0, 3, 0, 0, 0, 0, 0x7c, 0x85, 2];
        assert!(h.push(&p).is_none());
        p[3] = 3;
        p[1] |= 0x80;
        p[13] = 0x45;
        assert!(h.push(&p).is_none());
        p[3] = 4;
        p[7] = 4;
        p.truncate(12);
        p.extend([24, 0, 2, 0x65, 1, 0, 1, 0x61]);
        assert_eq!(
            h.push(&p),
            Some((4, true, vec![0, 0, 0, 1, 0x65, 1, 0, 0, 0, 1, 0x61]))
        );
    }
}
