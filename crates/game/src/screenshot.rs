//! Saves one frame to disk and quits, to check the rendering without a person at the screen.

use std::path::PathBuf;

use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk},
};

/// Frames to render before capturing at the earliest, so that shaders and assets have time to load.
const WARM_UP_FRAMES: u32 = 120;

/// Plugin that captures the primary window once and then exits the app.
pub struct ScreenshotAndExit {
    /// Destination image file.
    pub path: PathBuf,
    /// Seconds of play before capturing.
    pub after: f64,
}

impl Plugin for ScreenshotAndExit {
    fn build(&self, app: &mut App) {
        let (path, after) = (self.path.clone(), self.after);
        app.add_systems(
            Update,
            move |mut commands: Commands,
                  time: Res<Time>,
                  mut frame: Local<u32>,
                  mut taken: Local<bool>| {
                *frame += 1;
                if !*taken && *frame >= WARM_UP_FRAMES && time.elapsed_secs_f64() >= after {
                    *taken = true;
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
