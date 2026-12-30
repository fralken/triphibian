//! Worlds described in text files: which kind a file describes, and the numbers of a generated one.

use std::fmt;

use serde::Deserialize;
#[cfg(test)]
use serde::Serialize;

use crate::SurfaceKind;
use crate::flat::FlatConfig;

/// The numbers a generated world is made from. Every one has a default, that of the world shipped
/// with the simulator, so a file lists only what differs. See `assets/worlds/endless.toml`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[cfg_attr(test, derive(Serialize))]
#[serde(default, deny_unknown_fields)]
pub struct WorldConfig {
    /// How the world is made.
    pub kind: Kind,
    /// Continents and the bed of the sea.
    pub land: LandConfig,
    /// Mountain ranges.
    pub mountains: MountainsConfig,
    /// Hills.
    pub hills: HillsConfig,
    /// Small unevenness of the ground.
    pub bumps: BumpsConfig,
    /// Runways away from the start.
    pub airstrips: AirstripsConfig,
    /// What the ground is made of, and where.
    pub ground: GroundConfig,
    /// Grip of each material.
    pub friction: FrictionConfig,
    /// Wind and waves.
    pub conditions: ConditionsConfig,
}

/// How a world is made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(Serialize))]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// From a seed, without edges.
    #[default]
    Generated,
    /// Level ground with patches and obstacles, all listed in the file.
    Flat,
}

/// What the file of a world describes.
#[derive(Clone, Debug, PartialEq)]
pub enum WorldFile {
    /// A world made from a seed.
    Generated(WorldConfig),
    /// Flat ground with obstacles.
    Flat(FlatConfig),
}

impl WorldFile {
    /// Reads and checks a world file of either kind.
    pub fn from_toml(text: &str) -> Result<Self, WorldError> {
        /// The only key that both kinds have.
        #[derive(Deserialize)]
        struct Header {
            #[serde(default)]
            kind: Kind,
        }
        let header: Header = toml::from_str(text).map_err(WorldError::Parse)?;
        Ok(match header.kind {
            Kind::Generated => Self::Generated(WorldConfig::from_toml(text)?),
            Kind::Flat => Self::Flat(FlatConfig::from_toml(text)?),
        })
    }
}

