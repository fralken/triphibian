//! Turns the look of a vehicle into things to draw.

use std::collections::BTreeMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use triphibian_sim::VehicleConfig;

use super::Source;
use super::bent::Holders;
use super::shape::{self, Plan, Planform, Profile, Section};
use super::{
    Hull, Wheels,
    dents::{Bends, Grid},
    floats, gear, helicopter,
    lights::{self, Lights},
    propeller, surfaces,
};
use crate::files::vehicle_look::{Across, Lit, Mount, Paint, Part, Shape, VehicleLook};
use crate::physics::Physics;

/// The materials of the paints of a look, by name.
pub(super) struct Paints(BTreeMap<String, Handle<StandardMaterial>>);

impl Paints {
    /// The material of a paint. A look is refused if it names one it does not have.
    pub fn get(&self, name: &str) -> Handle<StandardMaterial> {
        self.0.get(name).cloned().unwrap_or_default()
    }
}

fn material(paint: &Paint) -> StandardMaterial {
    let [r, g, b] = paint.colour;
    StandardMaterial {
        base_color: Color::srgb(r, g, b),
        perceptual_roughness: paint.roughness,
        metallic: paint.metallic,
        emissive: match (paint.glow, paint.lit) {
            (Some([r, g, b]), Lit::Always) => LinearRgba::rgb(r, g, b),
            _ => LinearRgba::BLACK,
        },
        ..default()
    }
}

/// The plan of the hull that slabs and keels follow.
fn plan(vehicle: &VehicleConfig) -> Plan {
    Plan {
        half: Vec3::from_array(vehicle.half_extents().map(|v| v as f32)),
        bow: match vehicle {
            VehicleConfig::Boat(boat) => boat.buoyancy.bow,
            VehicleConfig::Car(car) => car.buoyancy.and_then(|buoyancy| buoyancy.bow),
            VehicleConfig::Plane(_) | VehicleConfig::Helicopter(_) => None,
        },
    }
}

/// The meshes of a part and where each goes, in the coordinates of its mount. What is on the hull
/// is stretched by `scale`; slabs and keels take their width from the plan.
fn pieces(part: &Part, scale: Vec3, plan: Plan) -> Vec<(Mesh, Transform)> {
    let scale = match part.mount {
        Mount::Hull => scale,
        // The place of these is that of the physics.
        Mount::Engine | Mount::Propeller | Mount::Wing => Vec3::ONE,
    };
    let at = part.at * scale;
    let still = Transform::default();
    let mut pieces = match part.shape {
        Shape::Box { size } => {
            let size = Vec3::from_array(size) * scale;
            vec![(Cuboid::from_size(size).into(), still)]
        }
        Shape::Frustum {
            bottom,
            top,
            height,
            shift,
        } => {
            let flat = Vec2::new(scale.x, scale.z);
            let (bottom, top) = (
                Vec2::from_array(bottom) * flat,
                Vec2::from_array(top) * flat,
            );
            let mesh = shape::frustum(bottom, top, height * scale.y, shift * scale.z);
            vec![(mesh, still)]
        }
        Shape::Loft {
            ref sections,
            roundness,
            sides,
        } => {
            let sections: Vec<Section> = sections
                .iter()
                .map(|&[z, width, height, y]| {
                    Section::new(z * scale.z, width * scale.x, height * scale.y, y * scale.y)
                })
                .collect();
            vec![(shape::loft(&sections, roundness, sides), still)]
        }
        Shape::Slab {
            from,
            to,
            low,
            high,
            across,
            wall,
        } => {
            let (along, heights) = (
                (from * scale.z, to * scale.z),
                (low * scale.y, high * scale.y),
            );
            let wall = wall * scale.x;
            // Where the bow is narrower than its walls, the two sides meet in the middle.
            let inner = move |w: f32| (w - wall).max(0.0);
            match across {
                Across::Whole => vec![shape::slab(plan, along, heights, |w| (-w, w))],
                Across::Inside => {
                    vec![shape::slab(plan, along, heights, |w| (-inner(w), inner(w)))]
                }
                Across::Sides => vec![
                    shape::slab(plan, along, heights, |w| (-w, -inner(w))),
                    shape::slab(plan, along, heights, |w| (inner(w), w)),
                ],
            }
            .into_iter()
            .map(|mesh| (mesh, still))
            .collect()
        }
        Shape::Keel { floor, rise } => {
            vec![(shape::keel(plan, floor * scale.y, rise * scale.y), still)]
        }
        Shape::Blades {
            count,
            radius,
            hub,
            chord,
            pitch,
            thickness,
            camber,
        } => {
            // Each blade is a narrow wing from the hub to the tip, at an angle to the disc.
            let length = radius - hub;
            let profile = Profile { thickness, camber };
            let blade = shape::wing(
                Planform::straight(length, chord),
                profile,
                0.0,
                1.0,
                [true; 2],
            );
            let tilt = Quat::from_rotation_x(FRAC_PI_2 - pitch.to_radians());
            (0..count)
                .map(|k| {
                    let turn = TAU * k as f32 / count as f32;
                    let middle = Quat::from_rotation_z(turn) * Vec3::Y * (hub + length / 2.0);
                    let along = Quat::from_rotation_z(turn + FRAC_PI_2);
                    let placed = Transform::from_translation(middle).with_rotation(along * tilt)
                        * Transform::from_xyz(0.0, 0.0, -chord / 3.0);
                    (blade.clone(), placed)
                })
                .collect()
        }
        Shape::Cone { radius, length } => {
            // The point of the cone is towards +y: turn it to face forwards.
            let turned = Transform::from_rotation(Quat::from_rotation_x(-FRAC_PI_2));
            let mesh = Cone::new(radius * scale.x, length * scale.z).into();
            vec![(mesh, turned)]
        }
    };
    for (_, transform) in &mut pieces {
        transform.translation += at;
    }
    if part.mirrored {
        // The shapes are the same on their left and on their right: moving one across is enough.
        let across = Vec3::new(-2.0 * at.x, 0.0, 0.0);
        let others: Vec<_> = pieces
            .iter()
            .map(|(mesh, transform)| {
                let moved = transform.with_translation(transform.translation + across);
                (mesh.clone(), moved)
            })
            .collect();
        pieces.extend(others);
    }
    pieces
}

