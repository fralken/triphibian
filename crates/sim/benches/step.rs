//! How long physics takes: a second of simulated time, which is 240 steps, for the car, the car
//! afloat, the boat and the plane on the generated world, terrain colliders included; and for the
//! car with bodywork that dents, driving and lying on its roof; and
//! for the car standing among things that can move, and the boat among things that float.
//!
//! `cargo bench -p triphibian-sim`. The result is time per second of simulation: divide by 240 for
//! one step. The budgets are in `docs/testing.md`.

use std::time::Duration;

use criterion::{BatchSize, Criterion, Throughput, criterion_group, criterion_main};
use triphibian_sim::{
    BoatConfig, CarConfig, Controls, DQuat, DVec3, EndlessWorld, Environment, FlatConfig,
    FlatWorld, Obstacle, PlaneConfig, PlaneWorld, Simulation, Solid, Surface, SurfaceKind,
    VehicleId, VehicleSpec,
};

const SEED: u64 = 42;
/// Steps in a second of simulated time.
const SECOND: u64 = 240;
/// Steps taken before the timing starts, so that the ground around the vehicle is loaded.
const SETTLE: usize = 8;

/// A simulation of the world with its vehicle on the home airstrip, and the first terrain loaded.
fn start(
    spawn: impl FnOnce(DVec3, DQuat) -> triphibian_sim::VehicleSpec,
) -> (Simulation, VehicleId) {
    let world = EndlessWorld::new(SEED);
    let start = world.start();
    let ground = DVec3::new(start.x, world.height(start.x, start.z), start.z);
    let mut sim = Simulation::new(world);
    let id = sim.spawn(spawn(ground, DQuat::from_rotation_y(start.yaw)));
    (sim, id)
}

/// The first place east of the start where the sea is at least 5 m deep.
fn open_sea(world: &EndlessWorld) -> (f64, f64) {
    let start = world.start();
    (0..100_000)
        .map(|i| (start.x + 20.0 * f64::from(i), start.z))
        .find(|&(x, z)| world.height(x, z) < -5.0)
        .expect("there is sea to the east")
}

/// The car standing on a flat world beside 50 towers of four crates.
fn among_things() -> Simulation {
    let asphalt = Surface {
        friction: 1.0,
        kind: SurfaceKind::Asphalt,
    };
    let wood = Surface {
        friction: 0.5,
        kind: SurfaceKind::Wood,
    };
    let mut sim = Simulation::new(PlaneWorld::flat(asphalt));
    sim.spawn(CarConfig::standard().vehicle(DVec3::ZERO, DQuat::IDENTITY));
    for i in 0..200 {
        let (tower, level) = (i / 4, i % 4);
        let one = Obstacle {
            shape: Solid::Box(DVec3::splat(0.4)),
            position: DVec3::new(
                5.0 + 2.0 * f64::from(tower % 10),
                0.4 + 0.8 * f64::from(level),
                2.0 * f64::from(tower / 10),
            ),
            rotation: DQuat::IDENTITY,
            surface: wood,
        };
        sim.add_thing(one, 30.0);
    }
    sim
}

/// The boat on waves among 200 buoys and barrels.
fn among_buoys() -> Simulation {
    let metal = Surface {
        friction: 0.4,
        kind: SurfaceKind::Metal,
    };
    let water = "kind = \"flat\"\n[water]\nwaves = 0.3";
    let mut sim = Simulation::new(FlatWorld::new(FlatConfig::from_toml(water).unwrap()));
    sim.spawn(BoatConfig::standard().vehicle(DVec3::new(-20.0, 0.0, 0.0), DQuat::IDENTITY));
    for i in 0..200 {
        let place = DVec3::new(4.0 * f64::from(i % 20), 0.4, 4.0 * f64::from(i / 20));
        let one = Obstacle {
            shape: Solid::Ball(0.4),
            position: place,
            rotation: DQuat::IDENTITY,
            surface: metal,
        };
        sim.add_moored(one, 60.0, if i % 2 == 0 { 0.4 } else { 0.0 });
    }
    sim
}

fn run(sim: &mut Simulation) {
    for _ in 0..SECOND {
        sim.step();
    }
}

