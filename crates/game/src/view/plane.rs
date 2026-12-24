//! The aircraft: a fuselage lofted through a few sections, wings and tail drawn from the same
//! lifting strips the simulation uses, control surfaces that move as the pilot asks, a propeller
//! and landing gear on struts.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use bevy::prelude::*;
use triphibian_sim::{DVec3, FoilControl, FoilSpec, PlaneConfig, VehicleConfig};

use super::shape::{self, Profile, Section};
use super::{Hull, Wheels, paint, tyre_width};
use crate::physics::Physics;

/// Share of the chord of a control surface that moves.
const HINGED: f32 = 0.3;
/// Thickness of the profiles, as a share of the chord: a cambered one (a wing) and a symmetric
/// one (tail and fin), as on light aircraft.
const WING_THICKNESS: f32 = 0.12;
const TAIL_THICKNESS: f32 = 0.09;
/// Strips whose ends are closer than this, in metres, are one surface: no face between them.
const JOINED: f64 = 0.05;
/// The widest gap across the fuselage, in metres, that is filled between mirrored surfaces.
const WIDEST_MIDDLE: f64 = 2.0;
/// Corners per cross section of the fuselage.
const SIDES: usize = 20;
/// Squareness of the cross sections: 1 is an ellipse, smaller values have corners.
const ROUNDNESS: f32 = 0.65;
/// Radius of the propeller, in metres.
const BLADE: f32 = 0.95;
/// Where the blades start, their chord, and their angle to the disc.
const HUB: f32 = 0.12;
const BLADE_CHORD: f32 = 0.14;
const PITCH: f32 = 0.35;
const BLADE_PROFILE: Profile = Profile {
    thickness: 0.12,
    camber: 0.04,
};
/// Revolutions per second above which the blades blur into a disc.
const BLUR: f32 = 15.0;

pub struct PlaneViewPlugin;

impl Plugin for PlaneViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, build)
            .add_systems(Update, (move_flaps, move_struts, spin_propeller));
    }
}

/// A control surface, hinged at its leading edge.
#[derive(Component)]
struct Flap {
    control: FoilControl,
    /// Angle at full input, in radians, with the sign that makes it do what the pilot asks.
    throw: f32,
}

/// A landing gear leg, from the fuselage to the hub of a wheel.
#[derive(Component)]
struct Strut {
    wheel: usize,
    from: Vec3,
}

#[derive(Component)]
struct Blades;

#[derive(Component)]
struct Disc(Handle<StandardMaterial>);

/// The fuselage is lofted through its sections, with this many corners each.
fn loft(sections: &[Section]) -> Mesh {
    shape::loft(sections, ROUNDNESS, SIDES)
}

fn build(
    mut commands: Commands,
    physics: Res<Physics>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let VehicleConfig::Plane(config) = &physics.config else {
        return;
    };
    let paint = |materials: &mut Assets<StandardMaterial>, c: Color, rough: f32, metal: f32| {
        paint(materials, c, rough, metal)
    };
    let white = paint(&mut materials, Color::srgb(0.9, 0.9, 0.86), 0.45, 0.0);
    let red = paint(&mut materials, Color::srgb(0.75, 0.08, 0.06), 0.4, 0.0);
    let glass = paint(&mut materials, Color::srgb(0.1, 0.16, 0.22), 0.1, 0.6);
    let grey = paint(&mut materials, Color::srgb(0.2, 0.21, 0.23), 0.5, 0.4);
    let hull = commands
        .spawn((Hull, Transform::default(), Visibility::default()))
        .id();

    fuselage(
        &mut commands,
        &mut meshes,
        config,
        hull,
        &white,
        &red,
        &glass,
    );
    surfaces(
        &mut commands,
        &mut meshes,
        &mut materials,
        config,
        hull,
        &white,
        &red,
    );
    propeller(
        &mut commands,
        &mut meshes,
        &mut materials,
        config,
        hull,
        &grey,
    );

    let wheels = Wheels::new(
        &mut meshes,
        &mut materials,
        config.wheel.radius as f32,
        tyre_width(&physics.config),
    );
    let strut = meshes.add(Cuboid::new(0.07, 1.0, 0.1));
    for (index, leg) in config.gear.iter().enumerate() {
        wheels.spawn(&mut commands, hull, index);
        let [x, y, z] = leg.position.map(|v| v as f32);
        // The leg leaves the fuselage a little above and inside the point where it is mounted.
        let from = Vec3::new(x.signum() * x.abs().min(0.4), y + 0.2, z);
        commands.spawn((
            Strut { wheel: index, from },
            Mesh3d(strut.clone()),
            MeshMaterial3d(grey.clone()),
            Transform::default(),
            ChildOf(hull),
        ));
    }
}

