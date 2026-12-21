//! The aircraft: a fuselage lofted through a few sections, wings and tail drawn from the same
//! lifting strips the simulation uses, control surfaces that move as the pilot asks, a propeller
//! and landing gear on struts.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use triphibian_sim::{FoilControl, PlaneConfig, VehicleConfig};

use super::{Hull, Wheels, paint, tyre_width};
use crate::physics::Physics;

/// Share of the chord of a control surface that moves.
const HINGED: f32 = 0.3;
/// Corners per cross section of the fuselage.
const SIDES: usize = 20;
/// Squareness of the cross sections: 1 is an ellipse, smaller values have corners.
const ROUNDNESS: f32 = 0.65;
/// Radius of the propeller, in metres.
const BLADE: f32 = 0.95;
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

/// A cross section of the fuselage.
struct Section {
    z: f32,
    half_width: f32,
    half_height: f32,
    y: f32,
}

impl Section {
    fn new(z: f32, half_width: f32, half_height: f32, y: f32) -> Self {
        Self {
            z,
            half_width,
            half_height,
            y,
        }
    }
}

/// A closed shape through the sections, from the first to the last along z.
fn loft(sections: &[Section]) -> Mesh {
    let rings: Vec<Vec<Vec3>> = sections
        .iter()
        .map(|s| {
            (0..SIDES)
                .map(|corner| {
                    let (sin, cos) = (TAU * corner as f32 / SIDES as f32).sin_cos();
                    let round = |v: f32| v.signum() * v.abs().powf(ROUNDNESS);
                    Vec3::new(
                        round(cos) * s.half_width,
                        s.y + round(sin) * s.half_height,
                        s.z,
                    )
                })
                .collect()
        })
        .collect();
    let mut corners = Vec::new();
    for pair in rings.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        for j in 0..SIDES {
            let k = (j + 1) % SIDES;
            corners.extend([a[j], a[k], b[j], b[j], a[k], b[k]]);
        }
    }
    let middle = |ring: &[Vec3]| ring.iter().sum::<Vec3>() / SIDES as f32;
    let (first, last) = (&rings[0], &rings[rings.len() - 1]);
    for j in 0..SIDES {
        let k = (j + 1) % SIDES;
        corners.extend([middle(first), first[k], first[j]]);
        corners.extend([middle(last), last[j], last[k]]);
    }
    let positions: Vec<[f32; 3]> = corners.iter().map(|c| c.to_array()).collect();
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.compute_flat_normals();
    mesh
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
    for strip in config.strips() {
        let (span, chord) = (strip.span as f32, strip.chord as f32);
        let thickness = 0.07 * chord;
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
        let fixed = if strip.control.is_some() {
            chord * (1.0 - HINGED)
        } else {
            chord
        };
        let leading = -chord / 4.0;
        commands.spawn((
            Mesh3d(meshes.add(Cuboid::new(span, thickness, fixed))),
            MeshMaterial3d(white.clone()),
            Transform::from_xyz(0.0, 0.0, leading + fixed / 2.0),
            ChildOf(root),
        ));
        if let Some((control, angle)) = strip.control {
            let travel = match control {
                FoilControl::Aileron => config.travel.aileron,
                FoilControl::Elevator => config.travel.elevator,
                FoilControl::Rudder => config.travel.rudder,
            };
            let hinge = commands
                .spawn((
                    Flap {
                        control,
                        throw: angle.signum() as f32 * travel.to_radians() as f32,
                    },
                    Transform::from_xyz(0.0, 0.0, leading + fixed),
                    Visibility::default(),
                    ChildOf(root),
                ))
                .id();
            let moving = chord - fixed;
            commands.spawn((
                Mesh3d(meshes.add(Cuboid::new(span - 0.04, thickness * 0.8, moving))),
                MeshMaterial3d(red.clone()),
                Transform::from_xyz(0.0, 0.0, moving / 2.0),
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
    let blade = meshes.add(Cuboid::new(0.1, 2.0 * BLADE, 0.025));
    commands.spawn((
        Mesh3d(blade),
        MeshMaterial3d(grey.clone()),
        Transform::default(),
        ChildOf(spinning),
    ));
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
