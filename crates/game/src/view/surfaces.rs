//! Wings, tail and fins, drawn from the same lifting strips the simulation uses, with control
//! surfaces that move as in the simulation, and the plates of an air brake.

use bevy::prelude::*;
use triphibian_sim::{AirBrakeConfig, DVec3, FoilControl, FoilSpec, VehicleConfig};

use super::Source;
use super::bent::Holders;
use super::parts::Paints;
use super::shape::{self, Planform, Profile};
use crate::files::vehicle_look::{AirBrakeLook, SurfacesLook};
use crate::physics::Physics;
use crate::session::Kept;

/// Strips whose ends are closer than this, in metres, are one surface: no face between them.
const JOINED: f64 = 0.06;
/// How much longer than in the simulation, in metres, a strip is drawn that meets another one: with
/// dihedral they end a few millimetres apart, and light would shine through.
const OVERLAP: f64 = 0.006;
/// The widest gap across the fuselage, in metres, that is filled between mirrored surfaces.
const WIDEST_MIDDLE: f64 = 2.0;

/// Thickness of the plates of an air brake, in metres.
const PLATE: f32 = 0.03;
/// Seconds an air brake takes to open as drawn. In the simulation it is open at once.
const OPENING: f32 = 0.25;

/// A plate of an air brake, hinged at its front edge.
#[derive(Component)]
pub(super) struct Plate {
    /// Angle at which it is open, in radians, with the sign that turns its back edge outwards.
    open: f32,
}

/// A control surface, hinged at its leading edge.
#[derive(Component)]
pub(super) struct Flap {
    control: FoilControl,
    /// The line it turns on.
    hinge: Vec3,
    /// Angle at full input, in radians, with the sign that makes it do what the pilot asks.
    throw: f32,
}

/// The angle in degrees through which each control turns the strips of a vehicle.
fn travel(vehicle: &VehicleConfig) -> impl Fn(FoilControl) -> f64 {
    let (aileron, elevator, rudder, helm) = match vehicle {
        VehicleConfig::Plane(plane) => {
            let travel = &plane.travel;
            (travel.aileron, travel.elevator, travel.rudder, 0.0)
        }
        VehicleConfig::Boat(boat) => (0.0, 0.0, 0.0, boat.outboard.max_angle),
        // A car has no strips. Tailplane and fin of a helicopter have no moving parts: the rotors do
        // the steering.
        VehicleConfig::Car(_) | VehicleConfig::Helicopter(_) => (0.0, 0.0, 0.0, 0.0),
    };
    move |control| match control {
        FoilControl::Aileron => aileron,
        FoilControl::Elevator => elevator,
        FoilControl::Rudder => rudder,
        FoilControl::Helm => helm,
    }
}

