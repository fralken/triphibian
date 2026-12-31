//! Helicopters described in text files: a cabin, two rotors, a boom with a tail, and skids or floats.

use std::f64::consts::FRAC_PI_4;

use glam::{DQuat, DVec3};
use serde::Deserialize;

use super::attachments::{Roots, strip_part, tail_rotor_part};
use crate::error::{finite, positive, require};
use crate::{
    AttachmentSpec, AttachmentsConfig, BuoyancyConfig, ConfigError, Drag, FloatPiece, Floating,
    FloatsConfig, Foil, FoilSpec, ForceModel, Held, Hold, HoldConfig, HullPart, PlaneBodyConfig,
    Rotor, RotorConfig, ShellConfig, SurfaceConfig, TailRotorConfig, VehicleSpec,
};

/// The helicopter shipped with the simulator, also used by the tests.
const STANDARD_HELICOPTER: &str = include_str!("../../../../assets/vehicles/helicopter.toml");

/// Half thickness of the solid disc and of the skids, in metres.
const THIN: f64 = 0.05;
/// Half side of each of the two crossed squares that stand for the disc, over its radius. Their
/// corners reach the tips of the blades.
const SQUARE: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// Two runners under the cabin.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkidsConfig {
    /// Distance of each from the middle, in metres.
    pub track: f64,
    /// Height of their bottom, in hull coordinates.
    pub bottom: f64,
    /// In metres.
    pub length: f64,
}

/// The beam that carries the tail: from the back of the cabin to the tail rotor.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoomConfig {
    /// Height of its middle, in hull coordinates.
    pub height: f64,
    /// In metres.
    pub width: f64,
    /// From top to bottom, in metres.
    pub depth: f64,
}

/// A complete helicopter.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HelicopterConfig {
    /// The cabin.
    pub body: PlaneBodyConfig,
    /// The main rotor and the engine.
    pub rotor: RotorConfig,
    /// The rotor on the tail.
    pub tail_rotor: TailRotorConfig,
    /// The beam between them.
    pub boom: BoomConfig,
    /// What it stands on, unless it has floats.
    #[serde(default)]
    pub skids: Option<SkidsConfig>,
    /// Floats in place of the skids: it then lives on the water.
    #[serde(default)]
    pub floats: Option<FloatsConfig>,
    /// An aid that keeps it steady. Without it the controls move the rotors themselves, and hardly
    /// anyone could fly it.
    #[serde(default)]
    pub hold: Option<HoldConfig>,
    /// Tailplane and fin.
    #[serde(default)]
    pub surfaces: Vec<SurfaceConfig>,
    /// How the cabin floats. Without it the helicopter sinks.
    #[serde(default)]
    pub buoyancy: Option<BuoyancyConfig>,
    /// Bodywork that can be dented. Without it the hull is rigid.
    #[serde(default)]
    pub shell: Option<ShellConfig>,
    /// What bends when it is hit hard. Without it nothing does.
    #[serde(default)]
    pub attachments: Option<AttachmentsConfig>,
}

