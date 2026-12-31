//! Another size and another mass for a vehicle: the numbers of its file that have to follow, so that
//! it still stands, starts, turns, flies or floats much as it did.
//!
//! What the numbers follow:
//! - what carries or pushes the weight (springs, brakes, engines, what holds the parts) goes with the
//!   mass, so that accelerations stay the same;
//! - the area of wings and rotors goes with the mass too, so that speeds in flight stay the same, and
//!   their lengths therefore with its square root;
//! - the volume of floats goes with the mass, and their lengths with its cube root;
//! - places on the hull go with its sizes, but wheels, skids and floats keep their distance from its
//!   underside.

use std::ops::RangeInclusive;

use toml::{Table, Value};

/// How far from the vehicle that is started from the results have been tried in the simulator, as
/// many times its sizes: within these limits cars do not turn over on the road nor boats in waves of
/// 1 m, and aircraft take off, fly by themselves and answer the stick.
const SIZES: RangeInclusive<f64> = 0.6..=1.6;
/// What stands on wheels or floats on its hull turns over when it is narrower, or this many times as
/// tall for its width.
const NARROWEST: f64 = 0.85;
const TALLEST: f64 = 1.6;
/// How much heavier or lighter it may be for its size.
const HEAVIER: f64 = 1.5;
/// An aircraft that is lighter than this for what it shows to the wind is too slow to take off.
const LIGHTEST: f64 = 0.6;

/// How many times as much as in the file that is started from.
struct Times {
    mass: f64,
    /// Of the hull, across, up and along.
    size: [f64; 3],
    /// Half sizes of the hull, before and after.
    was: [f64; 3],
    now: [f64; 3],
}

impl Times {
    /// Of the lengths of a wing.
    fn wing(&self) -> f64 {
        self.mass.sqrt()
    }

    /// Of the lengths of a tail: farther back it can be smaller for a wing of the same size.
    fn tail(&self) -> f64 {
        (self.mass * self.wing() / self.size[2]).sqrt()
    }

    /// Of the lengths of a float.
    fn float(&self) -> f64 {
        self.mass.cbrt()
    }

    /// Of a wheel, which grows less than what it carries.
    fn wheel(&self) -> f64 {
        self.mass.powf(0.25)
    }

    /// A height that keeps its distance from the underside of the hull.
    fn under(&self, height: f64) -> f64 {
        height + self.was[1] - self.now[1]
    }

    /// A distance to the side that keeps that from the side of the hull.
    fn beside(&self, across: f64) -> f64 {
        across + (self.now[0] - self.was[0]) * across.signum()
    }
}

/// A number with no more digits than somebody would write.
fn tidy(value: f64) -> f64 {
    if value == 0.0 || !value.is_finite() {
        return value;
    }
    let digits = 2 - value.abs().log10().floor() as i32;
    let by = 10_f64.powi(digits.clamp(-6, 6));
    (value * by).round() / by
}

pub(super) fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Integer(whole) => Some(*whole as f64),
        Value::Float(number) => Some(*number),
        _ => None,
    }
}

/// Writes a number in the place of another, whole if that was. One that stays the same keeps all its
/// digits.
fn put(value: &mut Value, new: f64) {
    if number(value).is_some_and(|was| (new - was).abs() <= 1e-9 * was.abs()) {
        return;
    }
    let new = tidy(new);
    *value = match value {
        Value::Integer(_) => Value::Integer(new.round() as i64),
        _ => Value::Float(new),
    };
}

/// Changes the number of a key, if it is there.
fn change(table: &mut Table, key: &str, to: impl Fn(f64) -> f64) {
    if let Some(value) = table.get_mut(key)
        && let Some(was) = number(value)
    {
        put(value, to(was));
    }
}

fn scale(table: &mut Table, keys: &[&str], by: f64) {
    for key in keys {
        change(table, key, |was| was * by);
    }
}

/// Changes the numbers of a short list, if it is there.
fn change_each(table: &mut Table, key: &str, to: impl Fn([f64; 3]) -> [f64; 3]) {
    let Some(list) = table.get_mut(key).and_then(Value::as_array_mut) else {
        return;
    };
    let was: Vec<f64> = list.iter().filter_map(number).collect();
    if let Ok(was) = <[f64; 3]>::try_from(was) {
        for (value, new) in list.iter_mut().zip(to(was)) {
            put(value, new);
        }
    }
}