/// Wings, tailplane and fin, one plate for each strip of the simulation, with a movable part
/// at the back where the strip has a control. Each hangs on what holds it, which may bend; the
/// pieces across the fuselage stay on the hull.
pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    paints: &Paints,
    look: &SurfacesLook,
    vehicle: &VehicleConfig,
    holders: &Holders,
) {
    let travel = travel(vehicle);
    let (strips, on): (Vec<_>, Vec<_>) = vehicle.held_strips().into_iter().unzip();
    let tip_light = meshes.add(Cuboid::new(0.08, 0.08, 0.12));
    let widest = strips
        .iter()
        .map(|s| s.position.x.abs() + s.span / 2.0)
        .fold(0.0, f64::max);
    let planforms = planforms(&strips);
    let sides = |mirrored| if mirrored { 2 } else { 1 };
    let surfaces = vehicle.surfaces().iter().enumerate();
    let mut surface: Vec<usize> = surfaces
        .flat_map(|(at, s)| std::iter::repeat_n(at, sides(s.mirrored)))
        .collect();
    let (strips, planforms, like) = with_middles(strips, planforms);
    surface.extend(
        like.into_iter()
            .map(|strip| surface[strip])
            .collect::<Vec<_>>(),
    );
    for (index, (strip, &planform)) in strips.iter().zip(&planforms).enumerate() {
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
                Source::Physics("surfaces", surface.get(index).copied()),
                Transform {
                    translation: strip.position.as_vec3(),
                    rotation: Quat::from_mat3(&basis)
                        * Quat::from_rotation_x(strip.incidence as f32),
                    ..default()
                },
                Visibility::default(),
                ChildOf(holders.on(on.get(index).copied().flatten())),
            ))
            .id();
        // What is hinged takes the back of the profile, so that the two meet without a step.
        let share = if strip.control.is_some() {
            1.0 - look.hinged
        } else {
            1.0
        };
        let (leading, _) = planform.hinge(0.0, profile);
        commands.spawn((
            Mesh3d(meshes.add(shape::wing(planform, profile, 0.0, share, open))),
            MeshMaterial3d(paints.get(&look.paint)),
            Transform::from_translation(leading),
            ChildOf(root),
        ));
        if let Some((control, angle)) = strip.control {
            // On the mean line of the profile, where the moving part turns.
            let (middle, hinge_line) = planform.hinge(share, profile);
            let hinge = commands
                .spawn((
                    Flap {
                        control,
                        hinge: hinge_line,
                        throw: angle.signum() as f32 * travel(control).to_radians() as f32,
                    },
                    Transform::from_translation(middle),
                    Visibility::default(),
                    ChildOf(root),
                ))
                .id();
            // A little narrower than the strip, so that the gap at its ends shows.
            commands.spawn((
                Mesh3d(meshes.add(shape::wing(
                    Planform {
                        span: planform.span - 0.04,
                        ..planform
                    },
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
            for (side, paint) in [(-1.0, left), (1.0, right)] {
                // A strip across the middle has both tips.
                if strip.position.x * f64::from(side) < 0.0 {
                    continue;
                }
                commands.spawn((
                    Mesh3d(tip_light.clone()),
                    MeshMaterial3d(paints.get(paint)),
                    Transform::from_xyz(side * (planform.span / 2.0 + 0.02), 0.0, 0.1),
                    ChildOf(root),
                ));
            }
        }
    }
}

/// The two ends of a strip, across its span.
fn ends(strip: &FoilSpec) -> [DVec3; 2] {
    let half = strip.across() * strip.span / 2.0;
    [strip.position - half, strip.position + half]
}

/// The planform of each strip as it is drawn. The simulation has rectangles; a wing whose chord changes from one to
/// the next is drawn without steps, each strip meeting its neighbour half way. The strip at an end
/// of the wing keeps its area.
fn planforms(strips: &[FoilSpec]) -> Vec<Planform> {
    let planform = |(index, strip): (usize, &FoilSpec)| {
        // Chord, and how far back, where the strip meets another one of the same wing.
        let meeting = ends(strip).map(|end| {
            strips.iter().enumerate().find_map(|(other, s)| {
                let same = other != index && s.normal.dot(strip.normal) > 0.9;
                let near = ends(s).into_iter().find(|e| e.distance(end) < JOINED);
                near.filter(|_| same)
                    .map(|e| ((s.chord + strip.chord) / 2.0, (e.z - end.z) / 2.0))
            })
        });
        let free = |other: Option<(f64, f64)>| {
            other.map_or((strip.chord, 0.0), |(chord, back)| {
                (2.0 * strip.chord - chord, -back)
            })
        };
        let left = meeting[0].unwrap_or_else(|| free(meeting[1]));
        let right = meeting[1].unwrap_or_else(|| free(meeting[0]));
        let overlap = if meeting.iter().any(Option::is_some) {
            OVERLAP
        } else {
            0.0
        };
        Planform {
            span: (strip.span + overlap) as f32,
            chord: [left.0 as f32, right.0 as f32],
            back: [left.1 as f32, right.1 as f32],
        }
    };
    strips.iter().enumerate().map(planform).collect()
}

/// The strips, and a piece joining each mirrored pair of surfaces across the fuselage where
/// their inner ends stop short of it, as the wing of a real aircraft goes on over the cabin.
/// It has the profile, chord and incidence of the strips it joins, and their control if they
/// move the same way. It is only drawn: the simulation has no strip there. Gives also the strip that
/// each of these pieces is like.
fn with_middles(
    mut strips: Vec<FoilSpec>,
    mut planforms: Vec<Planform>,
) -> (Vec<FoilSpec>, Vec<Planform>, Vec<usize>) {
    let mut middles = Vec::new();
    let mut like = Vec::new();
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
        // The inner end of the strip on the right is its left one.
        planforms.push(Planform {
            span: gap as f32,
            chord: [planforms[index].chord[0]; 2],
            back: [planforms[index].back[0]; 2],
        });
        like.push(index);
        middles.push(FoilSpec {
            position: (right + left) / 2.0,
            normal: DVec3::Y,
            span: gap,
            control,
            ..*strip
        });
    }
    strips.extend(middles);
    (strips, planforms, like)
}

pub(super) fn move_flaps(physics: Res<Physics>, mut flaps: Query<(&Flap, &mut Transform)>) {
    // Where they are, which with a stabiliser is not where the stick is.
    let controls = physics.sim.moved(physics.id);
    for (flap, mut transform) in &mut flaps {
        // A positive angle lowers the trailing edge.
        let angle = flap.control.input(&controls) as f32 * flap.throw;
        transform.rotation = Quat::from_axis_angle(flap.hinge, angle);
    }
}

/// The two plates of an air brake, where the simulation puts its drag.
pub(super) fn spawn_air_brake(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    paints: &Paints,
    look: &AirBrakeLook,
    brake: &AirBrakeConfig,
    hull: Entity,
) {
    let [height, length] = brake.size.map(|v| v as f32);
    // Its origin is the hinge.
    let plate =
        Mesh::from(Cuboid::new(PLATE, height, length)).translated_by(Vec3::Z * length / 2.0);
    let plate = meshes.add(plate);
    for side in [1.0, -1.0] {
        let [x, y, z] = brake.position.map(|v| v as f32);
        commands.spawn((
            Source::Physics("air_brake", None),
            Plate {
                open: side * (brake.angle as f32).to_radians(),
            },
            Mesh3d(plate.clone()),
            MeshMaterial3d(paints.get(&look.paint)),
            Transform::from_xyz(side * x, y, z),
            ChildOf(hull),
        ));
    }
}

pub(super) fn move_air_brake(
    physics: Res<Physics>,
    time: Res<Time<Virtual>>,
    mut plates: Query<(&Plate, &mut Transform)>,
    mut open: Kept<f32>,
) {
    let wanted = physics.sim.moved(physics.id).handbrake as f32;
    let step = time.delta_secs() / OPENING;
    let open = open.get();
    *open += (wanted - *open).clamp(-step, step);
    for (plate, mut transform) in &mut plates {
        transform.rotation = Quat::from_rotation_y(*open * plate.open);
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
        let (all, ..) = with_middles(strips.clone(), planforms(&strips));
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

    #[test]
    fn a_wing_whose_strips_differ_in_chord_is_drawn_without_steps() {
        let jet = include_str!("../../../../assets/vehicles/jet.toml");
        let strips = PlaneConfig::from_toml(jet).expect("a sound file").strips();
        let planforms = planforms(&strips);
        // Where an end of a strip is, and its chord there.
        let edge = |index: usize, end: usize| {
            let (strip, planform) = (&strips[index], &planforms[index]);
            let back = f64::from(planform.back[end]);
            let place = ends(strip)[end] + DVec3::Z * back;
            (place, f64::from(planform.chord[end]))
        };
        let mut joints = 0;
        for (a, strip) in strips.iter().enumerate() {
            for (b, other) in strips.iter().enumerate() {
                if a == b || strip.position.x < 0.0 || strip.normal.dot(other.normal) < 0.9 {
                    continue;
                }
                let ((right, chord), (left, next)) = (edge(a, 1), edge(b, 0));
                if ends(strip)[1].distance(ends(other)[0]) < JOINED {
                    joints += 1;
                    assert!((chord - next).abs() < 1e-5, "a step: {chord} and {next}");
                    assert!((right.z - left.z).abs() < 1e-5, "{right} and {left}");
                }
            }
        }
        assert_eq!(joints, 2, "three strips on the right wing");
        // The area drawn is that of the simulation, within one in a hundred.
        let drawn: f64 = planforms
            .iter()
            .map(|p| f64::from(p.span * (p.chord[0] + p.chord[1]) / 2.0))
            .sum();
        let real: f64 = strips.iter().map(|s| s.span * s.chord).sum();
        assert!((drawn / real - 1.0).abs() < 0.01, "{drawn} and {real} m2");
        // Strips of one chord stay rectangles.
        for planform in super::planforms(&PlaneConfig::standard().strips()) {
            assert_eq!(planform.chord[0], planform.chord[1]);
            assert_eq!(planform.back, [0.0; 2]);
        }
    }
}
