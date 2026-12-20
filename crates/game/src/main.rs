//! Interactive front end. The physics lives in `triphibian-sim`; this crate only shows it.
//!
//! Usage: `triphibian-game [--screenshot <path.png>]`
//!
//! With `--screenshot` the game renders a few frames, saves an image and exits.

mod screenshot;

use bevy::prelude::*;

fn main() -> AppExit {
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(Window {
            title: "triphibian".into(),
            ..default()
        }),
        ..default()
    }))
    .add_systems(Startup, setup_scene);

    if let Some(path) = screenshot::path_from_args(std::env::args().skip(1)) {
        app.add_plugins(screenshot::ScreenshotAndExit { path });
    }
    app.run()
}

/// Spawns the ground plane, the sun and the camera.
fn setup_scene(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(200.0, 200.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.33, 0.45, 0.25))),
    ));
    // A one metre cube, as a scale reference.
    commands.spawn((
        Mesh3d(meshes.add(Cuboid::from_length(1.0))),
        MeshMaterial3d(materials.add(Color::srgb(0.8, 0.45, 0.15))),
        Transform::from_xyz(0.0, 0.5, 0.0),
    ));
    commands.spawn((
        DirectionalLight {
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(30.0, 50.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        Camera3d::default(),
        Transform::from_xyz(6.0, 4.0, 8.0).looking_at(Vec3::new(0.0, 0.5, 0.0), Vec3::Y),
    ));
}
