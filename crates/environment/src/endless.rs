//! The endless world: continents and sea, mountains, hills and airstrips, all from a seed.
//! See `docs/world.md`.

use glam::DVec3;

use crate::config::WorldConfig;
use crate::noise::{fbm, gradient, hash, mix, ridged, unit};
use crate::waves::Waves;
use crate::wind::Wind;
use crate::{Environment, Fluid, Surface, SurfaceKind};

/// Raised whenever a change to the generator changes the world a seed gives.
pub const GENERATOR_VERSION: u32 = 1;
/// Height of the sea everywhere, in metres.
pub const SEA_LEVEL: f64 = 0.0;
/// Side of the squares that may each hold an airstrip, in metres.
const STRIP_CELL: f64 = 3000.0;

/// Where a vehicle starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// Position in metres.
    pub x: f64,
    /// Position in metres.
    pub z: f64,
    /// Heading in radians, to the left of -z.
    pub yaw: f64,
}

/// A level, paved runway.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Airstrip {
    /// Middle of the runway.
    pub x: f64,
    /// Middle of the runway.
    pub z: f64,
    /// Height of the runway.
    pub level: f64,
    /// Which of eight directions it points in: that many eighths of a turn left of -z.
    pub heading: u8,
}

impl Airstrip {
    /// Half the length of a runway, in metres.
    pub const HALF_LENGTH: f64 = 300.0;
    /// Half its width.
    pub const HALF_WIDTH: f64 = 15.0;
    /// Width of the ground around it that is shaped to meet it.
    const SHOULDER: f64 = 120.0;
    /// Beyond this distance from its middle a strip changes nothing.
    const REACH: f64 = Self::HALF_LENGTH + Self::SHOULDER + Self::HALF_WIDTH;

    /// Unit vector along the runway, as (x, z).
    pub fn along(&self) -> (f64, f64) {
        const D: f64 = std::f64::consts::FRAC_1_SQRT_2;
        // Minus the sine and cosine of each eighth of a turn, written out to stay exact.
        [
            (0.0, -1.0),
            (-D, -D),
            (-1.0, 0.0),
            (-D, D),
            (0.0, 1.0),
            (D, D),
            (1.0, 0.0),
            (D, -D),
        ][usize::from(self.heading % 8)]
    }

    /// Heading in radians, to the left of -z.
    pub fn yaw(&self) -> f64 {
        f64::from(self.heading) * std::f64::consts::FRAC_PI_4
    }

    /// Position of a point along the runway from its middle, and to the side of it.
    pub fn local(&self, x: f64, z: f64) -> (f64, f64) {
        let (ax, az) = self.along();
        let (dx, dz) = (x - self.x, z - self.z);
        (dx * ax + dz * az, dz * ax - dx * az)
    }

    /// Distance from the paved rectangle: 0 on it.
    pub fn distance(&self, x: f64, z: f64) -> f64 {
        let (along, across) = self.local(x, z);
        let a = (along.abs() - Self::HALF_LENGTH).max(0.0);
        let b = (across.abs() - Self::HALF_WIDTH).max(0.0);
        (a * a + b * b).sqrt()
    }

    fn near(&self, x: f64, z: f64) -> bool {
        (x - self.x).abs() < Self::REACH && (z - self.z).abs() < Self::REACH
    }
}

/// Seeds of the separate noises the world is made of.
#[derive(Clone, Copy, Debug)]
struct Seeds {
    warp_x: u64,
    warp_z: u64,
    continent: u64,
    mountains: u64,
    ridges: u64,
    hills: u64,
    hilliness: u64,
    bumps: u64,
    pebbles: u64,
    moisture: u64,
    patches: u64,
    strips: u64,
}

impl Seeds {
    fn new(seed: u64) -> Self {
        let stream = |number: u64| mix(seed ^ mix(number));
        Self {
            warp_x: stream(1),
            warp_z: stream(2),
            continent: stream(3),
            mountains: stream(4),
            ridges: stream(5),
            hills: stream(6),
            hilliness: stream(7),
            bumps: stream(8),
            pebbles: stream(9),
            moisture: stream(10),
            patches: stream(11),
            strips: stream(12),
        }
    }
}