/// Declares one table of a world file: its keys, what they mean and their defaults.
macro_rules! table {
    ($(#[$about:meta])* $name:ident { $($(#[$doc:meta])* $key:ident: $type:ty = $default:expr,)+ }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
        #[cfg_attr(test, derive(Serialize))]
        #[serde(default, deny_unknown_fields)]
        pub struct $name {
            $($(#[$doc])* pub $key: $type,)+
        }

        impl Default for $name {
            fn default() -> Self {
                Self { $($key: $default,)+ }
            }
        }
    };
}

table! {
    /// Continents and the bed of the sea. Lengths in metres.
    LandConfig {
        /// Size of the continents.
        size: f64 = 5000.0,
        /// Added to a noise around 0 whose positive part is land: more gives more land.
        share_bias: f64 = 0.08,
        /// How far the coasts are bent out of round.
        warp: f64 = 700.0,
        /// Size of those bends.
        warp_size: f64 = 1800.0,
        /// Height of the land where the plains begin.
        shore: f64 = 2.0,
        /// How much higher the plains are far inland.
        plains: f64 = 60.0,
        /// How fast the bed of the sea falls away from the coast.
        sea_slope: f64 = 150.0,
        /// Depth at which it stops falling.
        sea_depth: f64 = 40.0,
    }
}

table! {
    /// Mountain ranges. Lengths in metres.
    MountainsConfig {
        /// Height of the peaks above the land around.
        height: f64 = 320.0,
        /// Distance between peaks.
        size: f64 = 1100.0,
        /// Size of the ranges, and of the lowlands between them.
        region: f64 = 3000.0,
        /// Where a noise from about -1 to 1 passes this, a range begins.
        from: f64 = 0.0,
        /// Where it passes this, the range has its full height.
        to: f64 = 0.3,
    }
}

table! {
    /// Hills. Lengths in metres.
    HillsConfig {
        /// Height of the hills where they are highest.
        height: f64 = 18.0,
        /// Distance between them.
        size: f64 = 260.0,
        /// Share of that height left where they are lowest, from 0 to 1.
        least: f64 = 0.25,
        /// Size of the regions with higher and lower hills.
        region: f64 = 1400.0,
    }
}

table! {
    /// Small unevenness of the ground, in two layers. Lengths in metres.
    BumpsConfig {
        /// Height of the larger bumps.
        height: f64 = 0.12,
        /// Distance between them.
        size: f64 = 9.0,
        /// Height of the smaller ones.
        pebble_height: f64 = 0.03,
        /// Distance between them.
        pebble_size: f64 = 2.3,
    }
}

table! {
    /// Runways away from the start.
    AirstripsConfig {
        /// One square of 3 km in this many may hold a runway, if its ground is fit for one.
        /// With 0 there is only the one at the start.
        one_in: u32 = 3,
    }
}

table! {
    /// What the ground is made of. The first rule that holds wins, in the order of the keys.
    GroundConfig {
        /// Beaches reach this height, in metres.
        sand_below: f64 = 1.2,
        /// Steeper ground than this, as rise over run, is bare rock.
        rock_slope: f64 = 0.65,
        /// Snow lies above this height, in metres.
        snow_above: f64 = 190.0,
        /// How far the edge of the snow wanders up and down, in metres.
        snow_edge: f64 = 25.0,
        /// Steeper ground than this, but less than rock, is gravel.
        gravel_slope: f64 = 0.45,
        /// Where a noise of moisture, from about -1 to 1, is below this, the ground is sand.
        dry_below: f64 = -0.17,
        /// Where a noise of patches, from about -1 to 1, is above this, the ground is gravel.
        gravel_over: f64 = 0.36,
    }
}

table! {
    /// Coulomb friction coefficient of each material.
    FrictionConfig {
        /// Runways.
        asphalt: f64 = 1.0,
        /// Meadows.
        grass: f64 = 0.7,
        /// Loose stones.
        gravel: f64 = 0.65,
        /// Beaches and dry land.
        sand: f64 = 0.55,
        /// Steep ground.
        rock: f64 = 0.85,
        /// High ground.
        snow: f64 = 0.35,
        /// Built things, which only flat worlds have.
        metal: f64 = 0.8,
        /// Crates, which only flat worlds have.
        wood: f64 = 0.5,
        /// Cones and balls, which only flat worlds have.
        rubber: f64 = 0.8,
    }
}

table! {
    /// The weather. [`crate::EndlessWorld::from_config`] leaves it to the caller, who may be asked
    /// for another.
    ConditionsConfig {
        /// Speed of the wind in m/s. Its direction follows from the seed.
        wind: f64 = 0.0,
        /// Significant height of the waves in metres.
        waves: f64 = 0.3,
    }
}

impl FrictionConfig {
    /// The friction of a material. No world has ice yet, which counts as snow.
    pub(crate) fn of(&self, kind: SurfaceKind) -> f64 {
        match kind {
            SurfaceKind::Asphalt => self.asphalt,
            SurfaceKind::Metal => self.metal,
            SurfaceKind::Wood => self.wood,
            SurfaceKind::Rubber => self.rubber,
            SurfaceKind::Grass => self.grass,
            SurfaceKind::Gravel => self.gravel,
            SurfaceKind::Sand => self.sand,
            SurfaceKind::Rock => self.rock,
            SurfaceKind::Ice | SurfaceKind::Snow => self.snow,
        }
    }

    /// Whether every one is a friction that things can have.
    pub(crate) fn holds(&self) -> bool {
        let Self {
            asphalt,
            grass,
            gravel,
            sand,
            rock,
            snow,
            metal,
            wood,
            rubber,
        } = self;
        [
            asphalt, grass, gravel, sand, rock, snow, metal, wood, rubber,
        ]
        .iter()
        .all(|v| (0.05..=1.5).contains(*v))
    }
}

/// Why the description of a world was refused.
#[derive(Debug)]
pub enum WorldError {
    /// Not the expected TOML.
    Parse(toml::de::Error),
    /// A value that would not give a world to drive on.
    Invalid(String),
}

impl fmt::Display for WorldError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => write!(f, "cannot read the world: {error}"),
            Self::Invalid(what) => write!(f, "invalid world: {what}"),
        }
    }
}

