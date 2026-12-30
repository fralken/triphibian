//! Flat ground with patches of other surfaces and solid obstacles, described in a file.

use std::ops::RangeInclusive;

use glam::DVec3;
use serde::Deserialize;

use crate::config::{FrictionConfig, Kind, WorldError};
use crate::{Environment, Fluid, Start, Surface, SurfaceKind};

/// Patches lie within these, along x and along z, in metres. It is the part of the ground that is
/// drawn in detail.
pub const PATCHED: [RangeInclusive<f64>; 2] = [-255.0..=255.0, -335.0..=175.0];

/// Obstacles and the start lie within this distance of the origin along x and z, in metres.
const FARTHEST: f64 = 2500.0;
/// The most obstacles in a world, with every one of a row counted.
const MOST: u32 = 2000;
/// The most of them that move. All in motion at once they take the simulation about a millisecond a
/// step.
const MOST_MOVING: u32 = 200;
/// What one that moves can weigh, in kg.
const MASSES: RangeInclusive<f64> = 0.1..=50_000.0;
/// The longest that one that moves can be, in metres: it takes the ground under it along.
const LONGEST_MOVING: f64 = 20.0;

/// The description of a flat world. Every key is optional. See `assets/worlds/proving.toml`.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatConfig {
    /// What the ground is made of outside the patches.
    pub base: SurfaceKind,
    /// Where it is made of something else. The first that holds a point wins.
    pub patches: Vec<Patch>,
    /// Where vehicles start.
    pub start: StartConfig,
    /// Grip of each material.
    pub friction: FrictionConfig,
    /// Solid things. Those with a mass move.
    pub obstacles: Vec<ObstacleConfig>,
}

impl Default for FlatConfig {
    fn default() -> Self {
        Self {
            base: SurfaceKind::Grass,
            patches: Vec::new(),
            start: StartConfig::default(),
            friction: FrictionConfig::default(),
            obstacles: Vec::new(),
        }
    }
}

/// A rectangle of ground with a surface of its own.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Patch {
    /// What it is made of.
    pub surface: SurfaceKind,
    /// From where to where along x, in metres.
    pub x: [f64; 2],
    /// From where to where along z, in metres.
    pub z: [f64; 2],
}

impl Patch {
    fn holds(&self, x: f64, z: f64) -> bool {
        (self.x[0]..self.x[1]).contains(&x) && (self.z[0]..self.z[1]).contains(&z)
    }
}

/// Where vehicles start in a flat world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StartConfig {
    /// Position in metres.
    pub x: f64,
    /// Position in metres.
    pub z: f64,
    /// Heading of the compass in degrees: 0 is north, towards -z, and 90 east, towards x.
    pub heading: f64,
}

/// A solid thing, or a row of equal ones.
#[derive(Clone, Debug, PartialEq)]
pub struct ObstacleConfig {
    /// What the look of the world calls it to give it a colour. Several may have the same name.
    pub name: String,
    /// The middle of its base, or of the foot of a ramp, in metres.
    pub at: DVec3,
    /// Heading of the compass in degrees that its side towards -z has once it is turned. A ramp rises
    /// that way.
    pub heading: f64,
    /// What it is made of.
    pub surface: SurfaceKind,
    /// Its friction, if it is not that of its material.
    pub friction: Option<f64>,
    /// How many there are.
    pub count: u32,
    /// From each to the next, in metres.
    pub step: DVec3,
    /// Its mass in kg. It moves when something hits it; with 0 it is fixed.
    pub mass: f64,
    /// Its shape.
    pub shape: ObstacleShape,
}

