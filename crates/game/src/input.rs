//! Keyboard and gamepad, and the demo driver.
//!
//! Pedals behave as in most driving games: the brake pedal, pressed again when nearly stopped,
//! engages reverse and then drives backwards, while the throttle brakes until it is pressed again
//! to go forwards. The simulation itself only knows pedals and a gear selector.
//!
//! A key is all or nothing, so the steering it asks for builds up while it is held and goes back
//! faster when it is let go. A gamepad stick is used as it is.
//!
//! An aircraft has a throttle lever, which stays where it is put, and a stick and rudder that
//! build up like the steering. The lever of a helicopter springs back to the middle, where it holds
//! its height.

use bevy::{input::InputSystems, prelude::*};
use triphibian_sim::{Controls, DVec3};

use crate::menu::menu_closed;
use crate::physics::Physics;
use crate::session::Kept;

/// Below this speed, in m/s, a fresh press of a pedal changes direction.
const NEARLY_STOPPED: f64 = 1.0;
/// Travel of an analog trigger that counts as pressing it.
const PRESSED: f64 = 0.1;
/// How much faster the keys bring the steering back to the centre than they turn it away.
const RETURN: f64 = 2.5;
/// Seconds the throttle lever takes to go from idle to full.
const LEVER: f64 = 1.5;
/// Throttle of an aircraft that starts in the air.
const CRUISE: f64 = 0.6;

/// Lets go of all the controls, for another session.
pub fn forget(world: &mut World) {
    // The editor has none.
    let Some(time) = world.get_resource::<Stick>().map(|stick| stick.time) else {
        return;
    };
    world.insert_resource(Pedals {
        steer_time: time,
        ..Pedals::default()
    });
    world.insert_resource(Stick {
        time,
        ..Stick::default()
    });
}

pub struct InputPlugin {
    pub demo: bool,
    /// Seconds a steering key takes to reach full lock.
    pub steer_time: f64,
}

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Pedals {
            steer_time: self.steer_time,
            ..Pedals::default()
        });
        app.insert_resource(Stick {
            time: self.steer_time,
            ..Stick::default()
        });
        if self.demo {
            app.add_systems(
                FixedPreUpdate,
                (
                    demo_drive.run_if(driving),
                    demo_fly.run_if(flying),
                    demo_hover.run_if(hovering),
                ),
            );
        } else {
            app.add_systems(
                PreUpdate,
                (
                    read_controls.run_if(driving),
                    read_flight.run_if(flying),
                    read_hover.run_if(hovering),
                )
                    .run_if(menu_closed)
                    .after(InputSystems),
            );
        }
        app.add_systems(Update, (reset_vehicle, pause).run_if(menu_closed));
    }
}

fn driving(physics: Res<Physics>) -> bool {
    !physics.flies()
}

fn flying(physics: Res<Physics>) -> bool {
    physics.is_plane()
}

fn hovering(physics: Res<Physics>) -> bool {
    physics.helicopter().is_some()
}

/// A control moved by keys: all or nothing, so it builds up while a key is held and returns
/// faster when it is let go.
#[derive(Clone, Copy, Default)]
struct Ramp(f64);

impl Ramp {
    /// Moves towards what the keys ask: -1, 0 or 1. `time` is how long it takes to go from the
    /// centre to the end.
    fn toward(&mut self, keys: f64, time: f64, dt: f64) -> f64 {
        let now = self.0;
        let back = keys == 0.0 || now * keys < 0.0;
        let step = dt * if back { RETURN } else { 1.0 } / time.max(0.01);
        let next = now + (keys - now).clamp(-step, step);
        // Changing sides stops at the centre, and goes on from there at the slower rate.
        self.0 = if now * keys < 0.0 && next * keys > 0.0 {
            0.0
        } else {
            next
        };
        self.0
    }
}

/// What must be remembered between frames to turn keys and pedals into controls.
#[derive(Resource, Default)]
struct Pedals {
    steer_time: f64,
    /// Steering held by the keys, from -1 to 1.
    steering: Ramp,
    reverse: bool,
    gas_down: bool,
    back_down: bool,
}

