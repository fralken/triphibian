//! Wings, tail and fins, drawn from the same lifting strips the simulation uses, with control
//! surfaces that move as the pilot asks.

use bevy::prelude::*;
use triphibian_sim::{DVec3, FoilControl, FoilSpec, VehicleConfig};

use super::parts::Paints;
use super::shape::{self, Profile};
use crate::files::vehicle_look::SurfacesLook;
use crate::physics::Physics;

/// Strips whose ends are closer than this, in metres, are one surface: no face between them.
const JOINED: f64 = 0.05;
/// The widest gap across the fuselage, in metres, that is filled between mirrored surfaces.
const WIDEST_MIDDLE: f64 = 2.0;

/// A control surface, hinged at its leading edge.
#[derive(Component)]
pub(super) struct Flap {
    control: FoilControl,
    /// Angle at full input, in radians, with the sign that makes it do what the pilot asks.
    throw: f32,
}

/// The strips of a vehicle, and the angle in degrees through which each control turns its own.
fn strips(vehicle: &VehicleConfig) -> (Vec<FoilSpec>, impl Fn(FoilControl) -> f64) {
    let (strips, aileron, elevator, rudder, helm) = match vehicle {
        VehicleConfig::Car(_) => (Vec::new(), 0.0, 0.0, 0.0, 0.0),
        VehicleConfig::Plane(plane) => {
            let travel = &plane.travel;
            let (aileron, elevator, rudder) = (travel.aileron, travel.elevator, travel.rudder);
            (plane.strips(), aileron, elevator, rudder, 0.0)
        }
        VehicleConfig::Boat(boat) => (boat.strips(), 0.0, 0.0, 0.0, boat.outboard.max_angle),
    };
    let travel = move |control| match control {
        FoilControl::Aileron => aileron,
        FoilControl::Elevator => elevator,
        FoilControl::Rudder => rudder,
        FoilControl::Helm => helm,
    };
    (strips, travel)
}

/// Wings, tailplane and fin, one plate for each strip of the simulation, with a movable part
/// at the back where the strip has a control.
pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    paints: &Paints,
    look: &SurfacesLook,
    vehicle: &VehicleConfig,
    hull: Entity,
) {
    let (strips, travel) = strips(vehicle);
    let tip_light = meshes.add(Cuboid::new(0.08, 0.08, 0.12));
    let widest = strips
        .iter()
        .map(|s| s.position.x.abs() + s.span / 2.0)
        .fold(0.0, f64::max);
    let strips = with_middles(strips);
    for (index, strip) in strips.iter().enumerate() {
        let (span, chord) = (strip.span as f32, strip.chord as f32);
        // The camber of the profile is the one that gives the angle of zero lift the simulation
        // uses.
        let zero_lift = strip.section.zero_lift as f32;
        let thickness = if zero_lift < 0.0 {
            look.wing_thickness
        } else {
            look.tail_thickness
        };
        let profile = Profile::for_zero_lift(zero_lift, thickness);
        let open = ends(strip).map(|end| {
            !strips.iter().enumerate().any(|(other, s)| {
                other != index && ends(s).iter().any(|e| e.distance(end) < JOINED)
            })
        });
        let basis = Mat3::from_cols(strip.across().as_vec3(), strip.normal.as_vec3(), Vec3::Z);
        // The strip turns about its quarter chord line, where the simulation puts the force.
        let root = commands
            .spawn((
                Transform {
                    translation: strip.position.as_vec3(),
                    rotation: Quat::from_mat3(&basis)
                        * Quat::from_rotation_x(strip.incidence as f32),
                    ..default()
                },
                Visibility::default(),
                ChildOf(hull),
            ))
            .id();
        // What is hinged takes the back of the profile, so that the two meet without a step.
        let share = if strip.control.is_some() {
            1.0 - look.hinged
        } else {
            1.0
        };
        let leading = -chord / 4.0;
        commands.spawn((
            Mesh3d(meshes.add(shape::wing(span, chord, profile, 0.0, share, open))),
            MeshMaterial3d(paints.get(&look.paint)),
            Transform::from_xyz(0.0, 0.0, leading),
            ChildOf(root),
        ));
        if let Some((control, angle)) = strip.control {
            let hinge = commands
                .spawn((
                    Flap {
                        control,
                        throw: angle.signum() as f32 * travel(control).to_radians() as f32,
                    },
                    // On the mean line of the profile, where the moving part turns.
                    Transform::from_xyz(
                        0.0,
                        profile.mean_line(share) * chord,
                        leading + share * chord,
                    ),
                    Visibility::default(),
                    ChildOf(root),
                ))
                .id();
            // A little narrower than the strip, so that the gap at its ends shows.
            commands.spawn((
                Mesh3d(meshes.add(shape::wing(
                    span - 0.04,
                    chord,
                    profile,
                    share,
                    1.0,
                    [true; 2],
                ))),
                MeshMaterial3d(paints.get(&look.moving)),
                Transform::default(),
                ChildOf(hinge),
            ));
        }
        // Navigation lights on the tip of the wing: red on the left, green on the right.
        if let Some([left, right]) = &look.tip_lights
            && strip.normal.y > 0.5
            && strip.position.x.abs() + strip.span / 2.0 > widest - 1e-6
        {
            let side = strip.position.x.signum() as f32;
            commands.spawn((
                Mesh3d(tip_light.clone()),
                MeshMaterial3d(paints.get(if side < 0.0 { left } else { right })),
                Transform::from_xyz(side * (span / 2.0 + 0.02), 0.0, 0.1),
                ChildOf(root),
            ));
        }
    }
}

