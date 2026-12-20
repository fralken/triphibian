//! Keyboard and gamepad, and the demo driver.
//!
//! Pedals behave as in most driving games: the brake pedal, pressed again when nearly stopped,
//! engages reverse and then drives backwards, while the throttle brakes until it is pressed again
//! to go forwards. The simulation itself only knows pedals and a gear selector.
//!
//! A key is all or nothing, so the steering it asks for builds up while it is held and goes back
//! faster when it is let go. A gamepad stick is used as it is.

use bevy::{input::InputSystems, prelude::*};
use triphibian_sim::{Controls, DVec3};

use crate::physics::Physics;

/// Below this speed, in m/s, a fresh press of a pedal changes direction.
const NEARLY_STOPPED: f64 = 1.0;
/// Travel of an analog trigger that counts as pressing it.
const PRESSED: f64 = 0.1;
/// How much faster the keys bring the steering back to the centre than they turn it away.
const RETURN: f64 = 2.5;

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
        if self.demo {
            app.add_systems(FixedPreUpdate, demo_drive);
        } else {
            app.add_systems(PreUpdate, read_controls.after(InputSystems));
        }
        app.add_systems(Update, (reset_car, pause));
    }
}

/// What must be remembered between frames to turn keys and pedals into controls.
#[derive(Resource, Default)]
struct Pedals {
    steer_time: f64,
    /// Steering held by the keys, from -1 to 1.
    steering: f64,
    reverse: bool,
    gas_down: bool,
    back_down: bool,
}

impl Pedals {
    /// Moves the steering towards what the keys ask: -1, 0 or 1.
    fn steer(&mut self, keys: f64, dt: f64) -> f64 {
        let now = self.steering;
        let back = keys == 0.0 || now * keys < 0.0;
        let step = dt * if back { RETURN } else { 1.0 } / self.steer_time.max(0.01);
        let next = now + (keys - now).clamp(-step, step);
        // Changing sides stops at the centre, and goes on from there at the slower rate.
        self.steering = if now * keys < 0.0 && next * keys > 0.0 {
            0.0
        } else {
            next
        };
        self.steering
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
    let car = physics.car;
    physics.sim.set_controls(car, controls);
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
    let car = physics.car;
    physics.sim.set_controls(car, controls);
}

/// R or Select goes back to the start; T or Y puts the car on its wheels where it is.
fn reset_car(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut physics: ResMut<Physics>,
) {
    let pad = |button| gamepads.iter().any(|pad| pad.just_pressed(button));
    if keys.just_pressed(KeyCode::KeyR) || pad(GamepadButton::Select) {
        physics.place(0.0, 0.0, 0.0);
    } else if keys.just_pressed(KeyCode::KeyT) || pad(GamepadButton::North) {
        let state = physics.state();
        let nose = state.rotation * DVec3::NEG_Z;
        let yaw = (-nose.x).atan2(-nose.z);
        physics.place(state.position.x, state.position.z, yaw);
    }
}

/// P or Start freezes time.
fn pause(
    keys: Res<ButtonInput<KeyCode>>,
    gamepads: Query<&Gamepad>,
    mut time: ResMut<Time<Virtual>>,
) {
    if keys.just_pressed(KeyCode::KeyP)
        || gamepads
            .iter()
            .any(|pad| pad.just_pressed(GamepadButton::Start))
    {
        if time.is_paused() {
            time.unpause();
        } else {
            time.pause();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
