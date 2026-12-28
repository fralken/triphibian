//! An aid that holds a helicopter still when it is left alone.
//!
//! Without help a helicopter falls over within seconds, and flying it from keys that are down or up
//! is beyond anyone. With this aid the stick asks for a tilt, the lever for a climb and the pedals
//! for a rate of turning; let go, the helicopter stops over the ground and keeps its height. Like
//! [`Stabiliser`](crate::Stabiliser) it pushes nothing itself: it changes the controls that the
//! models after it see. See `docs/helicopter.md`.

use glam::DVec3;
use serde::Deserialize;

use super::model::same;
use crate::error::{positive, require};
use crate::{
    Body, ConfigError, ForceModel, GRAVITY, MountId, MountState, RotorConfig, Step, TailRotorConfig,
};

/// Rate of turning asked for each radian of tilt missing, in 1/s.
const TILT: f64 = 3.0;
/// How fast a rate of turning that is missing is made up for, in 1/s, by the disc and by the tail.
const TURN: f64 = 6.0;
const TAIL_TURN: f64 = 4.0;
/// Tilt against each m/s over the ground with the stick let go, in radians.
const STOP: f64 = 0.11;
/// The same for each metre drifted, which leans the helicopter into the wind.
const DRIFT: f64 = 0.03;
/// Most of that lean, in radians, and most of what stays of it once the stick is moved.
const MOST_LEAN: f64 = 0.25;
const KEPT_LEAN: f64 = 0.12;
/// Most tilt to stop, in degrees, when fast and when slow.
const MOST_TO_STOP: [f64; 2] = [8.0, 15.0];
/// Up to the first of these speeds, in m/s, it is slow; from the second it is fast.
const SLOW: [f64; 2] = [8.0, 16.0];
/// Lever for each m/s of climb missing, and for each metre.
const CLIMB: f64 = 0.10;
const CLIMB_BUILT_UP: f64 = 0.12;
/// Climb asked for each metre away from the height to hold, in 1/s, and its limits in m/s.
const HEIGHT: f64 = 0.8;
const MOST_TO_HEIGHT: [f64; 2] = [-2.0, 3.0];
/// Fastest that it sinks close to the ground, in m/s, and how much faster for each metre above it.
const TOUCH: f64 = 0.6;
const TOUCH_FROM: f64 = 0.45;
/// How far down it looks for the ground, in metres: beyond, it sinks as fast as it can.
const LOOK: f64 = 30.0;
/// With less than this under the skids, in metres, the helicopter stands.
const STANDING: f64 = 0.12;
/// How far from its middle the lever still asks for no climb, as a share of its way.
const MIDDLE: f64 = 0.02;
/// Rate of turning asked for each radian away from the course, in 1/s, and bank for the same when
/// fast, up to the most of it in radians.
const COURSE: f64 = 1.0;
const COURSE_BANK: f64 = 1.5;
const MOST_COURSE_BANK: f64 = 0.25;
/// Slower than this, in rad/s, a turn is over and the course is the one to keep.
const TURN_OVER: f64 = 0.1;
/// Climb missing, in m/s, from which the tilt is given up to keep the height.
const SINKING: f64 = 0.7;

/// What the controls of a helicopter ask for with this aid.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HoldConfig {
    /// Tilt with the stick at its end, ahead and across, in degrees.
    pub tilt: [f64; 2],
    /// Climb with the lever up, in m/s. In the middle it holds the height.
    pub climb: f64,
    /// How fast it sinks with the lever down, in m/s.
    pub sink: f64,
    /// Rate of turning with the pedals at their end, in degrees per second.
    pub turn: f64,
    /// How strongly the aid acts: 1 is usual.
    pub strength: f64,
}

impl HoldConfig {
    /// Refuses values that make no physical sense.
    pub(crate) fn check(&self) -> Result<(), ConfigError> {
        require(&[(
            positive(&self.tilt)
                && self.tilt.iter().all(|tilt| *tilt <= 60.0)
                && positive(&[self.climb, self.sink, self.turn, self.strength]),
            "an aid that holds a helicopter needs a tilt up to 60 degrees and positive rates and strength",
        )])
    }
}

