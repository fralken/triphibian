//! How the instruments are drawn: a dial for the speed and the engine, cells for the rest, a strip
//! of compass for what flies, and the place and the hour in the top right corner.
//!
//! What they say comes from [`readings`]; here it is only copied to the nodes, and a node is touched
//! only when what it shows changes.

use std::f32::consts::TAU;

use bevy::{prelude::*, ui::AngularColorStop};
use triphibian_sim::DVec3;

use super::arrows::AIR;
use super::readings::{Cell, degrees, readings, wind_from};
use super::{CORNER, EDGE, GROUND, Layer, SMALL, panel, plain};
use crate::physics::Physics;
use crate::scene::Scene;
use crate::style::{ACCENT, DIM, TEXT};
use crate::world::sky::TimeOfDay;

/// The dial: its size, the width of the arc, and how much of the turn the arc takes. The rest is
/// open at the bottom, where the number of the engine is.
const DIAL: f32 = 142.0;
const RING: f32 = 11.0;
const SWEEP: f32 = 0.75 * TAU;
/// From here on the engine is close to its limit.
const RED: f32 = 0.9;

const TRACK: Color = Color::srgb(0.27, 0.31, 0.37);
const LIMIT: Color = Color::srgb(0.42, 0.13, 0.1);

/// Width of a letter over its height, in the font of Bevy, whose letters are all alike.
const LETTER: f32 = 0.6;
const VALUE: f32 = 20.0;

/// Degrees of the compass seen at once, and those of the whole strip: a turn, and half a view more
/// at each end.
const SEEN: f32 = 120.0;
const STRIP: f32 = 360.0 + SEEN;

/// The texts that are always there.
#[derive(Component, Clone, Copy)]
pub(super) enum Line {
    Speed,
    Engine,
    Place,
}

#[derive(Component)]
pub(super) struct Dial;

/// A row of cells, with the names of those in it.
#[derive(Component)]
pub(super) struct Row {
    conditions: bool,
    labels: Vec<&'static str>,
}

/// The number and the bar of a cell of a row.
#[derive(Component)]
pub(super) struct Value {
    conditions: bool,
    index: usize,
}
#[derive(Component)]
pub(super) struct Bar(usize);

/// The part of the compass that slides.
#[derive(Component)]
pub(super) struct Strip;

pub(super) fn spawn(hud: &mut ChildSpawnerCommands, physics: &Physics, scene: &Scene) {
    let corner = Node {
        position_type: PositionType::Absolute,
        left: px(EDGE),
        bottom: px(EDGE),
        align_items: AlignItems::FlexEnd,
        column_gap: px(10),
        ..default()
    };
    hud.spawn((Layer::Instruments, corner))
        .with_children(|corner| {
            dial(corner);
            let cells = Node {
                flex_direction: FlexDirection::Column,
                row_gap: px(8),
                padding: UiRect::axes(px(14), px(9)),
                border_radius: BorderRadius::all(px(CORNER)),
                ..default()
            };
            corner
                .spawn((cells, BackgroundColor(GROUND)))
                .with_children(|panel| {
                    if physics.flies() {
                        let wind = match scene {
                            Scene::Endless(world) => wind_from(physics, world),
                            Scene::Flat(_) => None,
                        };
                        compass(panel, wind.map(|from| from as f32));
                    }
                    for conditions in [false, true] {
                        panel.spawn((
                            Row {
                                conditions,
                                labels: Vec::new(),
                            },
                            Node {
                                // Until there is something in it.
                                display: Display::None,
                                column_gap: px(18),
                                ..default()
                            },
                        ));
                    }
                });
        });
    let corner = Node {
        right: px(EDGE),
        top: px(EDGE),
        ..panel()
    };
    hud.spawn((Layer::Instruments, corner, BackgroundColor(GROUND)))
        .with_children(|place| {
            place.spawn((Line::Place, Text::default(), plain(SMALL, TEXT)));
        });
}