/// Spawns the vehicle.
pub(super) fn build(
    mut commands: Commands,
    physics: Res<Physics>,
    look: Res<VehicleLook>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let vehicle = &physics.config;
    let paints = Paints(
        look.paints
            .iter()
            .map(|(name, paint)| (name.clone(), materials.add(material(paint))))
            .collect(),
    );
    let switched = look.paints.iter().filter(|(_, p)| p.lit != Lit::Always);
    commands.insert_resource(Lights(
        switched
            .filter_map(|(name, paint)| {
                let [r, g, b] = paint.glow?;
                Some((paints.get(name), paint.lit, LinearRgba::rgb(r, g, b)))
            })
            .collect(),
    ));

    let hull = commands
        .spawn((Hull, Transform::default(), Visibility::default()))
        .id();
    let (engine_at, hub_at) = propeller::places(vehicle);
    let engine = commands
        .spawn((
            propeller::Engine,
            Transform::from_translation(engine_at),
            Visibility::default(),
            ChildOf(hull),
        ))
        .id();
    let blades = commands
        .spawn((
            propeller::Blades,
            Transform::from_translation(hub_at),
            Visibility::default(),
            ChildOf(engine),
        ))
        .id();
    let holders = Holders::spawn(&mut commands, vehicle, hull);
    let plan = plan(vehicle);
    let grid = Grid::of(vehicle);
    for (index, part) in look.parts.iter().enumerate() {
        for (mesh, transform) in pieces(part, look.scale, plan) {
            let parent = match part.mount {
                Mount::Hull => hull,
                Mount::Engine => engine,
                Mount::Propeller => blades,
                Mount::Wing => holders.on_wing(transform.translation),
            };
            let bends = grid
                .filter(|_| part.mount == Mount::Hull)
                .map(|grid| Bends::new(&mesh, transform, grid));
            let (bends, mesh) = match bends {
                Some((bends, fine)) => (Some(bends), fine),
                None => (None, mesh),
            };
            let mut drawn = commands.spawn((
                Source::Look("parts", Some(index)),
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(paints.get(&part.paint)),
                transform,
                ChildOf(parent),
            ));
            if let Some(bends) = bends {
                drawn.insert(bends);
            }
            if let Some(beam) = &part.beam {
                commands.spawn((
                    lights::headlight(beam, transform.translation),
                    ChildOf(parent),
                ));
            }
        }
        if let (Shape::Blades { radius, .. }, VehicleConfig::Plane(_)) = (&part.shape, vehicle) {
            propeller::spawn_disc(&mut commands, &mut meshes, &mut materials, *radius, engine);
        }
    }
    if let Some(surfaces) = &look.surfaces {
        surfaces::spawn(
            &mut commands,
            &mut meshes,
            &paints,
            surfaces,
            vehicle,
            &holders,
        );
    }
    if let (Some(plates), Some(brake)) = (&look.air_brake, physics.air_brake()) {
        surfaces::spawn_air_brake(&mut commands, &mut meshes, &paints, plates, brake, hull);
    }
    if let Some(floats) = &look.floats {
        floats::spawn(&mut commands, &mut meshes, &paints, floats, vehicle, hull);
    }
    if let Some(own) = &look.helicopter {
        helicopter::spawn(
            &mut commands,
            &mut meshes,
            &mut materials,
            &paints,
            own,
            vehicle,
            hull,
        );
    }
    if let Some(struts) = &look.struts {
        gear::spawn(&mut commands, &mut meshes, &paints, struts, vehicle, hull);
    }
    if let Some(wheels) = &look.wheels {
        let (count, radius) = match vehicle {
            // Two on each axle.
            VehicleConfig::Car(car) => (2 * car.axles.len(), car.wheel.radius),
            VehicleConfig::Plane(plane) => {
                (plane.gear.len(), plane.wheel.map_or(0.0, |w| w.radius))
            }
            VehicleConfig::Boat(_) | VehicleConfig::Helicopter(_) => (0, 0.0),
        };
        let wheels = Wheels::new(&mut meshes, &paints, wheels, radius as f32);
        for index in 0..count {
            let source = match vehicle {
                VehicleConfig::Car(_) => Source::Physics("axles", Some(index / 2)),
                _ => Source::Physics("gear", Some(index)),
            };
            wheels.spawn(&mut commands, hull, index, source);
        }
    }
}

