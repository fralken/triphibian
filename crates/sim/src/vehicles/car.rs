//! Cars described in text files: a hull, axles with wheels, an engine with its gearbox, and an
//! outboard engine for one that swims.

use glam::{DQuat, DVec3};
use serde::Deserialize;

use super::attachments::{giving, wheel_parts};
use crate::error::require;
use crate::{
    AttachmentSpec, AttachmentsConfig, AxleConfig, BodyConfig, BrakeConfig, BuoyancyConfig,
    ConfigError, Drag, Drivetrain, EngineConfig, Floating, Foil, FoilControl, FoilSpec, ForceModel,
    GRAVITY, GearboxConfig, HullPart, Outboard, OutboardConfig, RunningGear, ShellConfig,
    SteeringConfig, SurfaceConfig, TractionConfig, TyreConfig, VehicleSpec, WheelConfig,
};

/// The car shipped with the simulator, also used by the tests.
const STANDARD_CAR: &str = include_str!("../../../../assets/vehicles/car.toml");

/// A complete car.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarConfig {
    /// The hull.
    pub body: BodyConfig,
    /// The engine.
    pub engine: EngineConfig,
    /// The gearbox.
    pub gearbox: GearboxConfig,
    /// The steering.
    pub steering: SteeringConfig,
    /// The brakes.
    pub brakes: BrakeConfig,
    /// The traction control.
    pub traction: TractionConfig,
    /// Size of the wheels, all alike.
    pub wheel: WheelConfig,
    /// Tyres, all alike.
    pub tyre: TyreConfig,
    /// The axles, each with two wheels.
    pub axles: Vec<AxleConfig>,
    /// How the hull floats. Without it the vehicle sinks.
    #[serde(default)]
    pub buoyancy: Option<BuoyancyConfig>,
    /// A propeller in the water, for a car that is also a boat. It shares the pedals and the
    /// steering wheel with the road wheels, and pushes only where it is wet.
    #[serde(default)]
    pub outboard: Option<OutboardConfig>,
    /// Fins under a hull that floats. One moved by the helm turns as far as the outboard engine.
    #[serde(default)]
    pub surfaces: Vec<SurfaceConfig>,
    /// Bodywork that can be dented. Without it the hull is rigid.
    #[serde(default)]
    pub shell: Option<ShellConfig>,
    /// What bends when it is hit hard. Without it nothing does, and the wheels hit nothing.
    #[serde(default)]
    pub attachments: Option<AttachmentsConfig>,
}

