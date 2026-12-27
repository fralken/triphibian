//! The helicopter: what the rotor does, and that it can be flown from keys that are down or up.
//!
//! Run with `--nocapture` to see the measured values.

use std::time::Instant;

use triphibian_sim::{
    Controls, DQuat, DVec3, Environment, Fluid, HelicopterConfig, STEP, SeaWorld, Simulation,
    Surface, SurfaceKind, VehicleId, VehicleSpec, Waves,
};

/// Ground that rises towards +x, under a wind with gusts of a third of its speed.
#[derive(Clone, Copy)]
struct Place {
    wind: f64,
    slope: f64,
}

const CALM: Place = Place {
    wind: 0.0,
    slope: 0.0,
};
const WINDY: Place = Place {
    wind: 8.0,
    slope: 0.0,
};

impl Environment for Place {
    fn height(&self, x: f64, _z: f64) -> f64 {
        self.slope * x
    }

    fn surface(&self, _x: f64, _z: f64) -> Surface {
        Surface {
            friction: 1.0,
            kind: SurfaceKind::Asphalt,
        }
    }

    fn water_level(&self, _x: f64, _z: f64, _time: f64) -> Option<f64> {
        None
    }

    fn highest_water(&self) -> f64 {
        f64::NEG_INFINITY
    }

    fn fluid(&self, point: DVec3, time: f64) -> Fluid {
        let wave = |rate: f64, from: f64| (rate * time + from + 0.02 * point.x).sin();
        let gust = DVec3::new(
            0.5 * (wave(0.9, 0.0) + wave(2.3, 1.0)),
            0.2 * wave(1.7, 2.0),
            0.5 * (wave(0.7, 4.0) + wave(1.9, 3.0)),
        );
        Fluid::air((DVec3::new(0.6, 0.0, 0.8) + gust * 0.35) * self.wind)
    }
}

fn helicopter() -> HelicopterConfig {
    HelicopterConfig::standard()
}

fn with_strength(strength: f64) -> HelicopterConfig {
    let mut config = helicopter();
    config.hold.as_mut().expect("it has an aid").strength = strength;
    config
}

/// With its skids `height` metres above the origin.
fn spec(config: &HelicopterConfig, height: f64) -> VehicleSpec {
    config.vehicle(DVec3::Y * height, DQuat::IDENTITY)
}

/// How it flies at one instant. Angles in degrees.
#[derive(Clone, Copy, Debug)]
struct Seen {
    /// Of the bottom of the skids.
    at: DVec3,
    velocity: DVec3,
    /// Nose up.
    pitch: f64,
    /// Right side down.
    bank: f64,
    heading: f64,
    /// Share of its power that the engine gives.
    engine: f64,
    /// Speed of the rotor over the usual one.
    rotor: f64,
}

impl Seen {
    fn speed(&self) -> f64 {
        self.velocity.with_y(0.0).length()
    }

    fn drift(&self) -> f64 {
        self.at.with_y(0.0).length()
    }
}

struct Trial {
    sim: Simulation,
    id: VehicleId,
    /// Of the skids under the centre of the cabin.
    under: f64,
}

impl Trial {
    fn new(place: impl Environment + 'static, config: &HelicopterConfig, height: f64) -> Self {
        Self::of(place, spec(config, height), config)
    }

    fn of(place: impl Environment + 'static, spec: VehicleSpec, config: &HelicopterConfig) -> Self {
        let mut sim = Simulation::new(place);
        let id = sim.spawn(spec);
        Self {
            sim,
            id,
            under: config.ride_height(),
        }
    }

    fn seen(&self) -> Seen {
        let state = self.sim.state(self.id);
        let [right, up, nose] =
            [DVec3::X, DVec3::Y, DVec3::NEG_Z].map(|axis| state.rotation * axis);
        let telemetry = self.sim.telemetry(self.id);
        Seen {
            at: state.position - DVec3::Y * self.under,
            velocity: state.velocity,
            pitch: nose.y.clamp(-1.0, 1.0).asin().to_degrees(),
            bank: (-right.y).atan2(up.y).to_degrees(),
            heading: nose.x.atan2(-nose.z).to_degrees(),
            engine: telemetry.engines.first().map_or(0.0, |e| e.throttle),
            rotor: telemetry.rotor.map_or(1.0, |r| r.speed),
        }
    }