/// What the aid must know of the helicopter: its gains follow from this.
#[derive(Clone, Copy, Debug)]
pub struct Held {
    /// In kg.
    pub mass: f64,
    /// Moments of inertia about the x (pitch), y (yaw) and z (roll) axes, in kg m².
    pub inertia: DVec3,
    /// Centre of mass, in hull coordinates.
    pub centre_of_mass: DVec3,
    /// Height of the bottom of the skids, in hull coordinates.
    pub bottom: f64,
}

/// How it moves, along its own axes.
struct Motion {
    /// Nose up and right side down, in radians.
    tilt: [f64; 2],
    /// The same, in rad/s.
    tilting: [f64; 2],
    /// Where the nose points, to the right of -z, in radians.
    heading: f64,
    /// Nose to the right, in rad/s.
    turning: f64,
    /// Over the ground, ahead and to the right, in m/s.
    speed: [f64; 2],
    /// Up component of the axis of the mast.
    upright: f64,
}

impl Motion {
    fn of(state: &MountState, body: &dyn Body) -> Self {
        let [right, up, nose] =
            [DVec3::X, DVec3::Y, DVec3::NEG_Z].map(|axis| state.rotation * axis);
        let turning = |arm: DVec3| body.velocity_at(state.position + arm) - state.velocity;
        let ahead = nose.with_y(0.0).normalize_or_zero();
        let across = DVec3::new(-ahead.z, 0.0, ahead.x);
        Self {
            tilt: [nose.y.clamp(-1.0, 1.0).asin(), (-right.y).atan2(up.y)],
            tilting: [turning(nose).dot(up), -turning(right).dot(up)],
            heading: nose.x.atan2(-nose.z),
            turning: turning(nose).dot(right),
            speed: [state.velocity.dot(ahead), state.velocity.dot(across)],
            upright: up.y,
        }
    }
}

/// The aid. It must come before the models that read the controls.
pub struct Hold {
    config: HoldConfig,
    held: Held,
    mount: Option<MountId>,
    /// Travel of the stick for each rad/s missing, ahead and across, and of the pedals.
    gains: [f64; 2],
    tail_gain: f64,
    /// Where the lever holds the weight.
    hover: f64,
    memory: Memory,
}

/// What the aid builds up as it goes.
#[derive(Clone, Copy, Debug, Default)]
struct Memory {
    /// Travel of the stick, ahead and across, and of the pedals.
    stick: [f64; 2],
    pedals: f64,
    /// Travel of the lever; not known before the first step.
    lever: Option<f64>,
    /// Lean against the wind, ahead and to the right, in radians.
    lean: [f64; 2],
    /// Where the nose must point, while neither stick nor pedals ask for a turn, in radians.
    course: Option<f64>,
    /// Height to hold, while the lever is in the middle.
    height: Option<f64>,
    /// Climb missing over the last moments, in m/s.
    missing: f64,
}

/// The share of the way of `value` from `from` to `to`.
fn between(value: f64, from: f64, to: f64) -> f64 {
    ((value - from) / (to - from)).clamp(0.0, 1.0)
}

impl Hold {
    /// The aid for a helicopter with these rotors.
    pub fn new(
        config: HoldConfig,
        held: Held,
        rotor: &RotorConfig,
        tail: &TailRotorConfig,
    ) -> Self {
        // What the disc turns the hull with, for each radian it leans.
        let height = rotor.position[1] - held.centre_of_mass.y;
        let moment = held.mass * GRAVITY * height + rotor.stiffness;
        let disc =
            |inertia: f64| config.strength * TURN * inertia / moment / rotor.cyclic.to_radians();
        let arm = (tail.position[2] - held.centre_of_mass.z).abs().max(0.1);
        Self {
            config,
            held,
            mount: None,
            gains: [disc(held.inertia.x), disc(held.inertia.z)],
            tail_gain: TAIL_TURN * held.inertia.y / (arm * tail.thrust),
            hover: rotor.hover(held.mass),
            memory: Memory::default(),
        }
    }

    /// Height of the skids over what is under them, looking no further than [`LOOK`], and whether
    /// that is water.
    fn clearance(&self, state: &MountState, step: &Step<'_>) -> (f64, bool) {
        let under = self.held.centre_of_mass.y - self.held.bottom;
        let at = state.position;
        let ground = step
            .ground
            .cast(at, DVec3::NEG_Y, under + LOOK)
            .map_or(under + LOOK, |hit| hit.distance);
        let level = if at.y - ground > step.environment.highest_water() {
            None
        } else {
            step.environment.water_level(at.x, at.z, step.time)
        };
        let water = level.map_or(f64::INFINITY, |level| at.y - level);
        (ground.min(water) - under, water < ground)
    }

