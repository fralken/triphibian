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

pub use editor::main as edit;
pub use game::main as play;
