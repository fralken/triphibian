//! Saves one frame to disk and quits, to check the rendering without a person at the screen.

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

/// Frames to render before capturing, so that shaders and assets have time to load.
const WARM_UP_FRAMES: u32 = 120;

/// Returns the value following `--screenshot`, if present.
pub fn path_from_args(mut args: impl Iterator<Item = String>) -> Option<String> {
    args.find(|arg| arg == "--screenshot")?;
    args.next()
}

/// Plugin that captures the primary window once and then exits the app.
pub struct ScreenshotAndExit {
    /// Destination image file.
    pub path: String,
}

impl Plugin for ScreenshotAndExit {
    fn build(&self, app: &mut App) {
        let path = self.path.clone();
        app.add_systems(
            Update,
            move |mut commands: Commands, mut frame: Local<u32>| {
                *frame += 1;
                if *frame == WARM_UP_FRAMES {
                    commands
                        .spawn(Screenshot::primary_window())
                        .observe(save_to_disk(path.clone()))
                        .observe(exit_after_capture);
                }
            },
        );
    }
}

fn exit_after_capture(_capture: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>) {
    exit.write(AppExit::Success);
}