fn fuselage(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    config: &PlaneConfig,
    hull: Entity,
    white: &Handle<StandardMaterial>,
    red: &Handle<StandardMaterial>,
    glass: &Handle<StandardMaterial>,
) {
    let [hx, hy, hz] = config.body.half_extents.map(|v| v as f32);
    // The tail ends where the rearmost surface does.
    let tail = config
        .strips()
        .iter()
        .map(|s| (s.position.z + 0.75 * s.chord) as f32)
        .fold(hz, f32::max);
    let (wx, wy) = (hx / 0.55, hy / 0.55);
    let section = |z: f32, width: f32, height: f32, y: f32| {
        Section::new(z * hz, width * hx, height * hy, y * wy)
    };
    let body = [
        section(-1.0, 0.55, 0.55, -0.02),
        section(-0.94, 0.76, 0.73, -0.02),
        section(-0.67, 0.95, 0.84, -0.04),
        section(-0.25, 1.0, 0.9, -0.03),
        section(0.33, 0.91, 0.84, 0.0),
        section(1.0, 0.47, 0.55, 0.05),
    ];
    let mut sections = Vec::from(body);
    sections.push(Section::new(tail, 0.06 * wx, 0.11 * wy, 0.15 * wy));
    let cowling = [
        Section::new(-hz, 0.3 * wx, 0.3 * wy, -0.02 * wy),
        Section::new(-hz + 0.1, 0.42 * wx, 0.4 * wy, -0.02 * wy),
        Section::new(-hz + 0.8, 0.5 * wx, 0.46 * wy, -0.04 * wy),
    ];
    let mut part = |mesh: Mesh, material: &Handle<StandardMaterial>| {
        commands.spawn((
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material.clone()),
            Transform::default(),
            ChildOf(hull),
        ));
    };
    part(loft(&sections), white);
    // A band of colour round the nose, over the front of the fuselage.
    part(loft(&cowling), red);
    // The cabin rises to the wing.
    let cabin = [
        Section::new(-1.45 * wx, 0.4 * wx, 0.03 * wy, 0.4 * wy),
        Section::new(-0.95 * wx, 0.46 * wx, 0.22 * wy, 0.5 * wy),
        Section::new(0.35 * wx, 0.46 * wx, 0.23 * wy, 0.5 * wy),
        Section::new(1.5 * wx, 0.2 * wx, 0.05 * wy, 0.38 * wy),
    ];
    part(loft(&cabin), glass);
}