    /// Flies for `seconds`: `pilot` sees the flight and the time, and so does `each`, after the
    /// step.
    fn fly(
        &mut self,
        seconds: f64,
        mut pilot: impl FnMut(&Seen, f64) -> Controls,
        mut each: impl FnMut(&Seen, f64),
    ) -> Seen {
        for k in 0..(seconds / STEP).round() as usize {
            let time = k as f64 * STEP;
            let controls = pilot(&self.seen(), time);
            self.sim.set_controls(self.id, controls);
            self.sim.step();
            each(&self.seen(), time);
        }
        self.seen()
    }
}

/// `climb` from -1 to 1: 0 is a lever in the middle.
fn controls(climb: f64, pitch: f64, roll: f64, yaw: f64) -> Controls {
    Controls {
        throttle: 0.5 + 0.5 * climb,
        pitch,
        roll,
        yaw,
        ..Controls::default()
    }
}

fn let_go() -> Controls {
    controls(0.0, 0.0, 0.0, 0.0)
}

#[test]
fn left_alone_it_stays_where_it_is_even_in_wind() {
    for (place, name) in [(CALM, "calm"), (WINDY, "windy")] {
        for strength in [0.5, 1.0, 2.0] {
            let mut trial = Trial::new(place, &with_strength(strength), 30.0);
            let (mut furthest, mut low, mut high) = (0.0_f64, 30.0_f64, 30.0_f64);
            let end = trial.fly(
                30.0,
                |_, _| let_go(),
                |seen, _| {
                    furthest = furthest.max(seen.drift());
                    low = low.min(seen.at.y);
                    high = high.max(seen.at.y);
                },
            );
            println!(
                "{name}, strength {strength}: at most {furthest:.1} m away, {low:.1} to {high:.1} m up, \
                 bank {:.1}, engine {:.0}%",
                end.bank,
                100.0 * end.engine
            );
            assert!(furthest < 3.0 && low > 28.5 && high < 31.5, "{end:?}");
            assert!(end.speed() < 0.5 && end.heading.abs() < 3.0, "{end:?}");
            if place.wind == 0.0 {
                // It leans to the left, against the push of the tail rotor.
                assert!((-3.5..-1.5).contains(&end.bank), "{end:?}");
                assert!((0.55..0.65).contains(&end.engine), "{end:?}");
                assert!((end.rotor - 1.0).abs() < 0.01, "{end:?}");
            }
        }
    }
}

#[test]
fn without_the_aid_it_wheels_down_to_the_ground() {
    let mut config = helicopter();
    config.hold = None;
    let mut trial = Trial::new(CALM, &config, 60.0);
    let (mut leaning, mut down) = (None, None);
    trial.fly(
        60.0,
        // The lever where it hovers, and the pedals against the turning of the rotor.
        |_, _| Controls {
            throttle: 0.49,
            yaw: -0.3,
            ..Controls::default()
        },
        |seen, time| {
            if leaning.is_none() && seen.pitch.abs().max(seen.bank.abs()) > 30.0 {
                leaning = Some(time);
            }
            if down.is_none() && seen.at.y < 1.0 {
                down = Some(time);
            }
        },
    );
    println!("without the aid: leans over 30 degrees at {leaning:.0?} s, down at {down:.0?} s");
    assert!(leaning.expect("it leans over") < 20.0 && down.is_some());
}

/// A key as the game reads it: held, it moves the stick to the end in half a second; let go, the
/// stick comes back faster.
#[derive(Clone, Copy, Default)]
struct Key {
    stick: f64,
    held: f64,
}

impl Key {
    fn step(&mut self) -> f64 {
        let back = self.held == 0.0 || self.stick * self.held < 0.0;
        let step = STEP * if back { 2.5 } else { 1.0 } / 0.5;
        self.stick += (self.held - self.stick).clamp(-step, step);
        self.stick
    }

    /// Holds, for the next `steps`, the side that brings the stick nearest to `wanted`.
    fn aim(&mut self, wanted: f64, steps: usize) {
        let wanted = wanted.clamp(-1.0, 1.0);
        let miss = |held: f64| {
            let mut key = Self { held, ..*self };
            let mean = (0..steps).map(|_| key.step()).sum::<f64>() / steps as f64;
            (mean - wanted).abs()
        };
        self.held = [0.0, 1.0, -1.0]
            .into_iter()
            .min_by(|a, b| miss(*a).total_cmp(&miss(*b)))
            .unwrap_or(0.0);
    }
}

