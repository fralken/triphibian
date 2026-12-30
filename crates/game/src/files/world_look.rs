//! How a world is drawn, read from a file beside the one it is generated from: the colours of the
//! ground and of the sea, and the hour of the start. See `docs/assets.md`.

use std::collections::BTreeMap;
use std::fmt;

use bevy::prelude::*;
use serde::Deserialize;
#[cfg(test)]
use serde::Serialize;
use triphibian_sim::{SEA_LEVEL, SurfaceKind};

/// The look of the world shipped with the simulator, which is also the default of every key.
pub const ENDLESS: &str = include_str!("../../../../assets/worlds/endless.look.toml");

/// Sand lower than this, in metres from the level of the sea, has the colour of the sea bed.
const WET: f64 = -0.3;

/// Two colours in sRGB: the ground goes from one to the other from place to place.
pub type Pair = [[f32; 3]; 2];

/// Obstacles whose colour is not said.
pub const CONCRETE: [f32; 3] = [0.55, 0.54, 0.5];

/// The colours of a world. Every key is optional.
#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(Serialize))]
#[serde(default, deny_unknown_fields)]
pub struct WorldLook {
    /// Hour at the start, since midnight.
    pub hour: f32,
    pub ground: GroundLook,
    pub sea: SeaLook,
    /// The colour in sRGB of the obstacles of each name, in a flat world.
    pub obstacles: BTreeMap<String, [f32; 3]>,
}

impl Default for WorldLook {
    fn default() -> Self {
        Self {
            hour: 10.0,
            ground: GroundLook::default(),
            sea: SeaLook::default(),
            obstacles: BTreeMap::new(),
        }
    }
}

/// The colours of each material.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(Serialize))]
#[serde(default, deny_unknown_fields)]
pub struct GroundLook {
    pub asphalt: Pair,
    pub grass: Pair,
    pub gravel: Pair,
    pub sand: Pair,
    pub rock: Pair,
    pub snow: Pair,
    /// Sand under the sea.
    pub sea_bed: Pair,
}

impl Default for GroundLook {
    fn default() -> Self {
        Self {
            asphalt: [[0.33, 0.34, 0.36], [0.30, 0.31, 0.33]],
            grass: [[0.33, 0.50, 0.19], [0.50, 0.57, 0.25]],
            gravel: [[0.58, 0.53, 0.45], [0.50, 0.45, 0.38]],
            sand: [[0.86, 0.75, 0.52], [0.78, 0.66, 0.44]],
            rock: [[0.50, 0.47, 0.44], [0.39, 0.38, 0.37]],
            snow: [[0.97, 0.98, 1.0], [0.89, 0.92, 0.97]],
            sea_bed: [[0.52, 0.49, 0.36], [0.42, 0.42, 0.33]],
        }
    }
}

/// The colours of the sea.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[cfg_attr(test, derive(Serialize))]
#[serde(default, deny_unknown_fields)]
pub struct SeaLook {
    /// The surface, in sRGB, and how much it hides of what is below.
    pub colour: [f32; 3],
    pub opacity: f32,
    /// What is left of the sea floor where it is very deep, in linear light.
    pub deep: [f32; 3],
    /// Depth in metres over which the sea floor fades towards `deep`.
    pub clear: f64,
    /// How much faster than that red, green and blue fade: red first, as in real water.
    pub fade: [f64; 3],
}

impl Default for SeaLook {
    fn default() -> Self {
        Self {
            colour: [0.05, 0.22, 0.34],
            opacity: 0.5,
            deep: [0.004, 0.04, 0.09],
            clear: 6.0,
            fade: [1.8, 0.8, 0.7],
        }
    }
}

/// Why the look of a world was refused.
#[derive(Debug)]
pub enum WorldLookError {
    Parse(toml::de::Error),
    Invalid(&'static str),
}

impl fmt::Display for WorldLookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => write!(f, "cannot read the look: {error}"),
            Self::Invalid(what) => write!(f, "invalid look: {what}"),
        }
    }
}

impl std::error::Error for WorldLookError {}

impl WorldLook {
    /// Reads and checks the look of a world.
    pub fn from_toml(text: &str) -> Result<Self, WorldLookError> {
        let look: Self = toml::from_str(text).map_err(WorldLookError::Parse)?;
        look.check()?;
        Ok(look)
    }

