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
                  time: Res<Time<Virtual>>,
                  clock: Res<Time<Real>>,
                  mut frame: Local<u32>,
                  mut taken: Local<bool>,
                  mut spent: Local<(f64, f64, u32, u32)>| {
                *frame += 1;
                // Behind the menu time stands still.
                let waited = if time.is_paused() {
                    clock.elapsed_secs_f64()
                } else {
                    time.elapsed_secs_f64()
                };
                // Frame times once the game has settled, to spot stutters.
                if *frame > WARM_UP_FRAMES && !*taken {
                    let each = clock.delta_secs_f64() * 1000.0;
                    let (total, worst, count, slow) = *spent;
                    // A frame that misses the next refresh of a 60 Hz screen.
                    let late = u32::from(each > 25.0);
                    *spent = (total + each, worst.max(each), count + 1, slow + late);
                }
                if !*taken && *frame >= WARM_UP_FRAMES && waited >= after {
                    *taken = true;
                    let (total, worst, count, slow) = *spent;
                    if count > 0 {
                        let mean = total / f64::from(count);
                        info!(
                            "{count} frames: {mean:.1} ms on average, {worst:.1} ms at worst, \
                             {slow} slower than 25 ms"
                        );
                    }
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
