//! Aircraft described in text files: a hull, lifting surfaces, a propeller or a jet, and landing
//! gear or floats.

use glam::{DQuat, DVec3};
use serde::Deserialize;

use super::attachments::{Roots, propeller_part, strip_part, wheel_parts};
use crate::error::{not_negative, require};
use crate::{
    AIR_DENSITY, AirBrake, AirBrakeConfig, AttachmentSpec, AttachmentsConfig, BuoyancyConfig,
    ConfigError, Drag, FloatPiece, Floating, FloatsConfig, Foil, FoilControl, FoilSpec, ForceModel,
    GRAVITY, Gear, GroundSteeringConfig, HullPart, Jet, JetConfig, LegConfig, PlaneBodyConfig,
    Propeller, PropellerConfig, ShellConfig, Stabiliser, StabiliserConfig, SurfaceConfig,
    TyreConfig, VehicleSpec, WheelConfig,
};

/// The aircraft shipped with the simulator, also used by the tests.
const STANDARD_PLANE: &str = include_str!("../../../../assets/vehicles/plane.toml");

/// Full travel of the control surfaces, in degrees.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TravelConfig {
    /// Ailerons.
    pub aileron: f64,
    /// Elevator.
    pub elevator: f64,
    /// Rudder.
    pub rudder: f64,
}

impl TravelConfig {
    /// Refuses values that make no physical sense.
    fn check(&self) -> Result<(), ConfigError> {
        require(&[(
            not_negative(&[self.aileron, self.elevator, self.rudder]),
            "the travel of the control surfaces cannot be negative",
        )])
    }
}

/// A complete aircraft.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneConfig {
    /// The fuselage.
    pub body: PlaneBodyConfig,
    /// An engine and its propeller. An aircraft has this or a jet.
    #[serde(default)]
    pub engine: Option<PropellerConfig>,
    /// A jet engine.
    #[serde(default)]
    pub jet: Option<JetConfig>,
    /// An aid between the stick and the surfaces, for a fast aircraft.
    #[serde(default)]
    pub stabiliser: Option<StabiliserConfig>,
    /// Plates that brake in the air, opened by the hand brake.
    #[serde(default)]
    pub air_brake: Option<AirBrakeConfig>,
    /// Travel of the control surfaces.
    pub travel: TravelConfig,
    /// The steered nose wheel. This and the next two go with the landing gear.
    #[serde(default)]
    pub steering: Option<GroundSteeringConfig>,
    /// Size of the wheels, all alike.
    #[serde(default)]
    pub wheel: Option<WheelConfig>,
    /// Tyres, all alike.
    #[serde(default)]
    pub tyre: Option<TyreConfig>,
    /// The legs of the landing gear. None on a seaplane, which needs floats.
    #[serde(default)]
    pub gear: Vec<LegConfig>,
    /// Floats, for an aircraft that lives on the water.
    #[serde(default)]
    pub floats: Option<FloatsConfig>,
    /// Wing, tailplane and fin.
    pub surfaces: Vec<SurfaceConfig>,
    /// How the fuselage floats. Without it the aircraft sinks.
    #[serde(default)]
    pub buoyancy: Option<BuoyancyConfig>,
    /// Bodywork that can be dented. Without it the hull is rigid.
    #[serde(default)]
    pub shell: Option<ShellConfig>,
    /// What bends when it is hit hard. Without it nothing does, and the wheels hit nothing.
    #[serde(default)]
    pub attachments: Option<AttachmentsConfig>,
}