/// The two ends of a strip, across its span.
fn ends(strip: &FoilSpec) -> [DVec3; 2] {
    let half = strip.across() * strip.span / 2.0;
    [strip.position - half, strip.position + half]
}

/// The strips, and a piece joining each mirrored pair of surfaces across the fuselage where
/// their inner ends stop short of it, as the wing of a real aircraft goes on over the cabin.
/// It has the profile, chord and incidence of the strips it joins, and their control if they
/// move the same way. It is only drawn: the simulation has no strip there.
fn with_middles(mut strips: Vec<FoilSpec>) -> Vec<FoilSpec> {
    let mut middles = Vec::new();
    for (index, strip) in strips.iter().enumerate() {
        if strip.position.x <= 0.0 || strip.normal.y < 0.5 {
            continue;
        }
        let mirror = strip.position * DVec3::new(-1.0, 1.0, 1.0);
        let Some(other) = strips.iter().find(|s| s.position.distance(mirror) < 1e-6) else {
            continue;
        };
        let inner = |s: &FoilSpec| {
            let [a, b] = ends(s);
            if a.x.abs() < b.x.abs() { a } else { b }
        };
        let (right, left) = (inner(strip), inner(other));
        let joined = strips
            .iter()
            .enumerate()
            .any(|(i, s)| i != index && ends(s).iter().any(|e| e.distance(right) < JOINED));
        let gap = right.x - left.x;
        if joined || gap <= 0.0 || gap > WIDEST_MIDDLE {
            continue;
        }
        let control = match (strip.control, other.control) {
            (Some((control, a)), Some((_, b))) if a.signum() == b.signum() => Some((control, a)),
            _ => None,
        };
        middles.push(FoilSpec {
            position: (right + left) / 2.0,
            normal: DVec3::Y,
            span: gap,
            control,
            ..*strip
        });
    }
    strips.extend(middles);
    strips
}

pub(super) fn move_flaps(physics: Res<Physics>, mut flaps: Query<(&Flap, &mut Transform)>) {
    let controls = physics.sim.controls(physics.id);
    for (flap, mut transform) in &mut flaps {
        // A positive angle lowers the trailing edge.
        let angle = flap.control.input(&controls) as f32 * flap.throw;
        transform.rotation = Quat::from_rotation_x(angle);
    }
}

#[cfg(test)]
mod tests {
    use triphibian_sim::PlaneConfig;

    use super::*;

    #[test]
    fn the_wing_and_the_tailplane_go_on_across_the_fuselage() {
        let config = PlaneConfig::standard();
        let strips = config.strips();
        let all = with_middles(strips.clone());
        let middles = &all[strips.len()..];
        // One for the wing and one for the tailplane; the fin is not mirrored.
        assert_eq!(middles.len(), 2);
        for middle in middles {
            assert!(middle.position.x.abs() < 1e-9);
            // Each end meets the inner end of a strip.
            for end in ends(middle) {
                assert!(
                    strips
                        .iter()
                        .any(|s| ends(s).iter().any(|e| e.distance(end) < 0.01))
                );
            }
        }
        // The middle of the tailplane moves with the elevator, that of the wing does not move.
        assert!(middles.iter().any(|m| m.control.is_some()));
        assert!(middles.iter().any(|m| m.control.is_none()));
    }
}
