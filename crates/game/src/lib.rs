//! The game and the editor of its vehicles and worlds. The physics lives in `triphibian-sim`; this crate
//! reads the controls, steps the simulation and turns what it reports into pictures and sound.
//!
//! It is a library so that two programs can share the drawing, not to be used by others: only what
//! starts each of them is public.

mod audio;
mod awake;
mod camera;
mod editor;
mod effects;
mod fields;
mod files;
mod game;
mod hud;
mod input;
mod menu;
mod panel;
mod physics;
mod scene;
mod screenshot;
mod session;
mod style;
mod view;
mod world;

/// Runs the game with the options this program was started with.
pub fn play() -> std::process::ExitCode {
    game::main(&std::env::args_os().collect::<Vec<_>>())
}

/// Runs the editor with the options this program was started with. It starts itself again to try what is
/// being made in the game, which needs no other program beside it: with `play` as the first option it is the
/// game.
pub fn edit() -> std::process::ExitCode {
    let mut arguments: Vec<_> = std::env::args_os().collect();
    if arguments.get(1).is_some_and(|first| first == editor::PLAY) {
        arguments.remove(1);
        return game::main(&arguments);
    }
    editor::main()
}
