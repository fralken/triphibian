//! A lap of the paved circuit, driven by a simulated driver who knows the road.

use triphibian_sim::{
    Along, Controls, DQuat, DVec3, FlatConfig, FlatWorld, GRAVITY, STEP, Simulation, VehicleConfig,
    VehicleState,
};

/// Someone who follows the middle of a road.
struct Driver {
    line: Vec<Along>,
    /// The speed at each place of the line that leaves the next bends possible.
    speeds: Vec<f64>,
    /// Where on the line the car is.
    here: usize,
}

impl Driver {
    /// One who takes bends with this share of the weight as push to the side.
    fn new(line: Vec<Along>, grip: f64) -> Self {
        let push = grip * GRAVITY;
        let bend = |place: &Along| (push / place.curve.abs()).sqrt().min(90.0);
        let mut speeds: Vec<f64> = line.iter().map(bend).collect();
        // Twice round, as the first bend is after the last straight.
        for k in (0..line.len()).rev().chain((0..line.len()).rev()) {
            let next = (k + 1) % line.len();
            let gap = line[k].at.distance(line[next].at);
            let braked = speeds[next].powi(2) + 2.0 * 0.7 * push * gap;
            speeds[k] = speeds[k].min(braked.sqrt());
        }
        Self {
            line,
            speeds,
            here: 0,
        }
    }

    /// The controls for a car here, which looks some way ahead.
    fn drive(&mut self, car: &VehicleState) -> Controls {
        let at = car.position;
        let away = |k: usize| {
            let place = self.line[k].at;
            (place.x - at.x).hypot(place.y - at.z)
        };
        let count = self.line.len();
        // It cannot have gone far since it was last asked.
        let near = (0..40).map(|k| (self.here + k) % count);
        self.here = near.min_by(|&a, &b| away(a).total_cmp(&away(b))).unwrap();
        let speed = car.velocity.length();
        let (mut ahead, mut far) = (self.here, 0.0);
        while far < 5.0 + 0.45 * speed {
            let next = (ahead + 1) % count;
            far += self.line[ahead].at.distance(self.line[next].at);
            ahead = next;
        }
        let to = self.line[ahead].at;
        let to = car.rotation.inverse() * DVec3::new(to.x - at.x, 0.0, to.y - at.z);
        // The circle through both, for wheels 2.5 m apart that turn by about half a radian.
        let angle = (2.0 * 2.5 * to.x / to.length_squared()).atan();
        let faster = self.speeds[self.here] - speed;
        Controls {
            throttle: (0.5 * faster).clamp(0.0, 1.0),
            brake: (-0.4 * faster).clamp(0.0, 1.0),
            steering: (angle / 0.5).clamp(-1.0, 1.0),
            ..Controls::default()
        }
    }
}

#[test]
fn a_car_and_a_van_go_round_without_leaving_the_asphalt() {
    let config = FlatConfig::from_toml(include_str!("../../../assets/worlds/circuit.toml"));
    let world = FlatWorld::new(config.unwrap());
    let road = &world.roads()[0];
    let car = include_str!("../../../assets/vehicles/car.toml");
    let van = include_str!("../../../assets/vehicles/van.toml");
    for (vehicle, grip, longest) in [(car, 0.7, 115.0), (van, 0.55, 135.0)] {
        let mut sim = Simulation::new(world.clone());
        let config = VehicleConfig::from_toml(vehicle).unwrap();
        // At the first place of the road, along it.
        let line = road.line(1.0);
        let first = line[0];
        let rotation =
            DQuat::from_rotation_arc(DVec3::NEG_Z, DVec3::new(first.way.x, 0.0, first.way.y));
        // Hulls that dent take six times as long, and nothing is hit.
        let ground = DVec3::new(first.at.x, 0.0, first.at.y);
        let id = sim.spawn(config.vehicle(ground, rotation));
        let mut driver = Driver::new(line, grip);
        let (mut time, mut before, mut half) = (0.0, 0, false);
        let (mut top, mut laps) = (0.0_f64, 0);
        while laps == 0 && time < longest {
            let state = sim.state(id);
            assert!(
                road.holds(state.position.x, state.position.z),
                "off the road after {time:.1} s at {}",
                state.position
            );
            top = top.max(state.velocity.length());
            let controls = driver.drive(&state);
            half |= driver.here > driver.line.len() / 2;
            laps += usize::from(half && driver.here < before);
            before = driver.here;
            sim.set_controls(id, controls);
            for _ in 0..8 {
                sim.step();
                time += STEP;
            }
        }
        println!(
            "a lap of {:.0} m in {time:.0} s, at most {:.0} km/h",
            road.length(),
            top * 3.6
        );
        assert_eq!(laps, 1, "in {longest} s");
        assert!(top > 30.0, "{top} m/s");
    }
}