/// The shape of an obstacle, which a file gives as its `kind`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ObstacleShape {
    /// A block standing on its base.
    Box {
        /// Size along x, y and z before it is turned, in metres.
        size: [f64; 3],
    },
    /// A round block standing on its base, such as a barrel.
    Cylinder {
        /// In metres.
        radius: f64,
        /// In metres.
        height: f64,
    },
    /// A cone standing on its base.
    Cone {
        /// Of the base, in metres.
        radius: f64,
        /// In metres.
        height: f64,
    },
    /// A ball lying on the ground.
    Ball {
        /// In metres.
        radius: f64,
    },
    /// A slab that rises from the ground.
    Ramp {
        /// Length along the slope, in metres.
        length: f64,
        /// Width in metres.
        width: f64,
        /// Slope in degrees.
        angle: f64,
    },
}

/// A flat world as it is written, with the obstacles still to be read: one at a time, so that what
/// is wrong with one can be said with its number.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    /// Has been read already: it is what brought here.
    #[serde(rename = "kind")]
    _kind: Kind,
    #[serde(default = "grass")]
    base: SurfaceKind,
    #[serde(default)]
    patches: Vec<Patch>,
    #[serde(default)]
    start: StartConfig,
    #[serde(default)]
    friction: FrictionConfig,
    #[serde(default)]
    obstacles: Vec<toml::Table>,
}

fn grass() -> SurfaceKind {
    SurfaceKind::Grass
}

/// What every obstacle has, whatever its shape.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Common {
    name: String,
    at: [f64; 3],
    #[serde(default)]
    heading: f64,
    surface: SurfaceKind,
    friction: Option<f64>,
    #[serde(default = "one")]
    count: u32,
    #[serde(default)]
    step: [f64; 3],
    #[serde(default)]
    mass: f64,
}

fn one() -> u32 {
    1
}

const COMMON: [&str; 8] = [
    "name", "at", "heading", "surface", "friction", "count", "step", "mass",
];

impl ObstacleConfig {
    fn read(table: toml::Table) -> Result<Self, String> {
        let (common, shape): (toml::Table, toml::Table) = table
            .into_iter()
            .partition(|(key, _)| COMMON.contains(&key.as_str()));
        let said = |error: toml::de::Error| error.message().to_owned();
        let common: Common = toml::Value::Table(common).try_into().map_err(said)?;
        let shape = toml::Value::Table(shape).try_into().map_err(said)?;
        Ok(Self {
            name: common.name,
            at: DVec3::from_array(common.at),
            heading: common.heading,
            surface: common.surface,
            friction: common.friction,
            count: common.count,
            step: DVec3::from_array(common.step),
            mass: common.mass,
            shape,
        })
    }

    fn check(&self) -> Result<(), &'static str> {
        let long = |v: &f64| (0.01..=1000.0).contains(v);
        let (lengths, slope) = match self.shape {
            ObstacleShape::Box { size } => (size.to_vec(), None),
            ObstacleShape::Cylinder { radius, height } | ObstacleShape::Cone { radius, height } => {
                (vec![radius, height], None)
            }
            ObstacleShape::Ball { radius } => (vec![radius], None),
            ObstacleShape::Ramp {
                length,
                width,
                angle,
            } => (vec![length, width], Some(angle)),
        };
        let fixed = self.mass == 0.0;
        let last = self.at + self.step * f64::from(self.count.saturating_sub(1));
        let near = |p: DVec3| p.is_finite() && p.abs().max_element() <= FARTHEST;
        let rules = [
            (
                lengths.iter().all(long),
                "its lengths must be from 0.01 to 1000 m",
            ),
            (
                slope.is_none_or(|angle| (1.0..=60.0).contains(&angle)),
                "angle must be from 1 to 60 degrees",
            ),
            (
                (1..=MOST).contains(&self.count),
                "count must be from 1 to 2000",
            ),
            (
                self.count == 1 || self.step != DVec3::ZERO,
                "with a count it needs a step",
            ),
            (
                near(self.at) && near(last),
                "at, and the last of a row, must be within 2500 m of the origin",
            ),
            (self.heading.is_finite(), "heading must be finite"),
            (
                self.friction.is_none_or(|v| (0.05..=1.5).contains(&v)),
                "friction must be from 0.05 to 1.5",
            ),
            (
                fixed || MASSES.contains(&self.mass),
                "mass must be from 0.1 to 50000 kg, or 0 for what does not move",
            ),
            (
                fixed || slope.is_none(),
                "a ramp cannot move: it can have no mass",
            ),
            (
                fixed || lengths.iter().all(|v| *v <= LONGEST_MOVING),
                "with a mass, its lengths can be 20 m at most",
            ),
            (
                fixed || self.at.y.min(last.y) >= 0.0,
                "with a mass, it cannot be sunk in the ground",
            ),
        ];
        rules
            .into_iter()
            .find(|(holds, _)| !holds)
            .map_or(Ok(()), |(_, what)| Err(what))
    }
}