impl Pedals {
    /// Moves the steering towards what the keys ask: -1, 0 or 1.
    fn steer(&mut self, keys: f64, dt: f64) -> f64 {
        self.steering.toward(keys, self.steer_time, dt)
    }

    /// Controls for the two pedals: `gas` asks to go forwards, `back` to slow down or go
    /// backwards. `speed` is the forward speed in m/s.
    fn press(&mut self, gas: f64, back: f64, speed: f64) -> Controls {
        let gas_tapped = gas > PRESSED && !self.gas_down;
        let back_tapped = back > PRESSED && !self.back_down;
        self.gas_down = gas > PRESSED;
        self.back_down = back > PRESSED;

        if back_tapped && speed < NEARLY_STOPPED {
            self.reverse = true;
        }
        if gas_tapped && speed > -NEARLY_STOPPED {
            self.reverse = false;
        }
        let (throttle, brake) = if self.reverse {
            (back, gas)
        } else {
            (gas, back)
        };
        Controls {
            throttle,
            brake,
            reverse: self.reverse,
            ..Controls::default()
        }
    }
}

fn read_controls(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    time: Res<Time>,
    mut pedals: ResMut<Pedals>,
    mut physics: ResMut<Physics>,
) {
    let held = |wanted: [KeyCode; 2]| f64::from(u8::from(keys.any_pressed(wanted)));
    let mut gas = held([KeyCode::KeyW, KeyCode::ArrowUp]);
    let mut back = held([KeyCode::KeyS, KeyCode::ArrowDown]);
    let turn =
        held([KeyCode::KeyD, KeyCode::ArrowRight]) - held([KeyCode::KeyA, KeyCode::ArrowLeft]);
    let mut steering = pedals.steer(turn, time.delta_secs_f64());
    let mut handbrake = f64::from(u8::from(keys.pressed(KeyCode::Space)));
    for pad in &gamepads {
        let axis = |input: GamepadButton| f64::from(pad.get(input).unwrap_or(0.0));
        gas = gas.max(axis(GamepadButton::RightTrigger2));
        back = back.max(axis(GamepadButton::LeftTrigger2));
        steering += f64::from(pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0));
        if pad.pressed(GamepadButton::South) {
            handbrake = 1.0;
        }
    }

    let speed = physics.forward_speed();
    let controls = Controls {
        steering,
        handbrake,
        ..pedals.press(gas, back, speed)
    };
    let car = physics.id;
    physics.sim.set_controls(car, controls);
}

/// What a pilot holds: the throttle lever and the stick and rudder, as keys move them.
#[derive(Resource, Default)]
struct Stick {
    /// Seconds a key takes to move the stick to the end.
    time: f64,
    pitch: Ramp,
    roll: Ramp,
    yaw: Ramp,
    /// The lever of a helicopter: 0 in the middle.
    lift: Ramp,
    /// Where the lever is, once it has been set.
    throttle: Option<f64>,
}

impl Stick {
    /// Pitch, roll and yaw, from -1 to 1. Pulling the stick back, which is the down arrow, raises the
    /// nose.
    fn read(
        &mut self,
        keys: &ButtonInput<KeyCode>,
        gamepads: &Query<&Gamepad>,
        dt: f64,
    ) -> [f64; 3] {
        let between = |more: KeyCode, less: KeyCode| {
            f64::from(i8::from(keys.pressed(more)) - i8::from(keys.pressed(less)))
        };
        let time = self.time;
        let mut pitch = self
            .pitch
            .toward(between(KeyCode::ArrowDown, KeyCode::ArrowUp), time, dt);
        let mut roll = self
            .roll
            .toward(between(KeyCode::ArrowRight, KeyCode::ArrowLeft), time, dt);
        let mut yaw = self
            .yaw
            .toward(between(KeyCode::KeyD, KeyCode::KeyA), time, dt);
        for pad in gamepads {
            let axis = |input: GamepadAxis| f64::from(pad.get(input).unwrap_or(0.0));
            pitch -= axis(GamepadAxis::LeftStickY);
            roll += axis(GamepadAxis::LeftStickX);
            // With the right bumper held the right stick looks round instead.
            if !pad.pressed(GamepadButton::RightTrigger) {
                yaw += axis(GamepadAxis::RightStickX);
            }
        }
        [pitch, roll, yaw].map(|v| v.clamp(-1.0, 1.0))
    }
}

