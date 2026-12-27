//! Scenarios for the simulator and for our own core, and the CSV they are recorded as.
//!
//! The `triphibian-lab` program runs one scenario and writes it. `tests/reference.rs` runs all of
//! them and compares each with the result kept in `reference/`. See `docs/testing.md`.

pub mod boating;
pub mod csv;
pub mod driving;
pub mod flying;
pub mod hovering;
pub mod scenario;
