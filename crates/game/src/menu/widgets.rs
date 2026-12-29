//! How the menu is drawn: a list of rows over the game, the chosen one with a coloured edge.

use bevy::{
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{
        Activate, Button, Slider, SliderPrecision, SliderRange, SliderStep, SliderValue,
        TrackClick, ValueChange,
    },
};

use super::Menu;
use super::draft::Row;
use crate::style::{ACCENT, DIM, TEXT};

const OFF: Color = Color::srgba(0.62, 0.68, 0.76, 0.35);
const WRONG: Color = Color::srgb(1.0, 0.5, 0.4);
const ROW: Color = Color::srgba(1.0, 1.0, 1.0, 0.06);
const TRACK: Color = Color::srgba(1.0, 1.0, 1.0, 0.14);

/// Height of the window, in logical pixels, that the sizes here and on the instruments are meant
/// for, and how far they follow another.
const DESIGNED_FOR: f32 = 720.0;
const SCALE: (f32, f32) = (0.75, 2.0);

/// What the chosen row does, for those that a name does not explain, or how to use the menu.
fn hint(chosen: Row) -> &'static str {
    match chosen {
        Row::Resume => "Goes on as before. Changes made here are dropped.",
        Row::Parameters => {
            "Goes on with a panel to change the numbers of the vehicle, with the mouse."
        }
        Row::Damage => "Whether the vehicle is dented and bent by what it hits.",
        Row::NewSession => "Starts over with the choices above.",
        _ => "Up and down choose, left and right change.",
    }
}

/// The menu, with a veil over the game.
#[derive(Component, Clone, Default)]
pub struct Screen;

/// A row, which can be chosen.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct Line(Row);

/// The name of a row.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct Name(Row);

/// The value of a row.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct Value(Row);

/// The bar of a row, and the filled part of it.
#[derive(Component, Clone, Copy, Default)]
pub(super) struct Bar(Row);
#[derive(Component, Clone, Copy, Default)]
pub(super) struct Fill(Row);

/// What is wrong with the choices, or how to use the menu.
#[derive(Component, Clone, Default)]
pub(super) struct Note;

pub fn screen() -> impl Scene {
    bsn! {
        Screen
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
        }
        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.3))
        GlobalZIndex(10)
        Children [
            Node {
                width: px(640),
                flex_direction: FlexDirection::Column,
                row_gap: px(5),
                padding: px(24),
                border_radius: px(14),
            }
            BackgroundColor(Color::srgba(0.07, 0.09, 0.12, 0.97))
            Children [
                @words("triphibian", 32.0, TEXT)
                -- @action(Row::Resume, "Resume")
                -- @action(Row::Parameters, "Parameters")
                -- @choice(Row::Vehicle, "Vehicle")
                -- @choice(Row::Damage, "Damage")
                -- @choice(Row::World, "World")
                -- @choice(Row::Seed, "Seed")
                -- @choice(Row::Place, "Start at")
                -- @choice(Row::Height, "Height")
                -- @amount(Row::Hour, "Time of day")
                -- @amount(Row::Wind, "Wind")
                -- @amount(Row::Waves, "Waves")
                -- @action(Row::NewSession, "New session")
                -- @action(Row::Quit, "Quit")
                --
                Note
                @words("", 14.0, DIM)
                Node { margin: UiRect { top: px(6) }, max_width: px(592) }
            ]
        ]
    }
}

fn words(text: &'static str, size: f32, colour: Color) -> impl Scene {
    bsn! { Text(text) TextFont { font_size: FontSize::Px(size) } TextColor(colour) }
}