/// Someone at the keys, who sees everything a quarter of a second late, and makes up their mind
/// every so many steps.
struct Pilot {
    keys: [Key; 4],
    seen: Vec<Seen>,
    every: usize,
    presses: usize,
}

impl Pilot {
    fn new(every: usize) -> Self {
        Self {
            keys: [Key::default(); 4],
            seen: Vec::new(),
            every,
            presses: 0,
        }
    }

    /// The controls that bring the skids to `to`.
    fn fly(&mut self, now: &Seen, to: DVec3) -> Controls {
        self.seen.push(*now);
        let late = self.seen[self.seen.len().saturating_sub(60)];
        if (self.seen.len() - 1).is_multiple_of(self.every) {
            let before = self.keys.map(|key| key.held);
            let (sin, cos) = late.heading.to_radians().sin_cos();
            // Along the heading and to its right.
            let turned = |v: DVec3| [v.x * sin - v.z * cos, v.x * cos + v.z * sin];
            let (away, speed) = (turned(to - late.at), turned(late.velocity));
            let tilt = |k: usize| {
                if away[k].abs() < 1.0 {
                    0.0
                } else {
                    4.0 * ((0.35 * away[k]).clamp(-5.0, 5.0) - speed[k])
                }
            };
            let up = to.y - late.at.y;
            let climb = if up.abs() < 0.5 { 0.0 } else { 0.8 * up / 6.0 };
            let turn = if late.heading.abs() < 3.0 {
                0.0
            } else {
                -0.8 * late.heading.to_radians()
            };
            let wanted = [
                -tilt(0).clamp(-15.0, 15.0) / 25.0,
                tilt(1).clamp(-15.0, 15.0) / 40.0,
                turn,
                climb.clamp(-0.33, 0.33),
            ];
            for (key, wanted) in self.keys.iter_mut().zip(wanted) {
                key.aim(wanted, self.every);
            }
            self.presses += self
                .keys
                .iter()
                .zip(before)
                .filter(|(key, before)| key.held != 0.0 && key.held != *before)
                .count();
        }
        let [pitch, roll, yaw, climb] = self.keys.each_mut().map(Key::step);
        controls(climb, pitch, roll, yaw)
    }
}

#[test]
fn it_can_be_held_over_a_spot_from_the_keyboard() {
    let spot = DVec3::new(10.0, 5.0, -20.0);
    for place in [CALM, WINDY] {
        // Ten decisions a second, and three.
        for every in [24, 80] {
            let mut trial = Trial::new(place, &helicopter(), 15.0);
            let mut pilot = Pilot::new(every);
            trial.fly(20.0, |seen, _| pilot.fly(seen, spot), |_, _| {});
            let before = pilot.presses;
            let mut worst = 0.0_f64;
            trial.fly(
                40.0,
                |seen, _| pilot.fly(seen, spot),
                |seen, _| worst = worst.max((seen.at - spot).length()),
            );
            let presses = pilot.presses - before;
            println!(
                "wind {}, a decision every {every} steps: within {worst:.1} m, {presses} presses in 40 s",
                place.wind
            );
            assert!(worst < 7.0, "{worst} m");
            assert!(presses < 100, "{presses} presses");
        }
    }
}

#[test]
fn it_flies_fast_and_level_and_stops_when_let_go() {
    let mut trial = Trial::new(CALM, &helicopter(), 60.0);
    let (mut low, mut high) = (60.0_f64, 60.0_f64);
    let fast = trial.fly(
        40.0,
        |_, _| controls(0.0, -1.0, 0.0, 0.0),
        |seen, _| {
            low = low.min(seen.at.y);
            high = high.max(seen.at.y);
        },
    );
    let kmh = 3.6 * fast.speed();
    println!("full forwards: {kmh:.0} km/h, {low:.0} to {high:.0} m up, {fast:?}");
    assert!((200.0..240.0).contains(&kmh), "{kmh} km/h");
    assert!(low > 55.0 && high < 65.0, "{low} to {high}");
    assert!(fast.rotor > 0.93);
    assert!(fast.heading.abs() < 5.0, "it keeps its course: {fast:?}");

    let mut stopped = None;
    let end = trial.fly(
        40.0,
        |_, _| let_go(),
        |seen, time| {
            if stopped.is_none() && seen.speed() < 0.5 {
                stopped = Some((time, (seen.at - fast.at).length()));
            }
        },
    );
    let (time, distance) = stopped.expect("it stops");
    println!("let go: stops in {time:.0} s and {distance:.0} m");
    assert!(time < 35.0, "{time} s");
    assert!((end.at.y - fast.at.y).abs() < 5.0, "{end:?}");
}