impl CarConfig {
    /// Reads and checks a vehicle file.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(ConfigError::Parse)?;
        config.check()?;
        Ok(config)
    }

    /// The car shipped with the simulator.
    pub fn standard() -> Self {
        Self::from_toml(STANDARD_CAR).expect("the shipped car is valid")
    }

    fn check(&self) -> Result<(), ConfigError> {
        self.body.check()?;
        self.engine.check()?;
        self.gearbox.check(self.engine.max_rpm)?;
        self.steering.check()?;
        self.brakes.check()?;
        self.traction.check()?;
        self.wheel.check()?;
        self.tyre.check()?;
        self.axles.iter().try_for_each(AxleConfig::check)?;
        let shares: f64 = self.axles.iter().map(|a| a.drive_share).sum();
        require(&[
            (self.axles.len() >= 2, "a car needs at least two axles"),
            (
                self.axles.windows(2).all(|a| a[0].position < a[1].position),
                "axles must be listed from front to back",
            ),
            (
                (shares - 1.0).abs() < 1e-9,
                "the drive shares must add up to 1",
            ),
            (
                self.outboard.is_none() || self.buoyancy.is_some(),
                "a car with an outboard engine must float: it needs [buoyancy]",
            ),
        ])?;
        if let Some(attachments) = &self.attachments {
            attachments.check(true, false, false)?;
        }
        let body = &self.body;
        if let Some(buoyancy) = &self.buoyancy {
            buoyancy.check(body.half_extents[2])?;
        }
        if let Some(outboard) = &self.outboard {
            outboard.check()?;
        }
        self.surfaces.iter().try_for_each(SurfaceConfig::check)?;
        require(&[
            (
                self.surfaces.is_empty() || self.buoyancy.is_some(),
                "a car with surfaces must float, as they are fins in the water: it needs [buoyancy]",
            ),
            (
                self.surfaces.iter().all(|s| match s.control {
                    None => true,
                    Some(control) => control == FoilControl::Helm && self.outboard.is_some(),
                }),
                "only the helm moves the surfaces of a car, with an [outboard]",
            ),
        ])?;
        self.shell.map_or(Ok(()), |shell| {
            shell.check(
                body.half_extents,
                &body.top,
                body.mass,
                body.centre_of_mass,
                None,
            )
        })
    }

    /// Half the widest track and half the distance between the first and last axle, in metres.
    pub fn footprint(&self) -> (f64, f64) {
        let (first, last) = (&self.axles[0], &self.axles[self.axles.len() - 1]);
        let half_track = self.axles.iter().map(|a| a.half_track).fold(0.0, f64::max);
        (half_track, (last.position - first.position) / 2.0)
    }

    /// Height of the centre of the hull above level ground when the car is at rest.
    pub fn ride_height(&self) -> f64 {
        // Share of the weight on each of the first and last axle.
        let (first, last) = (&self.axles[0], &self.axles[self.axles.len() - 1]);
        let centre = self.body.centre_of_mass[2];
        let on_first = (last.position - centre) / (last.position - first.position);
        let height = |axle: &AxleConfig, share: f64| {
            let load = self.body.mass * GRAVITY * share / 2.0;
            let compression = load / axle.suspension.stiffness;
            self.wheel.radius + axle.suspension.rest_length - compression - axle.height
        };
        (height(first, on_first) + height(last, 1.0 - on_first)) / 2.0
    }

    /// What the wheels hang on, in the order of the telemetry.
    pub(crate) fn attached(&self) -> Vec<AttachmentSpec> {
        let tops = self.axles.iter().flat_map(|axle| {
            [-1.0, 1.0].map(|side| DVec3::new(side * axle.half_track, axle.height, axle.position))
        });
        let config = self.attachments.iter();
        config.flat_map(|a| a.of_wheels(tops.clone())).collect()
    }

    /// What is solid besides the hull once it can be damaged.
    pub(crate) fn solids(&self) -> Vec<HullPart> {
        let wheels = wheel_parts(self.attached().len(), self.wheel.radius, self.wheel.width);
        let bottom = -self.body.half_extents[1];
        let fixing = giving(self.body.mass);
        let outboard = self.outboard.iter().map(|o| o.part(bottom, fixing));
        wheels.chain(outboard).collect()
    }

    /// Every surface, mirrored ones included, in hull coordinates.
    pub fn strips(&self) -> Vec<FoilSpec> {
        let travel = self.outboard.map_or(0.0, |o| o.max_angle.to_radians());
        SurfaceConfig::strips(&self.surfaces, |_, _| travel)
    }

    fn running_gear(&self) -> RunningGear {
        RunningGear::new(
            &self.axles,
            self.wheel,
            self.tyre,
            Drivetrain::new(self.engine.clone(), self.gearbox.clone()),
            self.steering,
            self.brakes,
            self.traction,
        )
    }

    /// The car standing on `ground`, turned by `rotation`. It heads towards -z when unturned.
    pub fn vehicle(&self, ground: DVec3, rotation: DQuat) -> VehicleSpec {
        let body = &self.body;
        let centre_of_mass = DVec3::from_array(body.centre_of_mass);
        let half = DVec3::from_array(body.half_extents);
        let mut models: Vec<Box<dyn ForceModel>> = vec![
            Box::new(self.running_gear()),
            Box::new(Drag::new(body.drag_area, centre_of_mass)),
        ];
        if let Some(buoyancy) = &self.buoyancy {
            models.push(Box::new(Floating::new(half, buoyancy)));
        }
        if let Some(outboard) = self.outboard {
            // After the car, whose engine is the first in the telemetry.
            models.push(Box::new(Outboard::new(outboard)));
        }
        for strip in self.strips() {
            models.push(Box::new(Foil::new(strip)));
        }
        VehicleSpec {
            centre_of_mass,
            friction: body.friction,
            position: ground + rotation * DVec3::Y * self.ride_height(),
            rotation,
            models,
            top: self.body.top.clone(),
            ..VehicleSpec::cuboid(half, body.mass)
        }
    }
}