fn with(table: &mut Table, key: &str, what: impl FnOnce(&mut Table)) {
    if let Some(table) = table.get_mut(key).and_then(Value::as_table_mut) {
        what(table);
    }
}

fn with_each(table: &mut Table, key: &str, what: impl Fn(&mut Table)) {
    let list = table.get_mut(key).and_then(Value::as_array_mut);
    for table in list.into_iter().flatten().filter_map(Value::as_table_mut) {
        what(table);
    }
}

fn get(table: &Table, key: &str) -> f64 {
    table.get(key).and_then(number).unwrap_or(0.0)
}

fn by_size([x, y, z]: [f64; 3], size: [f64; 3]) -> [f64; 3] {
    [x * size[0], y * size[1], z * size[2]]
}

/// The half sizes of the hull and the mass in the file of a vehicle.
pub fn measures(file: &Table) -> Option<([f64; 3], f64)> {
    let body = file.get("body")?.as_table()?;
    let half = body.get("half_extents")?.as_array()?;
    let half: Vec<f64> = half.iter().filter_map(number).collect();
    Some((half.try_into().ok()?, number(body.get("mass")?)?))
}

fn flies(file: &Table) -> bool {
    file.contains_key("rotor") || file.contains_key("travel")
}

/// The half sizes that the vehicle of a file may be given. How tall it may be goes by how wide it is.
pub fn sizes(file: &Table, half_width: f64) -> Option<[RangeInclusive<f64>; 3]> {
    let (was, _) = measures(file)?;
    let mut limits = was.map(|was| was * SIZES.start()..=was * SIZES.end());
    if !flies(file) {
        limits[0] = was[0] * NARROWEST..=was[0] * SIZES.end();
        let tallest = SIZES.end().min(TALLEST * half_width / was[0]);
        limits[1] = was[1] * SIZES.start()..=was[1] * tallest;
    }
    Some(limits)
}

/// The mass that the vehicle of a file may be given with these half sizes.
pub fn masses(file: &Table, half: [f64; 3]) -> Option<RangeInclusive<f64>> {
    let (was, mass) = measures(file)?;
    let [x, y, z] = std::array::from_fn(|k| half[k] / was[k]);
    let mut least = x * y * z / HEAVIER;
    if flies(file) {
        least = least.max(LIGHTEST * x * y);
    }
    Some(mass * least..=mass * (x * y * z * HEAVIER).max(least))
}

/// Gives the vehicle of a file these half sizes and this mass, and what follows from them.
pub fn resize(file: &mut Table, half: [f64; 3], mass: f64) {
    let Some((was, before)) = measures(file) else {
        return;
    };
    let times = Times {
        mass: mass / before,
        size: std::array::from_fn(|k| half[k] / was[k]),
        was,
        now: half,
    };
    let flies = flies(file);
    let rotor = file.contains_key("rotor");
    let float = file.get("floats").and_then(Value::as_table).cloned();

    with(file, "body", |body| {
        let (by, size) = (&times, times.size);
        change_each(body, "half_extents", |_| half);
        change_each(body, "centre_of_mass", |was| by_size(was, size));
        body.insert("mass".into(), Value::Float(mass));
        scale(body, &["drag_area"], size[0] * size[1]);
        let long = if rotor { by.wing() } else { size[2] };
        let turn = [long, long, by.wing()].map(|length| by.mass * length * length);
        change_each(body, "inertia", |was| by_size(was, turn));
    });
    keep_upright(file, &times);
    with(file, "attachments", |held| {
        scale(held, &["wheels", "wing", "tail"], times.mass);
    });
    with(file, "buoyancy", |hull| {
        with(hull, "bow", |bow| scale(bow, &["length"], times.size[2]));
    });
    land(file, &times);
    engines(file, &times);
    aircraft(file, &times);
    with_each(file, "surfaces", |one| match &float {
        _ if !flies => under_water(one, &times),
        Some(float) if lies_low(one, was[1]) => on_float(one, float, &times),
        _ if rotor => behind_rotor(one, &times),
        _ => surface(one, &times),
    });
}

