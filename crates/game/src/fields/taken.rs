//! Which of the mouse and the keys are meant for the fields and not for the rest.

use bevy::input::{InputSystems, keyboard, mouse};
use bevy::prelude::*;
use bevy_egui::{EguiGlobalSettings, EguiPlugin, egui};

/// What of the mouse and the keys the fields keep for themselves.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct Taken {
    pub mouse: bool,
    pub keys: bool,
}

impl Taken {
    /// What `egui` wants now.
    pub fn by(ctx: &egui::Context) -> Self {
        Self {
            mouse: ctx.egui_wants_pointer_input(),
            keys: ctx.egui_wants_keyboard_input(),
        }
    }
}

/// Makes `egui` ready. Whoever draws with it puts a `PrimaryEguiContext` on a camera, and says what is
/// [`Taken`].
pub fn plugin(app: &mut App) {
    // By itself it would only find the camera of the first session.
    app.insert_resource(EguiGlobalSettings {
        auto_create_primary_context: false,
        ..default()
    })
    .add_plugins(EguiPlugin::default());
    keep(app);
}

/// Without `egui` itself, for the tests.
pub fn keep(app: &mut App) {
    app.init_resource::<Taken>().add_systems(
        PreUpdate,
        hush.in_set(InputSystems)
            .after(keyboard::keyboard_input_system)
            .after(mouse::mouse_button_input_system)
            .after(mouse::accumulate_mouse_scroll_system),
    );
}

/// The rest of the program does not hear what is meant for the fields.
fn hush(
    taken: Res<Taken>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
    mut scroll: ResMut<mouse::AccumulatedMouseScroll>,
) {
    if taken.keys {
        keys.reset_all();
    }
    if taken.mouse {
        buttons.reset_all();
        scroll.delta = Vec2::ZERO;
    }
}