/// Wings, tailplane and fin, one plate for each strip of the simulation, with a movable part
/// at the back where the strip has a control.
fn surfaces(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    config: &PlaneConfig,
    hull: Entity,
    white: &Handle<StandardMaterial>,
    red: &Handle<StandardMaterial>,
) {
    let (left, right) = (
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.6, 0.0, 0.0),
            emissive: LinearRgba::rgb(4.0, 0.0, 0.0),
            ..default()
        }),
        materials.add(StandardMaterial {
            base_color: Color::srgb(0.0, 0.5, 0.0),
            emissive: LinearRgba::rgb(0.0, 3.0, 0.0),
            ..default()
        }),
    );
    let tip_light = meshes.add(Cuboid::new(0.08, 0.08, 0.12));
    let widest = config
        .strips()
        .iter()
        .map(|s| s.position.x.abs() + s.span / 2.0)
        .fold(0.0, f64::max);
    let strips = with_middles(config.strips());
    for (index, strip) in strips.iter().enumerate() {
        let (span, chord) = (strip.span as f32, strip.chord as f32);
        // The camber of the profile is the one that gives the angle of zero lift the simulation
        // uses.
        let zero_lift = strip.section.zero_lift as f32;
        let thickness = if zero_lift < 0.0 {
            WING_THICKNESS
        } else {
            TAIL_THICKNESS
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
            1.0 - HINGED
        } else {
            1.0
        };
        let leading = -chord / 4.0;
        commands.spawn((
            Mesh3d(meshes.add(shape::wing(span, chord, profile, 0.0, share, open))),
            MeshMaterial3d(white.clone()),
            Transform::from_xyz(0.0, 0.0, leading),
            ChildOf(root),
        ));
        if let Some((control, angle)) = strip.control {
            let travel = match control {
                FoilControl::Aileron => config.travel.aileron,
                FoilControl::Elevator => config.travel.elevator,
                FoilControl::Rudder => config.travel.rudder,
                // An aircraft file with a helm is refused.
                FoilControl::Helm => 0.0,
            };
            let hinge = commands
                .spawn((
                    Flap {
                        control,
                        throw: angle.signum() as f32 * travel.to_radians() as f32,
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
                MeshMaterial3d(red.clone()),
                Transform::default(),
                ChildOf(hinge),
            ));
        }
        // Navigation lights on the tip of the wing: red on the left, green on the right.
        if strip.normal.y > 0.5 && strip.position.x.abs() + strip.span / 2.0 > widest - 1e-6 {
            let side = strip.position.x.signum() as f32;
            commands.spawn((
                Mesh3d(tip_light.clone()),
                MeshMaterial3d(if side < 0.0 {
                    left.clone()
                } else {
                    right.clone()
                }),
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

fn propeller(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    config: &PlaneConfig,
    hull: Entity,
    grey: &Handle<StandardMaterial>,
) {
    let at = Vec3::from_array(config.engine.position.map(|v| v as f32));
    commands.spawn((
        Mesh3d(meshes.add(Cone::new(0.14, 0.3))),
        MeshMaterial3d(grey.clone()),
        // The point of the cone is towards +y: turn it to face forwards.
        Transform::from_translation(at - Vec3::Z * 0.1)
            .with_rotation(Quat::from_rotation_x(-FRAC_PI_2)),
        ChildOf(hull),
    ));
    let spinning = commands
        .spawn((
            Blades,
            Transform::from_translation(at),
            Visibility::default(),
            ChildOf(hull),
        ))
        .id();
    // Two blades, each a narrow wing from the hub to the tip, set at an angle to the disc as a
    // fixed pitch propeller is.
    let length = BLADE - HUB;
    let blade = meshes.add(shape::wing(
        length,
        BLADE_CHORD,
        BLADE_PROFILE,
        0.0,
        1.0,
        [true; 2],
    ));
    for turn in [0.0, PI] {
        let along = Quat::from_rotation_z(turn + FRAC_PI_2);
        commands.spawn((
            Mesh3d(blade.clone()),
            MeshMaterial3d(grey.clone()),
            Transform::from_translation(
                Quat::from_rotation_z(turn) * Vec3::Y * (HUB + length / 2.0),
            )
            .with_rotation(along * Quat::from_rotation_x(FRAC_PI_2 - PITCH))
                * Transform::from_xyz(0.0, 0.0, -BLADE_CHORD / 3.0),
            ChildOf(spinning),
        ));
    }
    // At speed the blades are a blur: a disc that grows more visible with the revs.
    let blur = materials.add(StandardMaterial {
        base_color: Color::srgba(0.8, 0.8, 0.85, 0.0),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        Disc(blur.clone()),
        Mesh3d(meshes.add(Circle::new(BLADE))),
        MeshMaterial3d(blur),
        Transform::from_translation(at),
        Visibility::Hidden,
        ChildOf(hull),
    ));
}

fn move_flaps(physics: Res<Physics>, mut flaps: Query<(&Flap, &mut Transform)>) {
    let controls = physics.sim.controls(physics.id);
    for (flap, mut transform) in &mut flaps {
        // A positive angle lowers the trailing edge.
        let angle = flap.control.input(&controls) as f32 * flap.throw;
        transform.rotation = Quat::from_rotation_x(angle);
    }
}

fn move_struts(physics: Res<Physics>, mut struts: Query<(&Strut, &mut Transform)>) {
    let wheels = &physics.telemetry().wheels;
    for (strut, mut transform) in &mut struts {
        let Some(wheel) = wheels.get(strut.wheel) else {
            continue;
        };
        let to = wheel.hub.as_vec3() - strut.from;
        let length = to.length().max(0.01);
        transform.translation = strut.from + to / 2.0;
        transform.rotation = Quat::from_rotation_arc(Vec3::Y, to / length);
        transform.scale = Vec3::new(1.0, length, 1.0);
    }
}

fn spin_propeller(
    physics: Res<Physics>,
    time: Res<Time>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut blades: Query<(&mut Transform, &mut Visibility), With<Blades>>,
    mut disc: Query<(&Disc, &mut Visibility), Without<Blades>>,
    mut angle: Local<f32>,
    mut shown: Local<u32>,
) {
    let Some(engine) = physics.telemetry().engines.first() else {
        return;
    };
    let turns = engine.speed as f32 / TAU;
    // Slowed down so that it can be seen at a frame rate of 60.
    *angle = (*angle + turns.min(BLUR) * TAU * time.delta_secs()) % TAU;
    let blurred = turns > BLUR;
    for (mut transform, mut visibility) in &mut blades {
        transform.rotation = Quat::from_rotation_z(*angle);
        *visibility = if blurred {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
    let alpha = (0.25 * ((turns - 8.0) / 25.0).clamp(0.0, 1.0) * 100.0).round() as u32;
    for (disc, mut visibility) in &mut disc {
        *visibility = if alpha > 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        // Writing to a material uploads it again, so only when it changes.
        if alpha != *shown {
            *shown = alpha;
            if let Some(mut material) = materials.get_mut(&disc.0) {
                material.base_color = Color::srgba(0.8, 0.8, 0.85, alpha as f32 / 100.0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