    /// How far the nose is from the course to keep, in radians to the right; 0 while a turn is
    /// asked for or not over yet.
    fn off_course(&mut self, stick: f64, pedals: f64, motion: &Motion) -> f64 {
        let course = &mut self.memory.course;
        if stick.abs().max(pedals.abs()) > MIDDLE {
            *course = None;
        } else if course.is_none() && motion.turning.abs() < TURN_OVER {
            *course = Some(motion.heading);
        }
        course.map_or(0.0, |course| {
            let off = course - motion.heading;
            off.sin().atan2(off.cos())
        })
    }

    /// The tilt to ask for, nose up and right side down, in radians.
    fn tilt_asked(
        &mut self,
        stick: [f64; 2],
        off_course: f64,
        motion: &Motion,
        standing: bool,
        dt: f64,
    ) -> [f64; 2] {
        // Leaning over takes from the lift: at the limit of the engine the height comes first.
        let kept = (1.0 - 0.3 * (self.memory.missing - SINKING)).clamp(0.0, 1.0);
        let [most_ahead, most_across] = self.config.tilt.map(f64::to_radians);
        let mut asked = [stick[0] * most_ahead, stick[1] * most_across];
        // Leaning back slows it down, which does not cost height.
        asked[0] = asked[0].max(asked[0] * kept);
        asked[1] *= 0.4 + 0.6 * kept;

        let speed = motion.speed[0].hypot(motion.speed[1]);
        let slow = 1.0 - between(speed, SLOW[0], SLOW[1]);
        // Fast, it banks to come back on its course.
        asked[1] +=
            (1.0 - slow) * (COURSE_BANK * off_course).clamp(-MOST_COURSE_BANK, MOST_COURSE_BANK);
        for k in 0..2 {
            let let_go = 1.0 - (6.0 * stick[k].abs()).min(1.0);
            // It slows down ahead from any speed; across only when slow, or it could not bank.
            let acting = if k == 0 { let_go } else { let_go * slow };
            let gentle = if k == 0 { slow } else { 1.0 };
            let most =
                (MOST_TO_STOP[0] + (MOST_TO_STOP[1] - MOST_TO_STOP[0]) * gentle).to_radians();
            let v = motion.speed[k];
            let lean = &mut self.memory.lean[k];
            if acting < 0.5 {
                *lean = (*lean * (1.0 - dt)).clamp(-KEPT_LEAN, KEPT_LEAN);
            } else if standing {
                *lean *= 1.0 - dt;
            } else if v.abs() < 3.0 {
                *lean = (*lean + DRIFT * v * dt).clamp(-MOST_LEAN, MOST_LEAN);
            }
            // Nose up to stop going ahead, but left side down to stop going right.
            let sense = if k == 0 { 1.0 } else { -1.0 };
            asked[k] += sense * acting * (STOP * v + *lean).clamp(-most, most);
        }
        asked
    }

    /// The pedals that turn the nose as asked. Fast, a bank turns it too. With its skids on the
    /// `ground` there is nothing to learn from how it turns.
    fn pedals(
        &mut self,
        pedals: f64,
        off_course: f64,
        motion: &Motion,
        ground: bool,
        dt: f64,
    ) -> f64 {
        let [ahead, across] = motion.speed;
        let speed = ahead.hypot(across);
        let fast = between(speed, 8.0, 18.0);
        let speed = speed.max(8.0);
        let banked = GRAVITY * motion.tilt[1].tan().clamp(-2.0, 2.0) / speed;
        // And the nose is brought round to where it is going.
        let slipping = 0.6 * across / speed;
        let asked = self.config.turn.to_radians() * pedals * (1.0 - 0.6 * fast)
            + (1.0 - fast) * COURSE * off_course
            + fast * (banked + slipping);
        let missing = asked - motion.turning;
        if !ground {
            let more = 2.0 * self.tail_gain * missing * dt;
            self.memory.pedals = (self.memory.pedals + more).clamp(-0.9, 0.9);
        }
        self.tail_gain * missing + self.memory.pedals
    }

