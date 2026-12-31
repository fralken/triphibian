//! A vehicle with a shell is the same vehicle until it hits something.
//!
//! Run with `--nocapture` to see the measured values.

use triphibian_sim::{
    ConfigError, Controls, DQuat, DVec3, Ground, PlaneWorld, STEP, SeaWorld, Simulation, Surface,
    SurfaceKind, VehicleConfig, VehicleId, VehicleSpec, Waves,
};

const CAR: &str = include_str!("../../../assets/vehicles/car.toml");
const PLANE: &str = include_str!("../../../assets/vehicles/plane.toml");
const BOAT: &str = include_str!("../../../assets/vehicles/boat.toml");

fn asphalt() -> Simulation {
    Simulation::new(PlaneWorld::flat(Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    }))
}

/// Puts a vehicle at `at`, with the shell of its file or without.
fn spawn(sim: &mut Simulation, text: &str, at: DVec3, shell: bool) -> VehicleId {
    let config = VehicleConfig::from_toml(text).expect("a sound file");
    sim.spawn(VehicleSpec {
        shell: config.shell().filter(|_| shell),
        ..config.vehicle(at, DQuat::IDENTITY)
    })
}

#[test]
fn a_car_with_a_shell_stands_as_high() {
    let height = |shell| {
        let mut sim = asphalt();
        let car = spawn(&mut sim, CAR, DVec3::ZERO, shell);
        for _ in 0..720 {
            sim.step();
        }
        sim.state(car).position.y
    };
    let (rigid, shelled) = (height(false), height(true));
    println!("rigid {rigid:.5} m, with a shell {shelled:.5} m");
    assert!((rigid - shelled).abs() < 1e-3);
}

#[test]
fn a_shell_does_not_change_the_handling() {
    for (name, text) in [("car", CAR), ("plane", PLANE), ("boat", BOAT)] {
        let path = |shell| {
            let mut sim = match name {
                "boat" => Simulation::new(SeaWorld {
                    depth: 30.0,
                    waves: Waves::new(1, 0.3, DVec3::X),
                }),
                _ => asphalt(),
            };
            let id = spawn(&mut sim, text, DVec3::ZERO, shell);
            (0..(5.0 / STEP) as usize)
                .map(|step| {
                    let turning = step as f64 * STEP > 2.5;
                    sim.set_controls(
                        id,
                        Controls {
                            throttle: 1.0,
                            steering: if turning { 0.3 } else { 0.0 },
                            ..Controls::default()
                        },
                    );
                    sim.step();
                    sim.state(id).position
                })
                .collect::<Vec<_>>()
        };
        let (rigid, shelled) = (path(false), path(true));
        let apart = rigid
            .iter()
            .zip(&shelled)
            .map(|(a, b)| a.distance(*b))
            .fold(0.0, f64::max);
        let far = rigid.last().unwrap().length();
        println!("{name}: {far:.1} m away, {apart:.4} m apart");
        assert!(far > 10.0, "{name} went only {far} m");
        assert!(apart < 0.05, "{name}: {apart} m apart");
    }
}

#[test]
fn a_ray_finds_the_shell_of_another_vehicle_and_not_its_own() {
    let mut sim = asphalt();
    let car = spawn(&mut sim, CAR, DVec3::ZERO, true);
    let other = spawn(&mut sim, CAR, DVec3::X * 10.0, true);
    sim.step();
    let nose = sim.state(car).position + DVec3::new(0.3, 3.0, -1.6);

    let hit = sim.ground(Some(other)).cast(nose, DVec3::NEG_Y, 10.0);
    let hit = hit.expect("the car is below");
    assert_eq!(hit.vehicle, Some(car));
    assert_eq!(hit.surface.kind, SurfaceKind::Metal);
    // The bonnet, not as high as the roof.
    let top = sim.state(car).position.y + 0.14;
    assert!((hit.point.y - top).abs() < 0.05, "hit at {}", hit.point.y);

    let hit = sim.ground(Some(car)).cast(nose, DVec3::NEG_Y, 10.0);
    let hit = hit.expect("the ground is below");
    assert_eq!(hit.vehicle, None);
    assert!(hit.point.y.abs() < 1e-6);

    // It is still so once the shell has been replaced.
    sim.repair(car);
    let hit = sim.ground(Some(other)).cast(nose, DVec3::NEG_Y, 10.0);
    assert_eq!(hit.expect("the car is below").vehicle, Some(car));
    let hit = sim.ground(Some(car)).cast(nose, DVec3::NEG_Y, 10.0);
    assert_eq!(hit.expect("the ground is below").vehicle, None);
}

#[test]
fn two_runs_with_a_shell_are_identical() {
    let run = || {
        let mut sim = asphalt();
        let car = spawn(&mut sim, CAR, DVec3::Y * 1.5, true);
        let other = spawn(&mut sim, CAR, DVec3::new(0.5, 0.0, -12.0), true);
        sim.set_velocity(car, DVec3::NEG_Z * 15.0);
        for _ in 0..480 {
            sim.step();
        }
        sim.repair(car);
        for _ in 0..120 {
            sim.step();
        }
        (sim.state(car), sim.state(other))
    };
    assert_eq!(run(), run());
}

#[test]
fn a_wrong_shell_is_refused() {
    for (key, wrong) in [
        ("nodes = [3, 2, 7]", "nodes = [1, 2, 7]"),
        ("nodes = [3, 2, 7]", "nodes = [3, 10, 7]"),
        ("nodes = [3, 2, 7]", "nodes = [3, 2, 4]"),
        ("mass_share = 0.15", "mass_share = 0.01"),
        ("mass_share = 0.15", "mass_share = 0.5"),
        ("stiffness = 110.0", "stiffness = 10.0"),
        ("stiffness = 110.0", "stiffness = nan"),
        ("yield_strain = 0.03", "yield_strain = 0.0"),
        ("yield_strain = 0.03", "yield_strain = 0.3"),
        ("crush = 0.5", "crush = 0.05"),
        ("crush = 0.5", "crush = 1.0"),
    ] {
        for text in [CAR, PLANE, BOAT] {
            assert!(text.contains(key), "{key} is not in the file");
            let refused = VehicleConfig::from_toml(&text.replace(key, wrong));
            assert!(
                matches!(refused, Err(ConfigError::Invalid(_))),
                "{wrong} was accepted"
            );
        }
    }
    let unknown = CAR.replace("crush = 0.5", "crash = 0.5");
    assert!(matches!(
        VehicleConfig::from_toml(&unknown),
        Err(ConfigError::Parse(_))
    ));
    // A core cannot make up for nodes that are further out than the mass of the file.
    let slim = PLANE.replace(
        "inertia = [1400.0, 2200.0, 1100.0]",
        "inertia = [100.0, 100.0, 100.0]",
    );
    assert_ne!(slim, PLANE);
    assert!(matches!(
        VehicleConfig::from_toml(&slim),
        Err(ConfigError::Invalid(_))
    ));
}

#[test]
fn an_empty_table_asks_for_the_usual_shell() {
    let start = CAR.find("[shell]").unwrap();
    let end = start + CAR[start..].find("[engine]").unwrap();
    let shell = |table: &str| {
        let text = format!("{}{table}{}", &CAR[..start], &CAR[end..]);
        VehicleConfig::from_toml(&text).unwrap().shell()
    };
    let shipped = VehicleConfig::from_toml(CAR).unwrap().shell();
    assert!(shipped.is_some());
    assert_eq!(shell("[shell]\n"), shipped);
    assert_eq!(shell(""), None);
}