/// A helicopter: the same stick and pedals, and a lever that goes back to the middle.
fn read_hover(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    time: Res<Time>,
    mut stick: ResMut<Stick>,
    mut physics: ResMut<Physics>,
) {
    let dt = time.delta_secs_f64();
    let [pitch, roll, yaw] = stick.read(&keys, &gamepads, dt);
    let held = |key: KeyCode| i8::from(keys.pressed(key));
    let ramp = stick.time;
    let mut lift = stick.lift.toward(
        f64::from(held(KeyCode::KeyW) - held(KeyCode::KeyS)),
        ramp,
        dt,
    );
    for pad in &gamepads {
        let trigger = |input: GamepadButton| f64::from(pad.get(input).unwrap_or(0.0));
        lift += trigger(GamepadButton::RightTrigger2) - trigger(GamepadButton::LeftTrigger2);
    }
    let helicopter = physics.id;
    physics.sim.set_controls(
        helicopter,
        Controls {
            throttle: 0.5 + 0.5 * lift.clamp(-1.0, 1.0),
            pitch,
            roll,
            yaw,
            ..Controls::default()
        },
    );
}

fn read_flight(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    time: Res<Time>,
    mut stick: ResMut<Stick>,
    mut physics: ResMut<Physics>,
) {
    let dt = time.delta_secs_f64();
    let held = |wanted: [KeyCode; 1]| f64::from(u8::from(keys.any_pressed(wanted)));
    // The lever starts at idle on the ground and part way up in the air. Where the aircraft starts
    // is what was asked for, not what its instruments say: they know nothing before the first
    // step and still describe the old place after a restart.
    let mut lever = stick.throttle.unwrap_or(if physics.starts_in_the_air() {
        CRUISE
    } else {
        0.0
    });
    lever += (held([KeyCode::KeyW]) - held([KeyCode::KeyS])) * dt / LEVER;
    let [pitch, roll, yaw] = stick.read(&keys, &gamepads, dt);
    let mut brake = held([KeyCode::Space]);
    for pad in &gamepads {
        let trigger = |input: GamepadButton| f64::from(pad.get(input).unwrap_or(0.0));
        lever += (trigger(GamepadButton::RightTrigger2) - trigger(GamepadButton::LeftTrigger2))
            * dt
            / LEVER;
        if pad.pressed(GamepadButton::South) {
            brake = 1.0;
        }
    }
    let lever = lever.clamp(0.0, 1.0);
    stick.throttle = Some(lever);

    let controls = Controls {
        throttle: lever,
        brake,
        // One key for both brakes: that of the air matters in flight, those of the wheels on the
        // ground.
        handbrake: if physics.air_brake().is_some() {
            brake
        } else {
            0.0
        },
        // On the ground the rudder pedals also steer the nose wheel.
        steering: yaw,
        pitch,
        roll,
        yaw,
        ..Controls::default()
    };
    let plane = physics.id;
    physics.sim.set_controls(plane, controls);
}

/// A scripted run up to speed and a handbrake turn, for screenshots and demonstrations.
fn demo_drive(mut physics: ResMut<Physics>) {
    let time = physics.sim.time();
    let mut controls = Controls::default();
    match time {
        t if t < 1.0 => {}
        // Straight ahead, past the ramp on its right side.
        t if t < 1.45 => {
            controls.throttle = 1.0;
            controls.steering = -0.5;
        }
        t if t < 1.9 => {
            controls.throttle = 1.0;
            controls.steering = 0.5;
        }
        t if t < 3.8 => controls.throttle = 1.0,
        t if t < 5.6 => {
            controls.steering = -0.9;
            controls.handbrake = 1.0;
        }
        _ => controls.throttle = 1.0,
    }
    let car = physics.id;
    physics.sim.set_controls(car, controls);
}

