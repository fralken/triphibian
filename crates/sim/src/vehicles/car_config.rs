//! The description of a car: its file, the checks on it, and the vehicle made from it.

use glam::{DQuat, DVec3};
use serde::Deserialize;

use crate::{
    BuoyancyConfig, Car, ConfigError, Drag, EngineConfig, Floating, ForceModel, GRAVITY,
    GearboxConfig, Outboard, OutboardConfig, ShellConfig, SuspensionConfig, TyreConfig,
    VehicleSpec, WheelConfig,
};

/// The car shipped with the simulator, also used by the tests.
const STANDARD_CAR: &str = include_str!("../../../../assets/vehicles/car.toml");

/// Hull of a vehicle.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyConfig {
    /// Mass in kg.
    pub mass: f64,
    /// Half width, half height and half length, in metres.
    pub half_extents: [f64; 3],
    /// Centre of mass relative to the centre of the hull.
    pub centre_of_mass: [f64; 3],
    /// Drag coefficient times frontal area, in m².
    pub drag_area: f64,
    /// Friction of the hull when it scrapes.
    pub friction: f64,
}

/// A pair of wheels.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AxleConfig {
    /// Position along the car, in metres. Negative is forward.
    pub position: f64,
    /// Half the distance between the wheels.
    pub half_track: f64,
    /// Height of the top of the struts relative to the centre of the hull.
    pub height: f64,
    /// Whether these wheels steer.
    pub steered: bool,
    /// Share of the engine torque. The shares of all axles add up to 1.
    pub drive_share: f64,
    /// Coupling between the two wheels in N m s/rad: 0 is an open differential.
    pub limited_slip: f64,
    /// Brake torque on each wheel at full pedal, in N m.
    pub brake_torque: f64,
    /// Torque on each wheel with the parking brake on, in N m.
    pub handbrake_torque: f64,
    /// Anti-roll bar rate in N/m.
    pub anti_roll: f64,
    /// Springs and dampers.
    pub suspension: SuspensionConfig,
}

/// Steering of the road wheels.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SteeringConfig {
    /// Largest angle of the road wheels, in degrees.
    pub max_angle: f64,
    /// How fast they turn, in degrees per second.
    pub rate: f64,
    /// Steering aid: at speed the wheels turn no further than the angle that puts the front tyres
    /// this many degrees into slip, where they grip best. Steering against a slide is allowed
    /// more. 0 turns the aid off.
    pub aid_slip: f64,
}

/// Traction control.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TractionConfig {
    /// The drive is cut back as the driven tyres go past this multiple of the slip of best grip,
    /// and is gone at half a unit more. 0 turns the control off.
    pub limit: f64,
}

