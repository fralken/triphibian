//! The menu: vehicle, world and conditions, chosen while the game waits.
//!
//! `Esc` and Start open and close it. Its choices are a [`Draft`], which becomes a new session with
//! New session; if something is wrong with them, the menu says so and the old session goes on. It is
//! built when it opens and despawned when it closes, so that it costs nothing in between.

pub mod draft;
mod widgets;

use bevy::{input::InputSystems, prelude::*};

use crate::panel::Panel;
use crate::physics::Physics;
use crate::session::{self, AssetsFolder, Choice, Next, Place};
use crate::world::sky::TimeOfDay;
use draft::{Draft, ROWS, Row};

/// Seconds a direction is held before it repeats, and between one repeat and the next.
const WAIT: f32 = 0.4;
const REPEAT: f32 = 0.09;
/// How far a stick is pushed to count as a direction.
const PUSHED: f32 = 0.5;

pub struct MenuPlugin {
    /// Begin with the menu open.
    pub open: bool,
}

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Menu {
            wanted: self.open,
            ..Menu::default()
        })
        .add_systems(
            PreUpdate,
            (toggle, listen.run_if(not(menu_closed)))
                .chain()
                .after(InputSystems),
        )
        .add_systems(
            Update,
            (
                widgets::scale,
                (widgets::point, obey, widgets::show)
                    .chain()
                    .run_if(not(menu_closed)),
            ),
        );
    }
}

/// Whether the keys belong to the game. A run condition for whatever listens to them.
pub fn menu_closed(menu: Option<Res<Menu>>) -> bool {
    menu.is_none_or(|menu| menu.draft.is_none())
}

/// The menu, open if it has a draft.
#[derive(Resource, Default)]
pub struct Menu {
    draft: Option<Draft>,
    chosen: Row,
    wrong: Option<String>,
    /// Open it with the next frame.
    wanted: bool,
    /// What was asked for with keys, gamepad or mouse, and not done yet.
    asked: Vec<(Row, i32)>,
    held: Held,
}

/// The direction that is held, across and down, and the seconds until it counts again.
#[derive(Default)]
struct Held {
    direction: (i32, i32),
    left: f32,
}

impl Held {
    /// The direction to act on now: at once when it is new, then again and again.
    fn next(&mut self, direction: (i32, i32), dt: f32) -> (i32, i32) {
        if direction != self.direction {
            *self = Self {
                direction,
                left: WAIT,
            };
            return direction;
        }
        self.left -= dt;
        if self.left > 0.0 {
            return (0, 0);
        }
        self.left = REPEAT;
        direction
    }
}

impl Menu {
    fn draft(&self) -> Option<&Draft> {
        self.draft.as_ref()
    }

    fn chosen(&self) -> Row {
        self.chosen
    }

    fn wrong(&self) -> Option<&str> {
        self.wrong.as_deref()
    }

    /// Asks for a row to be changed, or done.
    fn ask(&mut self, row: Row, by: i32) {
        self.asked.push((row, by));
    }

    fn point(&mut self, row: Row) {
        if self.draft.as_ref().is_some_and(|draft| draft.counts(row)) {
            self.chosen = row;
        }
    }

    fn slide(&mut self, row: Row, amount: f32) {
        if let Some(draft) = &mut self.draft {
            draft.set(row, amount);
        }
    }

    /// Chooses the next row that counts, up or down, going round at the ends.
    fn go(&mut self, down: i32) {
        let Some(draft) = &self.draft else {
            return;
        };
        let count = ROWS.len() as i32;
        let mut at = ROWS.iter().position(|r| *r == self.chosen).unwrap_or(0) as i32;
        loop {
            at = (at + down).rem_euclid(count);
            if draft.counts(ROWS[at as usize]) {
                break;
            }
        }
        self.chosen = ROWS[at as usize];
    }
}