fn dial(corner: &mut ChildSpawnerCommands) {
    // A rim of dark ground round the arc, which is white and would be lost over snow.
    let disc = Node {
        padding: UiRect::all(px(5)),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    corner
        .spawn((disc, BackgroundColor(GROUND)))
        .with_children(ring);
}

fn ring(disc: &mut ChildSpawnerCommands) {
    disc.spawn((
        Dial,
        Node {
            width: px(DIAL),
            height: px(DIAL),
            border: UiRect::all(px(RING)),
            border_radius: BorderRadius::MAX,
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        },
        arc(0.0),
    ))
    .with_children(|dial| {
        dial.spawn((Line::Speed, Text::default(), plain(44.0, TEXT)));
        dial.spawn((Text::new("km/h"), plain(13.0, DIM)));
        dial.spawn((
            Line::Engine,
            Text::default(),
            plain(13.0, TEXT),
            Node {
                position_type: PositionType::Absolute,
                bottom: px(0),
                ..default()
            },
        ));
    });
}

/// The arc of the dial, filled up to a share of it, from 0 to 1.
fn arc(full: f32) -> BorderGradient {
    let stop = |colour: Color, share: f32| AngularColorStop::new(colour, share * SWEEP);
    let stops = vec![
        stop(TEXT, 0.0),
        stop(TEXT, full.min(RED)),
        stop(TRACK, full.min(RED)),
        stop(TRACK, RED),
        stop(ACCENT, RED),
        stop(ACCENT, full.max(RED)),
        stop(LIMIT, full.max(RED)),
        stop(LIMIT, 1.0),
        stop(Color::NONE, 1.0),
        AngularColorStop::new(Color::NONE, TAU),
    ];
    // From the lower left, over the top, to the lower right.
    ConicGradient::new(UiPosition::CENTER, stops)
        .with_start(TAU - SWEEP / 2.0)
        .into()
}

/// Degrees along the strip, from its left end, at which a direction is drawn: once, or twice near
/// the north, where the strip begins and ends.
fn along(direction: f32) -> impl Iterator<Item = f32> {
    [-360.0, 0.0, 360.0]
        .map(|turn| direction + turn + SEEN / 2.0)
        .into_iter()
        .filter(|at| (0.0..=STRIP).contains(at))
}

fn compass(panel: &mut ChildSpawnerCommands, wind: Option<f32>) {
    let window = Node {
        width: percent(100),
        height: px(30),
        overflow: Overflow::clip(),
        ..default()
    };
    panel.spawn(window).with_children(|window| {
        window
            .spawn((
                Strip,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100.0 * STRIP / SEEN),
                    height: percent(100),
                    ..default()
                },
                UiTransform::default(),
            ))
            .with_children(|strip| {
                for step in 0..24 {
                    let direction = 15.0 * step as f32;
                    for at in along(direction) {
                        mark(strip, at, direction as i32);
                    }
                }
                for at in wind.into_iter().flat_map(along) {
                    // A drop that points down, in the colour of the air.
                    strip.spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: percent(100.0 * at / STRIP),
                            bottom: px(1),
                            width: px(9),
                            height: px(9),
                            margin: UiRect::left(px(-4.5)),
                            border_radius: BorderRadius {
                                bottom_right: px(0).into(),
                                ..BorderRadius::all(px(4.5))
                            },
                            ..default()
                        },
                        BackgroundColor(AIR),
                        UiTransform::from_rotation(Rot2::degrees(45.0)),
                    ));
                }
            });
        // Straight ahead.
        window.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(50),
                // Below the letters, not through them.
                bottom: px(0),
                width: px(3),
                height: px(13),
                margin: UiRect::left(px(-1.5)),
                ..default()
            },
            BackgroundColor(ACCENT),
        ));
    });
}

/// A tick of the compass, with a letter or a number over every other.
fn mark(strip: &mut ChildSpawnerCommands, at: f32, direction: i32) {
    const WIDTH: f32 = 40.0;
    let name = match direction {
        0 => "N".to_owned(),
        45 => "NE".to_owned(),
        90 => "E".to_owned(),
        135 => "SE".to_owned(),
        180 => "S".to_owned(),
        225 => "SW".to_owned(),
        270 => "W".to_owned(),
        315 => "NW".to_owned(),
        _ if direction % 30 == 0 => direction.to_string(),
        _ => String::new(),
    };
    let colour = if direction % 45 == 0 { TEXT } else { DIM };
    strip
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: percent(100.0 * at / STRIP),
            width: px(WIDTH),
            height: percent(100),
            margin: UiRect::left(px(-WIDTH / 2.0)),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            ..default()
        })
        .with_children(|mark| {
            mark.spawn((Text::new(name), plain(13.0, colour)));
            mark.spawn((
                Node {
                    width: px(1),
                    height: px(7),
                    ..default()
                },
                BackgroundColor(colour),
            ));
        });
}

/// How far to the left the strip is pushed to have a heading in the middle, as a share of its
/// width.
fn slide(heading: f64) -> UiTransform {
    UiTransform::from_xy(percent(-100.0 * heading as f32 / STRIP), px(0))
}