impl FlatConfig {
    /// Reads and checks the file of a flat world.
    pub fn from_toml(text: &str) -> Result<Self, WorldError> {
        let file: File = toml::from_str(text).map_err(WorldError::Parse)?;
        let obstacles = file
            .obstacles
            .into_iter()
            .enumerate()
            .map(|(i, table)| {
                let name = table.get("name").and_then(|v| v.as_str()).unwrap_or("?");
                let which = format!("obstacle {} ({name})", i + 1);
                ObstacleConfig::read(table)
                    .map_err(|what| WorldError::Invalid(format!("{which}: {what}")))
            })
            .collect::<Result<_, _>>()?;
        let config = Self {
            base: file.base,
            patches: file.patches,
            start: file.start,
            friction: file.friction,
            obstacles,
        };
        config.check()?;
        Ok(config)
    }

    /// Refuses what cannot be driven on or drawn.
    fn check(&self) -> Result<(), WorldError> {
        let refuse = |what: String| Err(WorldError::Invalid(what));
        let ground = |kind| match kind {
            SurfaceKind::Asphalt
            | SurfaceKind::Grass
            | SurfaceKind::Gravel
            | SurfaceKind::Sand
            | SurfaceKind::Rock
            | SurfaceKind::Snow => true,
            SurfaceKind::Ice | SurfaceKind::Metal | SurfaceKind::Wood | SurfaceKind::Rubber => {
                false
            }
        };
        if !ground(self.base) {
            return refuse("base must be asphalt, grass, gravel, sand, rock or snow".into());
        }
        for (i, patch) in self.patches.iter().enumerate() {
            let which = format!("patch {}", i + 1);
            if !ground(patch.surface) {
                return refuse(format!(
                    "{which}: surface must be asphalt, grass, gravel, sand, rock or snow"
                ));
            }
            for (key, [from, to], range) in
                [("x", patch.x, &PATCHED[0]), ("z", patch.z, &PATCHED[1])]
            {
                if !(range.contains(&from) && range.contains(&to) && from < to) {
                    return refuse(format!(
                        "{which}: {key} must go up, and stay from {} to {} m",
                        range.start(),
                        range.end()
                    ));
                }
            }
        }
        let StartConfig { x, z, heading } = self.start;
        if !(x.abs() <= FARTHEST && z.abs() <= FARTHEST && heading.is_finite()) {
            return refuse("start must be within 2500 m of the origin, its heading finite".into());
        }
        if !self.friction.holds() {
            return refuse("every friction must be from 0.05 to 1.5".into());
        }
        for (i, obstacle) in self.obstacles.iter().enumerate() {
            if let Err(what) = obstacle.check() {
                return refuse(format!("obstacle {} ({}): {what}", i + 1, obstacle.name));
            }
        }
        let all: u32 = self.obstacles.iter().map(|o| o.count).sum();
        if all > MOST {
            return refuse(format!(
                "{all} obstacles, more than the {MOST} there may be"
            ));
        }
        let moving = self.obstacles.iter().filter(|o| o.mass > 0.0);
        let moving: u32 = moving.map(|o| o.count).sum();
        if moving > MOST_MOVING {
            return refuse(format!(
                "{moving} obstacles with a mass, more than the {MOST_MOVING} that may move"
            ));
        }
        Ok(())
    }
}