#[test]
fn it_climbs_turns_and_banks() {
    let mut trial = Trial::new(CALM, &helicopter(), 5.0);
    let up = trial.fly(12.0, |_, _| controls(1.0, 0.0, 0.0, 0.0), |_, _| {});
    println!("straight up: {:.1} m/s", up.velocity.y);
    assert!((up.velocity.y - 8.0).abs() < 0.5, "{up:?}");

    // On itself: to the right, and nearly on the spot.
    let mut trial = Trial::new(CALM, &helicopter(), 50.0);
    let (mut turned, mut last, mut furthest) = (0.0, 0.0, 0.0_f64);
    let mut count = |seen: &Seen, _: f64| {
        turned += (seen.heading - last + 540.0).rem_euclid(360.0) - 180.0;
        last = seen.heading;
        furthest = furthest.max(seen.drift());
    };
    trial.fly(10.0, |_, _| controls(0.0, 0.0, 0.0, 1.0), &mut count);
    println!("pedal held 10 s: {turned:.0} degrees, {furthest:.1} m away");
    assert!((600.0..1000.0).contains(&turned), "{turned}");
    assert!(furthest < 3.0, "{furthest} m");

    // Fast, a bank to the right turns it to the right.
    let mut trial = Trial::new(CALM, &helicopter(), 100.0);
    trial.fly(20.0, |_, _| controls(0.0, -0.5, 0.0, 0.0), |_, _| {});
    let mut low = 100.0_f64;
    let end = trial.fly(
        6.0,
        |_, _| controls(0.0, -0.4, 0.8, 0.0),
        |seen, _| low = low.min(seen.at.y),
    );
    println!(
        "banked 6 s: heading {:.0}, {low:.0} m up at the least",
        end.heading
    );
    assert!((20.0..90.0).contains(&end.heading), "{end:?}");
    assert!(low > 93.0, "{low} m");
}

#[test]
fn it_comes_down_gently_with_the_key_held() {
    for place in [CALM, WINDY] {
        for slope in [0.0, 0.1, 0.2] {
            let mut trial = Trial::new(Place { slope, ..place }, &helicopter(), 60.0);
            let (mut before, mut touched) = (0.0_f64, None);
            let end = trial.fly(
                30.0,
                |_, _| controls(-1.0, 0.0, 0.0, 0.0),
                |seen, _| {
                    // The uphill skid touches first.
                    if touched.is_none() && seen.at.y < slope * (seen.at.x + 1.0) + 0.03 {
                        touched = Some(before);
                    }
                    before = seen.velocity.y;
                },
            );
            println!(
                "wind {}, slope {slope}: touches at {touched:.2?} m/s, then {end:?}",
                place.wind
            );
            assert!(touched.expect("it lands") > -0.7);
            assert!(
                end.velocity.length() < 0.05 && end.pitch.abs() < 2.0,
                "{end:?}"
            );
            assert!(
                (end.bank + slope.atan().to_degrees()).abs() < 2.0,
                "{end:?}"
            );
        }
    }
}