/// Behaviour of the brakes.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BrakeConfig {
    /// Release a wheel that is about to lock.
    pub anti_lock: bool,
    /// Slip ratio at which the anti-lock releases it.
    pub anti_lock_slip: f64,
}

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
    /// Bodywork that can be dented. Without it the hull is rigid.
    #[serde(default)]
    pub shell: Option<ShellConfig>,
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
        if let Some(buoyancy) = &self.buoyancy {
            buoyancy.check()?;
        }
        if let Some(outboard) = &self.outboard {
            outboard.check()?;
            if self.buoyancy.is_none() {
                return Err(ConfigError::Invalid(
                    "a car with an outboard engine must float: it needs [buoyancy]",
                ));
            }
        }
        if let Some(bow) = self.buoyancy.and_then(|buoyancy| buoyancy.bow)
            && bow.length > 2.0 * self.body.half_extents[2]
        {
            return Err(ConfigError::Invalid("the bow is longer than the hull"));
        }
        let positive = |values: &[f64]| values.iter().all(|v| v.is_finite() && *v > 0.0);
        let not_negative = |values: &[f64]| values.iter().all(|v| v.is_finite() && *v >= 0.0);
        let finite = |values: &[f64]| values.iter().all(|v| v.is_finite());
        let front_to_back = self.axles.windows(2).all(|a| a[0].position < a[1].position);
        let gearbox = &self.gearbox;
        let rising = self.engine.torque.windows(2).all(|p| p[0][0] < p[1][0]);
        let shape = |s: f64| s > 1.0 && s < 2.0;
        let shares: f64 = self.axles.iter().map(|a| a.drive_share).sum();
        let rules = [
            (
                positive(&[self.body.mass]) && positive(&self.body.half_extents),
                "the hull needs a positive mass and size",
            ),
            (
                positive(&[self.wheel.radius, self.wheel.inertia]),
                "wheels need a positive radius and inertia",
            ),
            (
                self.axles.len() >= 2
                    && self.axles.iter().all(|a| {
                        positive(&[
                            a.half_track,
                            a.suspension.rest_length,
                            a.suspension.stiffness,
                        ])
                    }),
                "at least two axles with a track and a spring are needed",
            ),
            (
                front_to_back
                    && self.axles.iter().all(|a| {
                        finite(&[a.position, a.height])
                            && not_negative(&[
                                a.suspension.travel,
                                a.suspension.damping_bump,
                                a.suspension.damping_rebound,
                                a.suspension.bump_stop,
                                a.limited_slip,
                                a.brake_torque,
                                a.handbrake_torque,
                                a.anti_roll,
                            ])
                    }),
                "axles must be listed from front to back, with no negative damping, travel or brakes",
            ),
            (
                finite(&self.body.centre_of_mass)
                    && not_negative(&[self.body.drag_area, self.body.friction]),
                "the centre of mass must be finite, and drag and friction not negative",
            ),
            (
                (shares - 1.0).abs() < 1e-9 && self.axles.iter().all(|a| a.drive_share >= 0.0),
                "the drive shares must add up to 1",
            ),
            (
                !self.engine.torque.is_empty() && rising,
                "the torque curve needs points of increasing speed",
            ),
            (
                !self.gearbox.ratios.is_empty()
                    && positive(&self.gearbox.ratios)
                    && positive(&[self.gearbox.reverse, self.gearbox.final_drive]),
                "gear ratios must be positive",
            ),
            (
                gearbox.efficiency > 0.0
                    && gearbox.efficiency <= 1.0
                    && not_negative(&[gearbox.shift_time])
                    && 0.0 < gearbox.shift_down_rpm
                    && gearbox.shift_down_rpm < gearbox.shift_up_rpm
                    && gearbox.shift_up_rpm <= self.engine.max_rpm,
                "the gearbox needs 0 < efficiency <= 1 and 0 < shift down < shift up <= max rpm",
            ),
            (
                0.0 < self.engine.idle_rpm
                    && self.engine.idle_rpm <= self.engine.launch_rpm
                    && self.engine.launch_rpm <= self.engine.clutch_rpm
                    && self.engine.clutch_rpm <= self.engine.max_rpm,
                "engine speeds must satisfy 0 < idle <= launch <= clutch <= max",
            ),
            (
                positive(&[
                    self.tyre.grip,
                    self.tyre.peak_slip_ratio,
                    self.tyre.peak_slip_angle,
                    self.tyre.relaxation_long,
                    self.tyre.relaxation_lat,
                    self.tyre.reference_load,
                ]) && shape(self.tyre.shape_long)
                    && shape(self.tyre.shape_lat),
                "tyre values must be positive and the curve shapes between 1 and 2",
            ),
        ];
        match rules.iter().find(|(holds, _)| !holds) {
            Some((_, what)) => Err(ConfigError::Invalid(what)),
            None => Ok(()),
        }?;
        self.shell.map_or(Ok(()), |shell| {
            let body = &self.body;
            shell.check(body.half_extents, body.mass, body.centre_of_mass, None)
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

    /// The car standing on `ground`, turned by `rotation`. It heads towards -z when unturned.
    pub fn vehicle(&self, ground: DVec3, rotation: DQuat) -> VehicleSpec {
        let body = &self.body;
        let centre_of_mass = DVec3::from_array(body.centre_of_mass);
        let half = DVec3::from_array(body.half_extents);
        let mut models: Vec<Box<dyn ForceModel>> = vec![
            Box::new(Car::new(self)),
            Box::new(Drag::new(body.drag_area, centre_of_mass)),
        ];
        if let Some(buoyancy) = &self.buoyancy {
            models.push(Box::new(Floating::new(half, buoyancy)));
        }
        if let Some(outboard) = self.outboard {
            // After the car, whose engine is the first in the telemetry.
            models.push(Box::new(Outboard::new(outboard)));
        }
        VehicleSpec {
            centre_of_mass,
            friction: body.friction,
            position: ground + rotation * DVec3::Y * self.ride_height(),
            rotation,
            models,
            ..VehicleSpec::cuboid(half, body.mass)
        }
    }
}
