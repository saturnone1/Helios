// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Session ownership shared by future authenticated launch and capture adapters.
use std::{
    collections::VecDeque,
    sync::atomic::{AtomicU64, Ordering},
};

/// Process-wide allocation prevents a callback for one profile matching another.
static GENERATION: AtomicU64 = AtomicU64::new(1);

/// Per-instance reservation manager. The caller serializes changes across workers.
#[derive(Default)]
pub struct Sessions {
    generation: u64,
    active: Option<Buffers>,
    stopped: bool,
}
/// Queues are owned by a reservation and dropped together when its device fails.
#[derive(Default)]
struct Buffers {
    audio: VecDeque<i16>,
    input: VecDeque<u8>,
}
/// Injected platform boundary. Implementations own their device and encoder handles.
pub trait Media {
    /// Acquire a frame or report device loss.
    fn capture(&mut self) -> std::io::Result<Vec<u8>>;
    /// Encode a captured frame or report an encoder failure.
    fn encode(&mut self, frame: Vec<u8>) -> std::io::Result<Vec<u8>>;
}
impl Sessions {
    /// Reserve a new generation exclusively. A stopped instance cannot be reused.
    pub fn reserve(&mut self) -> Option<u64> {
        if self.stopped || self.active.is_some() {
            return None;
        }
        self.generation = GENERATION
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_add(1))
            .ok()?;
        self.active = Some(Buffers::default());
        Some(self.generation)
    }
    /// Release only the generation that owns the reservation.
    pub fn release(&mut self, generation: u64) {
        if generation == self.generation {
            self.active = None;
        }
    }
    /// Close admission and discard buffered data.
    pub fn stop(&mut self) {
        self.stopped = true;
        self.active = None;
    }
    /// Return the next encoded unit. Device errors invalidate the reservation.
    pub fn frame(&mut self, generation: u64, media: &mut impl Media) -> std::io::Result<Vec<u8>> {
        if self.active.is_none() || generation != self.generation {
            return Err(std::io::Error::other("stale reservation"));
        }
        let result = media.capture().and_then(|f| media.encode(f));
        if result.is_err() {
            self.release(generation)
        }
        result
    }
    /// Admit one bounded audio block for the current reservation.
    pub fn audio(&mut self, generation: u64, block: &[i16]) -> bool {
        let Some(q) = self
            .active
            .as_mut()
            .filter(|_| generation == self.generation)
        else {
            return false;
        };
        if block.len() > 4096 - q.audio.len() {
            return false;
        }
        q.audio.extend(block);
        true
    }
    /// Admit one input event for the current reservation.
    pub fn input(&mut self, generation: u64, event: u8) -> bool {
        let Some(q) = self
            .active
            .as_mut()
            .filter(|_| generation == self.generation)
        else {
            return false;
        };
        if q.input.len() >= 128 {
            return false;
        }
        q.input.push_back(event);
        true
    }
    /// Consume one buffered input event and one audio sample, if available.
    pub fn consume(&mut self, generation: u64) -> Option<(Option<u8>, Option<i16>)> {
        let q = self
            .active
            .as_mut()
            .filter(|_| generation == self.generation)?;
        Some((q.input.pop_front(), q.audio.pop_front()))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Synthetic capture and encoder errors only.
    struct Fixture(bool, bool);
    impl Media for Fixture {
        fn capture(&mut self) -> std::io::Result<Vec<u8>> {
            if self.0 {
                Err(std::io::Error::other("capture lost"))
            } else {
                Ok(vec![1])
            }
        }
        fn encode(&mut self, f: Vec<u8>) -> std::io::Result<Vec<u8>> {
            if self.1 {
                Err(std::io::Error::other("encoder lost"))
            } else {
                Ok(f)
            }
        }
    }
    #[test]
    fn loss_reclaims_queues_and_stale_completions() {
        let mut s = Sessions::default();
        for mut fault in [Fixture(true, false), Fixture(false, true)] {
            let a = s.reserve().unwrap();
            let mut other = Sessions::default();
            let _ = other.reserve().unwrap();
            assert!(!other.audio(a, &[1]));
            assert!(!other.input(a, 1));
            assert!(s.reserve().is_none());
            assert!(s.audio(a, &[9; 4096]));
            assert!(!s.audio(a, &[8]));
            for _ in 0..128 {
                assert!(s.input(a, 7))
            }
            assert!(!s.input(a, 6));
            assert!(s.frame(a, &mut fault).is_err());
            let b = s.reserve().unwrap();
            s.release(a);
            assert!(!s.audio(a, &[1]));
            assert!(!s.input(a, 2));
            assert!(s.consume(a).is_none());
            assert_eq!(s.consume(b), Some((None, None)));
            assert!(s.frame(a, &mut Fixture(false, false)).is_err());
            assert_eq!(s.frame(b, &mut Fixture(false, false)).unwrap(), [1]);
            s.release(b);
        }
        s.stop();
        assert!(s.reserve().is_none());
    }
}
