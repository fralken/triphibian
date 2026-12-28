//! What the instruments say, worked out from the simulation. Nothing here knows how it is drawn.

use std::f64::consts::TAU;

use triphibian_sim::{DVec3, EndlessWorld, VehicleConfig};

use crate::menu::draft::clock;
use crate::physics::Physics;
use crate::scene::Scene;

/// A number with its name over it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub label: &'static str,
    pub value: String,
    /// Letters to leave room for, so that what is beside it stands still.
    pub room: usize,
    /// How full the bar under it is, from 0 to 1, if there is one.
    pub bar: Option<f32>,
}

impl Cell {
    fn new(label: &'static str, room: usize, value: String) -> Self {
        Self {
            label,
            value,
            room,
            bar: None,
        }
    }

    fn with_bar(self, full: f64) -> Self {
        Self {
            bar: Some(full.clamp(0.0, 1.0) as f32),
            ..self
        }
    }
}

/// All that is shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Readings {
    /// In km/h, without the unit.
    pub speed: String,
    /// How far the arc of the dial goes, from 0 to 1.
    pub arc: f32,
    /// What the arc stands for, in numbers.
    pub engine: String,
    pub cells: Vec<Cell>,
    /// The wind and the waves, when they matter.
    pub conditions: Vec<Cell>,
    /// The place, the heading, the hour and the number of the world: what it takes to come back.
    pub place: String,
}

/// Between what stands in one line: two spaces as wide as the letters are high.
const GAP: &str = "\u{2003}\u{2003}";

/// Reads the instruments of the vehicle at an `hour` of the day.
pub fn readings(physics: &Physics, scene: &Scene, hour: f32) -> Readings {
    let state = physics.state();
    let engine = physics.engine();
    let throttle = engine.map_or(0.0, |e| e.throttle);
    let altitude = || Cell::new("altitude", 7, format!("{} m", whole(state.position.y)));
    let lever = || Cell::new("throttle", 5, percent(throttle)).with_bar(throttle);
    let in_flight = |above: f64| {
        [
            altitude(),
            Cell::new("above ground", 7, format!("{} m", whole(above))),
            Cell::new("climb", 9, format!("{:+.1} m/s", tenths(state.velocity.y))),
        ]
    };
    let gear = |text: String| Cell::new("gear", 2, text);

    let mut cells = Vec::new();
    let speed;
    if physics.is_plane() {
        let flight = physics.flight();
        speed = flight.airspeed;
        cells.push(lever());
        cells.extend(in_flight(flight.above_ground));
        let angle = whole(flight.angle_of_attack.to_degrees());
        cells.push(Cell::new("angle of attack", 8, format!("{angle:+} deg")));
        let load = tenths(flight.load_factor);
        cells.push(Cell::new("load", 6, format!("{load:.1} g")));
    } else if physics.helicopter().is_some() {
        // Over the ground, as that is what it stands still over, whatever the wind.
        speed = state.velocity.with_y(0.0).length();
        let rotor = physics.telemetry().rotor.map_or(0.0, |r| r.speed);
        cells.push(Cell::new("rotor", 5, percent(rotor)));
        cells.extend(in_flight(physics.flight().above_ground));
    } else {
        speed = physics.forward_speed().abs();
        if physics.by_outboard() {
            let astern = engine.is_some_and(|e| e.gear < 0);
            cells.push(lever());
            cells.push(gear(if astern { "R" } else { "F" }.to_owned()));
        } else {
            cells.push(gear(match engine.map(|e| e.gear) {
                Some(gear) if gear < 0 => "R".to_owned(),
                Some(gear) => gear.to_string(),
                None => "-".to_owned(),
            }));
            if matches!(scene, Scene::Endless(_)) {
                cells.push(altitude());
            }
        }
    }

    let (arc, engine) = if physics.helicopter().is_some() {
        (throttle, format!("{} power", percent(throttle)))
    } else if let Some((idle, most)) = revs(physics) {
        let rpm = engine.map_or(0.0, |e| e.speed * 60.0 / TAU);
        let share = (rpm - idle) / (most - idle).max(1.0);
        (share, format!("{} rpm", whole(rpm)))
    } else {
        (0.0, String::new())
    };

    Readings {
        speed: whole(speed * 3.6).to_string(),
        arc: arc.clamp(0.0, 1.0) as f32,
        engine,
        cells,
        conditions: match scene {
            Scene::Endless(world) => conditions(physics, world),
            Scene::Flat(_) => Vec::new(),
        },
        place: format!(
            "x {}{GAP}z {}{GAP}heading {} deg{GAP}time {}{}",
            whole(state.position.x),
            whole(state.position.z),
            bearing(state.rotation * DVec3::NEG_Z),
            clock(hour),
            match scene {
                Scene::Endless(world) => format!("{GAP}seed {}", world.seed()),
                Scene::Flat(_) => String::new(),
            },
        ),
    }
}

