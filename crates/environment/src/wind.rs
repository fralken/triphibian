//! Wind over the generated world: a steady breeze with gusts, a pure function of place and time.

use glam::DVec3;

use crate::endless::smoothstep;
use crate::noise::{gradient, mix};

/// Size of the gusts, in metres.
const GUST: f64 = 180.0;
/// Strength of the gusts as a share of the steady wind.
const GUSTINESS: f64 = 0.35;

/// A wind of one direction and speed, weaker near the sea, with gusts carried along by it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wind {
    seed: u64,
    /// Steady velocity in m/s, horizontal.
    velocity: DVec3,
}

impl Wind {
    /// No wind at all.
    pub const CALM: Self = Self {
        seed: 0,
        velocity: DVec3::ZERO,
    };

    /// A wind of `speed` m/s in one of eight directions picked by the seed.
    pub fn new(seed: u64, speed: f64) -> Self {
        Self {
            seed,
            velocity: Self::direction(seed) * speed,
        }
    }

    /// The direction the wind of `seed` blows towards, horizontal and of length 1. The waves of
    /// the sea run the same way.
    pub fn direction(seed: u64) -> DVec3 {
        const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
        let (x, z) = [
            (0.0, -1.0),
            (-D, -D),
            (-1.0, 0.0),
            (-D, D),
            (0.0, 1.0),
            (D, D),
            (1.0, 0.0),
            (D, -D),
        ][(mix(seed ^ 0x5749_4E44) % 8) as usize];
        DVec3::new(x, 0.0, z)
    }

    /// The steady wind, without gusts, in m/s.
    pub fn steady(&self) -> DVec3 {
        self.velocity
    }

    /// Velocity of the air at a point and time.
    pub fn at(&self, point: DVec3, time: f64) -> DVec3 {
        let speed = self.velocity.length();
        if speed == 0.0 {
            return DVec3::ZERO;
        }
        // The ground slows the wind: it is full from some hundred metres above the sea. The height
        // is that above sea level, not above the ground under the point.
        let height = 0.5 + 0.5 * smoothstep(0.0, 120.0, point.y);
        // Gusts drift with the wind, so their pattern is looked up where the air came from.
        let x = (point.x - self.velocity.x * time) / GUST;
        let z = (point.z - self.velocity.z * time) / GUST;
        let gust = |channel: u64| gradient(mix(self.seed ^ channel), x, z);
        let vertical = 0.4 * smoothstep(0.0, 40.0, point.y);
        let gusts = DVec3::new(gust(1), vertical * gust(2), gust(3));
        (self.velocity + gusts * (GUSTINESS * speed)) * height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calm_is_still_and_a_breeze_is_repeatable_and_weaker_low_down() {
        let here = DVec3::new(120.0, 300.0, -50.0);
        assert_eq!(Wind::CALM.at(here, 10.0), DVec3::ZERO);
        let wind = Wind::new(42, 6.0);
        assert_eq!(wind.at(here, 10.0), wind.at(here, 10.0));
        let mean = |height: f64| {
            (0..400)
                .map(|k| wind.at(DVec3::new(f64::from(k) * 97.0, height, 0.0), 0.0))
                .sum::<DVec3>()
                .length()
                / 400.0
        };
        assert!((mean(300.0) - 6.0).abs() < 1.0, "{}", mean(300.0));
        assert!(mean(1.0) < 0.6 * mean(300.0), "{}", mean(1.0));
    }
}
