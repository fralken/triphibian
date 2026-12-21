//! Gradient noise from a seed: the raw material of the terrain.
//!
//! It uses only integer arithmetic, additions, multiplications, divisions and `floor`, all of
//! which IEEE 754 and Rust define exactly, so a seed gives the same bits on every machine.

/// Mixes the bits of an integer (the finaliser of SplitMix64).
pub(crate) fn mix(value: u64) -> u64 {
    let mut v = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    v = (v ^ (v >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    v ^ (v >> 31)
}

/// A random number for a point of an integer lattice.
pub(crate) fn hash(seed: u64, x: i64, z: i64) -> u64 {
    mix(mix(seed ^ x as u64) ^ z as u64)
}

/// A number from 0 to 1 out of a random integer.
pub(crate) fn unit(hash: u64) -> f64 {
    (hash >> 11) as f64 / (1_u64 << 53) as f64
}

const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
const GRADIENTS: [(f64, f64); 8] = [
    (1.0, 0.0),
    (D, D),
    (0.0, 1.0),
    (-D, D),
    (-1.0, 0.0),
    (-D, -D),
    (0.0, -1.0),
    (D, -D),
];

/// Smooth noise from -1 to 1 with features about one unit across. It is zero at every point of
/// the integer lattice.
pub(crate) fn gradient(seed: u64, x: f64, z: f64) -> f64 {
    // `floor`, not a cast: a cast rounds towards zero and would mirror the noise at the origin.
    let (west, north) = (x.floor(), z.floor());
    let (ix, iz) = (west as i64, north as i64);
    let (fx, fz) = (x - west, z - north);
    let corner = |dx: i64, dz: i64| {
        let (gx, gz) = GRADIENTS[(hash(seed, ix + dx, iz + dz) >> 61) as usize];
        gx * (fx - dx as f64) + gz * (fz - dz as f64)
    };
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let (u, w) = (fade(fx), fade(fz));
    let north = lerp(corner(0, 0), corner(1, 0), u);
    let south = lerp(corner(0, 1), corner(1, 1), u);
    std::f64::consts::SQRT_2 * lerp(north, south, w)
}

/// The seed and offset of one octave. The offset keeps the lattices of the octaves from lining up.
fn octave(seed: u64, number: u32) -> (u64, f64, f64) {
    let seed = mix(seed ^ u64::from(number));
    let across = mix(seed);
    (seed, 256.0 * unit(across), 256.0 * unit(mix(across)))
}

/// Fractal noise from -1 to 1: each octave has half the size and half the height of the last.
pub(crate) fn fbm(seed: u64, x: f64, z: f64, octaves: u32) -> f64 {
    let (mut sum, mut total) = (0.0, 0.0);
    let (mut height, mut scale) = (1.0, 1.0);
    for number in 0..octaves {
        let (seed, dx, dz) = octave(seed, number);
        sum += height * gradient(seed, x * scale + dx, z * scale + dz);
        total += height;
        height *= 0.5;
        scale *= 2.0;
    }
    sum / total
}

/// Fractal noise from 0 to 1 with sharp crests, for mountains. Detail gathers on the crests and
/// leaves the valleys smooth.
pub(crate) fn ridged(seed: u64, x: f64, z: f64, octaves: u32) -> f64 {
    let (mut sum, mut total) = (0.0, 0.0);
    let (mut height, mut scale, mut weight) = (1.0, 1.0, 1.0);
    for number in 0..octaves {
        let (seed, dx, dz) = octave(seed, number);
        let fold = 1.0 - gradient(seed, x * scale + dx, z * scale + dz).abs();
        let crest = fold * fold * weight;
        sum += height * crest;
        total += height;
        weight = (2.0 * crest).clamp(0.0, 1.0);
        height *= 0.5;
        scale *= 2.0;
    }
    sum / total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_stays_in_range_and_has_no_jumps_on_either_side_of_zero() {
        let step = 0.001;
        for seed in [1, 2, 99] {
            let mut x = -20.0;
            let mut last = gradient(seed, x, 0.37 * x);
            let mut widest = 0.0_f64;
            while x < 20.0 {
                x += step;
                let now = gradient(seed, x, 0.37 * x);
                assert!((now - last).abs() < 0.01, "jump at {x}");
                widest = widest.max(now.abs());
                last = now;
            }
            assert!(widest > 0.3 && widest <= 1.0, "{widest}");
        }
        for k in -500..500 {
            let (x, z) = (f64::from(k) * 0.7, f64::from(k) * -1.3);
            assert!(fbm(5, x, z, 5).abs() <= 1.0);
            assert!((0.0..=1.0).contains(&ridged(5, x, z, 5)));
        }
    }
}