/// What every row shares.
fn line(row: Row) -> impl Scene {
    bsn! {
        Line(row)
        Node {
            height: px(36),
            padding: UiRect::horizontal(px(14)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::SpaceBetween,
            border: px(2),
            border_radius: px(8),
        }
        BackgroundColor(ROW)
        BorderColor::all(Color::NONE)
        Hovered
    }
}

fn name(row: Row, text: &'static str) -> impl Scene {
    bsn! { Name(row) @words(text, 18.0, DIM) }
}

/// Room for a number, and for a name or a place.
const NARROW: f32 = 110.0;
const WIDE: f32 = 330.0;

fn value(row: Row, width: f32) -> impl Scene {
    bsn! {
        Node { min_width: px(width), justify_content: JustifyContent::Center }
        Children [
            Value(row) @words("", 18.0, TEXT) TextLayout { linebreak: LineBreak::NoWrap }
        ]
    }
}

/// A button to step a row back or forth.
fn arrow(row: Row, text: &'static str, by: i32) -> impl Scene {
    bsn! {
        Button
        Node { padding: UiRect::axes(px(12), px(4)) }
        on(move |_: On<Activate>, mut menu: ResMut<Menu>| menu.ask(row, by))
        Children [ @words(text, 18.0, DIM) ]
    }
}

/// A row to do something.
fn action(row: Row, text: &'static str) -> impl Scene {
    bsn! {
        @line(row)
        Button
        Node { justify_content: JustifyContent::Center }
        on(move |_: On<Activate>, mut menu: ResMut<Menu>| menu.ask(row, 1))
        Children [ @words(text, 18.0, TEXT) ]
    }
}

/// A row to step through a list.
fn choice(row: Row, text: &'static str) -> impl Scene {
    bsn! {
        @line(row)
        Children [
            @name(row, text)
            --
            Node { align_items: AlignItems::Center }
            Children [ @arrow(row, "<", -1) -- @value(row, WIDE) -- @arrow(row, ">", 1) ]
        ]
    }
}

/// A row for a number, with a bar to drag.
fn amount(row: Row, text: &'static str) -> impl Scene {
    let (most, step) = row.scale().unwrap_or((1.0, 1.0));
    bsn! {
        @line(row)
        Children [
            @name(row, text)
            --
            Node { height: percent(100), align_items: AlignItems::Center, column_gap: px(8) }
            Children [
                Bar(row)
                Slider { track_click: TrackClick::Snap }
                SliderValue(0.0)
                SliderRange::new(0.0, most)
                SliderStep(step)
                SliderPrecision(2)
                // As high as the row, to be easy to take hold of.
                Node { width: px(170), height: percent(100), align_items: AlignItems::Center }
                on(move |change: On<ValueChange<f32>>, mut menu: ResMut<Menu>| {
                    menu.slide(row, change.value);
                })
                Children [
                    Node { width: percent(100), height: px(12), border_radius: px(6) }
                    BackgroundColor(TRACK)
                    Children [
                        Fill(row)
                        Node { height: percent(100), border_radius: px(6) }
                        BackgroundColor(ACCENT)
                    ]
                ]
                --
                Node { align_items: AlignItems::Center }
                Children [ @arrow(row, "<", -1) -- @value(row, NARROW) -- @arrow(row, ">", 1) ]
            ]
        ]
    }
}

/// The mouse chooses the row it comes over.
pub(super) fn point(mut menu: ResMut<Menu>, lines: Query<(&Line, &Hovered), Changed<Hovered>>) {
    for (line, hovered) in &lines {
        if hovered.0 {
            menu.point(line.0);
        }
    }
}

/// Brings what is drawn up to date with the choices.
#[allow(clippy::type_complexity)]
pub(super) fn show(
    menu: Res<Menu>,
    mut lines: Query<(&Line, &mut BorderColor)>,
    mut texts: Query<
        (
            &mut Text,
            &mut TextColor,
            Option<&Name>,
            Option<&Value>,
            Has<Note>,
        ),
        Or<(With<Name>, With<Value>, With<Note>)>,
    >,
    bars: Query<(Entity, &Bar, &SliderValue)>,
    mut fills: Query<(&Fill, &mut Node)>,
    mut commands: Commands,
) {
    let Some(draft) = menu.draft() else {
        return;
    };
    for (line, mut border) in &mut lines {
        border.set_if_neq(BorderColor::all(if line.0 == menu.chosen() {
            ACCENT
        } else {
            Color::NONE
        }));
    }
    for (mut text, mut colour, name, value, note) in &mut texts {
        let on = |row, on| if draft.counts(row) { on } else { OFF };
        let (written, wanted) = match (name, value) {
            (Some(name), _) => (None, on(name.0, DIM)),
            (_, Some(value)) => (Some(draft.text(value.0)), on(value.0, TEXT)),
            _ if note => match menu.wrong() {
                Some(wrong) => (Some(wrong.to_owned()), WRONG),
                None => (Some(hint(menu.chosen()).to_owned()), DIM),
            },
            _ => continue,
        };
        if let Some(written) = written
            && text.0 != written
        {
            text.0 = written;
        }
        colour.set_if_neq(TextColor(wanted));
    }
    for (entity, bar, value) in &bars {
        let amount = draft.amount(bar.0);
        if value.0 != amount {
            commands.entity(entity).insert(SliderValue(amount));
        }
    }
    for (fill, mut node) in &mut fills {
        let share = fill
            .0
            .scale()
            .map_or(0.0, |(most, _)| draft.amount(fill.0) / most);
        let width = percent(100.0 * share.clamp(0.0, 1.0));
        if node.width != width {
            node.width = width;
        }
    }
}

/// How large to draw for a window of this height.
fn scale_for(height: f32) -> f32 {
    (height / DESIGNED_FOR).clamp(SCALE.0, SCALE.1)
}

/// Everything on the screen grows with the window.
pub(super) fn scale(windows: Query<&Window, Changed<Window>>, mut scale: ResMut<UiScale>) {
    for window in &windows {
        let wanted = scale_for(window.height());
        if scale.0 != wanted {
            scale.0 = wanted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_grows_with_the_window_within_reason() {
        assert_eq!(scale_for(720.0), 1.0);
        assert_eq!(scale_for(1080.0), 1.5);
        assert_eq!(scale_for(200.0), 0.75);
        assert_eq!(scale_for(4320.0), 2.0);
    }
}
