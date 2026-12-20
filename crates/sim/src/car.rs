//! A car's running gear: axles with wheels, engine, brakes and steering.

use glam::DVec3;

use crate::drivetrain::Drivetrain;
use crate::wheel::{Torques, Wheel};
use crate::{
    AxleConfig, Body, BrakeConfig, CarConfig, EngineTelemetry, ForceModel, GRAVITY, MountId,
    SteeringConfig, Step, TractionConfig,
};

struct Axle {
    config: AxleConfig,
    /// Left and right.
    wheels: [Wheel; 2],
}

/// Everything that makes a hull drive: a [`ForceModel`] built from a [`CarConfig`].
pub struct Car {
    axles: Vec<Axle>,
    drivetrain: Drivetrain,
    steering: SteeringConfig,
    brakes: BrakeConfig,
    traction: TractionConfig,
    /// Distance between the first and last axle, in metres.
    wheelbase: f64,
    /// Position of the last axle behind the centre, in metres.
    rear: f64,
    /// Lateral acceleration the tyres can give on a good road, in m/s².
    cornering: f64,
    steer: f64,
    centre: Option<MountId>,
}

impl Car {
    /// Builds the running gear described by `config`.
    pub fn new(config: &CarConfig) -> Self {
        let axles = config
            .axles
            .iter()
            .map(|axle| {
                let wheel = |side: f64| {
                    let top = DVec3::new(side * axle.half_track, axle.height, axle.position);
                    Wheel::new(top, axle.suspension, config.wheel, config.tyre)
                };
                Axle {
                    config: axle.clone(),
                    wheels: [wheel(-1.0), wheel(1.0)],
                }
            })
            .collect();
        let positions = || config.axles.iter().map(|axle| axle.position);
        let rear = positions().fold(f64::MIN, f64::max);
        let wheelbase = rear - positions().fold(f64::MAX, f64::min);
        Self {
            axles,
            traction: config.traction,
            wheelbase,
            rear,
            cornering: config.tyre.grip * GRAVITY,
            drivetrain: Drivetrain::new(config.engine.clone(), config.gearbox.clone()),
            steering: config.steering,
            brakes: config.brakes,
            steer: 0.0,
            centre: None,
        }
    }

    /// Turns the road wheels towards what the steering wheel asks, at a limited rate. `ahead` is
    /// the speed of the car along its nose, `aside` the speed of its rear axle to the right: a
    /// tail that moves sideways tells a slide from an ordinary turn.
    fn turn_wheels(&mut self, steering: f64, ahead: f64, aside: f64, dt: f64) {
        let s = &self.steering;
        let mut lock = s.max_angle.to_radians();
        if s.aid_slip > 0.0 && ahead.abs() > 1.0 {
            // The angle of the tightest turn the tyres can hold at this speed, plus their slip.
            let mut useful =
                (self.wheelbase * self.cornering / ahead.powi(2)).atan() + s.aid_slip.to_radians();
            // Steering towards where the car is going, to catch a slide, needs more.
            if steering * aside > 0.0 {
                useful += aside.abs().atan2(ahead.abs());
            }
            lock = lock.min(useful);
        }
        let change = s.rate.to_radians() * dt;
        self.steer += (steering * lock - self.steer).clamp(-change, change);
    }

    /// Share of the engine torque the traction control lets through.
    fn traction(&self) -> f64 {
        if self.traction.limit <= 0.0 {
            return 1.0;
        }
        let worst = self
            .axles
            .iter()
            .filter(|axle| axle.config.drive_share > 0.0)
            .flat_map(|axle| &axle.wheels)
            .map(Wheel::saturation)
            .fold(0.0, f64::max);
        (1.0 - (worst - self.traction.limit) / 0.5).clamp(0.0, 1.0)
    }
}

impl ForceModel for Car {
    fn attach(&mut self, body: &mut dyn Body) {
        self.centre = Some(body.attach(DVec3::ZERO));
        for axle in &mut self.axles {
            for wheel in &mut axle.wheels {
                wheel.attach(body);
            }
        }
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let centre = step.body.mount(self.centre.expect("attached at spawn"));
        let speed = centre.velocity.dot(centre.rotation * DVec3::NEG_Z);
        let controls = step.controls;
        let radius = self.axles[0].wheels[0].radius();

        let tail = centre.position + centre.rotation * (DVec3::Z * self.rear);
        let aside = step.body.velocity_at(tail).dot(centre.rotation * DVec3::X);
        self.turn_wheels(controls.steering, speed, aside, step.dt);
        self.drivetrain
            .select(step.dt, speed, controls.reverse, radius);

        // Speed of the driven wheels, each axle weighted by its share of the drive.
        let driven: f64 = self
            .axles
            .iter()
            .map(|axle| {
                axle.config.drive_share * (axle.wheels[0].spin() + axle.wheels[1].spin()) / 2.0
            })
            .sum();
        // Pulling the handbrake also disengages the clutch: the engine can be revved at a
        // standstill and does not fight the brake.
        let engine = if controls.handbrake > 0.5 {
            self.drivetrain.declutched(controls.throttle)
        } else {
            self.drivetrain.drive(driven, controls.throttle)
        };
        let rpm = self.drivetrain.rev(step.dt, engine.rpm);
        let traction = self.traction();

        for axle in &mut self.axles {
            let config = &axle.config;
            let readings = [axle.wheels[0].sense(step), axle.wheels[1].sense(step)];
            // The anti-roll bar moves load to the wheel that is squeezed more.
            let roll = config.anti_roll * (readings[0].compression - readings[1].compression);
            // An open differential gives both wheels the same torque; a limited-slip one also
            // drags the faster wheel and helps the slower.
            let slip = config.limited_slip * (axle.wheels[1].spin() - axle.wheels[0].spin());
            let share = config.drive_share / 2.0;
            let steer = if config.steered { self.steer } else { 0.0 };

            for (i, wheel) in axle.wheels.iter_mut().enumerate() {
                let side = if i == 0 { 1.0 } else { -1.0 };
                let load = (wheel.spring_force(&readings[i]) + side * roll).max(0.0);

                // Anti-lock braking lets go of a wheel that is about to lock.
                let locking = self.brakes.anti_lock
                    && speed.abs() > 2.0
                    && wheel.slip_ratio() * speed.signum() < -self.brakes.anti_lock_slip;
                let brake = if locking {
                    0.0
                } else {
                    controls.brake * config.brake_torque
                };
                let torques = Torques {
                    drive: traction * share * engine.drive
                        + if config.drive_share > 0.0 {
                            side * slip
                        } else {
                            0.0
                        },
                    resist: brake
                        + controls.handbrake * config.handbrake_torque
                        + share * engine.resist,
                    inertia: share * engine.inertia,
                };
                wheel.roll(step, &readings[i], load, steer, torques);
            }
        }

        step.telemetry.braking = controls.brake > 0.0;
        step.telemetry.engines.push(EngineTelemetry {
            speed: rpm * std::f64::consts::TAU / 60.0,
            thrust: 0.0,
            gear: self.drivetrain.gear(),
            throttle: controls.throttle,
        });
    }

    fn reset(&mut self) {
        self.steer = 0.0;
        self.drivetrain.reset();
        for axle in &mut self.axles {
            for wheel in &mut axle.wheels {
                wheel.reset();
            }
        }
    }
}