#[test]
fn it_lands_on_the_water_as_gently_and_floats() {
    let sea = SeaWorld {
        depth: 20.0,
        waves: Waves::CALM,
    };
    let mut trial = Trial::new(sea, &helicopter(), 40.0);
    let (mut before, mut touched) = (0.0_f64, None);
    let end = trial.fly(
        30.0,
        |_, _| controls(-1.0, 0.0, 0.0, 0.0),
        |seen, _| {
            if touched.is_none() && seen.at.y < 0.0 {
                touched = Some(before);
            }
            before = seen.velocity.y;
        },
    );
    println!("on water: touches at {touched:.2?} m/s, then {end:?}");
    assert!(touched.expect("it lands") > -0.8);
    // The skids are 0.6 m under the cabin, which floats.
    assert!((-1.6..-0.6).contains(&end.at.y), "{end:?}");
    assert!(end.pitch.abs() < 5.0 && end.bank.abs() < 5.0, "{end:?}");
    // The tail rotor goes on pushing it aside, slowly.
    assert!(end.heading.abs() < 10.0 && end.speed() < 1.0, "{end:?}");

    let up = trial.fly(5.0, |_, _| controls(1.0, 0.0, 0.0, 0.0), |_, _| {});
    println!("up again: {up:?}");
    assert!(up.at.y > 10.0, "{up:?}");
}

#[test]
fn on_the_ground_it_rests_until_it_is_asked_to_climb() {
    for (pitch, roll, yaw) in [
        (0.0, 0.0, 0.0),
        (-1.0, 0.0, 0.0),
        (1.0, 0.0, 0.0),
        (0.0, 1.0, 0.0),
        (0.0, 0.0, 1.0),
    ] {
        // Neither a lever in the middle nor one that is down lifts it.
        for climb in [0.0, -1.0] {
            let mut trial = Trial::new(WINDY, &helicopter(), 0.0);
            let mut most = 0.0_f64;
            let end = trial.fly(
                8.0,
                |_, _| controls(climb, pitch, roll, yaw),
                |seen, _| most = most.max(seen.pitch.abs()).max(seen.bank.abs()),
            );
            assert!(end.drift() < 0.1 && most < 1.0, "{end:?}, {most} degrees");
            assert!(end.at.y.abs() < 0.05 && end.heading.abs() < 1.0, "{end:?}");
        }
    }
    let mut trial = Trial::new(WINDY, &helicopter(), 0.0);
    trial.fly(5.0, |_, _| let_go(), |_, _| {});
    trial.fly(2.0, |_, _| controls(1.0, 0.0, 0.0, 0.0), |_, _| {});
    let end = trial.fly(8.0, |_, _| let_go(), |_, _| {});
    println!("lifted for 2 s, then let go: {end:?}");
    assert!(end.at.y > 5.0 && end.drift() < 4.0 && end.velocity.length() < 0.5);
}

#[test]
fn no_use_of_the_keys_turns_it_over() {
    for strength in [0.5, 1.0, 2.0] {
        let (mut pitch, mut bank) = (0.0_f64, 0.0_f64);
        for seed in 0..12_u64 {
            let mut trial = Trial::new(WINDY, &with_strength(strength), 400.0);
            let mut keys = [Key::default(); 4];
            let mut dice = seed * 7919 + 1;
            let mut steps = 0_usize;
            trial.fly(
                30.0,
                |_, _| {
                    // Other keys every half a second.
                    if steps.is_multiple_of(120) {
                        for key in &mut keys {
                            dice = dice
                                .wrapping_mul(6_364_136_223_846_793_005)
                                .wrapping_add(1_442_695_040_888_963_407);
                            key.held = [-1.0, 0.0, 1.0][((dice >> 33) % 3) as usize];
                        }
                    }
                    steps += 1;
                    let [a, b, c, d] = keys.each_mut().map(Key::step);
                    controls(a, b, c, d)
                },
                |seen, _| {
                    pitch = pitch.max(seen.pitch.abs());
                    bank = bank.max(seen.bank.abs());
                },
            );
        }
        println!("strength {strength}: at most {pitch:.0} of pitch, {bank:.0} of bank");
        assert!(pitch < 65.0 && bank < 65.0, "{pitch}, {bank}");
    }
}

#[test]
fn turned_over_near_the_ground_it_comes_to_rest() {
    let config = helicopter();
    for bank in [60.0_f64, 100.0, 180.0] {
        for sinking in [0.0, 12.0] {
            let mut spec = spec(&config, 6.0);
            spec.shell = config.shell;
            spec.rotation = DQuat::from_rotation_z(-bank.to_radians());
            spec.velocity = DVec3::new(0.0, -sinking, -10.0);
            let mut trial = Trial::of(CALM, spec, &config);
            let (mut low, mut high) = (6.0_f64, 0.0_f64);
            let end = trial.fly(
                20.0,
                |_, _| let_go(),
                |seen, _| {
                    let centre = seen.at.y + config.ride_height();
                    low = low.min(centre);
                    high = high.max(centre);
                },
            );
            println!("bank {bank}, sinking {sinking}: {low:.1} to {high:.1} m, then {end:?}");
            assert!(low > 0.0 && high < 10.0, "{low} to {high}");
            assert!(end.velocity.length() < 0.5, "{end:?}");
        }
    }
}