impl PlaneConfig {
    /// Reads and checks an aircraft file.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(ConfigError::Parse)?;
        config.check()?;
        Ok(config)
    }

    /// The aircraft shipped with the simulator.
    pub fn standard() -> Self {
        Self::from_toml(STANDARD_PLANE).expect("the shipped plane is valid")
    }

    fn check(&self) -> Result<(), ConfigError> {
        self.body.check()?;
        if let Some(engine) = &self.engine {
            engine.check()?;
        }
        if let Some(jet) = &self.jet {
            jet.check()?;
        }
        if let Some(stabiliser) = &self.stabiliser {
            stabiliser.check()?;
        }
        if let Some(air_brake) = &self.air_brake {
            air_brake.check()?;
        }
        self.travel.check()?;
        self.surfaces.iter().try_for_each(SurfaceConfig::check)?;
        self.gear.iter().try_for_each(LegConfig::check)?;
        if let Some(steering) = &self.steering {
            steering.check()?;
        }
        if let Some(wheel) = &self.wheel {
            wheel.check()?;
        }
        if let Some(tyre) = &self.tyre {
            tyre.check()?;
        }
        let centre = self.body.centre_of_mass[2];
        let legs = || self.gear.iter().map(|leg| leg.position[2]);
        let moved_by = |control| {
            self.surfaces
                .iter()
                .filter(move |s| s.control == Some(control))
        };
        require(&[
            (
                self.engine.is_some() != self.jet.is_some(),
                "an aircraft needs one engine: a propeller in [engine] or a [jet]",
            ),
            (
                !self.gear.is_empty() || self.floats.is_some(),
                "an aircraft needs landing gear or floats",
            ),
            (
                [
                    self.steering.is_some(),
                    self.wheel.is_some(),
                    self.tyre.is_some(),
                ] == [!self.gear.is_empty(); 3],
                "steering, wheel and tyre go with landing gear: all of them or none",
            ),
            (
                self.gear.is_empty() || (legs().any(|z| z < centre) && legs().any(|z| z >= centre)),
                "the gear needs legs both ahead of and behind the centre of mass",
            ),
            (!self.surfaces.is_empty(), "an aircraft needs surfaces"),
            (
                moved_by(FoilControl::Helm).next().is_none(),
                "an aircraft has no helm to move a surface",
            ),
            (
                !moved_by(FoilControl::Rudder).any(|s| s.mirrored),
                "a mirrored rudder would push both ways: write a surface for each side",
            ),
        ])?;
        if let Some(attachments) = &self.attachments {
            let roots = self.roots();
            attachments.check(!self.gear.is_empty(), roots.has_wing(), roots.has_tail())?;
        }
        let body = &self.body;
        if let Some(buoyancy) = &self.buoyancy {
            buoyancy.check(body.half_extents[2])?;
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

    /// Every strip, mirrored ones included, in hull coordinates.
    pub fn strips(&self) -> Vec<FoilSpec> {
        SurfaceConfig::strips(&self.surfaces, |control, position| {
            // The sense of the input: the ailerons move opposite ways, the elevator lifts the
            // tail less to raise the nose.
            let (travel, sense) = match control {
                FoilControl::Aileron => (self.travel.aileron, -position.x.signum()),
                FoilControl::Elevator => (self.travel.elevator, -1.0),
                FoilControl::Rudder => (self.travel.rudder, 1.0),
                // Refused by `check`: an aircraft has no helm.
                FoilControl::Helm => (0.0, 0.0),
            };
            sense * travel.to_radians()
        })
    }

    /// Where the tail begins, along the hull.
    fn tail(&self) -> f64 {
        self.body.centre_of_mass[2] + 1.0
    }

    /// The strips of the wing: the level ones, without those of the tail.
    fn wing(&self) -> impl Iterator<Item = FoilSpec> {
        let tail = self.tail();
        self.strips()
            .into_iter()
            .filter(move |s| s.normal.y > 0.5 && s.position.z < tail)
    }

    /// What holds the strips.
    fn roots(&self) -> Roots {
        Roots::new(&self.strips(), -self.body.half_extents[1], self.tail())
    }

    /// Every strip with the attachment it hangs on: those of the legs come first.
    pub(crate) fn held_strips(&self) -> Vec<(FoilSpec, Option<usize>)> {
        let on: Vec<_> = self.roots().on(self.gear.len()).collect();
        self.strips().into_iter().zip(on).collect()
    }

    /// What legs, wing and tail hang on.
    pub(crate) fn attached(&self) -> Vec<AttachmentSpec> {
        let Some(config) = &self.attachments else {
            return Vec::new();
        };
        let tops = self.gear.iter().map(|leg| DVec3::from_array(leg.position));
        let mut attached = config.of_legs(tops);
        attached.extend(self.roots().attachments(config));
        attached
    }

    /// What is solid besides fuselage, wings, tail and floats once the aircraft can be damaged.
    pub(crate) fn solids(&self) -> Vec<HullPart> {
        let wheel = self.wheel.filter(|_| self.attachments.is_some());
        let wheels = wheel.map(|w| wheel_parts(self.gear.len(), w.radius, w.width));
        let propeller = self.engine.and_then(|engine| {
            let position = DVec3::from_array(engine.position);
            Some(propeller_part(engine.radius?, position, self.body.mass))
        });
        wheels.into_iter().flatten().chain(propeller).collect()
    }

    /// Lowest speed, in m/s, at which the wing alone can carry the weight, from the shape of its
    /// lift curve; 0 without a wing.
    pub fn stall_speed(&self) -> f64 {
        let wing: Vec<FoilSpec> = self.wing().collect();
        // Lift for each unit of pressure, at the best of the angles of the hull.
        let best = (0..300)
            .map(|k| (f64::from(k) / 10.0).to_radians())
            .map(|angle| {
                wing.iter()
                    .map(|s| s.area() * s.section.coefficients(angle + s.incidence, 0.0).0)
                    .sum::<f64>()
            })
            .fold(0.0, f64::max);
        if best > 0.0 {
            (2.0 * self.body.mass * GRAVITY / (AIR_DENSITY * best)).sqrt()
        } else {
            0.0
        }
    }

    /// The engine, as the model that pushes the aircraft.
    fn propulsion(&self) -> Option<Box<dyn ForceModel>> {
        let propeller = self
            .engine
            .map(|config| Box::new(Propeller::new(config)) as Box<dyn ForceModel>);
        propeller.or_else(|| Some(Box::new(Jet::new(self.jet?))))
    }

    /// Where the engine pushes, in hull coordinates.
    pub fn engine_position(&self) -> DVec3 {
        let propeller = self.engine.map(|engine| engine.position);
        let position = propeller.or_else(|| self.jet.map(|jet| jet.position));
        position.map_or(DVec3::ZERO, DVec3::from_array)
    }

    /// Half the widest track and half the distance between the front and back wheels, or the same
    /// of the floats.
    pub fn footprint(&self) -> (f64, f64) {
        if let (true, Some(floats)) = (self.gear.is_empty(), &self.floats) {
            return (floats.track, (floats.back - floats.front) / 2.0);
        }
        let half_track = self
            .gear
            .iter()
            .map(|leg| leg.position[0].abs())
            .fold(0.0, f64::max);
        let along = || self.gear.iter().map(|leg| leg.position[2]);
        let front = along().fold(f64::MAX, f64::min);
        let back = along().fold(f64::MIN, f64::max);
        (half_track, (back - front) / 2.0)
    }

    /// Height of the centre of the fuselage above level ground, or above calm water for an aircraft
    /// without landing gear, when it is at rest.
    pub fn ride_height(&self) -> f64 {
        let Some(wheel) = &self.wheel else {
            return self.floats.map_or(0.0, |floats| {
                -floats.bottom - floats.draught(self.body.mass)
            });
        };
        let centre = self.body.centre_of_mass[2];
        let group = |ahead: bool| {
            let legs: Vec<&LegConfig> = self
                .gear
                .iter()
                .filter(|leg| (leg.position[2] < centre) == ahead)
                .collect();
            let at = legs.iter().map(|leg| leg.position[2]).sum::<f64>() / legs.len() as f64;
            (legs, at)
        };
        let ((front, front_at), (back, back_at)) = (group(true), group(false));
        // Share of the weight carried by the front legs, by the lever rule.
        let on_front = (back_at - centre) / (back_at - front_at);
        let weight = self.body.mass * GRAVITY;
        let height = |legs: &[&LegConfig], share: f64| {
            let each = weight * share / legs.len() as f64;
            legs.iter()
                .map(|leg| {
                    let s = leg.suspension;
                    wheel.radius + s.rest_length - each / s.stiffness - leg.position[1]
                })
                .sum::<f64>()
                / legs.len() as f64
        };
        (height(&front, on_front) + height(&back, 1.0 - on_front)) / 2.0
    }

    /// The boxes of the surfaces and floats, so that a wing tip or the tail can touch the ground.
    fn parts(&self) -> Vec<HullPart> {
        self.held_strips()
            .iter()
            .map(|(strip, on)| strip_part(strip, *on))
            .chain(self.floats.iter().flat_map(FloatsConfig::parts))
            .collect()
    }

    /// All that keeps the aircraft on the water, if anything does.
    fn floating(&self) -> Option<Floating> {
        let half = DVec3::from_array(self.body.half_extents);
        let Some(floats) = &self.floats else {
            return self
                .buoyancy
                .as_ref()
                .map(|buoyancy| Floating::new(half, buoyancy));
        };
        let fuselage = self.buoyancy.map(|config| FloatPiece {
            centre: DVec3::ZERO,
            half_extents: half,
            tilt: 0.0,
            config,
            behind_step: false,
        });
        Some(Floating::joined(
            floats.pieces().into_iter().chain(fuselage),
        ))
    }

    /// The aircraft standing on `ground`, turned by `rotation`; without landing gear it floats
    /// there, `ground` being a point of the water surface. It heads towards -z when unturned.
    pub fn vehicle(&self, ground: DVec3, rotation: DQuat) -> VehicleSpec {
        let body = &self.body;
        let centre_of_mass = DVec3::from_array(body.centre_of_mass);
        let mut models: Vec<Box<dyn ForceModel>> = Vec::new();
        // First, because it changes the controls that the others read.
        if let Some(stabiliser) = self.stabiliser {
            let stall = self.wing().map(|s| s.section.stall);
            let stall = stall.fold(f64::INFINITY, f64::min);
            models.push(Box::new(Stabiliser::new(stabiliser, stall, centre_of_mass)));
        }
        if let (Some(steering), Some(wheel), Some(tyre)) = (self.steering, self.wheel, self.tyre) {
            let stall = self.stall_speed();
            models.push(Box::new(Gear::new(
                &self.gear, steering, wheel, tyre, stall,
            )));
        }
        models.extend(self.propulsion());
        models.push(Box::new(Drag::new(body.drag_area, centre_of_mass)));
        if let Some(air_brake) = self.air_brake {
            models.push(Box::new(AirBrake::new(air_brake)));
        }
        for (strip, on) in self.held_strips() {
            models.push(Box::new(Foil::new(strip).on(on)));
        }
        if let Some(floating) = self.floating() {
            models.push(Box::new(floating));
        }
        VehicleSpec {
            centre_of_mass,
            friction: body.friction,
            position: ground + rotation * DVec3::Y * self.ride_height(),
            rotation,
            inertia: Some(DVec3::from_array(body.inertia)),
            parts: self.parts(),
            models,
            top: self.body.top.clone(),
            ..VehicleSpec::cuboid(DVec3::from_array(body.half_extents), body.mass)
        }
    }
}