#[cfg(test)]
mod tests {
    use triphibian_sim::{BoatConfig, CarConfig, PlaneConfig};

    use super::*;
    use triphibian_sim::FoilSpec;

    fn standard(vehicle: &VehicleConfig) -> VehicleLook {
        VehicleLook::standard(vehicle).expect("a sound look")
    }

    /// The corners of a part, in the coordinates of its mount.
    fn corners(part: &Part, look: &VehicleLook, vehicle: &VehicleConfig) -> Vec<Vec3> {
        pieces(part, look.scale, plan(vehicle))
            .iter()
            .flat_map(|(mesh, transform)| {
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                    .and_then(|a| a.as_float3())
                    .expect("positions")
                    .iter()
                    .map(|p| transform.transform_point(Vec3::from_array(*p)))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The parts on the hull, each with its corners.
    fn on_hull(vehicle: &VehicleConfig) -> Vec<(Part, Vec<Vec3>)> {
        on_hull_of(&standard(vehicle), vehicle)
    }

    fn on_hull_of(look: &VehicleLook, vehicle: &VehicleConfig) -> Vec<(Part, Vec<Vec3>)> {
        let parts = look.parts.iter().filter(|p| p.mount == Mount::Hull);
        parts
            .map(|part| (part.clone(), corners(part, look, vehicle)))
            .collect()
    }

    fn box_of(corners: &[Vec3]) -> (Vec3, Vec3) {
        let low = corners.iter().copied().reduce(Vec3::min).expect("corners");
        let high = corners.iter().copied().reduce(Vec3::max).expect("corners");
        (low, high)
    }

    fn car() -> VehicleConfig {
        VehicleConfig::Car(CarConfig::standard())
    }

    fn boat() -> (BoatConfig, VehicleConfig) {
        let config = BoatConfig::standard();
        (config.clone(), VehicleConfig::Boat(config))
    }

    /// A car or a boat on its roof rests on the hull box the physics collides with, so the roof
    /// must be the top of that box, with nothing above it.
    #[test]
    fn the_roof_is_the_top_of_the_hull_box() {
        for vehicle in [car(), boat().1] {
            let half = plan(&vehicle).half;
            let all: Vec<Vec3> = on_hull(&vehicle).into_iter().flat_map(|p| p.1).collect();
            let (low, high) = box_of(&all);
            assert!((high.y - half.y).abs() < 1e-4, "{high} against {half}");
            // Lights stand out by the thickness of a plate.
            let out = (low.abs().max(high.abs()) - half).max_element();
            assert!(out < 0.03, "{low} {high} outside {half}");
        }
    }

    /// The same for those that are not built in.
    #[test]
    fn the_vehicles_that_are_only_files_fill_their_hull_boxes_too() {
        let files = [
            (
                include_str!("../../../../assets/vehicles/van.toml"),
                include_str!("../../../../assets/vehicles/van.look.toml"),
            ),
            (
                include_str!("../../../../assets/vehicles/offroader.toml"),
                include_str!("../../../../assets/vehicles/offroader.look.toml"),
            ),
            (
                include_str!("../../../../assets/vehicles/trawler.toml"),
                include_str!("../../../../assets/vehicles/trawler.look.toml"),
            ),
            (
                include_str!("../../../../assets/vehicles/amphibian.toml"),
                include_str!("../../../../assets/vehicles/amphibian.look.toml"),
            ),
            (
                include_str!("../../../../assets/vehicles/jet.toml"),
                include_str!("../../../../assets/vehicles/jet.look.toml"),
            ),
        ];
        // Not those of helicopters: the mast stands out of the box.
        for (physics, look) in files {
            let vehicle = VehicleConfig::from_toml(physics).expect("a sound file");
            let look = VehicleLook::from_toml(look, &vehicle).expect("a sound look");
            let half = plan(&vehicle).half;
            let parts = on_hull_of(&look, &vehicle);
            let all: Vec<Vec3> = parts.iter().flat_map(|p| p.1.clone()).collect();
            let (low, high) = box_of(&all);
            assert!((high.y - half.y).abs() < 1e-3, "{high} against {half}");
            // A car that swims has a fin under the box, which is drawn as deep as it is.
            let mut under = half;
            if let VehicleConfig::Car(car) = &vehicle {
                let foot = |s: &FoilSpec| (0.5 * s.span - s.position.y) as f32;
                let fins = car.strips();
                let fins = fins.iter().filter(|s| s.control.is_none()).map(foot);
                under.y = fins.fold(half.y, f32::max);
                assert!((-low.y - under.y).abs() < 0.03, "{low} against {under}");
            }
            let out = (-low - under).max(high - half).max_element();
            assert!(out < 0.03, "{low} {high} outside {half}");
            if let VehicleConfig::Boat(boat) = &vehicle {
                let deck = parts.iter().find(|(p, _)| p.paint == "deck");
                let deck = box_of(&deck.expect("a deck").1).0.y;
                assert!(deck > 0.1 - boat.ride_height() as f32, "deck at {deck}");
            }
        }
    }

    /// What lies on a vehicle rests on the outline of its hull: it must be neither above what is drawn nor
    /// inside it.
    #[test]
    fn the_top_of_the_hull_is_as_high_as_what_is_drawn() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let names = crate::files::library::vehicles(&assets);
        assert!(names.len() >= 12);
        for name in names {
            let read = |end: &str| {
                std::fs::read_to_string(assets.join(format!("vehicles/{name}.{end}"))).unwrap()
            };
            let vehicle = VehicleConfig::from_toml(&read("toml")).expect("a sound file");
            let look = VehicleLook::from_toml(&read("look.toml"), &vehicle).expect("a sound look");
            let half = plan(&vehicle).half;
            let triangles: Vec<Vec3> = look
                .parts
                .iter()
                .filter(|part| part.mount == Mount::Hull)
                .flat_map(|part| pieces(part, look.scale, plan(&vehicle)))
                .flat_map(|(mesh, placed)| {
                    let (corners, _) = shape::cut(&mesh, f32::INFINITY);
                    corners.into_iter().map(move |c| placed.transform_point(c))
                })
                .collect();
            // Things lie on the rim of an open deck, and the mast of a rotor is thin.
            let to_look_at = |share: f32| match name.as_str() {
                "boat" => share < 0.42,
                "trawler" => (-0.38..0.08).contains(&share),
                "helicopter" | "seacopter" => share.abs() > 0.3,
                _ => true,
            };
            for step in -19..=17 {
                let share = step as f32 / 20.0;
                if !to_look_at(share) {
                    continue;
                }
                // Not where two triangles meet.
                let place = Vec2::new(0.013, share * half.z + 0.0017);
                let drawn = triangles
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .filter_map(|corners| height_over(place, *corners))
                    .fold(f32::MIN, f32::max);
                let half = triphibian_sim::DVec3::from_array(vehicle.half_extents());
                let top = vehicle.top().at(f64::from(place.y), half) as f32;
                assert!(
                    (top - drawn).abs() < 0.1,
                    "{name} at {share}: {top} over {drawn}"
                );
            }
        }
    }

    /// Height of a triangle at a place seen from above, given as x and z.
    fn height_over(place: Vec2, [a, b, c]: [Vec3; 3]) -> Option<f32> {
        let (u, v) = ((b - a).xz(), (c - a).xz());
        let across = u.perp_dot(v);
        let to = place - a.xz();
        let (s, t) = (to.perp_dot(v) / across, u.perp_dot(to) / across);
        (across != 0.0 && s >= 0.0 && t >= 0.0 && s + t <= 1.0)
            .then_some(a.y + s * (b.y - a.y) + t * (c.y - a.y))
    }

    #[test]
    fn the_glass_of_a_cabin_reaches_from_the_body_to_the_roof() {
        for vehicle in [car(), boat().1] {
            let parts = on_hull(&vehicle);
            let glass = parts
                .iter()
                .position(|(p, _)| p.paint == "glass")
                .expect("glass");
            // In both files the roof comes after the glass.
            let (low, high) = box_of(&parts[glass].1);
            let (roof, _) = box_of(&parts[glass + 1].1);
            assert!((high.y - roof.y).abs() < 1e-4, "a gap under the roof");
            assert!(high.y - low.y > 0.1, "there is room left for glass");
            let below = parts[..glass].iter().map(|(_, c)| box_of(c).1.y);
            assert!(
                below.fold(f32::MIN, f32::max) >= low.y - 1e-4,
                "a gap under the glass"
            );
        }
    }

    #[test]
    fn a_boat_narrows_like_the_hull_that_floats_and_is_dry_inside() {
        let (config, vehicle) = boat();
        let half = plan(&vehicle).half;
        let parts = on_hull(&vehicle);
        let all: Vec<Vec3> = parts.iter().flat_map(|p| p.1.clone()).collect();
        let tip = all
            .iter()
            .filter(|p| p.z < -half.z + 1e-3)
            .map(|p| p.x.abs())
            .fold(0.0, f32::max);
        let width = config.buoyancy.bow.expect("a bow").width as f32;
        assert!((tip - half.x * width).abs() < 1e-4, "{tip}");
        let water_line = -(config.ride_height() as f32);
        let floor = parts.iter().find_map(|(p, _)| match p.shape {
            Shape::Keel { floor, .. } => Some(floor),
            _ => None,
        });
        assert!(floor.expect("a keel") > water_line + 0.1);
    }

    #[test]
    fn a_longer_hull_stretches_the_parts_on_it_and_no_others() {
        let mut config = PlaneConfig::standard();
        let before = VehicleConfig::Plane(config.clone());
        config.body.half_extents[2] *= 2.0;
        let after = VehicleConfig::Plane(config);
        let (one, two) = (standard(&before), standard(&after));
        assert_eq!(two.scale, Vec3::new(1.0, 1.0, 2.0));
        for (a, b) in one.parts.iter().zip(&two.parts) {
            let stretch = if a.mount == Mount::Hull {
                two.scale
            } else {
                Vec3::ONE
            };
            let (a, b) = (corners(a, &one, &before), corners(b, &two, &after));
            assert_eq!(a.len(), b.len());
            for (a, b) in a.iter().zip(&b) {
                assert!((*a * stretch).distance(*b) < 1e-4, "{a} became {b}");
            }
        }
    }

    #[test]
    fn a_mirrored_part_is_drawn_on_both_sides() {
        let (_, lights) = on_hull(&car())
            .into_iter()
            .find(|(p, _)| p.paint == "headlight")
            .expect("headlights");
        let (low, high) = box_of(&lights);
        assert!((low.x + high.x).abs() < 1e-6 && high.x > 0.5);
    }
}
