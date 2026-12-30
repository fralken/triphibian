//! The vehicle that is being edited, as the game draws it: standing on the proving ground, or lying on the
//! sea if it needs water. It is a session of the game that nobody plays.

use std::path::PathBuf;
use std::sync::Arc;

use bevy::camera::{Viewport, primitives::Aabb};
use bevy::ecs::system::SystemParam;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use triphibian_sim::VehicleConfig;

use super::desk::Made;
use super::vehicle::Built;
use super::window::Bench;
use crate::camera::{CameraPlaced, CameraPlugin};
use crate::files::library;
use crate::physics::{Physics, PhysicsPlugin};
use crate::scene::{Scene, ScenePlugin};
use crate::session::{self, Choice, Loaded, Next, Redraw, SessionPlugin};
use crate::style;
use crate::view::{Source, ViewPlugin, shape};
use crate::world::WorldPlugin;

/// What is on the stage.
#[derive(Resource, Default)]
struct Stage {
    built: Option<Arc<Built>>,
    /// The text of its physics.
    text: String,
    sea: bool,
    /// Its numbers have been changed under it, and it may be hanging or have sunk in.
    loose: bool,
}

/// All that the stage needs, with a vehicle on it that gives way to the first one that is opened.
pub fn plugin(assets: PathBuf) -> Result<impl FnOnce(&mut App), String> {
    let (vehicle, look) = library::shipped_car().vehicle()?;
    let first = load(&Built { vehicle, look }, library::shipped_car(), false)?;
    Ok(move |app: &mut App| {
        app.add_plugins((
            SessionPlugin::new(first, assets),
            ScenePlugin,
            PhysicsPlugin,
            WorldPlugin,
            ViewPlugin,
            CameraPlugin {
                msaa: Msaa::Sample2,
            },
        ))
        .init_resource::<Stage>()
        .add_systems(
            Update,
            (put, frame, (pick, outline).chain().after(CameraPlaced)),
        );
        let mut gizmos = app.world_mut().resource_mut::<GizmoConfigStore>();
        let (lines, _) = gizmos.config_mut::<DefaultGizmoConfigGroup>();
        // Over what is in front of it.
        lines.depth_bias = -1.0;
        lines.line.width = 2.0;
    })
}

fn load(built: &Built, files: library::Files, sea: bool) -> Result<Loaded, String> {
    let world = if sea {
        library::usual_world()
    } else {
        library::proving()
    };
    let choice = Choice {
        vehicle: String::new(),
        world: String::new(),
        seed: 42,
        at: None,
        altitude: None,
        hour: Some(10.0),
        wind: None,
        waves: None,
        rigid: true,
    };
    let vehicle = (built.vehicle.clone(), built.look.clone(), files);
    session::join(&choice, vehicle, world.world()?)
}

/// Whether the simulator can go on with other numbers for the same vehicle.
fn alike(a: &VehicleConfig, b: &VehicleConfig) -> bool {
    let count = |v: &VehicleConfig| (v.attached().len(), v.held_strips().len(), v.hulls().len());
    std::mem::discriminant(a) == std::mem::discriminant(b) && count(a) == count(b)
}

/// Puts the vehicle there as it is now, whenever it has changed.
fn put(
    bench: Res<Bench>,
    scene: Res<Scene>,
    mut stage: ResMut<Stage>,
    mut physics: ResMut<Physics>,
    (mut redraw, mut next): (ResMut<Redraw>, ResMut<Next>),
    mut time: ResMut<Time<Virtual>>,
) -> Result {
    let Made::Vehicle(built) = bench.desk().made() else {
        if !time.is_paused() {
            time.pause();
        }
        return Ok(());
    };
    if time.is_paused() {
        time.unpause();
    }
    let known = stage
        .built
        .as_ref()
        .is_some_and(|old| Arc::ptr_eq(old, built));
    let settle = stage.loose && !bench.dragging();
    if known && !settle {
        return Ok(());
    }
    let files = bench.desk().pair.files();
    let mut vehicle = built.vehicle.clone();
    vehicle.make_rigid();
    let sea = vehicle.afloat();
    if sea != stage.sea {
        next.0 = Some(load(built, files.clone(), sea)?);
        stage.loose = false;
    } else {
        if settle || files.text() != stage.text {
            stage.loose = bench.dragging() && alike(&vehicle, &physics.config);
            if stage.loose {
                physics.revise(vehicle);
            } else {
                let at = physics.state().position;
                let place = sea.then_some((at.x, at.z, None));
                *physics = Physics::new(vehicle, &scene, place, None);
            }
        }
        redraw.0 = Some(built.look.clone());
    }
    stage.sea = sea;
    files.text().clone_into(&mut stage.text);
    stage.built = Some(built.clone());
    Ok(())
}

