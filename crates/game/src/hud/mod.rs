//! What is written and drawn over the game: the instruments, the list of controls, the warnings, and
//! the arrows of the forces with their legend. All of it goes while the menu is open.

mod arrows;
mod help;
mod instruments;
mod readings;

use bevy::{
    gizmos::config::{DefaultGizmoConfigGroup, GizmoConfigStore},
    prelude::*,
};

use crate::menu::{Menu, menu_closed};
use crate::physics::Physics;
use crate::scene::Scene;
use crate::session::NewVehicle;
use arrows::ShowArrows;

/// Distance from the edges of the window, and the rounding of the panels.
const EDGE: f32 = 14.0;
const CORNER: f32 = 8.0;
/// Height of the letters of labels, help and legend.
const SMALL: f32 = 12.0;
/// The ground of the panels, dark enough to read them over snow.
const GROUND: Color = Color::srgba(0.04, 0.06, 0.09, 0.76);

pub struct HudPlugin {
    pub arrows: bool,
}

/// What decides whether a node is on the screen.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
enum Layer {
    /// The whole window, with everything else in it: it goes while the menu is open.
    All,
    Instruments,
    Help,
    /// What the arrows of the forces mean.
    Legend,
    /// Lights up when the wing is close to the stall.
    Stall,
    /// Lights up while time stands still.
    Paused,
}

/// What `H` has left on the screen.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
struct Shown {
    help: bool,
    instruments: bool,
}

impl Shown {
    const BOTH: Self = Self {
        help: true,
        instruments: true,
    };

    /// Help and instruments, instruments, nothing, help, and round again.
    fn next(self) -> Self {
        Self {
            help: !self.instruments,
            instruments: self.help,
        }
    }
}

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ShowArrows(self.arrows))
            .add_systems(NewVehicle, build)
            .insert_resource(Shown::BOTH)
            .add_systems(
                Update,
                (
                    instruments::show,
                    (turn, arrows::toggle).run_if(menu_closed),
                    arrows::draw,
                    layers,
                )
                    .chain(),
            );
    }
}

/// A panel at the edge of the window, to be put in its corner.
fn panel() -> Node {
    Node {
        position_type: PositionType::Absolute,
        padding: UiRect::axes(px(10), px(6)),
        border_radius: BorderRadius::all(px(CORNER)),
        ..default()
    }
}

/// Letters of a size and a colour.
fn plain(size: f32, colour: Color) -> impl Bundle {
    (
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(colour),
        TextLayout::no_wrap(),
    )
}

/// The same with a shadow, to be read straight over the game.
fn shadowed(size: f32, colour: Color) -> impl Bundle {
    (
        plain(size, colour),
        TextShadow {
            offset: Vec2::splat(size / 16.0),
            ..default()
        },
    )
}