/// Level ground at height zero as a [`FlatConfig`] describes it, with still air and no water.
///
/// The obstacles are not part of the ground: whoever simulates the world adds them.
#[derive(Clone, Debug, Default)]
pub struct FlatWorld {
    config: FlatConfig,
}

impl FlatWorld {
    /// The world of this description.
    pub fn new(config: FlatConfig) -> Self {
        Self { config }
    }

    /// What it was made from.
    pub fn config(&self) -> &FlatConfig {
        &self.config
    }

    /// Where vehicles start.
    pub fn start(&self) -> Start {
        let StartConfig { x, z, heading } = self.config.start;
        Start {
            x,
            z,
            yaw: -heading.to_radians(),
        }
    }

    /// The surface of an obstacle.
    pub fn surface_of(&self, obstacle: &ObstacleConfig) -> Surface {
        Surface {
            friction: obstacle
                .friction
                .unwrap_or_else(|| self.config.friction.of(obstacle.surface)),
            kind: obstacle.surface,
        }
    }
}

impl Environment for FlatWorld {
    fn height(&self, _x: f64, _z: f64) -> f64 {
        0.0
    }

    fn surface(&self, x: f64, z: f64) -> Surface {
        let patch = self.config.patches.iter().find(|p| p.holds(x, z));
        let kind = patch.map_or(self.config.base, |p| p.surface);
        Surface {
            friction: self.config.friction.of(kind),
            kind,
        }
    }

    fn water_level(&self, _x: f64, _z: f64, _time: f64) -> Option<f64> {
        None
    }

    fn highest_water(&self) -> f64 {
        f64::NEG_INFINITY
    }