/// The direction asked for by the arrow keys, the D-pad and the left stick.
fn direction(keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>) -> (i32, i32) {
    let held = |more: bool, less: bool| i32::from(more) - i32::from(less);
    let mut across = held(
        keys.pressed(KeyCode::ArrowRight),
        keys.pressed(KeyCode::ArrowLeft),
    );
    let mut down = held(
        keys.pressed(KeyCode::ArrowDown),
        keys.pressed(KeyCode::ArrowUp),
    );
    for pad in pads {
        let stick = |axis| pad.get(axis).unwrap_or(0.0);
        let (x, y) = (
            stick(GamepadAxis::LeftStickX),
            stick(GamepadAxis::LeftStickY),
        );
        across += held(
            pad.pressed(GamepadButton::DPadRight) || x > PUSHED,
            pad.pressed(GamepadButton::DPadLeft) || x < -PUSHED,
        );
        down += held(
            pad.pressed(GamepadButton::DPadDown) || y < -PUSHED,
            pad.pressed(GamepadButton::DPadUp) || y > PUSHED,
        );
    }
    // One thing at a time: a stick is never pushed quite straight.
    if down != 0 {
        (0, down.signum())
    } else {
        (across.signum(), 0)
    }
}

/// `Esc` and Start open the menu, and close it again.
#[allow(clippy::too_many_arguments)]
fn toggle(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    (physics, choice, hour, assets): (Res<Physics>, Res<Choice>, Res<TimeOfDay>, Res<AssetsFolder>),
    mut time: ResMut<Time<Virtual>>,
    mut menu: ResMut<Menu>,
    screens: Query<Entity, With<widgets::Screen>>,
    mut commands: Commands,
) {
    let pad = |button| pads.iter().any(|pad| pad.just_pressed(button));
    let pressed = keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::Start);
    let wanted = std::mem::take(&mut menu.wanted);
    if menu.draft.is_some() {
        if pressed || pad(GamepadButton::East) {
            close(&mut menu, &mut time, &screens, &mut commands);
        }
        return;
    }
    if !(pressed || wanted) {
        return;
    }
    let here = Place::of(&physics.state());
    match Draft::new(choice.clone(), hour.0, here, assets.0.clone()) {
        Ok(draft) => {
            *menu = Menu {
                draft: Some(draft),
                // What is held to fly must not move through the menu.
                held: Held {
                    direction: direction(&keys, &pads),
                    left: f32::INFINITY,
                },
                ..Menu::default()
            };
            time.pause();
            commands.spawn_scene(widgets::screen());
        }
        Err(error) => error!("the menu cannot be opened: {error}"),
    }
}

/// Closes the menu, and time goes on.
fn close(
    menu: &mut Menu,
    time: &mut Time<Virtual>,
    screens: &Query<Entity, With<widgets::Screen>>,
    commands: &mut Commands,
) {
    menu.draft = None;
    time.unpause();
    for screen in screens {
        commands.entity(screen).despawn();
    }
}

/// The digit of a key, on the main keys or on the pad of numbers.
fn digit(key: KeyCode) -> Option<u64> {
    use KeyCode::*;
    const KEYS: [[KeyCode; 2]; 10] = [
        [Digit0, Numpad0],
        [Digit1, Numpad1],
        [Digit2, Numpad2],
        [Digit3, Numpad3],
        [Digit4, Numpad4],
        [Digit5, Numpad5],
        [Digit6, Numpad6],
        [Digit7, Numpad7],
        [Digit8, Numpad8],
        [Digit9, Numpad9],
    ];
    let at = KEYS.iter().position(|keys| keys.contains(&key))?;
    Some(at as u64)
}

/// Keys and gamepad: up and down choose a row, left and right change it, Enter or A does it.
fn listen(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    clock: Res<Time<Real>>,
    mut menu: ResMut<Menu>,
) {
    let direction = direction(&keys, &pads);
    let (across, down) = menu.held.next(direction, clock.delta_secs());
    if down != 0 {
        menu.go(down);
    }
    let chosen = menu.chosen;
    let acts = matches!(
        chosen,
        Row::Resume | Row::Parameters | Row::NewSession | Row::Quit
    );
    if across != 0 && !acts {
        menu.ask(chosen, across);
    }
    let done = keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::Space])
        || pads.iter().any(|p| p.just_pressed(GamepadButton::South));
    if done {
        menu.ask(chosen, 1);
    }
    if chosen == Row::Seed {
        for key in keys.get_just_pressed() {
            let erased = *key == KeyCode::Backspace;
            if let (Some(draft), true) = (&mut menu.draft, erased || digit(*key).is_some()) {
                draft.type_seed(digit(*key));
            }
        }
    }
}