/// Lowers the centre of mass of a car for it to turn over no sooner than before, which goes by its
/// height above the road over the track of the wheels. It stays inside the hull.
fn keep_upright(file: &mut Table, times: &Times) {
    let radius = file.get("wheel").and_then(Value::as_table);
    let radius = radius.map_or(0.0, |wheel| get(wheel, "radius"));
    let axles = file.get("axles").and_then(Value::as_array);
    let Some(axle) = axles.and_then(|axles| axles.first()?.as_table()) else {
        return;
    };
    let suspension = axle.get("suspension").and_then(Value::as_table);
    let leg = suspension.map_or(0.0, |spring| get(spring, "rest_length"));
    let (track, height) = (get(axle, "half_track"), get(axle, "height"));
    with(file, "body", |body| {
        change_each(body, "centre_of_mass", |[x, y, z]| {
            // From the road up to the middle of the hull.
            let was = leg + radius - height;
            let now = leg + radius * times.wheel() - times.under(height);
            let above = was + y / times.size[1];
            // A taller or heavier hull swings farther before the springs stop it.
            let steady = times.size[1].max(1.0).sqrt() * times.mass.max(1.0).powf(0.1);
            let most = above * times.beside(track) / track / steady - now;
            [x, y.min(most).max(-0.95 * times.now[1]), z]
        });
    });
}

/// Wheels and what they need.
fn land(file: &mut Table, times: &Times) {
    let turning = times.mass * times.wheel();
    with(file, "wheel", |wheel| {
        scale(wheel, &["radius", "width"], times.wheel());
        scale(wheel, &["inertia"], turning * times.wheel());
    });
    with(file, "tyre", |tyre| {
        scale(tyre, &["reference_load"], times.mass);
    });
    let suspended = |wheel: &mut Table| {
        scale(wheel, &["brake_torque", "handbrake_torque"], turning);
        scale(wheel, &["anti_roll"], times.mass);
        with(wheel, "suspension", |spring| {
            let keys = ["stiffness", "damping_bump", "damping_rebound", "bump_stop"];
            scale(spring, &keys, times.mass);
        });
    };
    with_each(file, "axles", |axle| {
        scale(axle, &["position"], times.size[2]);
        change(axle, "half_track", |was| times.beside(was));
        change(axle, "height", |was| times.under(was));
        suspended(axle);
    });
    with_each(file, "gear", |leg| {
        change_each(leg, "position", |[x, y, z]| {
            [x * times.size[0], times.under(y), z * times.size[2]]
        });
        change_each(leg, "folded", |was| by_size(was, times.size));
        suspended(leg);
    });
}

fn engines(file: &mut Table, times: &Times) {
    let turning = times.mass * times.wheel();
    with(file, "engine", |engine| {
        // Of a car.
        scale(engine, &["inertia", "braking_torque"], turning);
        let torque = engine.get_mut("torque").and_then(Value::as_array_mut);
        for pair in torque.into_iter().flatten() {
            if let Some(torque) = pair.as_array_mut().and_then(|pair| pair.get_mut(1))
                && let Some(was) = number(torque)
            {
                put(torque, was * turning);
            }
        }
        // Of a plane. The propeller must stay clear of the ground.
        let keys = ["power", "static_thrust", "idle_drag_area"];
        scale(engine, &keys, times.mass);
        scale(
            engine,
            &["radius"],
            times.wing().min(times.size[1].max(1.0)),
        );
    });
    with(file, "jet", |jet| {
        scale(jet, &["static_thrust"], times.mass)
    });
    for key in ["engine", "jet"] {
        with(file, key, |engine| {
            change_each(engine, "position", |was| by_size(was, times.size));
        });
    }
    with(file, "outboard", |engine| {
        scale(engine, &["power", "static_thrust"], times.mass);
        change_each(engine, "position", |was| below(was, times));
    });
}

/// A place under a hull.
fn below([x, y, z]: [f64; 3], times: &Times) -> [f64; 3] {
    [x * times.size[0], times.under(y), z * times.size[2]]
}

