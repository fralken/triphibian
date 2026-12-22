//! Asks the desktop not to dim or lock the screen while the game runs. A gamepad is not activity
//! to the desktop, so without this the screen goes dark in the middle of a drive.

use bevy::log::warn;
use keepawake::{Builder, KeepAwake};

/// Keeps the screen on until the returned value is dropped, or the process ends. `None` when the
/// system cannot be asked (no desktop session, for one): the game goes on without.
pub fn keep_screen_on() -> Option<KeepAwake> {
    let asked = Builder::default()
        .display(true)
        .reason("Driving or flying")
        .app_name("triphibian")
        .app_reverse_domain("org.triphibian.game")
        .create();
    match asked {
        Ok(awake) => Some(awake),
        Err(error) => {
            warn!("could not ask for the screen to stay on: {error}");
            None
        }
    }
}