fn cells(row: &mut ChildSpawnerCommands, conditions: bool, cells: &[Cell]) {
    for (index, cell) in cells.iter().enumerate() {
        let size = if conditions { 15.0 } else { VALUE };
        row.spawn(Node {
            flex_direction: FlexDirection::Column,
            min_width: px(cell.room as f32 * size * LETTER),
            ..default()
        })
        .with_children(|node| {
            // As its mark on the compass.
            let colour = if cell.label == "wind" { AIR } else { DIM };
            node.spawn((Text::new(cell.label), plain(SMALL, colour)));
            node.spawn((
                Value { conditions, index },
                Text::new(&cell.value),
                plain(size, TEXT),
            ));
            if cell.bar.is_some() {
                let track = Node {
                    width: percent(100),
                    height: px(4),
                    ..default()
                };
                node.spawn((track, BackgroundColor(TRACK)))
                    .with_children(|track| {
                        track.spawn((
                            Bar(index),
                            Node {
                                height: percent(100),
                                ..default()
                            },
                            BackgroundColor(TEXT),
                        ));
                    });
            }
        });
    }
}

/// Copies the readings to the nodes.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn show(
    (physics, scene, hour): (Res<Physics>, Res<Scene>, Res<TimeOfDay>),
    mut lines: Query<(&Line, &mut Text), Without<Value>>,
    mut dials: Query<&mut BorderGradient, With<Dial>>,
    mut strips: Query<&mut UiTransform, With<Strip>>,
    mut rows: Query<(Entity, &mut Row, &mut Node), Without<Bar>>,
    mut values: Query<(&Value, &mut Text), Without<Line>>,
    mut bars: Query<(&Bar, &mut Node)>,
    mut commands: Commands,
) {
    let read = readings(&physics, &scene, hour.0);
    let write = |text: &mut Mut<Text>, wanted: &str| {
        if text.0 != wanted {
            wanted.clone_into(&mut text.0);
        }
    };
    for (line, mut text) in &mut lines {
        let wanted = match line {
            Line::Speed => &read.speed,
            Line::Engine => &read.engine,
            Line::Place => &read.place,
        };
        write(&mut text, wanted);
    }
    // In steps too small to see, so that an engine that hardly changes changes nothing.
    let full = (read.arc * 400.0).round() / 400.0;
    for mut dial in &mut dials {
        dial.set_if_neq(arc(full));
    }
    let nose = physics.state().rotation * DVec3::NEG_Z;
    for mut strip in &mut strips {
        strip.set_if_neq(slide(degrees(nose)));
    }
    for (entity, mut row, mut node) in &mut rows {
        let of = if row.conditions {
            &read.conditions
        } else {
            &read.cells
        };
        // An amphibious car has other instruments in the water.
        if !row.labels.iter().eq(of.iter().map(|cell| &cell.label)) {
            row.labels = of.iter().map(|cell| cell.label).collect();
            let conditions = row.conditions;
            node.display = if of.is_empty() {
                Display::None
            } else {
                Display::Flex
            };
            commands
                .entity(entity)
                .despawn_children()
                .with_children(|row| cells(row, conditions, of));
        }
    }
    for (value, mut text) in &mut values {
        let of = if value.conditions {
            &read.conditions
        } else {
            &read.cells
        };
        if let Some(cell) = of.get(value.index) {
            write(&mut text, &cell.value);
        }
    }
    for (bar, mut node) in &mut bars {
        let full = read.cells.get(bar.0).and_then(|cell| cell.bar);
        let width = percent((100.0 * full.unwrap_or(0.0)).round());
        if node.width != width {
            node.width = width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_has_every_direction_wherever_the_nose_points() {
        // What is seen when heading somewhere is half a view to each side of it.
        for heading in 0..360 {
            let left = heading as f32;
            let seen = left..=left + SEEN;
            for off in [-59.0_f32, 0.0, 59.0] {
                let direction = (heading as f32 + off).rem_euclid(360.0);
                let drawn = along(direction).filter(|at| seen.contains(at)).count();
                assert_eq!(drawn, 1, "{direction} seen from {heading}");
            }
        }
    }

    #[test]
    fn the_heading_is_in_the_middle_of_the_compass() {
        let Val::Percent(pushed) = slide(90.0).translation.x else {
            panic!("a share of the strip");
        };
        let east = along(90.0).next().unwrap();
        let middle = east + pushed / 100.0 * STRIP;
        assert!((middle - SEEN / 2.0).abs() < 1e-3, "{middle}");
    }

    #[test]
    fn the_arc_is_filled_in_order_whatever_its_share() {
        for full in [0.0, 0.5, RED, 0.95, 1.0] {
            let Gradient::Conic(gradient) = &arc(full).0[0] else {
                panic!("a conic gradient");
            };
            let angles: Vec<_> = gradient.stops.iter().filter_map(|s| s.angle).collect();
            assert!(angles.is_sorted(), "{full}: {angles:?}");
        }
    }
}