/// The camera sees only what the fields leave free.
fn frame(
    bench: Res<Bench>,
    window: Single<&Window>,
    mut camera: Single<&mut Camera, With<Camera3d>>,
) {
    let whole = window.physical_size();
    // The window may have become smaller since.
    let free = bench.stage().map(|stage| {
        let point = |at: bevy_egui::egui::Pos2| {
            let at = Vec2::new(at.x, at.y).max(Vec2::ZERO) * window.scale_factor();
            at.as_uvec2().min(whole)
        };
        (point(stage.min), point(stage.max))
    });
    let free = free.filter(|(from, to)| to.x > from.x + 16 && to.y > from.y + 16);
    camera.is_active = free.is_some();
    if let Some((from, to)) = free {
        let same = |old: &Viewport| old.physical_position == from && old.physical_size == to - from;
        if !camera.viewport.as_ref().is_some_and(same) {
            camera.viewport = Some(Viewport {
                physical_position: from,
                physical_size: to - from,
                ..default()
            });
        }
    }
}

/// How far the mouse may move between the press and the release of a click, in points. A finger that
/// presses a trackpad slides on it.
const STILL: f32 = 12.0;

/// Where the mouse was pressed, and what was seen there.
#[derive(Default)]
struct Pressed(Option<(Vec2, Source)>);