/// Does what was asked for.
fn obey(
    mut menu: ResMut<Menu>,
    (mut next, mut panel): (ResMut<Next>, ResMut<Panel>),
    assets: Res<AssetsFolder>,
    mut time: ResMut<Time<Virtual>>,
    screens: Query<Entity, With<widgets::Screen>>,
    mut exit: MessageWriter<AppExit>,
    mut commands: Commands,
) {
    if menu.asked.is_empty() {
        return;
    }
    for (row, by) in std::mem::take(&mut menu.asked) {
        let Some(draft) = &mut menu.draft else {
            return;
        };
        let done = match row {
            Row::Resume => Ok(true),
            Row::Parameters => {
                panel.open = true;
                Ok(true)
            }
            Row::Quit => {
                exit.write(AppExit::Success);
                Ok(false)
            }
            Row::NewSession => session::load(&draft.choice(), &assets.0).map(|loaded| {
                next.0 = Some(loaded);
                true
            }),
            _ => draft.step(row, by).map(|()| false),
        };
        match done {
            Ok(true) => {
                close(&mut menu, &mut time, &screens, &mut commands);
                return;
            }
            Ok(false) => menu.wrong = None,
            Err(wrong) => menu.wrong = Some(wrong),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use bevy::input::ButtonState;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};

    use super::*;
    use crate::{input, physics, scene, session::SessionPlugin};

    /// The game without a window, with the menu open or not.
    fn game(open: bool) -> App {
        let choice = Choice {
            vehicle: "car".into(),
            world: "proving".into(),
            seed: 42,
            at: None,
            altitude: None,
            hour: None,
            wind: None,
            waves: None,
            rigid: false,
        };
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
        let first = session::load(&choice, &assets).unwrap();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::scene::ScenePlugin,
            bevy::input::InputPlugin,
            SessionPlugin::new(first, assets),
            scene::ScenePlugin,
            physics::PhysicsPlugin,
            input::InputPlugin {
                demo: false,
                steer_time: 0.5,
            },
            MenuPlugin { open },
        ))
        .init_resource::<UiScale>()
        .insert_resource(Panel { open: false });
        app.update();
        app.update();
        app
    }

    fn send(app: &mut App, key: KeyCode, state: ButtonState) {
        app.world_mut().write_message(KeyboardInput {
            key_code: key,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    /// Presses a key for one frame and lets go of it.
    fn press(app: &mut App, key: KeyCode) {
        send(app, key, ButtonState::Pressed);
        send(app, key, ButtonState::Released);
    }

    fn is_open(app: &mut App) -> bool {
        let mut screens = app.world_mut().query::<&widgets::Screen>();
        let drawn = screens.iter(app.world()).count();
        let menu = app.world().resource::<Menu>();
        assert_eq!(drawn, usize::from(menu.draft.is_some()));
        let paused = app.world().resource::<Time<Virtual>>().is_paused();
        assert_eq!(paused, menu.draft.is_some());
        menu.draft.is_some()
    }

    fn chosen(app: &App) -> Row {
        app.world().resource::<Menu>().chosen
    }

    fn go_to(app: &mut App, row: Row) {
        for _ in ROWS {
            if chosen(app) == row {
                return;
            }
            press(app, KeyCode::ArrowDown);
        }
        panic!("{row:?} cannot be reached");
    }

    #[test]
    fn esc_opens_the_menu_and_stops_time_and_closes_it_again() {
        let mut app = game(false);
        assert!(!is_open(&mut app));
        for _ in 0..2 {
            press(&mut app, KeyCode::Escape);
            assert!(is_open(&mut app));
            press(&mut app, KeyCode::Escape);
            assert!(!is_open(&mut app));
        }
        // Even out of a pause: it is the menu that is closed, to go on.
        press(&mut app, KeyCode::KeyP);
        press(&mut app, KeyCode::Escape);
        press(&mut app, KeyCode::Escape);
        assert!(!is_open(&mut app));
    }

    #[test]
    fn down_goes_through_every_row_that_counts_and_round() {
        let mut app = game(true);
        assert!(is_open(&mut app));
        let first = chosen(&app);
        let mut seen = vec![first];
        loop {
            press(&mut app, KeyCode::ArrowDown);
            if chosen(&app) == first {
                break;
            }
            seen.push(chosen(&app));
        }
        // A flat world has no seed, wind or waves.
        assert_eq!(seen.len(), ROWS.len() - 3);
        press(&mut app, KeyCode::ArrowUp);
        assert_eq!(chosen(&app), seen[seen.len() - 1]);
    }

    #[test]
    fn a_direction_repeats_only_after_a_while_and_not_if_it_was_held_before() {
        let mut held = Held::default();
        let mut steps = |direction, frames: usize| {
            (0..frames)
                .filter(|_| held.next(direction, 0.05) != (0, 0))
                .count()
        };
        assert_eq!(steps((1, 0), 7), 1);
        assert!((9..=11).contains(&steps((1, 0), 20)));
        assert_eq!(steps((0, 0), 1), 0);
        assert_eq!(steps((1, 0), 1), 1);

        let mut app = game(false);
        send(&mut app, KeyCode::ArrowDown, ButtonState::Pressed);
        press(&mut app, KeyCode::Escape);
        let first = chosen(&app);
        app.update();
        assert_eq!(chosen(&app), first);
    }

    #[test]
    fn the_vehicle_does_not_hear_the_keys_of_the_menu() {
        let throttle = |app: &App| {
            let physics = app.world().resource::<Physics>();
            physics.sim.controls(physics.id).throttle
        };
        let mut app = game(true);
        send(&mut app, KeyCode::KeyW, ButtonState::Pressed);
        assert_eq!(throttle(&app), 0.0);
        press(&mut app, KeyCode::Escape);
        app.update();
        assert_eq!(throttle(&app), 1.0);
    }

    #[test]
    fn new_session_begins_what_was_chosen() {
        let mut app = game(true);
        go_to(&mut app, Row::Vehicle);
        for _ in 0..30 {
            let draft = app.world().resource::<Menu>().draft().unwrap();
            if draft.text(Row::Vehicle) == "plane" {
                break;
            }
            press(&mut app, KeyCode::ArrowRight);
        }
        assert!(!app.world().resource::<Physics>().is_plane());
        go_to(&mut app, Row::NewSession);
        press(&mut app, KeyCode::Enter);
        app.update();
        assert!(app.world().resource::<Physics>().is_plane());
        assert!(!is_open(&mut app));
    }

    #[test]
    fn a_new_session_takes_damage_away_and_gives_it_back() {
        let mut app = game(false);
        let damaged = |app: &App| {
            let physics = app.world().resource::<Physics>();
            let bends = !physics.sim.bends(physics.id).is_empty();
            assert_eq!(physics.sim.dents(physics.id).is_some(), bends);
            bends
        };
        assert!(damaged(&app));
        for on in [false, true] {
            press(&mut app, KeyCode::Escape);
            go_to(&mut app, Row::Damage);
            press(&mut app, KeyCode::ArrowRight);
            go_to(&mut app, Row::NewSession);
            press(&mut app, KeyCode::Enter);
            app.update();
            assert_eq!(damaged(&app), on);
        }
    }

    #[test]
    fn a_choice_that_cannot_be_is_refused_and_the_old_session_goes_on() {
        let mut app = game(true);
        for _ in 0..30 {
            let draft = app.world().resource::<Menu>().draft().unwrap();
            if draft.text(Row::Vehicle) == "boat" {
                break;
            }
            press(&mut app, KeyCode::ArrowRight);
        }
        go_to(&mut app, Row::NewSession);
        press(&mut app, KeyCode::Enter);
        assert!(is_open(&mut app));
        let menu = app.world().resource::<Menu>();
        assert!(menu.wrong().unwrap().contains("needs open water"));
        assert_eq!(app.world().resource::<Choice>().vehicle, "car");
        press(&mut app, KeyCode::Escape);
        assert!(!is_open(&mut app));
    }
}