impl HelicopterConfig {
    /// Reads and checks the file of a helicopter.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(ConfigError::Parse)?;
        config.check()?;
        Ok(config)
    }

    /// The helicopter shipped with the simulator.
    pub fn standard() -> Self {
        Self::from_toml(STANDARD_HELICOPTER).expect("the shipped helicopter is valid")
    }

    fn check(&self) -> Result<(), ConfigError> {
        let body = &self.body;
        body.check()?;
        self.rotor.check()?;
        self.tail_rotor.check()?;
        if let Some(hold) = &self.hold {
            hold.check()?;
        }
        self.surfaces.iter().try_for_each(SurfaceConfig::check)?;
        let [_, half_height, half_length] = body.half_extents;
        require(&[
            (
                self.rotor.position[1] > body.centre_of_mass[1],
                "the rotor must be above the centre of mass",
            ),
            (
                self.tail_rotor.position[2] > half_length,
                "the tail rotor must be behind the cabin",
            ),
            (
                finite(&[self.boom.height]) && positive(&[self.boom.width, self.boom.depth]),
                "the boom needs a height and a positive size",
            ),
            (
                self.skids.is_some() != self.floats.is_some(),
                "a helicopter stands on [skids] or on [floats]: one of the two",
            ),
            (
                self.skids.is_none_or(|skids| {
                    positive(&[skids.track, skids.length])
                        && skids.bottom.is_finite()
                        && skids.bottom < -half_height
                }),
                "the skids need a positive track and length, and a bottom under the cabin",
            ),
            (
                self.surfaces.iter().all(|s| s.control.is_none()),
                "the stick of a helicopter moves no surfaces",
            ),
        ])?;
        if let Some(attachments) = &self.attachments {
            attachments.check(false, false, self.roots().has_tail())?;
        }
        if let Some(buoyancy) = &self.buoyancy {
            buoyancy.check(half_length)?;
        }
        if let Some(floats) = &self.floats {
            floats.check(body.mass)?;
        }
        self.shell.map_or(Ok(()), |shell| {
            shell.check(
                body.half_extents,
                &body.top,
                body.mass,
                body.centre_of_mass,
                Some(body.inertia),
            )
        })
    }

    /// Every strip of the tail, mirrored ones included, in hull coordinates.
    pub fn strips(&self) -> Vec<FoilSpec> {
        SurfaceConfig::strips(&self.surfaces, |_, _| 0.0)
    }

    /// What holds the strips: all of them are tail.
    fn roots(&self) -> Roots {
        Roots::new(
            &self.strips(),
            -self.body.half_extents[1],
            f64::NEG_INFINITY,
        )
    }

    /// Every strip with the attachment it hangs on.
    pub(crate) fn held_strips(&self) -> Vec<(FoilSpec, Option<usize>)> {
        let on: Vec<_> = self.roots().on(0).collect();
        self.strips().into_iter().zip(on).collect()
    }

    /// What the tail hangs on.
    pub(crate) fn attached(&self) -> Vec<AttachmentSpec> {
        let config = self.attachments.iter();
        config.flat_map(|a| self.roots().attachments(a)).collect()
    }

    /// What is solid besides cabin, boom, tail, main rotor, and skids or floats once the helicopter can
    /// be damaged.
    pub(crate) fn solids(&self) -> Vec<HullPart> {
        let rotor = self.tail_rotor;
        let position = DVec3::from_array(rotor.position);
        let part = |radius| tail_rotor_part(radius, position, self.body.mass);
        rotor.radius.map(part).into_iter().collect()
    }

    /// Half the distance between the skids or floats, and half their length.
    pub fn footprint(&self) -> (f64, f64) {
        let skids = self.skids.map(|s| (s.track, s.length / 2.0));
        let floats = || self.floats.map(|f| (f.track, (f.back - f.front) / 2.0));
        skids.or_else(floats).unwrap_or_default()
    }

    /// Height of the lowest part of skids or floats, in hull coordinates.
    fn bottom(&self) -> f64 {
        let skids = self.skids.map(|skids| skids.bottom);
        skids
            .or_else(|| self.floats.map(|floats| floats.bottom))
            .unwrap_or(-self.body.half_extents[1])
    }

    /// Height of the centre of the cabin above level ground, or above calm water with floats, at
    /// rest.
    pub fn ride_height(&self) -> f64 {
        let draught = self.floats.map_or(0.0, |f| f.draught(self.body.mass));
        -self.bottom() - draught
    }

    /// All that keeps the helicopter on the water, if anything does.
    fn floating(&self) -> Option<Floating> {
        let cabin = self.buoyancy.map(|config| FloatPiece {
            centre: DVec3::ZERO,
            half_extents: DVec3::from_array(self.body.half_extents),
            tilt: 0.0,
            config,
            behind_step: false,
        });
        let floats = self.floats.iter().flat_map(FloatsConfig::pieces);
        let pieces: Vec<FloatPiece> = floats.chain(cabin).collect();
        (!pieces.is_empty()).then(|| Floating::joined(pieces))
    }

    /// What is solid besides the cabin: skids or floats, boom, tail, and the disc of the rotor.
    fn parts(&self) -> Vec<HullPart> {
        let level = |half_extents: DVec3, position: DVec3| {
            HullPart::solid(half_extents, position, DQuat::IDENTITY)
        };
        let skids = self.skids.iter().flat_map(|skids| {
            [1.0, -1.0].map(|side| {
                level(
                    DVec3::new(THIN, THIN, skids.length / 2.0),
                    DVec3::new(side * skids.track, skids.bottom + THIN, 0.0),
                )
            })
        });
        let floats = self.floats.iter().flat_map(FloatsConfig::parts);
        let (from, to) = (self.body.half_extents[2], self.tail_rotor.position[2]);
        let boom = level(
            DVec3::new(self.boom.width, self.boom.depth, to - from) / 2.0,
            DVec3::new(0.0, self.boom.height, (from + to) / 2.0),
        );
        let square = SQUARE * self.rotor.radius;
        let disc = |turned: f64| HullPart {
            rotation: DQuat::from_rotation_y(turned),
            ..level(
                DVec3::new(square, THIN, square),
                DVec3::from_array(self.rotor.position),
            )
        };
        let strips = self.held_strips();
        let tail = strips.iter().map(|(strip, on)| strip_part(strip, *on));
        skids
            .chain(floats)
            .chain([boom, disc(0.0), disc(FRAC_PI_4)])
            .chain(tail)
            .collect()
    }

    /// The helicopter standing on `ground`, turned by `rotation`; with floats `ground` is a point of
    /// the water surface. It heads towards -z when unturned.
    pub fn vehicle(&self, ground: DVec3, rotation: DQuat) -> VehicleSpec {
        let body = &self.body;
        let centre_of_mass = DVec3::from_array(body.centre_of_mass);
        let half_extents = DVec3::from_array(body.half_extents);
        let inertia = DVec3::from_array(body.inertia);
        let mut models: Vec<Box<dyn ForceModel>> = Vec::new();
        // First, because it changes the controls that the rotors read.
        if let Some(hold) = self.hold {
            let held = Held {
                mass: body.mass,
                inertia,
                centre_of_mass,
                bottom: self.bottom(),
            };
            models.push(Box::new(Hold::new(
                hold,
                held,
                &self.rotor,
                &self.tail_rotor,
            )));
        }
        models.push(Box::new(Rotor::new(self.rotor, self.tail_rotor)));
        models.push(Box::new(Drag::new(body.drag_area, centre_of_mass)));
        for (strip, on) in self.held_strips() {
            models.push(Box::new(Foil::new(strip).on(on)));
        }
        if let Some(floating) = self.floating() {
            models.push(Box::new(floating));
        }
        VehicleSpec {
            centre_of_mass,
            friction: body.friction,
            position: ground + DVec3::Y * self.ride_height(),
            rotation,
            inertia: Some(inertia),
            parts: self.parts(),
            models,
            top: self.body.top.clone(),
            ..VehicleSpec::cuboid(half_extents, body.mass)
        }
    }
}