    /// The lever that gives the climb asked by a lever from -1 to 1.
    fn lever(&mut self, asked: f64, state: &MountState, clearance: f64, dt: f64) -> f64 {
        let c = &self.config;
        let standing = clearance < STANDING;
        let lever = self
            .memory
            .lever
            .unwrap_or(if standing { 0.0 } else { self.hover });
        let mut climb = asked * if asked > 0.0 { c.climb } else { c.sink };
        climb = climb.max(-(TOUCH + TOUCH_FROM * clearance.max(0.0)));
        if asked.abs() < MIDDLE && !standing {
            // The height it will have stopped at, not the one where the key was let go.
            let height = self
                .memory
                .height
                .get_or_insert(state.position.y + 0.4 * state.velocity.y);
            let [down, up] = MOST_TO_HEIGHT;
            climb += (HEIGHT * (*height - state.position.y)).clamp(down, up);
        } else {
            self.memory.height = None;
        }
        let missing = climb - state.velocity.y;
        self.memory.missing += (missing - self.memory.missing) * dt / 0.3;
        if standing && asked <= MIDDLE {
            // Down, the blades go flat.
            let flatter = (lever - 0.5 * dt).max(0.0);
            self.memory.lever = Some(flatter);
            return flatter;
        }
        let wanted = CLIMB * missing + lever;
        // With the lever at its end, going on would only have to be undone later.
        let more = if (0.0..1.0).contains(&wanted) || wanted * missing < 0.0 {
            CLIMB_BUILT_UP * missing * dt
        } else {
            0.0
        };
        self.memory.lever = Some(lever + more);
        wanted
    }
}

impl ForceModel for Hold {
    fn attach(&mut self, body: &mut dyn Body) {
        self.mount = Some(body.attach(self.held.centre_of_mass));
    }

    fn apply(&mut self, step: &mut Step<'_>) {
        let state = step.body.mount(self.mount.expect("attached at spawn"));
        let motion = Motion::of(&state, step.body);
        let (clearance, over_water) = self.clearance(&state, step);
        let standing = clearance < STANDING;
        let climb = 2.0 * step.controls.throttle - 1.0;
        // Until it is asked to climb the disc stays level: leaning, it would push it over.
        let resting = standing && climb <= MIDDLE;
        let (stick, pedals) = if resting {
            ([0.0; 2], 0.0)
        } else {
            ([step.controls.pitch, step.controls.roll], step.controls.yaw)
        };

        let off_course = self.off_course(stick[1], pedals, &motion);
        let asked = self.tilt_asked(stick, off_course, &motion, standing, step.dt);
        let mut moved = [0.0; 2];
        for k in 0..2 {
            let rate = self.config.strength * TILT * (asked[k] - motion.tilt[k]);
            let missing = rate - motion.tilting[k];
            let built_up = &mut self.memory.stick[k];
            if standing {
                *built_up *= 1.0 - 2.0 * step.dt;
            } else {
                let more = 1.5 * self.gains[k] * missing * step.dt;
                *built_up = (*built_up + more).clamp(-0.6, 0.6);
            }
            if !resting {
                moved[k] = self.gains[k] * missing + *built_up;
            }
        }
        [step.controls.pitch, step.controls.roll] = moved.map(|v| v.clamp(-1.0, 1.0));
        let on_the_ground = standing && !over_water;
        step.controls.yaw = self
            .pedals(pedals, off_course, &motion, on_the_ground, step.dt)
            .clamp(-1.0, 1.0);
        step.controls.throttle = if motion.upright < 0.2 {
            // On its side or beyond, lift would only throw it about.
            self.memory.lever = Some(0.0);
            0.0
        } else {
            self.lever(climb, &state, clearance, step.dt)
                .clamp(0.0, 1.0)
        };
    }

    fn reset(&mut self) {
        self.memory = Memory::default();
    }

    fn take_over(&mut self, before: &dyn ForceModel) {
        if let Some(before) = same::<Self>(before) {
            self.memory = before.memory;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_aid_that_asks_for_nonsense_is_refused() {
        let usual = HoldConfig {
            tilt: [25.0, 40.0],
            climb: 8.0,
            sink: 6.0,
            turn: 80.0,
            strength: 1.0,
        };
        assert!(usual.check().is_ok());
        for wrong in [
            HoldConfig {
                tilt: [25.0, 80.0],
                ..usual
            },
            HoldConfig { sink: 0.0, ..usual },
            HoldConfig {
                strength: f64::NAN,
                ..usual
            },
        ] {
            assert!(wrong.check().is_err(), "{wrong:?}");
        }
    }
}
