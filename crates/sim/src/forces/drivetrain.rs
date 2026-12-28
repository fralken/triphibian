//! Engine and automatic gearbox.

use serde::Deserialize;

use crate::ConfigError;
use crate::error::{not_negative, positive, require};

/// Engine speed per wheel angular speed: rad/s to revolutions per minute.
const RPM: f64 = 60.0 / std::f64::consts::TAU;
/// Time after a change before the gearbox changes again, in seconds.
const SETTLE: f64 = 0.5;
/// Speed below which the gearbox accepts a change of direction, in m/s.
const STOPPED: f64 = 1.0;
/// How fast the engine can pick up and lose speed, in rpm per second.
const REV_UP: f64 = 7000.0;
const REV_DOWN: f64 = 12_000.0;

/// An engine with its torque curve.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineConfig {
    /// Lowest running speed, in rpm.
    pub idle_rpm: f64,
    /// Speed of the rev limiter, in rpm.
    pub max_rpm: f64,
    /// Speed the engine takes at a standing start with full throttle, while the clutch slips, in
    /// rpm.
    pub launch_rpm: f64,
    /// Speed at which the clutch is fully home in first gear with full throttle, in rpm: from
    /// `launch_rpm` the engine climbs with the car until it meets the wheels here.
    pub clutch_rpm: f64,
    /// Moment of inertia of the rotating parts, in kg m².
    pub inertia: f64,
    /// Torque holding back the car at full speed with the throttle closed, in N m.
    pub braking_torque: f64,
    /// Full-throttle torque as `[rpm, N m]` pairs, by increasing speed.
    pub torque: Vec<[f64; 2]>,
}

impl EngineConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[
            (
                !self.torque.is_empty()
                    && self.torque.iter().flatten().all(|v| v.is_finite())
                    && self.torque.windows(2).all(|p| p[0][0] < p[1][0]),
                "the torque curve needs points of increasing speed",
            ),
            (
                0.0 < self.idle_rpm
                    && self.idle_rpm <= self.launch_rpm
                    && self.launch_rpm <= self.clutch_rpm
                    && self.clutch_rpm <= self.max_rpm
                    && self.max_rpm.is_finite(),
                "engine speeds must satisfy 0 < idle <= launch <= clutch <= max",
            ),
            (
                not_negative(&[self.inertia, self.braking_torque]),
                "the inertia and the braking torque of the engine cannot be negative",
            ),
        ])
    }
}

/// An automatic gearbox and final drive.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GearboxConfig {
    /// Forward ratios, first gear first.
    pub ratios: Vec<f64>,
    /// Reverse ratio.
    pub reverse: f64,
    /// Ratio of the final drive.
    pub final_drive: f64,
    /// Share of the engine torque that reaches the wheels.
    pub efficiency: f64,
    /// Changes up above this engine speed, in rpm.
    pub shift_up_rpm: f64,
    /// Changes down below this engine speed, in rpm.
    pub shift_down_rpm: f64,
    /// Time without drive during a change, in seconds.
    pub shift_time: f64,
}

impl GearboxConfig {
    /// Refuses values that make no physical sense behind an engine that turns up to `max_rpm`.
    pub(crate) fn check(&self, max_rpm: f64) -> Result<(), ConfigError> {
        require(&[
            (
                !self.ratios.is_empty()
                    && positive(&self.ratios)
                    && positive(&[self.reverse, self.final_drive]),
                "gear ratios must be positive",
            ),
            (
                self.efficiency > 0.0
                    && self.efficiency <= 1.0
                    && not_negative(&[self.shift_time])
                    && 0.0 < self.shift_down_rpm
                    && self.shift_down_rpm < self.shift_up_rpm
                    && self.shift_up_rpm <= max_rpm,
                "the gearbox needs 0 < efficiency <= 1 and 0 < shift down < shift up <= max rpm",
            ),
        ])
    }
}

/// What the engine and gearbox give the driven wheels during one step, all together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EngineOutput {
    /// Torque at the wheels, in N m, positive forwards.
    pub drive: f64,
    /// Engine braking at the wheels, in N m.
    pub resist: f64,
    /// Inertia of the engine seen from the wheels, in kg m².
    pub inertia: f64,
    /// Engine speed in rpm.
    pub rpm: f64,
}

/// Engine and gearbox together.
#[derive(Clone, Debug)]
pub struct Drivetrain {
    engine: EngineConfig,
    gearbox: GearboxConfig,
    gear: i8,
    /// Time since the last change of gear.
    since_change: f64,
    /// Whether a gear has been chosen since the start or the last reset.
    running: bool,
    /// Engine speed as last reported, in rpm.
    shown: Option<f64>,
}

impl Drivetrain {
    /// In first gear, ready to start.
    pub fn new(engine: EngineConfig, gearbox: GearboxConfig) -> Self {
        Self {
            engine,
            gearbox,
            gear: 1,
            since_change: SETTLE,
            running: false,
            shown: None,
        }
    }

    /// Engaged gear: 1 upwards, -1 for reverse.
    pub fn gear(&self) -> i8 {
        self.gear
    }