impl std::error::Error for WorldError {}

/// The tallest and deepest that anything may be, in metres.
const TALLEST: f64 = 3000.0;
/// The largest feature, in metres.
const LARGEST: f64 = 1.0e5;

impl WorldConfig {
    /// Reads and checks a world file.
    pub fn from_toml(text: &str) -> Result<Self, WorldError> {
        let config: Self = toml::from_str(text).map_err(WorldError::Parse)?;
        config.check()?;
        Ok(config)
    }

    /// Refuses numbers that give no world, or one with walls. A height divided by the distance it
    /// is reached over bounds the slope, so most rules are about such ratios; the limits are those
    /// `tests/properties.rs` tries random worlds against.
    ///
    /// Files are checked when they are read; this is for numbers set in code.
    pub fn check(&self) -> Result<(), WorldError> {
        let Self {
            kind,
            land,
            mountains,
            hills,
            bumps,
            airstrips: _,
            ground,
            friction,
            conditions,
        } = self;
        let size = |values: &[f64]| values.iter().all(|v| (0.1..=LARGEST).contains(v));
        let height = |values: &[f64]| values.iter().all(|v| (0.0..=TALLEST).contains(v));
        let finite = |values: &[f64]| values.iter().all(|v| v.is_finite());
        let rules = [
            (*kind == Kind::Generated, "kind must be \"generated\""),
            (
                size(&[land.size, land.warp_size]),
                "land.size and land.warp_size must be from 0.1 to 100000 m",
            ),
            (
                (-1.0..=1.0).contains(&land.share_bias),
                "land.share_bias must be from -1 to 1",
            ),
            (
                (0.0..=0.6).contains(&(land.warp / land.warp_size)),
                "land.warp must be from 0 to 0.6 times land.warp_size",
            ),
            (
                height(&[land.shore, land.plains, land.sea_depth]),
                "land.shore, land.plains and land.sea_depth must be from 0 to 3000 m",
            ),
            (
                land.plains / land.size <= 0.05,
                "land.plains must be at most 0.05 times land.size",
            ),
            (
                land.sea_slope > 0.0 && land.sea_slope / land.size <= 0.1,
                "land.sea_slope must be above 0 and at most 0.1 times land.size",
            ),
            (
                size(&[mountains.size, mountains.region]),
                "mountains.size and mountains.region must be from 0.1 to 100000 m",
            ),
            (
                height(&[mountains.height]) && mountains.height / mountains.size <= 0.6,
                "mountains.height must be from 0 to 3000 m and at most 0.6 times mountains.size",
            ),
            (
                finite(&[mountains.from, mountains.to]) && mountains.from < mountains.to,
                "mountains.from must be less than mountains.to",
            ),
            (
                mountains.height / ((mountains.to - mountains.from) * mountains.region) <= 0.6,
                "mountains.height is too much for ranges that rise so quickly: raise \
                 mountains.region, or the distance between mountains.from and mountains.to",
            ),
            (
                mountains.height / land.size <= 0.15,
                "mountains.height must be at most 0.15 times land.size",
            ),
            (
                size(&[hills.size, hills.region]),
                "hills.size and hills.region must be from 0.1 to 100000 m",
            ),
            (
                height(&[hills.height]) && hills.height / hills.size <= 0.15,
                "hills.height must be from 0 to 3000 m and at most 0.15 times hills.size",
            ),
            (
                hills.height / hills.region <= 0.15 && hills.height / land.size <= 0.05,
                "hills.height must be at most 0.15 times hills.region and 0.05 times land.size",
            ),
            (
                (0.0..=1.0).contains(&hills.least),
                "hills.least must be from 0 to 1",
            ),
            (
                size(&[bumps.size, bumps.pebble_size]),
                "bumps.size and bumps.pebble_size must be from 0.1 to 100000 m",
            ),
            (
                height(&[bumps.height, bumps.pebble_height])
                    && bumps.height / bumps.size <= 0.03
                    && bumps.pebble_height / bumps.pebble_size <= 0.03,
                "bumps must not be negative, nor higher than 0.03 times their size",
            ),
            (
                finite(&[
                    ground.sand_below,
                    ground.rock_slope,
                    ground.snow_above,
                    ground.snow_edge,
                    ground.gravel_slope,
                    ground.dry_below,
                    ground.gravel_over,
                ]),
                "the values of ground must be finite",
            ),
            (friction.holds(), "every friction must be from 0.05 to 1.5"),
            (
                (0.0..=40.0).contains(&conditions.wind),
                "conditions.wind must be from 0 to 40 m/s",
            ),
            (
                (0.0..=2.0).contains(&conditions.waves),
                "conditions.waves must be from 0 to 2 m",
            ),
        ];
        match rules.into_iter().find(|(holds, _)| !holds) {
            Some((_, what)) => Err(WorldError::Invalid(what.to_owned())),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENDLESS: &str = include_str!("../../../assets/worlds/endless.toml");

    /// The shipped file is both the default and the list of all there is to set.
    #[test]
    fn the_shipped_file_lists_every_key_with_its_default() {
        let read = WorldConfig::from_toml(ENDLESS).expect("valid");
        assert_eq!(read, WorldConfig::default());
        let written: toml::Table = toml::from_str(ENDLESS).expect("TOML");
        let all = toml::Table::try_from(WorldConfig::default()).expect("a table");
        assert_eq!(written, all);
        assert_eq!(
            WorldConfig::from_toml("").expect("valid"),
            WorldConfig::default()
        );
    }

    #[test]
    fn a_file_changes_only_what_it_lists() {
        let config = WorldConfig::from_toml("[mountains]\nheight = 500\n").expect("valid");
        assert_eq!(config.mountains.height, 500.0);
        assert_eq!(config.mountains.size, MountainsConfig::default().size);
        assert_eq!(config.hills, HillsConfig::default());
    }

    #[test]
    fn the_kind_says_what_the_rest_of_the_file_is() {
        let read = |text| WorldFile::from_toml(text);
        let usual = WorldFile::Generated(WorldConfig::default());
        assert_eq!(read("").expect("valid"), usual);
        assert_eq!(read(ENDLESS).expect("valid"), usual);
        let flat = WorldFile::Flat(FlatConfig::default());
        assert_eq!(read("kind = \"flat\"").expect("valid"), flat);
        for (text, named) in [
            ("kind = \"cubic\"", "flat"),
            ("kind = \"flat\"\n[hills]\nheight = 3.0", "hills"),
            ("base = \"grass\"", "base"),
        ] {
            let said = read(text).expect_err(text).to_string();
            assert!(said.contains(named), "{text}: {said}");
        }
    }

    #[test]
    fn a_mistake_is_refused_and_named() {
        for (text, named) in [
            ("[land]\nsise = 1.0", "sise"),
            ("[lands]\nsize = 1.0", "lands"),
            ("kind = \"cubic\"", "cubic"),
            ("kind = \"flat\"", "kind"),
            ("[land]\nsize = 0.0", "land.size"),
            ("[land]\nsize = nan", "land.size"),
            ("[land]\nwarp = 5000.0", "land.warp"),
            ("[land]\nshore = -1.0", "land.shore"),
            ("[land]\nplains = 400.0", "land.plains"),
            ("[land]\nsea_slope = 0.0", "land.sea_slope"),
            ("[mountains]\nheight = 900.0", "mountains.height"),
            ("[mountains]\nheight = nan", "mountains.height"),
            ("[mountains]\nfrom = 0.4", "mountains.from"),
            ("[mountains]\nto = 0.05", "mountains.region"),
            ("[hills]\nheight = 60.0", "hills.height"),
            ("[hills]\nleast = 1.5", "hills.least"),
            ("[bumps]\nheight = 0.5", "bumps"),
            ("[airstrips]\none_in = -1", "one_in"),
            ("[ground]\nsnow_above = inf", "ground"),
            ("[friction]\nsnow = 0.0", "friction"),
            ("[conditions]\nwaves = 3.0", "conditions.waves"),
            ("[conditions]\nwind = -1.0", "conditions.wind"),
        ] {
            let said = WorldConfig::from_toml(text).expect_err(text).to_string();
            assert!(said.contains(named), "{text}: {said}");
        }
    }
}