/// The slowest and the fastest that the engine at work turns, in revolutions per minute.
fn revs(physics: &Physics) -> Option<(f64, f64)> {
    if physics.by_outboard() {
        let outboard = physics.config.outboard()?;
        return Some((outboard.idle_rpm, outboard.max_rpm));
    }
    match &physics.config {
        VehicleConfig::Car(car) => Some((car.engine.idle_rpm, car.engine.max_rpm)),
        VehicleConfig::Plane(plane) => {
            let propeller = plane.engine.as_ref().map(|e| (e.idle_rpm, e.max_rpm));
            propeller.or(plane.jet.as_ref().map(|e| (e.idle_rpm, e.max_rpm)))
        }
        VehicleConfig::Boat(_) | VehicleConfig::Helicopter(_) => None,
    }
}

/// The wind and the waves, when there are any and the vehicle feels them: the wind in an aircraft,
/// the waves in whatever lives on the water or has ended up in it.
fn conditions(physics: &Physics, world: &EndlessWorld) -> Vec<Cell> {
    let mut cells = Vec::new();
    if let Some(from) = wind_from(physics, world) {
        let speed = whole(world.wind().length());
        let from = from.round().rem_euclid(360.0) as i64;
        cells.push(Cell::new("wind", 0, format!("{speed} m/s from {from} deg")));
    }
    let waves = world.waves().significant_height();
    if waves > 0.0 && (physics.config.afloat() || !physics.telemetry().water.is_empty()) {
        cells.push(Cell::new("waves", 0, format!("{waves:.1} m")));
    }
    cells
}

/// Where the wind comes from, in degrees of the compass, if there is any and the vehicle feels it.
pub fn wind_from(physics: &Physics, world: &EndlessWorld) -> Option<f64> {
    let wind = world.wind();
    (physics.flies() && wind.length() > 0.1).then(|| degrees(-wind))
}

/// Degrees of the compass of a direction, from 0 to 360: north is towards -z, east towards +x.
pub fn degrees(direction: DVec3) -> f64 {
    direction
        .x
        .atan2(-direction.z)
        .to_degrees()
        .rem_euclid(360.0)
}

/// The same in whole degrees, from 0 to 359.
fn bearing(direction: DVec3) -> i64 {
    whole(degrees(direction)) % 360
}

/// To the nearest whole number. An integer, as a number a hair below zero would read "-0".
fn whole(value: f64) -> i64 {
    value.round() as i64
}

/// To the nearest tenth. Adding zero turns -0, which would be shown as such, into 0.
fn tenths(value: f64) -> f64 {
    (value * 10.0).round() / 10.0 + 0.0
}

