//! Waves on the sea: a sum of sine waves, a pure function of place and time.
//!
//! The waves are those of deep water: each runs at the speed its length gives it, and the water
//! under it moves in circles that fade with depth. Sines, not Gerstner's sharper crests, because
//! the height of the surface over a given place is then a formula, not something to search for.
//!
//! The trigonometry is that of `libm`: the standard library does not promise the same bits on every
//! platform, and a world must be the same everywhere.

use glam::DVec3;

use crate::noise::{mix, unit};

/// Acceleration of gravity, which sets how fast a wave of a given length runs, in m/s².
const GRAVITY: f64 = 9.81;
/// How many sine waves make the sea.
pub const COUNT: usize = 6;
/// Length of each wave, as a share of the length of the main one.
const LENGTHS: [f64; COUNT] = [1.6, 1.2, 1.0, 0.7, 0.45, 0.28];
/// Length of the main wave for each metre of significant height, and the limits of that length.
const LENGTH_PER_HEIGHT: f64 = 25.0;
const SHORTEST: f64 = 4.0;
const LONGEST: f64 = 120.0;
/// How far the direction of a wave may stray from that of the sea, in radians (35 degrees).
const SPREAD: f64 = 35.0 * std::f64::consts::PI / 180.0;

/// One sine wave running over the sea.
#[derive(Clone, Copy, Debug)]
struct Wave {
    /// Height of the crest over the mean level, in metres.
    amplitude: f64,
    /// Radians per metre.
    number: f64,
    /// Radians per second.
    frequency: f64,
    /// Unit vector in the direction of travel, on x and z.
    x: f64,
    z: f64,
    /// Where the wave is at the origin at time zero, in radians.
    phase: f64,
}

impl Wave {
    const NONE: Self = Self {
        amplitude: 0.0,
        number: 0.0,
        frequency: 0.0,
        x: 0.0,
        z: 0.0,
        phase: 0.0,
    };

    /// The angle of the sine at a place and time.
    fn angle(&self, x: f64, z: f64, time: f64) -> f64 {
        self.number * (self.x * x + self.z * z) - self.frequency * time + self.phase
    }
}

/// One of the sine waves of a sea, for whoever draws it: at (x, z) and time `t` its height over the
/// mean level is `amplitude * sin(x_number * x + z_number * z - frequency * t + phase)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveComponent {
    /// Height of the crest over the mean level, in metres.
    pub amplitude: f64,
    /// Radians per metre along x.
    pub x_number: f64,
    /// Radians per metre along z.
    pub z_number: f64,
    /// Radians per second.
    pub frequency: f64,
    /// Radians at the origin at time zero.
    pub phase: f64,
}

/// The waves of a sea. The mean level is 0: heights are measured from it.
#[derive(Clone, Copy, Debug)]
pub struct Waves {
    waves: [Wave; COUNT],
    highest: f64,
}

impl Waves {
    /// A sea as flat as a mirror.
    pub const CALM: Self = Self {
        waves: [Wave::NONE; COUNT],
        highest: 0.0,
    };

