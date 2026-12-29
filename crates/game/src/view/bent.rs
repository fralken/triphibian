//! What bends about its attachment: wings, tail, and what hangs on them. Wheels and legs are not
//! here, as the telemetry says where they are.

use bevy::prelude::*;
use triphibian_sim::VehicleConfig;

use crate::physics::Physics;

/// Holds the parts of one attachment, which keep the coordinates of the hull.
#[derive(Component)]
pub(super) struct Bent {
    attachment: usize,
    /// The point about which it turns, in hull coordinates.
    pivot: Vec3,
}

impl Bent {
    /// Where its parts are, turned by `bend` about the pivot.
    fn turned(&self, bend: Quat) -> Transform {
        Transform::from_translation(self.pivot - bend * self.pivot).with_rotation(bend)
    }
}

/// The entities on which wings and tail are drawn.
pub(super) struct Holders {
    hull: Entity,
    /// One for each attachment. None if nothing bends.
    bent: Vec<Entity>,
    /// Middle of each strip that carries the vehicle, and its attachment.
    level: Vec<(Vec3, Option<usize>)>,
}

impl Holders {
    pub fn spawn(commands: &mut Commands, vehicle: &VehicleConfig, hull: Entity) -> Self {
        let bent = |(attachment, spec): (usize, triphibian_sim::AttachmentSpec)| {
            let pivot = spec.pivot.as_vec3();
            let on = Bent { attachment, pivot };
            let place = on.turned(Quat::IDENTITY);
            commands
                .spawn((on, place, Visibility::default(), ChildOf(hull)))
                .id()
        };
        let strips = vehicle.held_strips();
        Self {
            hull,
            bent: vehicle
                .attached()
                .into_iter()
                .enumerate()
                .map(bent)
                .collect(),
            level: strips
                .iter()
                .filter(|(strip, _)| strip.normal.y > 0.5)
                .map(|(strip, on)| (strip.position.as_vec3(), *on))
                .collect(),
        }
    }

    /// What holds the parts of an attachment, or of none.
    pub fn on(&self, attachment: Option<usize>) -> Entity {
        attachment
            .and_then(|index| self.bent.get(index))
            .copied()
            .unwrap_or(self.hull)
    }

    /// What holds the wing nearest to a place.
    pub fn on_wing(&self, at: Vec3) -> Entity {
        self.on(nearest(&self.level, at))
    }
}

/// The attachment of the strip nearest to a place.
fn nearest(strips: &[(Vec3, Option<usize>)], at: Vec3) -> Option<usize> {
    let away = |strip: &(Vec3, Option<usize>)| strip.0.distance_squared(at);
    strips
        .iter()
        .min_by(|a, b| away(a).total_cmp(&away(b)))
        .and_then(|strip| strip.1)
}

pub(super) fn follow(physics: Res<Physics>, mut held: Query<(&Bent, &mut Transform)>) {
    if held.is_empty() {
        return;
    }
    let bends = physics.sim.bends(physics.id);
    for (bent, mut transform) in &mut held {
        if let Some(bend) = bends.get(bent.attachment) {
            transform.set_if_neq(bent.turned(bend.as_quat()));
        }
    }
}

#[cfg(test)]
mod tests {
    use triphibian_sim::DQuat;

    use super::*;

    fn biplane() -> VehicleConfig {
        let text = include_str!("../../../../assets/vehicles/biplane.toml");
        VehicleConfig::from_toml(text).expect("a sound file")
    }

    #[test]
    fn what_hangs_on_an_attachment_turns_about_its_pivot() {
        let bent = Bent {
            attachment: 0,
            pivot: Vec3::new(0.5, 0.2, -0.3),
        };
        let bend = DQuat::from_rotation_y(-0.6).as_quat();
        let turned = bent.turned(bend);
        assert!(turned.transform_point(bent.pivot).distance(bent.pivot) < 1e-6);
        let tip = bent.pivot + Vec3::X * 4.0;
        let expected = bent.pivot + bend * Vec3::X * 4.0;
        assert!(turned.transform_point(tip).distance(expected) < 1e-5);
    }

    #[test]
    fn the_struts_between_the_wings_hang_on_the_wing_of_their_side() {
        let vehicle = biplane();
        let strips: Vec<_> = vehicle
            .held_strips()
            .iter()
            .filter(|(strip, _)| strip.normal.y > 0.5)
            .map(|(strip, on)| (strip.position.as_vec3(), *on))
            .collect();
        for side in [-1.0, 1.0] {
            let on = nearest(&strips, Vec3::new(side * 1.9, 0.37, 0.0)).expect("held");
            // Whatever hangs there is on the same side, and ahead of the tail.
            let mates = strips.iter().filter(|(_, other)| *other == Some(on));
            assert!(mates.clone().count() > 1);
            assert!(mates.clone().all(|(at, _)| at.x * side > 0.0 && at.z < 1.0));
        }
    }
}