fn build(
    mut commands: Commands,
    mut gizmos: ResMut<GizmoConfigStore>,
    physics: Res<Physics>,
    scene: Res<Scene>,
) {
    // Arrows stay visible through the car.
    gizmos.config_mut::<DefaultGizmoConfigGroup>().0.depth_bias = -1.0;
    let window = Node {
        width: percent(100),
        height: percent(100),
        ..default()
    };
    commands
        .spawn((Layer::All, window, Pickable::IGNORE))
        .with_children(|hud| {
            help::spawn(hud, &physics);
            instruments::spawn(hud, &physics, &scene);
            arrows::spawn(hud, &physics);
            hud.spawn((
                Layer::Stall,
                Text::new("STALL"),
                shadowed(30.0, Color::srgb(1.0, 0.15, 0.1)),
                Node {
                    position_type: PositionType::Absolute,
                    right: px(EDGE),
                    bottom: px(EDGE),
                    ..default()
                },
                Visibility::Hidden,
            ));
            hud.spawn((
                Layer::Paused,
                Node {
                    position_type: PositionType::Absolute,
                    top: px(EDGE),
                    width: percent(100),
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                Visibility::Hidden,
            ))
            .with_children(|middle| {
                middle.spawn((Text::new("PAUSED"), shadowed(22.0, Color::WHITE)));
            });
        });
}

/// `H` goes through what can be on the screen, down to nothing but the game.
fn turn(keys: Res<ButtonInput<KeyCode>>, mut shown: ResMut<Shown>) {
    if keys.just_pressed(KeyCode::KeyH) {
        *shown = shown.next();
    }
}

/// Shows and hides the parts of the screen.
fn layers(
    (shown, arrows): (Res<Shown>, Res<ShowArrows>),
    physics: Res<Physics>,
    time: Res<Time<Virtual>>,
    menu: Option<Res<Menu>>,
    mut nodes: Query<(&Layer, &mut Visibility)>,
) {
    let playing = menu_closed(menu);
    for (layer, mut visibility) in &mut nodes {
        let visible = match layer {
            Layer::All => playing,
            Layer::Instruments => shown.instruments,
            Layer::Help => shown.help,
            Layer::Legend => arrows.0,
            Layer::Stall => shown.instruments && physics.is_plane() && physics.flight().warning,
            Layer::Paused => shown.instruments && time.is_paused(),
        };
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use triphibian_sim::{CarConfig, EndlessWorld, VehicleConfig};

    use super::*;

    /// An app with one node of every layer, the arrows on, and no window.
    fn app() -> App {
        let scene = Scene::Endless(Arc::new(EndlessWorld::new(42)));
        let car = VehicleConfig::Car(CarConfig::standard());
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Time<Virtual>>()
            .insert_resource(Physics::new(car, &scene, None, None))
            .insert_resource(ShowArrows(true))
            .insert_resource(Shown::BOTH)
            .add_systems(Update, (turn, arrows::toggle, layers).chain());
        for layer in [
            Layer::All,
            Layer::Instruments,
            Layer::Help,
            Layer::Legend,
            Layer::Stall,
            Layer::Paused,
        ] {
            app.world_mut().spawn((layer, Visibility::Inherited));
        }
        app.update();
        app
    }

    /// Presses and releases a key, with an update in between.
    fn tap(app: &mut App, key: KeyCode) {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
        app.update();
    }

    fn visible(app: &mut App) -> Vec<Layer> {
        let mut query = app.world_mut().query::<(&Layer, &Visibility)>();
        query
            .iter(app.world())
            .filter(|(layer, v)| **v != Visibility::Hidden && **layer != Layer::All)
            .map(|(layer, _)| *layer)
            .collect()
    }

    #[test]
    fn h_goes_through_help_and_instruments_down_to_nothing() {
        use Layer::{Help, Instruments, Legend};
        let mut app = app();
        assert_eq!(visible(&mut app), [Instruments, Help, Legend]);
        tap(&mut app, KeyCode::KeyF);
        for wanted in [
            &[Instruments][..],
            &[],
            &[Help],
            &[Instruments, Help],
            &[Instruments],
        ] {
            tap(&mut app, KeyCode::KeyH);
            assert_eq!(visible(&mut app), wanted);
        }
    }

    #[test]
    fn the_legend_goes_with_the_arrows_and_nothing_else() {
        let mut app = app();
        tap(&mut app, KeyCode::KeyH);
        tap(&mut app, KeyCode::KeyH);
        assert_eq!(visible(&mut app), [Layer::Legend]);
        tap(&mut app, KeyCode::KeyF);
        assert_eq!(visible(&mut app), []);
        tap(&mut app, KeyCode::KeyF);
        assert_eq!(visible(&mut app), [Layer::Legend]);
    }

    #[test]
    fn a_pause_is_told_with_the_instruments_only() {
        let mut app = app();
        app.world_mut().resource_mut::<Time<Virtual>>().pause();
        app.update();
        assert!(visible(&mut app).contains(&Layer::Paused));
        tap(&mut app, KeyCode::KeyH);
        tap(&mut app, KeyCode::KeyH);
        assert!(!visible(&mut app).contains(&Layer::Paused));
    }
}