/// Attitude of an aircraft as a pilot reads it.
struct Attitude {
    /// Of the nose above the horizon, in radians.
    pitch: f64,
    /// Of the right wing below the horizon, in radians.
    bank: f64,
    /// Pitching up and rolling right, in rad/s.
    pitch_rate: f64,
    roll_rate: f64,
}

fn attitude(physics: &Physics) -> Attitude {
    let state = physics.state();
    let nose = state.rotation * DVec3::NEG_Z;
    let right = state.rotation * DVec3::X;
    let up = state.rotation * DVec3::Y;
    let rates = state.rotation.inverse() * state.angular_velocity;
    Attitude {
        pitch: nose.y.asin(),
        bank: (-right.y).atan2(up.y),
        pitch_rate: rates.x,
        roll_rate: -rates.z,
    }
}

/// Aims the stick at an attitude: the pitch and bank wanted, in radians, and the stick that
/// follows from them.
fn aim(attitude: &Attitude, pitch: f64, bank: f64) -> (f64, f64) {
    (
        (3.0 * (pitch - attitude.pitch) - 0.8 * attitude.pitch_rate).clamp(-1.0, 1.0),
        (2.0 * (bank - attitude.bank) - 0.5 * attitude.roll_rate).clamp(-1.0, 1.0),
    )
}

/// A scripted flight, for screenshots and demonstrations: take off from the start, climb, bank
/// hard so that the wing tips leave trails, and then pull up until the wing stalls. Starting in
/// the air, it banks at once.
fn demo_fly(
    mut physics: ResMut<Physics>,
    mut line: Kept<Option<(DVec3, DVec3, bool)>>,
    mut turned_at: Kept<Option<f64>>,
) {
    let time = physics.sim.time();
    let flight = physics.flight();
    let state = physics.state();
    let (origin, along, in_the_air) = *line.get().get_or_insert_with(|| {
        let nose = (state.rotation * DVec3::NEG_Z)
            .with_y(0.0)
            .normalize_or(DVec3::NEG_Z);
        (state.position, nose, flight.airborne)
    });
    let current = attitude(&physics);
    let mut controls = Controls {
        throttle: 1.0,
        ..Controls::default()
    };
    if time < 0.5 && !flight.airborne {
        controls.throttle = 0.0;
    }
    // Keeps to the line of the runway with the rudder, as a pilot does with the pedals.
    let aside = (state.position - origin).cross(along).y;
    let askew = state.rotation.mul_vec3(DVec3::NEG_Z).cross(along).y;
    let rudder = (-0.15 * aside - 4.0 * askew).clamp(-1.0, 1.0);
    if flight.above_ground < 2.0 {
        controls.steering = rudder;
        controls.yaw = rudder;
    }
    let turn_at = if in_the_air { 1.0 } else { 12.0 };
    let high = flight.airborne && flight.above_ground > 40.0;
    if high && time > turn_at {
        turned_at.get().get_or_insert(time);
    }
    let (pitch, roll) = if let (true, Some(from)) = (high, *turned_at.get()) {
        if time - from < 7.0 {
            // A hard turn: bank, and pull to hold the height.
            let (_, roll) = aim(&current, 0.0, 1.15);
            ((0.7 - 0.04 * state.velocity.y).clamp(0.0, 1.0), roll)
        } else {
            // Wings level and the stick all the way back: the wing stalls.
            let (_, roll) = aim(&current, 0.0, 0.0);
            (1.0, roll)
        }
    } else if physics.config.afloat() && flight.above_ground < 10.0 {
        // Nose up from the start, for the floats to slide, and between one wave and the next: they
        // dig in and turn the seaplane over if it comes down on their bows.
        aim(&current, 0.12, 0.0)
    } else if flight.airspeed > 32.0 {
        aim(&current, 0.17, 0.0)
    } else {
        (0.0, 0.0)
    };
    controls.pitch = pitch;
    controls.roll = roll;
    let plane = physics.id;
    physics.sim.set_controls(plane, controls);
}