    /// The sea of `seed`, with waves of significant height `height` in metres (the mean height,
    /// crest to trough, of the highest third of them), running mostly towards `direction`, of which
    /// only x and z count. A height of 0, or a direction with no horizontal part, gives a calm sea.
    pub fn new(seed: u64, height: f64, direction: DVec3) -> Self {
        let level = DVec3::new(direction.x, 0.0, direction.z).normalize_or_zero();
        if height <= 0.0 || !height.is_finite() || level == DVec3::ZERO {
            return Self::CALM;
        }
        let main = (LENGTH_PER_HEIGHT * height).clamp(SHORTEST, LONGEST);
        let lengths = LENGTHS.map(|share| share * main);
        // Amplitudes in proportion to the lengths, so that all the waves are equally steep, and
        // together as large as the height asks: the standard deviation of the surface is a quarter
        // of the significant height.
        let squares: f64 = lengths.iter().map(|length| length * length).sum();
        let steepness = height / 4.0 * (2.0 / squares).sqrt();
        let mut waves = [Wave::NONE; COUNT];
        for (number, (wave, length)) in waves.iter_mut().zip(lengths).enumerate() {
            let random = mix(seed ^ mix(0x5741_5645 + number as u64));
            let turn = (unit(random) * 2.0 - 1.0) * SPREAD;
            let (sin, cos) = (libm::sin(turn), libm::cos(turn));
            let k = std::f64::consts::TAU / length;
            *wave = Wave {
                amplitude: steepness * length,
                number: k,
                frequency: (GRAVITY * k).sqrt(),
                x: level.x * cos - level.z * sin,
                z: level.x * sin + level.z * cos,
                phase: unit(mix(random)) * std::f64::consts::TAU,
            };
        }
        let highest = waves.iter().map(|wave| wave.amplitude).sum();
        Self { waves, highest }
    }

    /// The sine waves whose sum is [`Waves::height`]; all of amplitude 0 for a calm sea.
    pub fn components(&self) -> [WaveComponent; COUNT] {
        self.waves.map(|wave| WaveComponent {
            amplitude: wave.amplitude,
            x_number: wave.number * wave.x,
            z_number: wave.number * wave.z,
            frequency: wave.frequency,
            phase: wave.phase,
        })
    }

    /// No surface is ever higher than this, nor lower than its negative, in metres.
    pub fn highest(&self) -> f64 {
        self.highest
    }

    /// The significant height the sea was made with, in metres: about that of its larger waves.
    pub fn significant_height(&self) -> f64 {
        let squares: f64 = self.waves.iter().map(|wave| wave.amplitude.powi(2)).sum();
        4.0 * (squares / 2.0).sqrt()
    }

    /// Height of the surface over (x, z) at `time`, in metres from the mean level.
    pub fn height(&self, x: f64, z: f64, time: f64) -> f64 {
        if self.highest == 0.0 {
            return 0.0;
        }
        self.waves
            .iter()
            .map(|wave| wave.amplitude * libm::sin(wave.angle(x, z, time)))
            .sum()
    }

