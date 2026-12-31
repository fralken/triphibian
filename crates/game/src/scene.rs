//! Which world is played, and where the drawing has its origin.

use std::sync::Arc;

use bevy::prelude::*;
use triphibian_sim::{DVec3, EndlessWorld, FlatWorld, Waves};

use crate::physics::Physics;

/// Beyond this distance from the origin, along x or z, the drawing moves it.
const DRIFT: f64 = 1024.0;
/// The origin moves in whole multiples of this, which `f32` holds exactly.
const SNAP: f64 = 512.0;

/// The world being played.
#[derive(Resource, Clone)]
pub enum Scene {
    /// The generated world.
    Endless(Arc<EndlessWorld>),
    /// Flat ground with patches and obstacles, from a file.
    Flat(Arc<FlatWorld>),
}

impl Scene {
    /// The waves of its water, if it has any.
    pub fn waves(&self) -> Option<&Waves> {
        match self {
            Self::Endless(world) => Some(world.waves()),
            Self::Flat(world) => world.waves(),
        }
    }
}

/// The point of the world that is drawn at zero. The simulation works in `f64`, the drawing in
/// `f32`, which loses precision far from zero: so the drawing keeps zero near the car.
#[derive(Resource, Default)]
pub struct Origin(pub DVec3);

impl Origin {
    /// Where to draw a point of the world.
    pub fn drawn(&self, point: DVec3) -> Vec3 {
        (point - self.0).as_vec3()
    }
}

/// The origin has moved: add this to everything that stays where it was put.
#[derive(Message)]
pub struct OriginMoved(pub Vec3);

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<OriginMoved>()
            // Before anything is drawn in this frame.
            .add_systems(PreUpdate, follow);
    }
}

/// The origin to use when the car is at `car`, if the present one is too far from it.
fn moved(origin: DVec3, car: DVec3) -> Option<DVec3> {
    let away = (car.x - origin.x).abs().max((car.z - origin.z).abs());
    let snap = |v: f64| (v / SNAP).round() * SNAP;
    (away > DRIFT).then(|| DVec3::new(snap(car.x), 0.0, snap(car.z)))
}

fn follow(
    scene: Res<Scene>,
    physics: Res<Physics>,
    mut origin: ResMut<Origin>,
    mut messages: MessageWriter<OriginMoved>,
) {
    // A flat world is small, and drawn once where it is.
    if matches!(*scene, Scene::Flat(_)) {
        return;
    }
    if let Some(next) = moved(origin.0, physics.state().position) {
        messages.write(OriginMoved((origin.0 - next).as_vec3()));
        origin.0 = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_origin_follows_a_car_that_goes_far() {
        let origin = DVec3::ZERO;
        assert_eq!(moved(origin, DVec3::new(1000.0, 50.0, -1000.0)), None);
        let next = moved(origin, DVec3::new(1100.0, 50.0, -30_000.0)).expect("moved");
        assert_eq!(next, DVec3::new(1024.0, 0.0, -30_208.0));
    }
}
