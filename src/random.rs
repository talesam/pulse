//! Chance in the game. The same seed always gives the same run.

use std::cell::Cell;
use std::ops::Range;

use gtk::glib;

/// SplitMix64.
pub struct Random(Cell<u64>);

impl Random {
    pub fn new() -> Self {
        Self::with_seed(u64::from(glib::random_int()) << 32 | u64::from(glib::random_int()))
    }

    pub const fn with_seed(seed: u64) -> Self {
        Self(Cell::new(seed))
    }

    fn bits(&self) -> u64 {
        let state = self.0.get().wrapping_add(0x9e37_79b9_7f4a_7c15);
        self.0.set(state);
        let mixed = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }

    /// From 0 up to, never reaching, 1.
    pub fn share(&self) -> f64 {
        (self.bits() >> 11) as f64 / (1_u64 << 53) as f64
    }

    pub fn between(&self, range: Range<f64>) -> f64 {
        range.start + (range.end - range.start) * self.share()
    }

    /// From 0 up to, never reaching, `count`.
    pub fn below(&self, count: usize) -> usize {
        (self.share() * count as f64) as usize
    }
}
