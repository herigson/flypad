//! Haptics meter: how strong the DualSense's actuators are in the audio the game sends.
//!
//! On PC, the DualSense's haptics are audio: the game plays 4-channel PCM at 48 kHz (16 bits)
//! on the controller's "sound card"; channels 1–2 are the speaker and channels **3–4** are the
//! left and right actuators. Only the recent peak of each actuator is kept here, and `fd-dsmode`
//! turns it into ordinary vibration on the Apex 5.

use crate::descriptors::RENDER_CHANNELS;
use std::sync::atomic::{AtomicU16, AtomicU64, Ordering};

/// Peak of the actuators in the last audio block received (0 to 32767).
#[derive(Default)]
pub struct HapticsMeter {
    left: AtomicU16,
    right: AtomicU16,
    /// How many audio blocks have arrived (to know whether the game is playing anything).
    blocks: AtomicU64,
}

impl HapticsMeter {
    /// Takes a block of interleaved PCM (4 channels × i16 little-endian) and measures the actuators.
    pub(crate) fn push_pcm(&self, pcm: &[u8]) {
        let (left, right) = actuator_peaks(pcm);
        self.left.store(left, Ordering::Relaxed);
        self.right.store(right, Ordering::Relaxed);
        self.blocks.fetch_add(1, Ordering::Relaxed);
    }

    /// Clears the levels (the game closed the audio stream).
    pub(crate) fn clear(&self) {
        self.left.store(0, Ordering::Relaxed);
        self.right.store(0, Ordering::Relaxed);
    }

    /// `(left, right)`, from 0 to 32767.
    pub fn levels(&self) -> (u16, u16) {
        (self.left.load(Ordering::Relaxed), self.right.load(Ordering::Relaxed))
    }

    pub fn blocks(&self) -> u64 {
        self.blocks.load(Ordering::Relaxed)
    }
}

/// Absolute peak of channels 3 and 4 (indexes 2 and 3) in a block of 4-channel PCM.
fn actuator_peaks(pcm: &[u8]) -> (u16, u16) {
    let frame = RENDER_CHANNELS * 2;
    let mut left = 0u16;
    let mut right = 0u16;
    for f in pcm.chunks_exact(frame) {
        let sample = |ch: usize| i16::from_le_bytes([f[ch * 2], f[ch * 2 + 1]]).unsigned_abs().min(32767);
        left = left.max(sample(2));
        right = right.max(sample(3));
    }
    (left, right)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_only_actuator_channels() {
        // two frames: [speaker L, speaker R, actuator L, actuator R]
        let frames: [[i16; 4]; 2] = [[30000, -30000, 1000, -2000], [0, 0, -1500, 500]];
        let pcm: Vec<u8> = frames.iter().flatten().flat_map(|s| s.to_le_bytes()).collect();
        let m = HapticsMeter::default();
        m.push_pcm(&pcm);
        assert_eq!(m.levels(), (1500, 2000));
        assert_eq!(m.blocks(), 1);
    }
}