/// What only aircraft have, besides wings.
fn aircraft(file: &mut Table, times: &Times) {
    let wing = times.wing();
    with(file, "air_brake", |brake| {
        change_each(brake, "position", |was| by_size(was, times.size));
        let size = brake.get_mut("size").and_then(Value::as_array_mut);
        for value in size.into_iter().flatten() {
            if let Some(was) = number(value) {
                put(value, was * wing);
            }
        }
    });
    with(file, "rotor", |rotor| {
        change_each(rotor, "position", |[x, y, z]| {
            [
                x * times.size[0],
                y + times.now[1] - times.was[1],
                z * times.size[2],
            ]
        });
        scale(rotor, &["radius"], wing);
        scale(rotor, &["rpm"], 1.0 / wing);
        scale(rotor, &["inertia"], times.mass * wing * wing);
        scale(rotor, &["power", "stiffness"], times.mass);
    });
    with(file, "tail_rotor", |tail| {
        change_each(tail, "position", |[x, y, z]| {
            [x, y * times.size[1], z * wing]
        });
        scale(tail, &["thrust"], times.mass);
        scale(tail, &["radius"], wing);
    });
    with(file, "boom", |boom| {
        scale(boom, &["height"], times.size[1]);
        scale(boom, &["width", "depth"], wing);
    });
    with(file, "skids", |skids| {
        change(skids, "bottom", |was| times.under(was));
        scale(skids, &["track"], times.size[0]);
        scale(skids, &["length"], times.size[2]);
    });
    with(file, "floats", |floats| {
        let by = times.float();
        let deeper = get(floats, "height") * (by - 1.0);
        change(floats, "bottom", |was| times.under(was) - deeper);
        let keys = [
            "track",
            "step",
            "front",
            "back",
            "width",
            "height",
            "step_height",
        ];
        scale(floats, &keys, by);
        with(floats, "bow", |bow| scale(bow, &["length"], by));
    });
}

fn position(one: &Table) -> [f64; 3] {
    let list = one.get("position").and_then(Value::as_array);
    let list: Vec<f64> = list.into_iter().flatten().filter_map(number).collect();
    list.try_into().unwrap_or_default()
}

/// Whether a strip hangs below the hull, as a rudder of a float does.
fn lies_low(one: &Table, half_height: f64) -> bool {
    position(one)[1] < -half_height
}

/// A strip of a boat, under it.
fn under_water(one: &mut Table, times: &Times) {
    change_each(one, "position", |was| below(was, times));
    scale(one, &["span", "chord"], times.wing());
}

/// A rudder at the back of a float.
fn on_float(one: &mut Table, float: &Table, times: &Times) {
    let by = times.float();
    let bottom = get(float, "bottom");
    let deeper = get(float, "height") * (by - 1.0);
    change_each(one, "position", |[x, y, z]| {
        let foot = times.under(bottom) - deeper;
        [x * by, foot + (y - bottom) * by, z * by]
    });
    scale(one, &["span", "chord"], times.wing());
}

/// A strip of the tail of a helicopter.
fn behind_rotor(one: &mut Table, times: &Times) {
    let by = times.wing();
    change_each(one, "position", |[x, y, z]| {
        [x * by, y * times.size[1], z * by]
    });
    scale(one, &["span", "chord"], by);
}