    fn check(&self) -> Result<(), WorldLookError> {
        let share = |v: &f32| (0.0..=1.0).contains(v);
        let (ground, sea) = (&self.ground, &self.sea);
        let pairs = [
            ground.asphalt,
            ground.grass,
            ground.gravel,
            ground.sand,
            ground.rock,
            ground.snow,
            ground.sea_bed,
        ];
        let rules = [
            (
                (0.0..=24.0).contains(&self.hour),
                "hour must be from 0 to 24",
            ),
            (
                pairs.iter().flatten().flatten().all(share),
                "the colours of ground must be from 0 to 1",
            ),
            (
                self.obstacles.values().flatten().all(share),
                "the colours of obstacles must be from 0 to 1",
            ),
            (
                sea.colour.iter().chain(&sea.deep).all(share) && share(&sea.opacity),
                "sea.colour, sea.deep and sea.opacity must be from 0 to 1",
            ),
            (
                (0.1..=1000.0).contains(&sea.clear),
                "sea.clear must be from 0.1 to 1000 m",
            ),
            (
                sea.fade.iter().all(|v| (0.0..=100.0).contains(v)),
                "sea.fade must be from 0 to 100",
            ),
        ];
        match rules.into_iter().find(|(holds, _)| !holds) {
            Some((_, what)) => Err(WorldLookError::Invalid(what)),
            None => Ok(()),
        }
    }

    /// The colours of a material at a height.
    pub fn pair(&self, kind: SurfaceKind, height: f64) -> Pair {
        let ground = &self.ground;
        match kind {
            SurfaceKind::Grass => ground.grass,
            SurfaceKind::Sand if height < SEA_LEVEL + WET => ground.sea_bed,
            SurfaceKind::Sand => ground.sand,
            SurfaceKind::Gravel => ground.gravel,
            SurfaceKind::Rock => ground.rock,
            SurfaceKind::Snow => ground.snow,
            _ => ground.asphalt,
        }
    }

    /// The colour of the obstacles of this name.
    pub fn obstacle(&self, name: &str) -> Color {
        let [red, green, blue] = *self.obstacles.get(name).unwrap_or(&CONCRETE);
        Color::srgb(red, green, blue)
    }

    /// The colour of something made of the ground itself, such as its dust, given the colour it
    /// has in the shipped world: it differs from that as the ground does. On grass it is the earth
    /// below that shows, so the colour stays.
    pub fn tinted(&self, kind: SurfaceKind, usual: [f32; 3]) -> [f32; 3] {
        if !matches!(
            kind,
            SurfaceKind::Sand | SurfaceKind::Gravel | SurfaceKind::Snow
        ) {
            return usual;
        }
        let middle = |[a, b]: Pair| -> [f32; 3] { std::array::from_fn(|c| (a[c] + b[c]) / 2.0) };
        let here = middle(self.pair(kind, f64::MAX));
        let there = middle(Self::default().pair(kind, f64::MAX));
        std::array::from_fn(|c| (usual[c] * (here[c] / there[c])).min(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of a table and of the tables in it.
    fn keys(table: &toml::Table) -> Vec<String> {
        table
            .iter()
            .flat_map(|(key, value)| match value {
                toml::Value::Table(inner) => {
                    keys(inner).iter().map(|k| format!("{key}.{k}")).collect()
                }
                _ => vec![key.clone()],
            })
            .collect()
    }

    #[test]
    fn the_shipped_look_lists_every_key_with_its_default() {
        let read = WorldLook::from_toml(ENDLESS).expect("valid");
        assert_eq!(read, WorldLook::default());
        assert_eq!(
            WorldLook::from_toml("").expect("valid"),
            WorldLook::default()
        );
        let all = toml::Table::try_from(WorldLook::default()).expect("a table");
        assert_eq!(keys(&toml::from_str(ENDLESS).expect("TOML")), keys(&all));
    }

    #[test]
    fn a_mistake_is_refused_and_named() {
        for (text, named) in [
            ("houre = 3.0", "houre"),
            ("hour = 25.0", "hour"),
            (
                "[ground]\nlava = [[1.0, 0.0, 0.0], [1.0, 0.0, 0.0]]",
                "lava",
            ),
            ("[ground]\nsand = [[1.0, 0.0, 0.0]]", "sand"),
            (
                "[ground]\nsand = [[255.0, 0.0, 0.0], [1.0, 0.0, 0.0]]",
                "ground",
            ),
            ("[obstacles]\nramp = [1.0, 2.0, 0.0]", "obstacles"),
            ("[sea]\nopacity = 2.0", "sea.opacity"),
            ("[sea]\nclear = 0.0", "sea.clear"),
            ("[sea]\nfade = [nan, 1.0, 1.0]", "sea.fade"),
        ] {
            let said = WorldLook::from_toml(text).expect_err(text).to_string();
            assert!(said.contains(named), "{text}: {said}");
        }
    }

    #[test]
    fn dust_has_the_colour_of_the_ground_it_rises_from() {
        let dust = [236.0, 214.0, 164.0].map(|v: f32| v / 255.0);
        let mut look = WorldLook::default();
        assert_eq!(look.tinted(SurfaceKind::Sand, dust), dust);
        look.ground.sand = [[0.8, 0.4, 0.2]; 2];
        let red = look.tinted(SurfaceKind::Sand, dust);
        assert!(red[0] > 1.5 * red[1] && red[1] > red[2], "{red:?}");
        assert_eq!(look.tinted(SurfaceKind::Grass, dust), dust);
    }
}