/// All that is drawn of the vehicle, except the blur of what turns, which is seen through.
type Drawn<'w, 's, D> =
    Query<'w, 's, (Entity, D, &'static GlobalTransform), Without<NotShadowCaster>>;

/// The camera that the vehicle is seen with.
type Eye<'w, 's> = Single<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>;

/// Where something that is drawn comes from: it says so, or what it hangs from does.
#[derive(SystemParam)]
struct Sources<'w, 's> {
    sources: Query<'w, 's, &'static Source>,
    above: Query<'w, 's, &'static ChildOf>,
}

impl Sources<'_, '_> {
    fn of(&self, drawn: Entity) -> Option<Source> {
        std::iter::once(drawn)
            .chain(self.above.iter_ancestors(drawn))
            .find_map(|entity| self.sources.get(entity).ok().copied())
    }
}

/// A click chooses what is seen where it begins: the view may turn a little before it ends.
fn pick(
    mut bench: ResMut<Bench>,
    buttons: Res<ButtonInput<MouseButton>>,
    (window, camera): (Single<&Window>, Eye),
    drawn: Drawn<&'static Mesh3d>,
    sources: Sources,
    meshes: Res<Assets<Mesh>>,
    mut pressed: session::Kept<Pressed>,
) {
    let at = window.cursor_position();
    if buttons.just_pressed(MouseButton::Left) {
        let (camera, eye) = *camera;
        let ray = at.filter(|_| camera.is_active);
        let ray = ray.and_then(|at| camera.viewport_to_world(eye, at).ok());
        let source = ray.and_then(|ray| seen(ray, &drawn, &sources, &meshes));
        pressed.get().0 = at.zip(source);
    }
    // A tap may begin and end within one frame.
    if buttons.just_released(MouseButton::Left)
        && let Some((from, source)) = pressed.get().0.take()
        && at.is_some_and(|at| from.distance(at) <= STILL)
    {
        bench.choose_drawn(source);
    }
}

/// The source of what the ray meets first.
fn seen(
    ray: Ray3d,
    drawn: &Drawn<&'static Mesh3d>,
    sources: &Sources,
    meshes: &Assets<Mesh>,
) -> Option<Source> {
    let hits = drawn.iter().filter_map(|(entity, mesh, place)| {
        let source = sources.of(entity)?;
        let back = place.affine().inverse();
        let start = back.transform_point3(ray.origin);
        let along = back.transform_vector3(*ray.direction);
        Some((hit(meshes.get(&mesh.0)?, start, along)?, source))
    });
    let (_, source) = hits.min_by(|a, b| a.0.total_cmp(&b.0))?;
    Some(source)
}

/// How far along the ray the mesh is hit first, as many times `along`.
fn hit(mesh: &Mesh, start: Vec3, along: Vec3) -> Option<f32> {
    let triangles = shape::triangles(mesh).into_iter();
    let hits = triangles.filter_map(|triangle| {
        let [a, b, c] = triangle.map(|(corner, _)| corner);
        let (ab, ac) = (b - a, c - a);
        let p = along.cross(ac);
        let det = ab.dot(p);
        if det.abs() < 1e-12 {
            return None;
        }
        let s = start - a;
        let q = s.cross(ab);
        let (u, v, far) = (s.dot(p) / det, along.dot(q) / det, ac.dot(q) / det);
        (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && far > 0.0).then_some(far)
    });
    hits.min_by(f32::total_cmp)
}

/// Draws a box round what is chosen.
fn outline(bench: Res<Bench>, drawn: Drawn<&'static Aabb>, sources: Sources, mut lines: Gizmos) {
    if bench.stage().is_none() {
        return;
    }
    let chosen = |entity| sources.of(entity).is_some_and(|s| bench.is_chosen(s));
    for (_, bounds, place) in drawn.iter().filter(|(entity, ..)| chosen(*entity)) {
        let size = Vec3::from(bounds.half_extents) * 2.0 * place.scale();
        let middle = place.transform_point(bounds.center.into());
        lines.primitive_3d(
            &Cuboid::from_size(size),
            Isometry3d::new(middle, place.rotation()),
            style::HEAD,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::desk::Side;
    use crate::editor::pair::{Kind, tests::Folder};
    use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo};
    use bevy::ecs::system::RunSystemOnce;

    /// The part that is chosen after the mouse has been at these points, with the button pressed at
    /// the first and released at the last. All in one frame if there is only one.
    fn clicked(points: &[Vec2]) -> Option<usize> {
        let folder = Folder::new(&format!("click{}{}", points.len(), points[0].x));
        let bench = Bench::new(Kind::Vehicle, "van", 42, folder.0.clone()).unwrap();
        let mut app = App::new();
        let mut meshes = Assets::<Mesh>::default();
        let cube = meshes.add(Cuboid::from_length(2.0));
        app.insert_resource(meshes)
            .insert_resource(bench)
            .init_resource::<ButtonInput<MouseButton>>()
            .add_systems(Update, pick);
        let size = UVec2::new(1000, 1000);
        let window = app
            .world_mut()
            .spawn(Window {
                resolution: size.into(),
                ..default()
            })
            .id();
        let eye = Camera {
            computed: ComputedCameraValues {
                clip_from_view: PerspectiveProjection::default().get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: size,
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        };
        app.world_mut().spawn((Camera3d::default(), eye));
        // The nearer one hides the other.
        for (part, z) in [(3, -20.0), (7, -10.0)] {
            let place = GlobalTransform::from_xyz(0.0, 0.0, z);
            app.world_mut()
                .spawn((Source::Look("parts", Some(part)), place))
                .with_child((Mesh3d(cube.clone()), place));
        }
        for (k, at) in points.iter().enumerate() {
            let mut window = app.world_mut().get_mut::<Window>(window).unwrap();
            window.set_cursor_position(Some(*at));
            let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            buttons.clear();
            if k == 0 {
                buttons.press(MouseButton::Left);
            }
            if k == points.len() - 1 {
                buttons.release(MouseButton::Left);
            }
            app.update();
        }
        app.world().resource::<Bench>().part()
    }

    #[test]
    fn a_click_chooses_the_part_even_if_the_finger_slides() {
        let middle = Vec2::splat(500.0);
        assert_eq!(clicked(&[middle]), Some(7), "a tap");
        let slide = [
            middle,
            middle + Vec2::new(3.0, 2.0),
            middle + Vec2::new(9.0, 5.0),
        ];
        assert_eq!(clicked(&slide), Some(7), "a press on a trackpad");
        let turn = [middle + 1.0, middle + 20.0, middle + 60.0];
        assert_eq!(clicked(&turn), None, "a drag turns the view");
        assert_eq!(clicked(&[Vec2::splat(40.0)]), None, "nothing is there");
    }

    /// Every vehicle there is, built as the editor shows it.
    #[test]
    fn everything_drawn_of_every_vehicle_can_be_chosen() {
        let assets = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let names = std::fs::read_dir(assets.join("vehicles")).unwrap();
        let names = names.filter_map(|file| {
            let name = file.unwrap().file_name().into_string().unwrap();
            let name = name.strip_suffix(".toml")?;
            (!name.ends_with(".look")).then(|| name.to_owned())
        });
        let mut tables = std::collections::BTreeSet::new();
        for name in names {
            let mut bench = Bench::new(Kind::Vehicle, &name, 42, assets.clone()).unwrap();
            let Made::Vehicle(built) = bench.desk().made() else {
                panic!("{name} is a vehicle");
            };
            let files = bench.desk().pair.files();
            let first = load(built, files, built.vehicle.afloat()).unwrap();
            let mut app = App::new();
            app.add_plugins((
                MinimalPlugins,
                bevy::input::InputPlugin,
                SessionPlugin::new(first, assets.clone()),
                ScenePlugin,
                PhysicsPlugin,
                ViewPlugin,
            ))
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>();
            app.update();
            let mut found = Vec::new();
            let drawn = |all: Drawn<(&'static Mesh3d, Option<&'static Visibility>)>,
                         sources: Sources,
                         meshes: Res<Assets<Mesh>>| {
                let all = all.iter();
                all.map(|(entity, (mesh, seen), _)| {
                    let triangles = shape::triangles(meshes.get(&mesh.0).unwrap());
                    let [a, b, c] = triangles[0].map(|(corner, _)| corner);
                    let (middle, out) = ((a + b + c) / 3.0, (b - a).cross(c - a).normalize());
                    let far = hit(meshes.get(&mesh.0).unwrap(), middle + out * 50.0, -out);
                    (sources.of(entity), far, seen == Some(&Visibility::Hidden))
                })
                .collect::<Vec<_>>()
            };
            found.extend(app.world_mut().run_system_once(drawn).unwrap());
            assert!(found.len() > 5, "{name}: {}", found.len());
            for (source, far, hidden) in found {
                assert!(far.is_some_and(|far| far < 50.01), "{name}: {source:?}");
                let Some(source) = source else {
                    assert!(hidden, "{name} has something that cannot be chosen");
                    continue;
                };
                bench.choose_drawn(source);
                assert!(bench.is_chosen(source));
                let (side, table) = match source {
                    Source::Physics(table, _) => (Side::Physics, table),
                    Source::Look(table, _) => (Side::Look, table),
                };
                tables.insert(table);
                let fields = bench.desk_mut().fields(side);
                let path = fields.reveal.clone().unwrap();
                assert!(
                    fields.groups.iter().any(|group| group.path == path),
                    "{name}: {source:?} has no fields"
                );
            }
        }
        for table in [
            "parts", "surfaces", "gear", "axles", "floats", "rotor", "struts",
        ] {
            assert!(tables.contains(table), "{table}");
        }
    }

    #[test]
    fn a_ray_hits_the_near_side() {
        let mesh = Mesh::from(Cuboid::new(2.0, 2.0, 2.0));
        let far = hit(&mesh, Vec3::new(0.3, 0.2, 5.0), Vec3::NEG_Z);
        assert!((far.unwrap() - 4.0).abs() < 1e-5);
        // The shapes made here share no corners.
        let mesh = shape::frustum(Vec2::splat(2.0), Vec2::splat(1.0), 1.0, 0.0);
        let far = hit(&mesh, Vec3::new(0.1, 5.0, 0.2), Vec3::NEG_Y);
        assert!((far.unwrap() - 4.5).abs() < 1e-5);
        assert_eq!(hit(&mesh, Vec3::new(0.3, 0.2, 5.0), Vec3::Z), None);
        assert_eq!(hit(&mesh, Vec3::new(1.3, 0.2, 5.0), Vec3::NEG_Z), None);
    }
}