/// A strip of the wing or of the tail of a plane.
fn surface(one: &mut Table, times: &Times) {
    let (dihedral, span) = (get(one, "dihedral"), get(one, "span"));
    let is_tail = position(one)[2] > 0.5 * times.was[2];
    let by = if is_tail { times.tail() } else { times.wing() };
    change_each(one, "position", |[x, y, z]| {
        if !is_tail {
            // It begins at the side of the hull and rises from there.
            let across = times.now[0] + (x - times.was[0]) * by;
            let rise = dihedral.to_radians().tan();
            let root = y - rise * (x - times.was[0]);
            let up = root * times.size[1] + rise * (across - times.now[0]);
            [across, up, z * by]
        } else if dihedral > 45.0 {
            // A fin stands on the hull.
            let foot = y - span / 2.0;
            [
                x * by,
                foot * times.size[1] + span / 2.0 * by,
                z * times.size[2],
            ]
        } else {
            [x * by, y * times.size[1], z * times.size[2]]
        }
    });
    scale(one, &["span", "chord"], by);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use triphibian_sim::{
        DQuat, DVec3, Environment, PlaneWorld, STEP, SeaWorld, Simulation, Surface, SurfaceKind,
        VehicleConfig, Waves,
    };

    use super::*;
    use crate::files::library;

    /// The files of all the vehicles that are shipped.
    fn shipped() -> Vec<(String, Table)> {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let names = library::vehicles(&assets);
        assert!(names.len() >= 12);
        let file = |name: String| {
            let files = library::vehicle_files(&name, &assets).unwrap();
            let table = toml::from_str(files.text()).unwrap();
            (name, table)
        };
        names.into_iter().map(file).collect()
    }

    fn vehicle(name: &str, file: &Table) -> VehicleConfig {
        VehicleConfig::from_toml(&toml::to_string(file).unwrap())
            .unwrap_or_else(|why| panic!("{name}: {why}"))
    }

    /// Smallest and lightest, largest and heaviest, and in between.
    fn some_sizes(file: &Table) -> Vec<([f64; 3], f64)> {
        let (was, _) = measures(file).unwrap();
        let width = sizes(file, was[0]).unwrap()[0].clone();
        let mut some = Vec::new();
        for (across, others) in [(0.0, 0.0), (0.0, 1.0), (0.5, 0.5), (1.0, 0.0), (1.0, 1.0)] {
            let at = |range: &RangeInclusive<f64>, share: f64| {
                range.start() + (range.end() - range.start()) * share
            };
            let across = at(&width, across);
            let [_, up, along] = sizes(file, across).unwrap();
            let half = [across, at(&up, others), at(&along, others)];
            let mass = masses(file, half).unwrap();
            some.extend([0.0, 1.0].map(|share| (half, at(&mass, share))));
        }
        some
    }

    #[test]
    fn the_same_size_and_mass_change_nothing() {
        for (name, file) in shipped() {
            let (half, mass) = measures(&file).unwrap();
            let mut same = file.clone();
            resize(&mut same, half, mass);
            assert_eq!(same, file, "{name}");
            let limits = sizes(&file, half[0]).unwrap();
            assert!(
                limits
                    .iter()
                    .zip(half)
                    .all(|(range, half)| range.contains(&half))
            );
            assert!(masses(&file, half).unwrap().contains(&mass), "{name}");
        }
    }

    #[test]
    fn all_that_the_limits_allow_is_accepted_and_has_what_was_asked_for() {
        for (name, file) in shipped() {
            for (half, mass) in some_sizes(&file) {
                let mut other = file.clone();
                resize(&mut other, half, mass);
                let vehicle = vehicle(&name, &other);
                assert!((vehicle.mass() / mass - 1.0).abs() < 1e-9, "{name}");
                for (is, asked) in vehicle.half_extents().iter().zip(half) {
                    assert!((is / asked - 1.0).abs() < 0.01, "{name}: {is} for {asked}");
                }
            }
        }
    }

    /// How it drives, flies and sails was tried on some thousands of them: here only that it stands or
    /// floats as it should.
    #[test]
    fn whatever_its_size_it_stands_or_floats_upright() {
        for (name, file) in shipped() {
            for (half, mass) in some_sizes(&file) {
                let mut other = file.clone();
                resize(&mut other, half, mass);
                let vehicle = vehicle(&name, &other);
                let mut sim = if vehicle.afloat() {
                    let waves = Waves::CALM;
                    Simulation::new(SeaWorld { depth: 30.0, waves })
                } else {
                    Simulation::new(asphalt())
                };
                let id = sim.spawn(vehicle.vehicle(DVec3::ZERO, DQuat::IDENTITY));
                for _ in 0..(6.0 / STEP) as usize {
                    sim.step();
                }
                let state = sim.state(id);
                let up = (state.rotation * DVec3::Y).y;
                let off = state.position.y - vehicle.ride_height();
                let about = format!("{name} of {half:.2?} m, {mass:.0} kg: up {up}, off {off} m");
                assert!(
                    up > 0.98 && off.abs() < 0.3 * vehicle.half_extents()[1],
                    "{about}"
                );
            }
        }
    }

    fn asphalt() -> impl Environment + 'static {
        PlaneWorld::flat(Surface {
            friction: 1.0,
            kind: SurfaceKind::Asphalt,
        })
    }
}