#[test]
fn without_an_engine_the_air_keeps_the_rotor_turning() {
    let mut config = helicopter();
    config.hold = None;
    config.rotor.power = 1.0;
    // Only a rotor that hangs free from a heavy hull stays level by itself long enough.
    config.body.inertia = [1e6; 3];
    let mut trial = Trial::new(CALM, &config, 600.0);
    let end = trial.fly(
        20.0,
        |_, _| Controls {
            throttle: 0.15,
            ..Controls::default()
        },
        |_, _| {},
    );
    println!(
        "no engine: {:.1} m/s down, rotor {:.2}",
        -end.velocity.y, end.rotor
    );
    assert!((8.0..20.0).contains(&-end.velocity.y), "{end:?}");
    assert!((0.9..1.2).contains(&end.rotor), "{end:?}");
}

#[test]
fn a_heavier_one_needs_no_tuning() {
    let mut config = helicopter();
    config.body.mass *= 2.5;
    config.body.inertia = config.body.inertia.map(|i| 2.5 * i);
    config.rotor.solidity *= 2.5;
    config.rotor.power *= 2.7;
    config.tail_rotor.thrust *= 2.5;
    let mut trial = Trial::new(WINDY, &config, 30.0);
    let mut furthest = 0.0_f64;
    trial.fly(
        20.0,
        |_, _| let_go(),
        |seen, _| furthest = furthest.max(seen.drift()),
    );
    let mut most = 0.0_f64;
    trial.fly(
        10.0,
        |_, _| controls(0.0, -1.0, 1.0, 0.0),
        |seen, _| most = most.max(seen.pitch.abs()).max(seen.bank.abs()),
    );
    println!("2.5 times as heavy: {furthest:.1} m away, then at most {most:.0} degrees");
    assert!(furthest < 3.0 && most < 65.0);
}

#[test]
fn a_restart_forgets_the_flight_before() {
    let config = helicopter();
    let mut trial = Trial::new(WINDY, &config, 30.0);
    trial.fly(8.0, |_, _| controls(1.0, -1.0, 0.5, 0.3), |_, _| {});
    let start = spec(&config, 30.0);
    trial.sim.place(trial.id, start.position, start.rotation);
    let mut furthest = 0.0_f64;
    let end = trial.fly(
        10.0,
        |_, _| let_go(),
        |seen, _| furthest = furthest.max(seen.drift()),
    );
    println!("after a restart: {furthest:.1} m away, {end:?}");
    assert!(furthest < 3.0 && (end.at.y - 30.0).abs() < 1.5, "{end:?}");
}

#[test]
fn a_step_is_cheap() {
    // Rigid: what a shell costs is measured in `shell.rs`, and is the same for every vehicle.
    let mut trial = Trial::new(WINDY, &helicopter(), 5.0);
    trial
        .sim
        .set_controls(trial.id, controls(0.0, -0.2, 0.0, 0.0));
    let best = (0..5)
        .map(|_| {
            let before = Instant::now();
            for _ in 0..240 {
                trial.sim.step();
            }
            before.elapsed().as_secs_f64() / 240.0 * 1000.0
        })
        .fold(f64::MAX, f64::min);
    println!("{best:.3} ms a step");
    // Unoptimised builds are some ten times slower.
    let limit = if cfg!(debug_assertions) { 1.0 } else { 0.1 };
    assert!(best < limit, "{best} ms");
}

fn seacopter() -> HelicopterConfig {
    let text = include_str!("../../../assets/vehicles/seacopter.toml");
    HelicopterConfig::from_toml(text).expect("a sound file")
}

/// Open sea with waves of this height.
fn sea(waves: f64) -> SeaWorld {
    SeaWorld {
        depth: 20.0,
        waves: Waves::new(42, waves, DVec3::X),
    }
}