    fn fluid(&self, _point: DVec3, _time: f64) -> Fluid {
        Fluid::STILL_AIR
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROVING: &str = include_str!("../../../assets/worlds/proving.toml");

    #[test]
    fn the_first_patch_that_holds_a_point_wins() {
        let text = "
            kind = \"flat\"
            base = \"snow\"
            [[patches]]
            surface = \"sand\"
            x = [0.0, 10.0]
            z = [0.0, 10.0]
            [[patches]]
            surface = \"asphalt\"
            x = [-20.0, 20.0]
            z = [-20.0, 20.0]
            [friction]
            sand = 0.4";
        let world = FlatWorld::new(FlatConfig::from_toml(text).expect("valid"));
        let at = |x, z| world.surface(x, z);
        assert_eq!(at(5.0, 5.0).kind, SurfaceKind::Sand);
        assert_eq!(at(5.0, 5.0).friction, 0.4);
        assert_eq!(at(-5.0, 5.0).kind, SurfaceKind::Asphalt);
        assert_eq!(at(50.0, 5.0).kind, SurfaceKind::Snow);
    }

    #[test]
    fn headings_are_those_of_the_compass() {
        let text = "kind = \"flat\"\n[start]\nheading = 90.0";
        let start = FlatWorld::new(FlatConfig::from_toml(text).expect("valid")).start();
        let ahead = glam::DQuat::from_rotation_y(start.yaw) * DVec3::NEG_Z;
        assert!(ahead.abs_diff_eq(DVec3::X, 1e-12), "east: {ahead}");
    }

    #[test]
    fn a_file_needs_to_say_only_that_the_world_is_flat() {
        let read = FlatConfig::from_toml("kind = \"flat\"").expect("valid");
        assert_eq!(read, FlatConfig::default());
    }

    #[test]
    fn a_mistake_is_refused_and_named() {
        for (from, to, named) in [
            ("base = \"grass\"", "base = \"lava\"", "lava"),
            ("base = \"grass\"", "base = \"metal\"", "base"),
            ("base = \"grass\"", "bass = \"grass\"", "bass"),
            ("x = [14.0, 32.0]", "x = [32.0, 14.0]", "patch 1: x"),
            ("z = [-200.0, 40.0]", "z = [-500.0, 40.0]", "patch 3: z"),
            (
                "angle = 11.459155902616466",
                "angle = 80.0",
                "obstacle 1 (ramp): angle",
            ),
            ("width = 6.0", "widht = 6.0", "widht"),
            (
                "width = 6.0",
                "width = 0.0",
                "obstacle 1 (ramp): its lengths",
            ),
            ("kind = \"ramp\"", "kind = \"tree\"", "tree"),
            ("count = 8", "count = 0", "obstacle 2 (pylon): count"),
            ("count = 8", "count = 2001", "obstacle 2 (pylon): count"),
            (
                "step = [0.0, 0.0, -12.0]",
                "",
                "obstacle 2 (pylon): with a count",
            ),
            (
                "step = [0.0, 0.0, -12.0]",
                "step = [0.0, 0.0, -900.0]",
                "obstacle 2 (pylon): at",
            ),
            (
                "friction = 0.6",
                "friction = nan",
                "obstacle 4 (crate): friction",
            ),
            ("heading = 0.0", "heading = inf", "start"),
            (
                "width = 6.0",
                "width = 6.0\nmass = 5.0",
                "obstacle 1 (ramp): a ramp cannot move",
            ),
            ("count = 8", "mass = -1.0", "obstacle 2 (pylon): mass"),
            ("count = 8", "mass = 0.05", "obstacle 2 (pylon): mass"),
            ("count = 8", "mass = nan", "obstacle 2 (pylon): mass"),
            (
                "count = 6",
                "count = 6\nmass = 5.0",
                "obstacle 3 (bump): with a mass, it cannot be sunk",
            ),
            (
                "size = [40.0, 1.5, 1.0]",
                "size = [40.0, 1.5, 1.0]\nmass = 9000.0",
                "obstacle 7 (wall): with a mass, its lengths",
            ),
            (
                "count = 8",
                "count = 201\nmass = 5.0",
                "201 obstacles with a mass",
            ),
        ] {
            assert!(PROVING.contains(from), "{from}");
            let text = PROVING.replacen(from, to, 1);
            let said = FlatConfig::from_toml(&text).expect_err(to).to_string();
            assert!(said.contains(named), "{to}: {said}");
        }
    }

    #[test]
    fn obstacles_have_many_shapes_and_those_with_a_mass_move() {
        let text = "
            kind = \"flat\"
            [[obstacles]]
            name = \"barrel\"
            kind = \"cylinder\"
            radius = 0.29
            height = 0.88
            at = [0.0, 0.0, 0.0]
            surface = \"metal\"
            mass = 20.0
            [[obstacles]]
            name = \"cone\"
            kind = \"cone\"
            radius = 0.2
            height = 0.7
            at = [2.0, 0.0, 0.0]
            surface = \"rubber\"
            mass = 3.0
            [[obstacles]]
            name = \"ball\"
            kind = \"ball\"
            radius = 0.6
            at = [4.0, 0.0, 0.0]
            surface = \"wood\"";
        let read = FlatConfig::from_toml(text).expect("valid").obstacles;
        let shapes: Vec<_> = read.iter().map(|o| (o.shape, o.mass)).collect();
        assert_eq!(
            shapes,
            [
                (
                    ObstacleShape::Cylinder {
                        radius: 0.29,
                        height: 0.88
                    },
                    20.0
                ),
                (
                    ObstacleShape::Cone {
                        radius: 0.2,
                        height: 0.7
                    },
                    3.0
                ),
                (ObstacleShape::Ball { radius: 0.6 }, 0.0),
            ]
        );
        for wrong in ["", "height = 0.7\nangle = 5.0"] {
            let text = text.replacen("height = 0.7", wrong, 1);
            assert!(FlatConfig::from_toml(&text).is_err(), "{wrong:?}");
        }
    }
}