/// A scripted flight of a helicopter: up, forwards, into a turn, and let go. Starting in the air, it
/// goes forwards at once.
fn demo_hover(mut physics: ResMut<Physics>) {
    let mut time = physics.sim.time();
    if physics.starts_in_the_air() {
        time += 5.0;
    }
    let (throttle, pitch, roll) = match time {
        t if t < 1.0 => (0.5, 0.0, 0.0),
        t if t < 5.0 => (1.0, 0.0, 0.0),
        t if t < 12.0 => (0.5, -1.0, 0.0),
        t if t < 18.0 => (0.5, -0.6, 0.7),
        _ => (0.5, 0.0, 0.0),
    };
    let helicopter = physics.id;
    physics.sim.set_controls(
        helicopter,
        Controls {
            throttle,
            pitch,
            roll,
            ..Controls::default()
        },
    );
}

/// R or Select goes back to the start; T or Y puts the vehicle on its wheels where it is, or on
/// the nearest dry land if it is over water.
fn reset_vehicle(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut physics: ResMut<Physics>,
    mut stick: ResMut<Stick>,
) {
    let pad = |button| gamepads.iter().any(|pad| pad.just_pressed(button));
    if keys.just_pressed(KeyCode::KeyR) || pad(GamepadButton::Select) {
        physics.restart();
        // The lever of an aircraft goes back to idle, or part way up if it starts in the air.
        stick.throttle = None;
    } else if keys.just_pressed(KeyCode::KeyT) || pad(GamepadButton::North) {
        // An aircraft taken elsewhere waits at idle: at cruise power it would run off.
        if physics.set_upright() && physics.is_plane() {
            stick.throttle = Some(0.0);
        }
    }
}