/// How far it leans in any direction, in degrees.
fn lean(seen: &Seen) -> f64 {
    seen.pitch.abs().max(seen.bank.abs())
}

#[test]
fn on_floats_it_rests_on_the_sea_and_leaves_it_when_asked() {
    for (waves, most) in [(0.0, 3.0), (0.3, 10.0), (1.0, 15.0)] {
        let mut trial = Trial::new(sea(waves), &seacopter(), 0.0);
        let (mut leant, mut top) = (0.0_f64, 0.0_f64);
        let end = trial.fly(
            40.0,
            |_, _| let_go(),
            |seen, _| {
                leant = leant.max(lean(seen));
                top = top.max(seen.at.y);
            },
        );
        println!(
            "waves {waves}: {:.1} m away after 40 s, leans {leant:.1}, {top:.2} m up at most",
            end.drift()
        );
        assert!(leant < most && top < 0.8 * waves + 0.1, "{leant} {top}");
        // The tail rotor pushes it aside, slowly, and does not turn it.
        assert!(end.drift() < 25.0 && end.heading.abs() < 5.0, "{end:?}");

        let up = trial.fly(5.0, |_, _| controls(1.0, 0.0, 0.0, 0.0), |_, _| {});
        assert!(up.at.y > 25.0 && lean(&up) < 10.0, "{up:?}");
    }
}

#[test]
fn on_floats_it_lands_on_the_sea_and_on_the_ground() {
    for waves in [0.0, 0.3, 1.0] {
        for ahead in [0.0, -0.3] {
            let mut trial = Trial::new(sea(waves), &seacopter(), 40.0);
            let (mut leant, mut before, mut touched) = (0.0_f64, 0.0, None);
            let end = trial.fly(
                40.0,
                |_, time| controls(-1.0, if time < 20.0 { ahead } else { 0.0 }, 0.0, 0.0),
                |seen, _| {
                    leant = leant.max(lean(seen));
                    if touched.is_none() && seen.at.y < 0.2 {
                        touched = Some((before, seen.speed()));
                    }
                    before = seen.velocity.y;
                },
            );
            println!(
                "waves {waves}, stick {ahead}: touches at {touched:.2?}, leans {leant:.1}, then {end:.2?}"
            );
            assert!(touched.expect("it lands").0 > -1.2);
            assert!(leant < 20.0 && lean(&end) < 10.0, "{leant} {end:?}");
            assert!(end.at.y.abs() < waves + 0.1 && end.speed() < 1.0, "{end:?}");
        }
    }
    for slope in [0.0, 0.1, 0.2] {
        let mut trial = Trial::new(Place { slope, ..CALM }, &seacopter(), 30.0);
        let end = trial.fly(30.0, |_, _| controls(-1.0, 0.0, 0.0, 0.0), |_, _| {});
        println!("on a slope of {slope}: {end:.2?}");
        assert!(end.velocity.length() < 0.05, "{end:?}");
        assert!(
            (end.bank + slope.atan().to_degrees()).abs() < 2.0 && end.pitch.abs() < 2.0,
            "{end:?}"
        );
    }
}

/// Larger, with other rotors, and with the same aid.
#[test]
fn the_one_on_floats_flies_like_the_other() {
    let mut trial = Trial::new(WINDY, &seacopter(), 60.0);
    let mut away = 0.0_f64;
    trial.fly(
        30.0,
        |_, _| let_go(),
        |seen, _| away = away.max(seen.drift()),
    );
    assert!(away < 3.0, "{away}");

    let mut trial = Trial::new(CALM, &seacopter(), 60.0);
    let (mut low, mut high) = (f64::MAX, f64::MIN);
    let end = trial.fly(
        40.0,
        |_, _| controls(0.0, -1.0, 0.0, 0.0),
        |seen, _| {
            low = low.min(seen.at.y);
            high = high.max(seen.at.y);
        },
    );
    let fast = end.speed() * 3.6;
    println!(
        "let go in wind: {away:.1} m away; forwards: {fast:.0} km/h, {low:.0} to {high:.0} m up"
    );
    assert!((200.0..235.0).contains(&fast) && low > 55.0 && high < 65.0);
    let stopped = trial.fly(35.0, |_, _| let_go(), |_, _| {});
    assert!(stopped.speed() < 0.5, "{stopped:?}");
}