fn percent(share: f64) -> String {
    format!("{}%", whole(share * 100.0))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use triphibian_sim::Controls;

    use super::*;
    use crate::files::library;

    fn scene(wind: f64, waves: f64) -> Scene {
        let world = EndlessWorld::new(42).with_wind(wind).with_waves(waves);
        Scene::Endless(Arc::new(world))
    }

    fn vehicle(name: &str, scene: &Scene, altitude: Option<f64>) -> Physics {
        placed(name, scene, None, altitude)
    }

    /// A vehicle at a place: x, z and an angle to the left.
    fn placed(
        name: &str,
        scene: &Scene,
        at: Option<(f64, f64, Option<f64>)>,
        altitude: Option<f64>,
    ) -> Physics {
        let assets = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets"));
        let (config, ..) = library::vehicle(name, assets).expect("a shipped vehicle");
        Physics::new(config, scene, at, altitude)
    }

    fn labels(cells: &[Cell]) -> Vec<&str> {
        cells.iter().map(|cell| cell.label).collect()
    }

    #[test]
    fn each_kind_has_its_instruments() {
        let scene = scene(0.0, 0.0);
        let shown = |name, altitude| {
            let read = readings(&vehicle(name, &scene, altitude), &scene, 10.0);
            assert!(read.conditions.is_empty(), "{name}");
            labels(&read.cells).join(", ")
        };
        let flying = "throttle, altitude, above ground, climb, angle of attack, load";
        assert_eq!(shown("car", None), "gear, altitude");
        assert_eq!(shown("boat", None), "throttle, gear");
        for plane in ["plane", "seaplane", "jet"] {
            assert_eq!(shown(plane, Some(300.0)), flying);
        }
        for helicopter in ["helicopter", "seacopter"] {
            assert_eq!(
                shown(helicopter, None),
                "rotor, altitude, above ground, climb"
            );
        }
    }

    #[test]
    fn an_amphibious_car_shows_the_engine_that_is_at_work() {
        let scene = scene(0.0, 0.3);
        let car = vehicle("amphibian", &scene, None);
        assert_eq!(
            labels(&readings(&car, &scene, 10.0).cells),
            ["gear", "altitude"]
        );
        let start = car.state().position;
        let sea = triphibian_sim::open_water(car.sim.environment(), start.x, start.z)
            .expect("a sea somewhere");
        let mut car = placed("amphibian", &scene, Some((sea.x, sea.z, None)), None);
        for _ in 0..480 {
            car.sim.step();
        }
        let read = readings(&car, &scene, 10.0);
        assert_eq!(labels(&read.cells), ["throttle", "gear"]);
        assert_eq!(labels(&read.conditions), ["waves"]);
        assert_eq!(read.arc, 0.0, "idle: {}", read.engine);
    }

    #[test]
    fn the_arc_goes_from_idle_to_the_fastest() {
        let scene = scene(0.0, 0.0);
        let mut plane = vehicle("plane", &scene, None);
        plane.sim.step();
        let idle = readings(&plane, &scene, 10.0);
        assert_eq!((idle.arc, idle.engine.as_str()), (0.0, "800 rpm"));
        plane.sim.set_controls(
            plane.id,
            Controls {
                throttle: 1.0,
                ..Controls::default()
            },
        );
        for _ in 0..240 * 10 {
            plane.sim.step();
        }
        let full = readings(&plane, &scene, 10.0);
        // The rest of the way comes with the speed: the air helps the propeller round.
        assert!((0.85..=1.0).contains(&full.arc), "{}", full.arc);
        assert_eq!(full.cells[0].value, "100%");
        assert_eq!(full.cells[0].bar, Some(1.0));
    }

    #[test]
    fn wind_and_waves_are_told_to_the_vehicles_that_feel_them() {
        let told = |name: &str, wind: f64, waves: f64| {
            let scene = scene(wind, waves);
            let cells = readings(&vehicle(name, &scene, None), &scene, 10.0).conditions;
            cells
                .iter()
                .map(|cell| format!("{} {}", cell.label, cell.value))
                .collect::<Vec<_>>()
                .join(", ")
        };
        for flying in ["plane", "helicopter"] {
            let wind = told(flying, 8.0, 1.0);
            assert!(wind.starts_with("wind 8 m/s from "), "{wind}");
            assert!(!wind.contains("waves"), "{wind}");
        }
        assert_eq!(told("car", 8.0, 1.0), "");
        assert_eq!(told("plane", 0.0, 1.0), "");
        assert_eq!(told("boat", 8.0, 0.5), "waves 0.5 m");
        assert_eq!(told("boat", 8.0, 0.0), "");
        assert!(told("seaplane", 8.0, 0.5).contains("waves 0.5 m"));
    }

    #[test]
    fn the_hour_and_the_place_are_written_as_they_are_asked_for() {
        let scene = scene(0.0, 0.0);
        // The simulator counts angles to the left, so this is east.
        let east = -std::f64::consts::FRAC_PI_2;
        let car = placed("car", &scene, Some((-0.3, -3560.2, Some(east))), None);
        let place = |hour| readings(&car, &scene, hour).place;
        assert_eq!(
            place(10.5),
            ["x 0", "z -3560", "heading 90 deg", "time 10:30", "seed 42"].join(GAP)
        );
        assert!(place(23.0 + 59.0 / 60.0).contains("time 23:59"));
        assert!(place(23.999).contains("time 00:00"), "never 24:00");
    }

    #[test]
    fn bearings_go_round_the_compass_from_the_north() {
        let (north, east) = (DVec3::NEG_Z, DVec3::X);
        assert_eq!(bearing(north), 0);
        assert_eq!(bearing(east), 90);
        assert_eq!(bearing(-north), 180);
        assert_eq!(bearing(-east), 270);
        // Climbing changes nothing, and a hair west of north is 0 and not 360.
        assert_eq!(bearing(north + east + DVec3::Y), 45);
        assert_eq!(bearing(north - 0.001 * east), 0);
    }

    #[test]
    fn nothing_reads_minus_zero() {
        assert_eq!(whole(-0.4).to_string(), "0");
        assert_eq!(format!("{:+.1}", tenths(-0.04)), "+0.0");
        assert_eq!(format!("{:+}", whole(-0.4)), "+0");
    }
}