/// P freezes time.
fn pause(keys: Res<ButtonInput<KeyCode>>, mut time: ResMut<Time<Virtual>>) {
    if keys.just_pressed(KeyCode::KeyP) {
        if time.is_paused() {
            time.unpause();
        } else {
            time.pause();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use triphibian_sim::{EndlessWorld, Environment, HelicopterConfig, PlaneConfig, VehicleConfig};

    use super::*;
    use crate::scene::Scene;

    #[test]
    fn the_brake_pedal_reverses_only_when_pressed_again_at_rest() {
        let mut pedals = Pedals::default();
        // Braking from speed down to a stop, pedal held: the car just stays stopped.
        assert!(!pedals.press(0.0, 1.0, 20.0).reverse);
        let held = pedals.press(0.0, 1.0, 0.0);
        assert!(!held.reverse);
        assert_eq!((held.throttle, held.brake), (0.0, 1.0));
        // Released and pressed again: reverse.
        pedals.press(0.0, 0.0, 0.0);
        let again = pedals.press(0.0, 1.0, 0.0);
        assert!(again.reverse);
        assert_eq!((again.throttle, again.brake), (1.0, 0.0));
    }

    #[test]
    fn a_steering_key_turns_the_wheel_gradually_and_letting_go_is_quicker() {
        let mut pedals = Pedals {
            steer_time: 0.5,
            ..Pedals::default()
        };
        let mut hold =
            |key: f64, frames: usize| (0..frames).fold(0.0, |_, _| pedals.steer(key, 1.0 / 60.0));
        let tap = hold(1.0, 6);
        assert!((tap - 0.2).abs() < 1e-9, "{tap}");
        assert_eq!(hold(1.0, 30), 1.0);
        assert_eq!(hold(0.0, 13), 0.0);
        // From one lock to the other: quickly to the centre, then gradually away from it.
        hold(1.0, 30);
        let across = hold(-1.0, 18);
        assert!(across < 0.0 && across > -0.3, "{across}");
    }

    #[test]
    fn the_throttle_brakes_in_reverse_and_then_goes_forwards() {
        let mut pedals = Pedals::default();
        pedals.press(0.0, 1.0, 0.0);
        let braking = pedals.press(1.0, 0.0, -10.0);
        assert!(braking.reverse);
        assert_eq!((braking.throttle, braking.brake), (0.0, 1.0));
        pedals.press(0.0, 0.0, 0.0);
        let forwards = pedals.press(1.0, 0.0, 0.0);
        assert!(!forwards.reverse);
        assert_eq!(forwards.throttle, 1.0);
    }

    #[test]
    fn a_plane_taken_ashore_by_t_waits_with_its_throttle_at_idle() {
        let world = Arc::new(EndlessWorld::new(42));
        // Out at sea, where the usual seed has water.
        let sea = (1..)
            .map(|k| f64::from(k) * 100.0)
            .find(|x| world.height(*x, 0.0) < -5.0)
            .expect("there is sea to the east");
        let plane = VehicleConfig::Plane(PlaneConfig::standard());
        let at = Some((sea, 0.0, None));
        let physics = Physics::new(plane, &Scene::Endless(world), at, None);
        let mut app = App::new();
        app.insert_resource(physics)
            .insert_resource(Stick {
                throttle: Some(0.6),
                ..Stick::default()
            })
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, reset_vehicle);
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyT);
        app.update();
        assert_eq!(app.world().resource::<Stick>().throttle, Some(0.0));
    }

    #[test]
    fn the_lever_of_a_helicopter_goes_back_to_the_middle_when_the_keys_are_let_go() {
        let helicopter = VehicleConfig::Helicopter(HelicopterConfig::standard());
        let world = Scene::Endless(Arc::new(EndlessWorld::new(42)));
        let mut app = App::new();
        app.insert_resource(Physics::new(helicopter, &world, None, Some(100.0)))
            .insert_resource(Stick {
                time: 0.5,
                ..Stick::default()
            })
            .init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .add_systems(Update, read_hover);
        // Holds these keys for a second, and gives the lever, the stick and the pedals.
        let mut hold = |held: &[KeyCode]| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            keys.reset_all();
            held.iter().for_each(|key| keys.press(*key));
            for _ in 0..60 {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
                app.update();
            }
            let physics = app.world().resource::<Physics>();
            let c = physics.sim.controls(physics.id);
            [c.throttle, c.pitch, c.roll, c.yaw]
        };
        assert_eq!(hold(&[]), [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(hold(&[KeyCode::KeyW]), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(hold(&[]), [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(hold(&[KeyCode::KeyS]), [0.0, 0.0, 0.0, 0.0]);
        let away = [KeyCode::ArrowUp, KeyCode::ArrowRight, KeyCode::KeyA];
        assert_eq!(hold(&away), [0.5, -1.0, 1.0, -1.0]);
        assert_eq!(hold(&[]), [0.5, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn space_opens_the_air_brake_of_an_aircraft_that_has_one() {
        let pressed = |file: &str| {
            let vehicle = VehicleConfig::from_toml(file).expect("a sound file");
            let world = Scene::Endless(Arc::new(EndlessWorld::new(42)));
            let mut app = App::new();
            app.insert_resource(Physics::new(vehicle, &world, None, Some(300.0)))
                .init_resource::<Stick>()
                .init_resource::<Time>()
                .init_resource::<ButtonInput<KeyCode>>()
                .add_systems(Update, read_flight);
            app.world_mut()
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::Space);
            app.update();
            let physics = app.world().resource::<Physics>();
            let controls = physics.sim.controls(physics.id);
            (controls.brake, controls.handbrake)
        };
        let jet = include_str!("../../../assets/vehicles/jet.toml");
        let plane = include_str!("../../../assets/vehicles/plane.toml");
        assert_eq!(pressed(jet), (1.0, 1.0));
        assert_eq!(pressed(plane), (1.0, 0.0));
    }
}