    /// Velocity of the water at a point and time, in m/s. It fades with depth below the mean level
    /// and, for a point above it, is that at the mean level.
    pub fn velocity(&self, point: DVec3, time: f64) -> DVec3 {
        if self.highest == 0.0 {
            return DVec3::ZERO;
        }
        let depth = point.y.min(0.0);
        self.waves.iter().fold(DVec3::ZERO, |total, wave| {
            let angle = wave.angle(point.x, point.z, time);
            let speed = wave.amplitude * wave.frequency * libm::exp(wave.number * depth);
            let along = speed * libm::sin(angle);
            total + DVec3::new(along * wave.x, -speed * libm::cos(angle), along * wave.z)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sea() -> Waves {
        Waves::new(42, 0.5, DVec3::new(1.0, 0.0, -1.0))
    }

    /// Places spread over some kilometres, at different times.
    fn places() -> impl Iterator<Item = (f64, f64, f64)> {
        (0..40_000).map(|k| {
            let k = f64::from(k);
            (
                (k * 0.618_033_988_749_895).fract() * 5000.0 - 2500.0,
                (k * 0.414_213_562_373_095).fract() * 5000.0 - 2500.0,
                (k * 0.732_050_807_568_877).fract() * 600.0,
            )
        })
    }

    #[test]
    fn a_seed_always_gives_the_same_sea() {
        let (one, other) = (sea(), sea());
        for (x, z, t) in places().take(100) {
            assert_eq!(
                one.height(x, z, t).to_bits(),
                other.height(x, z, t).to_bits()
            );
        }
        let different = Waves::new(43, 0.5, DVec3::new(1.0, 0.0, -1.0));
        assert_ne!(
            one.height(10.0, 20.0, 3.0),
            different.height(10.0, 20.0, 3.0)
        );
    }

    /// Catches any change to the sea of a seed. The values are exact: `libm` gives the same bits
    /// everywhere.
    #[test]
    fn pinned_values() {
        let waves = sea();
        assert_eq!(waves.height(0.0, 0.0, 0.0), 0.12665179005621743);
        assert_eq!(waves.height(123.5, -45.25, 7.5), 0.12474566952343119);
        assert_eq!(
            waves.velocity(DVec3::new(123.5, -1.0, -45.25), 7.5),
            DVec3::new(
                0.08130798018946964,
                -0.16881788013514806,
                -0.1504144974514377
            )
        );
        assert_eq!(waves.highest(), 0.38486190509521623);
    }

    #[test]
    fn the_surface_is_as_rough_as_asked_and_never_higher_than_the_highest() {
        for height in [0.1, 0.5, 2.0, 4.0] {
            let waves = Waves::new(7, height, DVec3::X);
            assert!((waves.significant_height() - height).abs() < 1e-9);
            let (mut sum, mut squares, mut count) = (0.0, 0.0, 0.0);
            for (x, z, t) in places() {
                let level = waves.height(x, z, t);
                assert!(level.abs() <= waves.highest(), "{level}");
                sum += level;
                squares += level * level;
                count += 1.0;
            }
            let mean: f64 = sum / count;
            let spread = (squares / count - mean * mean).sqrt();
            println!(
                "Hs {height}: mean {mean:.4} m, deviation {spread:.4} m, highest {:.3} m",
                waves.highest()
            );
            assert!(mean.abs() < 0.02 * height, "{mean}");
            assert!(
                (spread - height / 4.0).abs() < 0.1 * height / 4.0,
                "{spread}"
            );
        }
    }

    #[test]
    fn at_the_surface_the_water_rises_as_fast_as_the_surface() {
        let waves = sea();
        let step = 1.0e-5;
        for (x, z, t) in places().take(200) {
            let rise = (waves.height(x, z, t + step) - waves.height(x, z, t - step)) / (2.0 * step);
            let water = waves.velocity(DVec3::new(x, 0.0, z), t).y;
            assert!((water - rise).abs() < 1.0e-6, "{water} against {rise}");
        }
    }

    #[test]
    fn water_is_neither_made_nor_lost() {
        let waves = sea();
        let step = 1.0e-4;
        for (x, z, t) in places().take(200) {
            let at = DVec3::new(x, -1.0, z);
            let flow = |offset: DVec3| waves.velocity(at + offset * step, t);
            let divergence = (flow(DVec3::X).x - flow(-DVec3::X).x + flow(DVec3::Y).y
                - flow(-DVec3::Y).y
                + flow(DVec3::Z).z
                - flow(-DVec3::Z).z)
                / (2.0 * step);
            assert!(divergence.abs() < 1.0e-6, "{divergence}");
        }
    }

    #[test]
    fn the_motion_of_the_water_fades_with_depth() {
        let waves = sea();
        let speed = |y: f64| {
            places()
                .take(500)
                .map(|(x, z, t)| waves.velocity(DVec3::new(x, y, z), t).length())
                .sum::<f64>()
        };
        assert!(speed(-2.0) < 0.6 * speed(0.0));
        assert!(speed(-20.0) < 0.05 * speed(0.0));
        assert_eq!(speed(3.0), speed(0.0), "above the mean level as at it");
    }

    #[test]
    fn a_calm_sea_is_exactly_flat_and_still() {
        for waves in [
            Waves::CALM,
            Waves::new(1, 0.0, DVec3::X),
            Waves::new(1, -1.0, DVec3::X),
            Waves::new(1, 1.0, DVec3::Y),
        ] {
            assert_eq!(waves.highest(), 0.0);
            for (x, z, t) in places().take(20) {
                assert_eq!(waves.height(x, z, t).to_bits(), 0.0_f64.to_bits());
                assert_eq!(waves.velocity(DVec3::new(x, -1.0, z), t), DVec3::ZERO);
            }
        }
    }
}
