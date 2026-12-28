//! The list of the controls, a table in the top left corner. `H` hides it.

use bevy::prelude::*;
use triphibian_sim::VehicleConfig;

use super::{Layer, SMALL, panel, plain};
use crate::physics::Physics;
use crate::style::{DIM, HEAD, TEXT};

/// What something does, the keys for it, and the buttons of a gamepad.
type Entry = [&'static str; 3];

/// None is empty: a text without letters has no height, and its column would be a line higher.
const HEADS: Entry = ["controls", "keyboard", "gamepad"];

const CAR: &[Entry] = &[
    ["throttle", "W", "right trigger"],
    ["brake; again: reverse", "S", "left trigger"],
    ["steer", "A  D", "left stick"],
    ["handbrake", "Space", "A"],
    START,
    ["on its wheels, on dry land", "T", "Y"],
];

const PLANE: &[Entry] = &[
    ["throttle lever up, down", "W  S", "right, left trigger"],
    ["nose up, down *", "Down  Up", "left stick"],
    ["roll", "Left  Right", "left stick"],
    ["rudder *", "A  D", "right stick"],
    ["brakes, air brake if any", "Space", "A"],
    START,
    ["upright *", "T", "Y"],
];
const PLANE_NOTES: &str = "\
* on wheels: the rudder turns the nose wheel, T leads to dry land
* on floats: hold the nose up to take off, the rudder works in the
  water too, T leads to open water";

const BOAT: &[Entry] = &[
    ["throttle", "W", "right trigger"],
    ["slow down; again: astern", "S", "left trigger"],
    ["helm", "A  D", "left stick"],
    START,
    ["upright, in open water", "T", "Y"],
];

const HELICOPTER: &[Entry] = &[
    ["climb, sink", "W  S", "right, left trigger"],
    ["forwards, backwards", "Up  Down", "left stick"],
    ["sideways, turn when fast", "Left  Right", "left stick"],
    ["turn on the spot", "A  D", "right stick"],
    ["stop, hold the height", "let go", "let go"],
    START,
    ["upright *", "T", "Y"],
];
const HELICOPTER_NOTES: &str = "\
* on skids T leads to dry land, on floats to open water";

const START: Entry = ["back to the start", "R", "Select"];

const VIEW: &[Entry] = &[
    ["look round", "drag the mouse", "right bumper, stick"],
    ["closer, farther", "wheel, two fingers", "D-pad up, down"],
    ["back to the chase view", "C", "click right stick"],
];

const GAME: &[Entry] = &[
    ["menu", "Esc", "Start"],
    ["pause", "P", ""],
    ["later in the day", "N", ""],
    ["sound", "M", ""],
    ["arrows of the forces", "F", ""],
    ["help and instruments", "H", ""],
];

/// The controls of a kind of vehicle, and what differs from one of the kind to another.
fn driving(vehicle: &VehicleConfig) -> (&'static [Entry], &'static str) {
    match vehicle {
        VehicleConfig::Car(_) => (CAR, ""),
        VehicleConfig::Plane(_) => (PLANE, PLANE_NOTES),
        VehicleConfig::Boat(_) => (BOAT, ""),
        VehicleConfig::Helicopter(_) => (HELICOPTER, HELICOPTER_NOTES),
    }
}

/// A column of the table, one line for each entry and an empty one between the groups.
fn column(groups: &[&[Entry]], at: usize) -> String {
    let groups = groups.iter().map(|group| {
        let cells: Vec<_> = group.iter().map(|entry| entry[at]).collect();
        cells.join("\n")
    });
    groups.collect::<Vec<_>>().join("\n\n")
}

pub(super) fn spawn(hud: &mut ChildSpawnerCommands, physics: &Physics) {
    let (driving, notes) = driving(&physics.config);
    let corner = Node {
        left: px(super::EDGE),
        top: px(super::EDGE),
        flex_direction: FlexDirection::Column,
        ..panel()
    };
    hud.spawn((Layer::Help, corner, BackgroundColor(super::GROUND)))
        .with_children(|help| {
            let row = Node {
                column_gap: px(16),
                ..default()
            };
            help.spawn(row)
                .with_children(|row| table(row, &[driving, VIEW, GAME]));
            if !notes.is_empty() {
                let below = Node {
                    margin: UiRect::top(px(8)),
                    ..default()
                };
                help.spawn((Text::new(notes), plain(SMALL, DIM), below));
            }
        });
}

fn table(row: &mut ChildSpawnerCommands, groups: &[&[Entry]]) {
    for (at, head) in HEADS.into_iter().enumerate() {
        // What it does is a label, as over the numbers of the instruments.
        let colour = if at == 0 { DIM } else { TEXT };
        let node = Node {
            flex_direction: FlexDirection::Column,
            ..default()
        };
        row.spawn(node).with_children(|node| {
            let line = Node {
                border: UiRect::bottom(px(1)),
                padding: UiRect::bottom(px(2)),
                margin: UiRect::bottom(px(4)),
                ..default()
            };
            node.spawn((line, BorderColor::all(HEAD.with_alpha(0.5))))
                .with_children(|line| {
                    line.spawn((Text::new(head), plain(SMALL, HEAD)));
                });
            node.spawn((Text::new(column(groups, at)), plain(SMALL, colour)));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [(&[Entry], &str); 4] = [
        (CAR, ""),
        (PLANE, PLANE_NOTES),
        (BOAT, ""),
        (HELICOPTER, HELICOPTER_NOTES),
    ];

    #[test]
    fn the_columns_of_the_table_are_level() {
        assert!(HEADS.iter().all(|head| !head.is_empty()));
        for (driving, _) in KINDS {
            let groups = [driving, VIEW, GAME];
            let lines = [0, 1, 2].map(|at| column(&groups, at).split('\n').count());
            assert_eq!([lines[0]; 3], lines);
        }
    }

    #[test]
    fn what_has_a_star_has_a_note() {
        for (driving, notes) in KINDS {
            let starred = driving.iter().any(|entry| entry[0].ends_with('*'));
            assert_eq!(starred, notes.starts_with('*'), "{notes}");
        }
    }
}