/// 0 below `from`, 1 above `to`, and a smooth step between.
pub(crate) fn smoothstep(from: f64, to: f64, value: f64) -> f64 {
    let t = ((value - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A world without edges, the same for a given seed, [`WorldConfig`] and [`GENERATOR_VERSION`].
#[derive(Clone, Copy, Debug)]
pub struct EndlessWorld {
    seed: u64,
    seeds: Seeds,
    config: WorldConfig,
    home: Airstrip,
    wind: Wind,
    waves: Waves,
}

impl EndlessWorld {
    /// The world of `seed` made with the default numbers.
    pub fn new(seed: u64) -> Self {
        Self::from_config(seed, &WorldConfig::default())
    }

    /// Builds the world of `seed` with these numbers. Nothing is stored: every query is computed
    /// afresh. The air is still and the sea calm, whatever `config.conditions` says: apply them
    /// with [`EndlessWorld::with_wind`] and [`EndlessWorld::with_waves`].
    pub fn from_config(seed: u64, config: &WorldConfig) -> Self {
        let seeds = Seeds::new(seed);
        let mut world = Self {
            seed,
            seeds,
            config: *config,
            home: Airstrip {
                x: 0.0,
                z: 0.0,
                level: 0.0,
                heading: 0,
            },
            wind: Wind::CALM,
            waves: Waves::CALM,
        };
        world.home = world.find_home();
        world
    }

    /// The same world with a wind of `speed` m/s, from a direction picked by the seed. It does
    /// not change the shape of the land.
    pub fn with_wind(mut self, speed: f64) -> Self {
        self.wind = Wind::new(self.seed, speed.max(0.0));
        self
    }

    /// The same world with waves of a significant height of `height` metres on its sea, running
    /// the way the wind of the seed blows. It does not change the shape of the land.
    pub fn with_waves(mut self, height: f64) -> Self {
        self.waves = Waves::new(self.seed, height, Wind::direction(self.seed));
        self
    }

    /// The waves of the sea, calm unless [`EndlessWorld::with_waves`] set them.
    pub fn waves(&self) -> &Waves {
        &self.waves
    }

    /// The steady wind, without gusts, in m/s.
    pub fn wind(&self) -> DVec3 {
        self.wind.steady()
    }

    /// The seed the world was built from.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// The airstrip where vehicles start.
    pub fn home(&self) -> Airstrip {
        self.home
    }

    /// At one end of the home airstrip, facing along it.
    pub fn start(&self) -> Start {
        let (ax, az) = self.home.along();
        let back = Airstrip::HALF_LENGTH - 30.0;
        Start {
            x: self.home.x - ax * back,
            z: self.home.z - az * back,
            yaw: self.home.yaw(),
        }
    }

    /// How far inland a place is: positive on land, negative at sea.
    fn continent(&self, x: f64, z: f64) -> f64 {
        let (s, land) = (&self.seeds, &self.config.land);
        // Bending the coordinates turns round blobs into ragged coasts.
        let bend = |seed| land.warp * fbm(seed, x / land.warp_size, z / land.warp_size, 3);
        let wx = x + bend(s.warp_x);
        let wz = z + bend(s.warp_z);
        fbm(s.continent, wx / land.size, wz / land.size, 4) + land.share_bias
    }

    /// From 0 in the lowlands to 1 among the mountains.
    fn mountains(&self, x: f64, z: f64, continent: f64) -> f64 {
        let ranges = &self.config.mountains;
        let region = fbm(
            self.seeds.mountains,
            x / ranges.region,
            z / ranges.region,
            3,
        );
        smoothstep(ranges.from, ranges.to, region) * smoothstep(0.03, 0.2, continent)
    }

    /// The shape of the land before bumps and airstrips.
    fn land(&self, x: f64, z: f64, continent: f64) -> f64 {
        let s = &self.seeds;
        let WorldConfig {
            land,
            mountains: ranges,
            hills: heights,
            ..
        } = &self.config;
        // Gentle plains above the shore, a steeper seabed below it.
        let base = if continent >= 0.0 {
            land.shore + land.plains * smoothstep(0.0, 0.5, continent)
        } else {
            (land.shore + land.sea_slope * continent).max(-land.sea_depth)
        };
        let mountains = self.mountains(x, z, continent);
        let peaks = if mountains > 0.0 {
            mountains * ranges.height * ridged(s.ridges, x / ranges.size, z / ranges.size, 5)
        } else {
            0.0
        };
        let region = fbm(s.hilliness, x / heights.region, z / heights.region, 2);
        let hilliness = heights.least + (1.0 - heights.least) * smoothstep(-0.15, 0.2, region);
        let inland = smoothstep(-0.03, 0.08, continent);
        let hills = inland
            * hilliness
            * heights.height
            * fbm(s.hills, x / heights.size, z / heights.size, 4);
        base + peaks + hills
    }

    /// Small unevenness that keeps the suspension busy.
    fn bumps(&self, x: f64, z: f64, continent: f64) -> f64 {
        let (s, bumps) = (&self.seeds, &self.config.bumps);
        let inland = smoothstep(-0.03, 0.08, continent);
        inland
            * (bumps.height * gradient(s.bumps, x / bumps.size, z / bumps.size)
                + bumps.pebble_height
                    * gradient(s.pebbles, x / bumps.pebble_size, z / bumps.pebble_size))
    }

    /// An airstrip of dry, level ground near the origin, found by searching outwards. A world with
    /// none makes do with the nearest place in the lowlands, or else on any land; a world without
    /// land has its airstrip on an island of its own at the origin.
    fn find_home(&self) -> Airstrip {
        const SPACING: f64 = 250.0;
        let strip = |x: f64, z: f64| Airstrip {
            x,
            z,
            level: self.land(x, z, self.continent(x, z)).max(2.5),
            heading: (mix(self.seeds.strips) % 8) as u8,
        };
        // Nearest first: a place in the lowlands, and one anywhere on land.
        let (mut lowland, mut land) = (None, None);
        for ring in 0_i32..200 {
            for i in -ring..=ring {
                for j in -ring..=ring {
                    if i.abs().max(j.abs()) != ring {
                        continue;
                    }
                    let (x, z) = (f64::from(i) * SPACING, f64::from(j) * SPACING);
                    let continent = self.continent(x, z);
                    if continent <= 0.0 {
                        continue;
                    }
                    let level = self.mountains(x, z, continent) < 0.02;
                    if level && continent > 0.1 {
                        return strip(x, z);
                    }
                    if level && continent > 0.03 {
                        lowland.get_or_insert((x, z));
                    }
                    land.get_or_insert((x, z));
                }
            }
        }
        let (x, z) = lowland.or(land).unwrap_or((0.0, 0.0));
        strip(x, z)
    }

    /// The airstrip that shapes the ground at (x, z), if any.
    pub fn airstrip_near(&self, x: f64, z: f64) -> Option<Airstrip> {
        if self.home.near(x, z) {
            return Some(self.home);
        }
        let cell = |v: f64| (v / STRIP_CELL).floor() as i64;
        self.strip_in_cell(cell(x), cell(z))
            .filter(|strip| strip.near(x, z))
    }

    /// Every airstrip that shapes some of the ground from (west, north) to (east, south).
    pub fn airstrips_within(&self, west: f64, north: f64, east: f64, south: f64) -> Vec<Airstrip> {
        let reach = Airstrip::REACH;
        let touches = |strip: &Airstrip| {
            strip.x + reach > west
                && strip.x - reach < east
                && strip.z + reach > north
                && strip.z - reach < south
        };
        let cell = |v: f64| (v / STRIP_CELL).floor() as i64;
        let mut strips: Vec<Airstrip> = Some(self.home).into_iter().collect();
        // A strip is kept inside its own cell, so only the cells within reach can hold one.
        for cx in cell(west - reach)..=cell(east + reach) {
            for cz in cell(north - reach)..=cell(south + reach) {
                strips.extend(self.strip_in_cell(cx, cz));
            }
        }
        strips.retain(touches);
        strips
    }

    /// The airstrip of a square of side [`STRIP_CELL`], if it has one.
    fn strip_in_cell(&self, cx: i64, cz: i64) -> Option<Airstrip> {
        let chance = hash(self.seeds.strips, cx, cz);
        let one_in = u64::from(self.config.airstrips.one_in);
        if one_in == 0 || !chance.is_multiple_of(one_in) {
            return None;
        }
        // Kept well inside its cell, so that no other cell has to be looked at.
        let (across, down) = (mix(chance), mix(mix(chance)));
        let mut strip = Airstrip {
            x: (cx as f64 + 0.3 + 0.4 * unit(across)) * STRIP_CELL,
            z: (cz as f64 + 0.3 + 0.4 * unit(down)) * STRIP_CELL,
            level: 0.0,
            heading: (chance >> 32) as u8 % 8,
        };
        let home = (strip.x - self.home.x, strip.z - self.home.z);
        if home.0 * home.0 + home.1 * home.1 < 1500.0 * 1500.0 {
            return None;
        }
        let continent = self.continent(strip.x, strip.z);
        if continent < 0.08 || self.mountains(strip.x, strip.z, continent) > 0.05 {
            return None;
        }
        strip.level = self.land(strip.x, strip.z, continent).max(2.5);
        Some(strip)
    }

    /// What the ground is made of, given its height and steepness (rise over run) there.
    pub(crate) fn classify(&self, x: f64, z: f64, height: f64, slope: f64) -> Surface {
        let (s, ground) = (&self.seeds, &self.config.ground);
        let kind = if self
            .airstrip_near(x, z)
            .is_some_and(|strip| strip.distance(x, z) == 0.0)
        {
            SurfaceKind::Asphalt
        } else if height < ground.sand_below {
            SurfaceKind::Sand
        } else if slope > ground.rock_slope {
            SurfaceKind::Rock
        } else if height + ground.snow_edge * gradient(s.patches, x / 70.0, z / 70.0)
            > ground.snow_above
        {
            SurfaceKind::Snow
        } else if slope > ground.gravel_slope {
            SurfaceKind::Gravel
        } else if fbm(s.moisture, x / 2500.0, z / 2500.0, 3) < ground.dry_below {
            SurfaceKind::Sand
        } else if fbm(s.patches, x / 180.0, z / 180.0, 2) > ground.gravel_over {
            SurfaceKind::Gravel
        } else {
            SurfaceKind::Grass
        };
        Surface {
            friction: self.config.friction.of(kind),
            kind,
        }
    }
}

impl Environment for EndlessWorld {
    fn height(&self, x: f64, z: f64) -> f64 {
        let continent = self.continent(x, z);
        let natural = self.land(x, z, continent) + self.bumps(x, z, continent);
        match self.airstrip_near(x, z) {
            Some(strip) => {
                let shaped = 1.0 - smoothstep(0.0, Airstrip::SHOULDER, strip.distance(x, z));
                natural + (strip.level - natural) * shaped
            }
            None => natural,
        }
    }

    fn surface(&self, x: f64, z: f64) -> Surface {
        let across = self.height(x + 1.0, z) - self.height(x - 1.0, z);
        let down = self.height(x, z + 1.0) - self.height(x, z - 1.0);
        let slope = (across * across + down * down).sqrt() / 2.0;
        self.classify(x, z, self.height(x, z), slope)
    }

    fn water_level(&self, x: f64, z: f64, time: f64) -> Option<f64> {
        let level = SEA_LEVEL + self.waves.height(x, z, time);
        (self.height(x, z) < level).then_some(level)
    }

    fn highest_water(&self) -> f64 {
        SEA_LEVEL + self.waves.highest()
    }

    fn fluid(&self, point: DVec3, time: f64) -> Fluid {
        // Most questions are asked high in the air: they are answered without reading the waves
        // or the ground.
        if point.y < self.highest_water()
            && let Some(level) = self.water_level(point.x, point.z, time)
            && point.y < level
        {
            let depth = point - DVec3::Y * SEA_LEVEL;
            return Fluid::water(self.waves.velocity(depth, time));
        }
        Fluid::air(self.wind.at(point, time))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Points far apart, on both sides of zero.
    const PLACES: [(f64, f64); 6] = [
        (700.0, 700.0),
        (1234.5, -987.25),
        (-4000.0, 2500.0),
        (-15_000.5, -22_000.5),
        (31_000.0, 17.0),
        (-1500.25, -1.5),
    ];

    #[test]
    fn a_seed_always_gives_the_same_world() {
        let heights = |seed| {
            let world = EndlessWorld::new(seed);
            PLACES.map(|(x, z)| world.height(x, z))
        };
        assert_eq!(heights(42), heights(42));
        assert_ne!(heights(42), heights(43));
    }

    /// Fails when the generator changes: raise [`GENERATOR_VERSION`] and pin the new values.
    #[test]
    fn the_world_of_a_seed_is_pinned() {
        let world = EndlessWorld::new(42);
        let heights = PLACES.map(|(x, z)| world.height(x, z));
        println!("version {GENERATOR_VERSION}: {heights:?}");
        assert_eq!(GENERATOR_VERSION, 1);
        assert_eq!(heights, PINNED);
    }

    const PINNED: [f64; 6] = [
        119.61464070001625,
        66.4320099824735,
        -12.158905974163348,
        -8.658757038150727,
        2.9240143581917137,
        3.929345511291568,
    ];

    #[test]
    fn the_ground_has_no_jumps() {
        let world = EndlessWorld::new(7);
        let home = world.home();
        // Long lines through the origin, through the home airstrip and far into the negative.
        for (from, towards) in [
            ((-3000.0, 0.0), (1.0, 0.0)),
            ((0.0, -3000.0), (0.0, 1.0)),
            ((home.x - 700.0, home.z - 700.0), (0.7, 0.7)),
            ((-20_000.0, -9000.0), (0.8, -0.6)),
        ] {
            let at = |k: i32| {
                let d = f64::from(k) * 0.25;
                world.height(from.0 + towards.0 * d, from.1 + towards.1 * d)
            };
            let steepest = (0..24_000)
                .map(|k| (at(k + 1) - at(k)).abs() / 0.25)
                .fold(0.0, f64::max);
            assert!(steepest < 4.0, "a step in the ground: {steepest}");
        }
    }

    #[test]
    fn a_car_starts_on_a_level_dry_runway() {
        for seed in [1, 2, 3, 42, 1000] {
            let world = EndlessWorld::new(seed);
            let start = world.start();
            let home = world.home();
            let (ax, az) = home.along();
            for d in [0.0, 100.0, 270.0, 400.0, 540.0] {
                let (x, z) = (start.x + ax * d, start.z + az * d);
                assert_eq!(
                    world.surface(x, z).kind,
                    SurfaceKind::Asphalt,
                    "seed {seed}"
                );
                assert_eq!(world.height(x, z), home.level, "seed {seed}");
            }
            assert!(home.level > SEA_LEVEL + 1.0, "seed {seed}");
            // The heading of the start is that of the runway.
            assert!((-start.yaw.sin() - ax).abs() < 1e-12);
            assert!((-start.yaw.cos() - az).abs() < 1e-12);
        }
    }

    #[test]
    fn a_world_without_lowlands_or_land_still_has_a_runway() {
        let mut config = WorldConfig::default();
        // Mountains everywhere, then small islands only, then no land at all.
        (config.mountains.from, config.mountains.to) = (-2.0, -1.0);
        let high = EndlessWorld::from_config(3, &config);
        config = WorldConfig::default();
        config.land.share_bias = -0.35;
        let islands = EndlessWorld::from_config(3, &config);
        config.land.share_bias = -1.0;
        let sea = EndlessWorld::from_config(3, &config);
        for world in [high, islands, sea] {
            let (start, home) = (world.start(), world.home());
            assert!(home.level > SEA_LEVEL + 1.0, "{home:?}");
            assert_eq!(world.height(start.x, start.z), home.level);
        }
        for world in [high, islands] {
            let home = world.home();
            assert!(world.continent(home.x, home.z) > 0.0, "{home:?}");
        }
        assert_eq!((sea.home().x, sea.home().z), (0.0, 0.0));
    }

    #[test]
    fn the_numbers_of_a_file_are_those_used() {
        let mut config = WorldConfig::default();
        config.airstrips.one_in = 0;
        config.ground.sand_below = 5000.0;
        config.friction.sand = 0.4;
        let world = EndlessWorld::from_config(42, &config);
        let far = 30_000.0;
        assert_eq!(world.airstrips_within(-far, -far, far, far), [world.home()]);
        let usual = EndlessWorld::new(42);
        for (x, z) in PLACES {
            assert_eq!(world.height(x, z), usual.height(x, z));
            let ground = world.surface(x, z);
            assert_eq!((ground.kind, ground.friction), (SurfaceKind::Sand, 0.4));
        }
        config.mountains.height = 0.0;
        let flat = EndlessWorld::from_config(42, &config);
        let highest = |world: &EndlessWorld| {
            (0..4000).fold(f64::MIN, |top, k| {
                let (x, z) = (f64::from(k % 64) * 300.0, f64::from(k / 64) * 300.0);
                top.max(world.height(x, z))
            })
        };
        assert!(highest(&flat) < 100.0 && highest(&world) > 150.0);
    }

    #[test]
    fn the_world_has_seas_lowlands_and_mountains() {
        let world = EndlessWorld::new(42);
        let (mut sea, mut highest, mut kinds) = (0, 0.0_f64, Vec::new());
        let side = 80;
        for i in 0..side {
            for j in 0..side {
                let (x, z) = (
                    f64::from(i - side / 2) * 300.0,
                    f64::from(j - side / 2) * 300.0,
                );
                let height = world.height(x, z);
                sea += i32::from(height < SEA_LEVEL);
                highest = highest.max(height);
                let kind = world.surface(x, z).kind;
                if !kinds.contains(&kind) {
                    kinds.push(kind);
                }
            }
        }
        let share = f64::from(sea) / f64::from(side * side);
        println!(
            "sea {:.0} %, highest {highest:.0} m, {kinds:?}",
            share * 100.0
        );
        assert!((0.12..0.6).contains(&share), "{share}");
        assert!(highest > 150.0, "{highest}");
        for kind in [
            SurfaceKind::Grass,
            SurfaceKind::Sand,
            SurfaceKind::Gravel,
            SurfaceKind::Rock,
        ] {
            assert!(kinds.contains(&kind), "no {kind:?}");
        }
    }

    #[test]
    fn there_are_airstrips_away_from_home() {
        let world = EndlessWorld::new(42);
        let mut found = Vec::new();
        for i in -300..300 {
            for j in -300..300 {
                let (x, z) = (f64::from(i) * 50.0, f64::from(j) * 50.0);
                if let Some(strip) = world.airstrip_near(x, z)
                    && !found.contains(&strip)
                {
                    found.push(strip);
                }
            }
        }
        assert!(found.len() > 3, "{}", found.len());
        for strip in &found {
            assert_eq!(world.height(strip.x, strip.z), strip.level);
        }
        // Asked for by area, a strip is found from any square that holds a piece of it, even
        // one whose middle is too far from the strip for `airstrip_near`.
        for strip in found {
            let (ax, az) = strip.along();
            let end = (
                strip.x + ax * (Airstrip::HALF_LENGTH - 5.0),
                strip.z + az * (Airstrip::HALF_LENGTH - 5.0),
            );
            for side in [128.0, 512.0, 2048.0] {
                let corner = |v: f64| (v / side).floor() * side;
                let (west, north) = (corner(end.0), corner(end.1));
                let strips = world.airstrips_within(west, north, west + side, north + side);
                assert!(strips.contains(&strip), "missed from a square of {side} m");
            }
        }
    }
}
