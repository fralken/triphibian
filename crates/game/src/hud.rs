//! Speed, gear and engine speed on screen, the list of controls and the force arrows.

use bevy::{
    gizmos::config::{DefaultGizmoConfigGroup, GizmoConfigStore},
    prelude::*,
};

use crate::physics::Physics;
use crate::scene::{Origin, Scene};

/// Newtons drawn as one metre of arrow.
const NEWTONS_PER_METRE: f32 = 3000.0;

const HELP: &str = "\
W / S    throttle / brake (press S again when stopped to reverse)
A / D    steer
Space    handbrake (with W: rev the engine)
R        back to the start          T    back on the wheels
F        force arrows               P    pause
M        sound on/off               H    hide this help
N        later in the day

Gamepad: triggers, left stick, A handbrake, Y back on the wheels";

pub struct HudPlugin {
    pub arrows: bool,
}

#[derive(Resource)]
struct ShowArrows(bool);

#[derive(Component)]
struct Dashboard;

#[derive(Component)]
struct Help;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ShowArrows(self.arrows))
            .add_systems(Startup, build)
            .add_systems(Update, (dashboard, toggle, arrows));
    }
}

fn build(mut commands: Commands, mut gizmos: ResMut<GizmoConfigStore>) {
    // Arrows stay visible through the car.
    gizmos.config_mut::<DefaultGizmoConfigGroup>().0.depth_bias = -1.0;
    let text = |size: f32| {
        (
            TextFont {
                font_size: FontSize::Px(size),
                ..default()
            },
            TextColor(Color::WHITE),
            TextShadow {
                offset: Vec2::splat(size / 16.0),
                ..default()
            },
        )
    };
    commands.spawn((
        Dashboard,
        Text::default(),
        text(30.0),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            bottom: Val::Px(12.0),
            ..default()
        },
    ));
    commands.spawn((
        Help,
        Text::new(HELP),
        text(14.0),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            top: Val::Px(12.0),
            ..default()
        },
    ));
}

fn dashboard(
    physics: Res<Physics>,
    scene: Res<Scene>,
    time: Res<Time<Virtual>>,
    mut text: Single<&mut Text, With<Dashboard>>,
) {
    let engine = physics.telemetry().engines.first();
    let gear = match engine.map(|e| e.gear) {
        Some(gear) if gear < 0 => "R".to_owned(),
        Some(gear) => gear.to_string(),
        None => "-".to_owned(),
    };
    let rpm = engine.map_or(0.0, |e| e.speed * 60.0 / std::f64::consts::TAU);
    let speed = physics.forward_speed().abs() * 3.6;
    let paused = if time.is_paused() { "   PAUSED" } else { "" };
    let place = match &*scene {
        Scene::Endless(world) => format!(
            "   altitude {:.0} m   seed {}",
            physics.state().position.y,
            world.seed()
        ),
        Scene::Proving => String::new(),
    };
    let rescued = physics
        .rescued
        .is_some_and(|at| physics.sim.time() - at < 3.0);
    let notice = if rescued {
        "\nInto the water: back on dry land"
    } else {
        ""
    };
    text.0 = format!("{speed:3.0} km/h   gear {gear}   {rpm:4.0} rpm{place}{paused}{notice}");
}

fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    mut arrows: ResMut<ShowArrows>,
    mut help: Single<&mut Visibility, With<Help>>,
) {
    if keys.just_pressed(KeyCode::KeyF) {
        arrows.0 = !arrows.0;
    }
    if keys.just_pressed(KeyCode::KeyH) {
        help.toggle_visible_hidden();
    }
}

/// For every wheel on the ground, the load (green) and the grip (red, or yellow when the tyre is
/// sliding); for the car, its velocity (blue).
fn arrows(show: Res<ShowArrows>, physics: Res<Physics>, origin: Res<Origin>, mut gizmos: Gizmos) {
    if !show.0 {
        return;
    }
    for wheel in &physics.telemetry().wheels {
        let Some(contact) = wheel.contact else {
            continue;
        };
        let point = origin.drawn(contact.point);
        let force = wheel.force.as_vec3() / NEWTONS_PER_METRE;
        let normal = contact.normal.as_vec3();
        let load = normal * force.dot(normal);
        let grip = force - load;
        let colour = if wheel.saturation > 1.0 {
            Color::srgb(1.0, 0.9, 0.1)
        } else {
            Color::srgb(1.0, 0.2, 0.15)
        };
        gizmos.arrow(point, point + load, Color::srgb(0.2, 1.0, 0.3));
        gizmos.arrow(point, point + grip, colour);
    }
    let state = physics.state();
    let from = origin.drawn(state.position) + Vec3::Y;
    gizmos.arrow(
        from,
        from + state.velocity.as_vec3() * 0.15,
        Color::srgb(0.3, 0.6, 1.0),
    );
}