    /// Back to first gear.
    pub fn reset(&mut self) {
        self.gear = 1;
        self.since_change = SETTLE;
        self.running = false;
        self.shown = None;
    }

    /// Goes on in the gear of the one before, or in the highest there is.
    pub fn take_over(&mut self, before: &Self) {
        self.gear = before.gear.min(self.gearbox.ratios.len() as i8);
        self.since_change = before.since_change;
        self.running = before.running;
        self.shown = before.shown;
    }

    /// The engine speed to show and to hear: it moves towards `rpm` no faster than an engine can,
    /// so that revs are seen to climb. The torque does not depend on it.
    pub fn rev(&mut self, dt: f64, rpm: f64) -> f64 {
        let next = self.shown.map_or(rpm, |now| {
            now + (rpm - now).clamp(-REV_DOWN * dt, REV_UP * dt)
        });
        self.shown = Some(next);
        next
    }

    /// Output with the clutch disengaged: the wheels get nothing and the engine revs freely.
    pub fn declutched(&self, throttle: f64) -> EngineOutput {
        let engine = &self.engine;
        EngineOutput {
            drive: 0.0,
            resist: 0.0,
            inertia: 0.0,
            rpm: engine.idle_rpm + throttle * (engine.max_rpm - engine.idle_rpm),
        }
    }

    /// Full-throttle torque at an engine speed, interpolated from the curve.
    pub fn full_torque(&self, rpm: f64) -> f64 {
        let curve = &self.engine.torque;
        let above = curve.partition_point(|point| point[0] < rpm);
        if above == 0 {
            curve[0][1]
        } else if above == curve.len() {
            curve[above - 1][1]
        } else {
            let ([low, from], [high, to]) = (curve[above - 1], curve[above]);
            from + (to - from) * (rpm - low) / (high - low)
        }
    }

    /// Total ratio from engine to wheels, negative in reverse.
    fn ratio(&self) -> f64 {
        let gear = if self.gear < 0 {
            -self.gearbox.reverse
        } else {
            self.gearbox.ratios[self.gear as usize - 1]
        };
        gear * self.gearbox.final_drive
    }

    /// Chooses direction and gear. `speed` is the forward speed of the car in m/s. Gears are
    /// chosen from the speed over the ground, so that spinning wheels do not change them.
    pub fn select(&mut self, dt: f64, speed: f64, reverse: bool, wheel_radius: f64) {
        if !self.running {
            // A car that starts already moving is in the gear for its speed.
            self.running = true;
            let top = self.gearbox.ratios.len() as i8;
            while self.gear < top
                && speed / wheel_radius * self.ratio() * RPM > self.gearbox.shift_up_rpm
            {
                self.gear += 1;
            }
        }
        self.since_change += dt;
        if reverse && self.gear > 0 && speed < STOPPED {
            self.gear = -1;
            self.since_change = 0.0;
        } else if !reverse && self.gear < 0 && speed > -STOPPED {
            self.gear = 1;
            self.since_change = 0.0;
        }
        if self.gear < 0 || self.since_change < self.gearbox.shift_time + SETTLE {
            return;
        }
        let rpm = speed / wheel_radius * self.ratio() * RPM;
        let top = self.gearbox.ratios.len() as i8;
        if rpm > self.gearbox.shift_up_rpm && self.gear < top {
            self.gear += 1;
            self.since_change = 0.0;
        } else if rpm < self.gearbox.shift_down_rpm && self.gear > 1 {
            self.gear -= 1;
            self.since_change = 0.0;
        }
    }

    /// Engine output when the driven wheels turn at `wheel_speed` rad/s.
    pub fn drive(&self, wheel_speed: f64, throttle: f64) -> EngineOutput {
        let engine = &self.engine;
        let ratio = self.ratio();
        let turned = wheel_speed * ratio * RPM;
        // With less throttle the clutch works at lower speeds.
        let eased = |rpm: f64| engine.idle_rpm + throttle * (rpm - engine.idle_rpm);
        let free = eased(engine.launch_rpm);
        // In first gear and reverse the clutch slips at a start: the engine runs faster than the
        // wheels ask, and the two come together as the car gathers speed. Higher gears are only
        // kept from stalling.
        let slipping = if self.gear.abs() == 1 {
            free + turned.max(0.0) * (1.0 - free / eased(engine.clutch_rpm))
        } else {
            free
        };
        let rpm = turned.max(slipping).min(engine.max_rpm);

        if self.since_change < self.gearbox.shift_time {
            return EngineOutput {
                drive: 0.0,
                resist: 0.0,
                inertia: 0.0,
                rpm,
            };
        }
        let torque = if turned < engine.max_rpm {
            self.full_torque(rpm) * throttle
        } else {
            0.0
        };
        let braking = if turned > engine.idle_rpm {
            (1.0 - throttle) * engine.braking_torque * (turned / engine.max_rpm).min(1.0)
        } else {
            0.0
        };
        EngineOutput {
            drive: torque * ratio * self.gearbox.efficiency,
            resist: braking * ratio.abs(),
            inertia: engine.inertia * ratio * ratio,
            rpm,
        }
    }
}