fn steps(c: &mut Criterion) {
    let mut group = c.benchmark_group("one second of simulation");
    group.throughput(Throughput::Elements(SECOND));
    group.sample_size(20);
    group.measurement_time(Duration::from_secs(6));

    group.bench_function("car, full throttle", |b| {
        b.iter_batched(
            || {
                let (mut sim, id) = start(|at, heading| CarConfig::standard().vehicle(at, heading));
                sim.set_controls(
                    id,
                    Controls {
                        throttle: 1.0,
                        ..Controls::default()
                    },
                );
                for _ in 0..SETTLE {
                    sim.step();
                }
                sim
            },
            |mut sim| run(&mut sim),
            BatchSize::PerIteration,
        );
    });

    group.bench_function("car with a shell, full throttle", |b| {
        b.iter_batched(
            || {
                let (mut sim, id) = start(|at, heading| {
                    let car = CarConfig::standard();
                    VehicleSpec {
                        shell: car.shell,
                        ..car.vehicle(at, heading)
                    }
                });
                sim.set_controls(
                    id,
                    Controls {
                        throttle: 1.0,
                        ..Controls::default()
                    },
                );
                for _ in 0..SETTLE {
                    sim.step();
                }
                sim
            },
            |mut sim| run(&mut sim),
            BatchSize::PerIteration,
        );
    });

    group.bench_function("car with a shell, on its roof", |b| {
        b.iter_batched(
            || {
                let (mut sim, _) = start(|at, heading| {
                    let car = CarConfig::standard();
                    VehicleSpec {
                        shell: car.shell,
                        position: at + DVec3::Y * (car.body.half_extents[1] + 0.05),
                        rotation: heading * DQuat::from_rotation_z(std::f64::consts::PI),
                        ..car.vehicle(at, heading)
                    }
                });
                // Until it lies still.
                for _ in 0..SECOND {
                    sim.step();
                }
                sim
            },
            |mut sim| run(&mut sim),
            BatchSize::PerIteration,
        );
    });

    group.bench_function("car, floating on waves", |b| {
        b.iter_batched(
            || {
                let world = EndlessWorld::new(SEED).with_waves(0.5);
                let (x, z) = open_sea(&world);
                let mut sim = Simulation::new(world);
                sim.spawn(CarConfig::standard().vehicle(DVec3::new(x, -0.7, z), DQuat::IDENTITY));
                for _ in 0..SETTLE {
                    sim.step();
                }
                sim
            },
            |mut sim| run(&mut sim),
            BatchSize::PerIteration,
        );
    });

    group.bench_function("boat, full throttle on waves", |b| {
        b.iter_batched(
            || {
                let world = EndlessWorld::new(SEED).with_waves(0.5);
                let (x, z) = open_sea(&world);
                let mut sim = Simulation::new(world);
                let at = DVec3::new(x, 0.0, z);
                let id = sim.spawn(BoatConfig::standard().vehicle(at, DQuat::IDENTITY));
                sim.set_controls(
                    id,
                    Controls {
                        throttle: 1.0,
                        ..Controls::default()
                    },
                );
                for _ in 0..SETTLE {
                    sim.step();
                }
                sim
            },
            |mut sim| run(&mut sim),
            BatchSize::PerIteration,
        );
    });

    group.bench_function("plane, flying", |b| {
        b.iter_batched(
            || {
                let (mut sim, id) = start(|at, heading| {
                    let mut spec = PlaneConfig::standard().vehicle(at + DVec3::Y * 300.0, heading);
                    spec.velocity = heading * DVec3::NEG_Z * 45.0;
                    spec
                });
                sim.set_controls(
                    id,
                    Controls {
                        throttle: 0.6,
                        ..Controls::default()
                    },
                );
                for _ in 0..SETTLE {
                    sim.step();
                }
                sim
            },
            |mut sim| run(&mut sim),
            BatchSize::PerIteration,
        );
    });
    group.bench_function("boat among 200 things afloat", |b| {
        b.iter_batched(
            among_buoys,
            |mut sim| run(&mut sim),
            BatchSize::PerIteration,
        );
    });
    for (name, awake) in [
        ("car among 200 things at rest", false),
        ("car among 200 things kept awake", true),
    ] {
        group.bench_function(name, |b| {
            b.iter_batched(
                || {
                    let mut sim = among_things();
                    for _ in 0..SECOND {
                        sim.step();
                    }
                    sim
                },
                |mut sim| {
                    let things: Vec<_> = sim.things().map(|(id, _)| id).collect();
                    for _ in 0..SECOND {
                        for thing in things.iter().filter(|_| awake) {
                            sim.wake(*thing);
                        }
                        sim.step();
                    }
                },
                BatchSize::PerIteration,
            );
        });
    }

    group.finish();
}

criterion_group!(benches, steps);
criterion_main!(benches);
