//! **The valve's operating point wanders.**
//!
//! No valve holds still. The heater's temperature sags and recovers, the bias supply
//! drifts with the mains, the two halves of a pair do not age at the same rate. On a
//! vari-mu this is not noise you hear as hiss: it is a slow movement of *where the
//! curve sits*, which the ear reads as a living instrument.
//!
//! What is modelled here is deliberately small and deliberately slow: a random target
//! somewhere in `−1…1` is picked every second or two and the output slews to it over
//! a fifth of a second. No sample-to-sample randomness at all — that would be noise,
//! and noise is a different defect.
//!
//! ## Why it is per channel
//!
//! Two valves are two valves. Each channel gets its own generator, seeded from the
//! channel and the model, so the left and right curves wander independently and the
//! two sides of a stereo pair never distort in step. The seed is deterministic, so a
//! render, a session and a test all hear the same wander from the same valve.
//!
//! ## Why it is gated by the drive
//!
//! The drift is applied to the gain cell's bias and drive, and the engine multiplies
//! it by the Valve Drive control. At 0 % it is exactly zero, which is what keeps the
//! clean engine bit-identical to the measured one and every measurement test valid.

/// A slow, deterministic wander in `−1…1`.
#[derive(Clone, Debug)]
pub struct Drift {
    seed: u64,
    value: f32,
    target: f32,
    /// Samples until the next target is drawn.
    left: u32,
    /// The slew coefficient, from the sample rate.
    k: f32,
    /// The rate the countdown is counted in.
    sr: f32,
}

impl Drift {
    /// A generator for one channel of one valve.
    pub fn new(channel: usize, model: usize) -> Self {
        // SplitMix64 with the same salts the component tolerances use, so the two
        // channels of one valve are as unrelated as two valves of one pair.
        let mut seed = 0x9E37_79B9_7F4A_7C15u64
            .wrapping_mul(channel as u64 + 1)
            .wrapping_add(0xD1B5_4A32_D192_ED03)
            .wrapping_mul(model as u64 + 1);
        seed ^= seed >> 29;
        Self {
            seed,
            value: 0.0,
            target: 0.0,
            left: 0,
            k: 0.001,
            sr: 48_000.0,
        }
    }

    /// Recompute the slew for a sample rate; called on `prepare`.
    pub fn set_rate(&mut self, sample_rate: f32) {
        self.sr = sample_rate.max(1.0);
        // A 180 ms approach: slow enough that a step is never a transient, quick
        // enough that the movement is heard as breathing rather than as a fade.
        self.k = 1.0 - (-1.0 / (0.18 * sample_rate.max(1.0))).exp();
    }

    /// Back to the middle. Called wherever the audio path is reset.
    pub fn reset(&mut self) {
        self.value = 0.0;
        self.target = 0.0;
        self.left = 0;
    }

    /// xorshift64*: no dependency, and the same answer every run.
    fn next_u64(&mut self) -> u64 {
        let mut x = self.seed;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.seed = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A value in `0…1`.
    fn unit(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// The current wander, in `−1…1`. One call per sample.
    #[inline]
    pub fn tick(&mut self) -> f32 {
        if self.left == 0 {
            self.target = self.unit() * 2.0 - 1.0;
            // 0.6 s to 2.4 s before the next one: uneven, like a supply.
            self.left = ((0.6 + self.unit() * 1.8) * self.sr) as u32;
        } else {
            self.left -= 1;
        }
        self.value += (self.target - self.value) * self.k;
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wander_stays_in_range() {
        let mut d = Drift::new(0, 0);
        d.set_rate(48_000.0);
        for _ in 0..48_000 * 12 {
            let v = d.tick();
            assert!(v.is_finite() && (-1.0..=1.0).contains(&v), "{v}");
        }
    }

    #[test]
    fn it_moves_slowly_enough_to_be_drift_and_not_noise() {
        let mut d = Drift::new(0, 0);
        d.set_rate(48_000.0);
        let mut prev = 0.0;
        let mut biggest = 0.0f32;
        let mut furthest = 0.0f32;
        for _ in 0..48_000 * 8 {
            let v = d.tick();
            biggest = biggest.max((v - prev).abs());
            furthest = furthest.max(v.abs());
            prev = v;
        }
        // A fifth of a second per step means a sample-to-sample move in the
        // thousandths, never in the percent: this is a bias supply, not a noise
        // generator.
        assert!(biggest < 0.005, "step of {biggest}");
        // And over eight seconds it has actually gone somewhere.
        assert!(furthest > 0.02, "it never wandered ({furthest})");
    }

    #[test]
    fn the_two_channels_do_not_move_together() {
        let mut l = Drift::new(0, 0);
        let mut r = Drift::new(1, 0);
        l.set_rate(48_000.0);
        r.set_rate(48_000.0);
        let mut diff = 0.0f32;
        for _ in 0..48_000 * 6 {
            diff = diff.max((l.tick() - r.tick()).abs());
        }
        assert!(diff > 0.05, "the two channels drifted together ({diff})");
    }

    #[test]
    fn the_same_seed_is_the_same_wander() {
        let mut a = Drift::new(1, 3);
        let mut b = Drift::new(1, 3);
        a.set_rate(44_100.0);
        b.set_rate(44_100.0);
        for _ in 0..44_100 {
            assert_eq!(a.tick(), b.tick());
        }
    }

    #[test]
    fn a_reset_puts_it_back_in_the_middle() {
        let mut d = Drift::new(0, 2);
        d.set_rate(48_000.0);
        for _ in 0..48_000 {
            d.tick();
        }
        d.reset();
        // The first tick after a reset draws a fresh target, so the value is at the
        // middle rather than exactly zero -- but only a step away from it.
        assert!(d.tick().abs() < 0.01);
    }
}
