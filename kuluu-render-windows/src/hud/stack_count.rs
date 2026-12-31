//! The count control of a shop list and of the bazaar price: one number from
//! a floor to a maximum.
//!
//! The reference draws `All < n /max > 1` with a plus arrow above the number
//! and a minus arrow below it. Up and Down step the number by one. Left takes
//! the maximum, which the word All marks. Right returns to the floor, which
//! the digit at the right end marks (docs/shop-transaction-observations.json).
//! The bazaar price draws the same control over 0 to 99,999,999 gil, as
//! `All < n G > 0` with `/99,999,999 G` on the line below
//! (docs/bazaar-observations.md). The price control steps one digit at a time:
//! a digit cursor starts on the ones digit, Left and Right move it, and Up and
//! Down add or subtract that digit's place value.

use bevy::prelude::*;
use bevy::text::{FontSize, LetterSpacing};

use crate::hud::bazaar_view::group_digits;
use crate::hud::item_ui::{text_font, theme};
use crate::hud::pixel_shape::{self, Span};
use crate::hud::style::{self, space, text_size};
use crate::hud::typography::MenuLabelFace;

/// The parts of a count or gil control that take the pointer. Each one does what its key does
/// (docs/charts/input-window-pointer.md#count-windows).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
#[require(bevy::picking::hover::Hovered)]
pub enum CountButton {
    /// The number, which accepts the count.
    Number,
    More,
    Fewer,
    /// The arrow and the word at the left of the number.
    Left,
    /// The arrow and the number at the right of it.
    Right,
}

/// The input held on a count window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountHold {
    Up,
    Down,
    /// The left mouse button, whose steps come from the arrow under the pointer.
    Button,
}

/// How long one input was held, and whether its step grew
/// (docs/charts/input-window-pointer.md#count-windows).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HeldStep {
    hold: Option<CountHold>,
    ticks: u32,
    grown: bool,
}

impl HeldStep {
    /// 1/60 s ticks of one held input before its step grows.
    const GROW_TICKS: u32 = 60;
    const GROWN: u32 = 10;

    fn step(self) -> u32 {
        if self.grown {
            Self::GROWN
        } else {
            1
        }
    }

    /// Counts a frame of `ticks` with `hold`. True on the frame the step grows.
    fn advance(&mut self, hold: Option<CountHold>, ticks: u32) -> bool {
        if hold.is_none() || hold != self.hold {
            *self = Self {
                hold,
                ..Self::default()
            };
            return false;
        }
        self.ticks = self.ticks.saturating_add(ticks);
        let grows = !self.grown && self.ticks > Self::GROW_TICKS;
        self.grown |= grows;
        grows
    }
}

/// The count a player sets before a purchase or a sale of a stack, or the
/// unit price of a bazaar item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackCount {
    pub value: u32,
    pub max: u32,
    /// The lowest value: 1 for a count, 0 for a price.
    pub min: u32,
    /// Whether the number is gil, which the control writes after it.
    pub gil: bool,
    /// Whether the keys work on one decimal place at a time (the price) and
    /// not on the whole number (a count).
    pub digitwise: bool,
    /// The decimal place the digit keys work on; 0 is the ones digit.
    pub cursor: u32,
    /// The input held on a count. A price does not use it.
    pub held: HeldStep,
}

/// Decimal places a number of at most `max` can have.
fn places(max: u32) -> u32 {
    max.checked_ilog10().map_or(1, |log| log + 1)
}

impl StackCount {
    /// A count that starts at 1. A maximum below 1 becomes 1.
    pub fn new(max: u32) -> Self {
        Self {
            value: 1,
            max: max.max(1),
            min: 1,
            gil: false,
            digitwise: false,
            cursor: 0,
            held: HeldStep::default(),
        }
    }

    /// A gil price from 0 to `max` that starts at `value`.
    pub fn price(value: u32, max: u32) -> Self {
        Self {
            value: value.min(max),
            max,
            min: 0,
            gil: true,
            digitwise: true,
            cursor: 0,
            held: HeldStep::default(),
        }
    }

    /// The amount one Up or Down adds or takes away.
    fn step(&self) -> u32 {
        if self.digitwise {
            10u32.saturating_pow(self.cursor)
        } else {
            self.held.step()
        }
    }

    /// Counts a frame of `ticks` with `hold`. When the step of a count grows to 10, the value
    /// drops to a multiple of 10 and a held Up adds 10. True when the value changed.
    pub fn hold(&mut self, hold: Option<CountHold>, ticks: u32) -> bool {
        if self.digitwise || !self.held.advance(hold, ticks) {
            return false;
        }
        let before = self.value;
        let step = self.step();
        self.value -= self.value % step;
        if hold == Some(CountHold::Up) {
            self.value = self.value.saturating_add(step);
        }
        self.value = self.value.min(self.max).max(self.min);
        self.value != before
    }

    pub fn up(&mut self) {
        self.value = self.value.saturating_add(self.step()).min(self.max);
    }

    /// A count stops at its floor. A price ignores a step that would take it
    /// below the floor, as the reference does.
    pub fn down(&mut self) {
        let step = self.step();
        if self.digitwise {
            if self.value >= self.min.saturating_add(step) {
                self.value -= step;
            }
        } else {
            self.value = self.value.saturating_sub(step).max(self.min);
        }
    }

    /// Left: a count takes the maximum. A price moves its digit cursor one
    /// place up, and takes the maximum from the highest place.
    pub fn left(&mut self) {
        if self.digitwise && self.cursor + 1 < places(self.max) {
            self.cursor += 1;
        } else {
            self.all();
        }
    }

    /// Right: a count returns to its floor. A price moves its digit cursor one
    /// place down, and returns to the floor from the ones digit.
    pub fn right(&mut self) {
        if self.digitwise && self.cursor > 0 {
            self.cursor -= 1;
        } else {
            self.floor();
        }
    }

    /// The price's digits with commas and zeros up to the cursor place, as the
    /// digits before the cursor digit, the cursor digit, and the digits after.
    pub fn digit_parts(&self) -> (String, String, String) {
        let width = (places(self.value) as usize).max(self.cursor as usize + 1);
        let digits = format!("{:0width$}", self.value);
        let split = width - 1 - self.cursor as usize;
        let (mut head, mut cursor, mut tail) = (String::new(), String::new(), String::new());
        for (index, digit) in digits.chars().enumerate() {
            let target = match index.cmp(&split) {
                std::cmp::Ordering::Less => &mut head,
                std::cmp::Ordering::Equal => &mut cursor,
                std::cmp::Ordering::Greater => &mut tail,
            };
            target.push(digit);
            let from_right = width - 1 - index;
            if from_right > 0 && from_right.is_multiple_of(3) {
                target.push(',');
            }
        }
        (head, cursor, tail)
    }

    pub fn all(&mut self) {
        self.value = self.max;
    }

    /// Return to the lowest value.
    pub fn floor(&mut self) {
        self.value = self.min;
    }
}

/// One text node of the drawn control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackCountPart {
    All,
    Value,
    /// The digit under a price's cursor, tinted.
    Cursor,
    /// The digits after the cursor digit.
    Tail,
    /// The "G" after a price's value field.
    Unit,
    Max,
    One,
}

const ARROW: Color = Color::srgb(0.93, 0.42, 0.55);
/// Orange of the price control's cursor digit, sampled from the reference
/// frame (docs/bazaar-observations.md).
const CURSOR_DIGIT: Color = Color::srgb_u8(231, 160, 114);
const VALUE_BG: Color = theme::FIELD_ACTIVE_BG;
/// The side arrows' width and row count, and the up and down arrows' width and row count.
/// The reference draws them about 9.4 by 10.25 and 10.6 by 9.75 at 1280x720.
const SIDE_ARROW: (f32, u8) = (9.5, 11);
const STEP_ARROW: (f32, u8) = (11.0, 10);
/// Width and height of the plus and minus marks right of the step arrows.
const PLUS_SIZE: (f32, f32) = (6.0, 8.0);
const MINUS_SIZE: (f32, f32) = (6.0, 2.5);
/// Thickness of the plus mark's bars.
const PLUS_BAR: f32 = 2.0;
/// Width of the price value field: three quarters of a panel-width unit,
/// 84 pt at scale 1 (docs/bazaar-observations.md).
const PRICE_FIELD_WIDTH: f32 = space::PANEL_WIDTH.pt() * 0.75;
/// Width of the count value field. It holds three digits, so it does not move
/// with the value, and the row still fits the box over Current Gil.
const COUNT_FIELD_WIDTH: f32 = space::MARGIN.pt() * 1.5;
/// Height of the count value field.
const COUNT_FIELD_HEIGHT: f32 = space::MARGIN.pt();

fn spawn_side_arrow(parent: &mut ChildSpawnerCommands, points_left: bool) {
    let (width, rows) = SIDE_ARROW;
    let button = if points_left {
        CountButton::Left
    } else {
        CountButton::Right
    };
    parent
        .spawn((button, Node::default()))
        .with_children(|arrow| {
            pixel_shape::spawn_shape(
                arrow,
                width,
                f32::from(rows),
                &pixel_shape::side_triangle(width, rows, points_left),
                ARROW,
            );
        });
}

/// The up or down arrow with its plus or minus mark. The mark hangs off the arrow's right
/// side, so the arrow stays centred on the number.
fn spawn_step_arrow(parent: &mut ChildSpawnerCommands, up: bool) {
    let button = if up {
        CountButton::More
    } else {
        CountButton::Fewer
    };
    let (width, rows) = STEP_ARROW;
    let height = f32::from(rows);
    let ((mark_width, mark_height), mark_top, spans): (_, _, Vec<Span>) = if up {
        let (w, h) = PLUS_SIZE;
        let bars = vec![
            [(w - PLUS_BAR) / 2.0, 0.0, PLUS_BAR, h],
            [0.0, (h - PLUS_BAR) / 2.0, w, PLUS_BAR],
        ];
        (PLUS_SIZE, -space::GUTTER.pt(), bars)
    } else {
        let (w, h) = MINUS_SIZE;
        (MINUS_SIZE, height - h, vec![[0.0, 0.0, w, h]])
    };
    parent
        .spawn((
            button,
            Node {
                width: style::pt(width),
                height: style::pt(height),
                flex_shrink: 0.0,
                ..default()
            },
        ))
        .with_children(|arrow| {
            pixel_shape::spawn_shape(
                arrow,
                width,
                height,
                &pixel_shape::apex_triangle(width, rows, up),
                ARROW,
            );
            arrow
                .spawn(Node {
                    position_type: PositionType::Absolute,
                    left: style::pt(width),
                    top: style::pt(mark_top),
                    ..default()
                })
                .with_children(|mark| {
                    pixel_shape::spawn_shape(mark, mark_width, mark_height, &spans, theme::TEXT);
                });
        });
}

/// Spawn the control as flex children of `parent`. The plus and minus arrows
/// share a column with the number, so they stay over and under it at any
/// scale. Each text node is empty until [`part_style`] fills it. The arrows are
/// drawn shapes, so the owner hides its box while there is no count.
pub fn spawn<M: Component>(parent: &mut ChildSpawnerCommands, mark: impl Fn(StackCountPart) -> M) {
    spawn_with(parent, mark, false);
}

/// Spawn the control with the maximum on its own line under the number, as
/// the bazaar price draws `/99,999,999 G`.
pub fn spawn_cap_below<M: Component>(
    parent: &mut ChildSpawnerCommands,
    mark: impl Fn(StackCountPart) -> M,
) {
    spawn_with(parent, mark, true);
}

fn spawn_with<M: Component>(
    parent: &mut ChildSpawnerCommands,
    mark: impl Fn(StackCountPart) -> M,
    cap_below: bool,
) {
    let text = |part: StackCountPart, size: FontSize| {
        (
            mark(part),
            Text::new(""),
            text_font(size),
            TextColor(theme::TEXT),
            BackgroundColor(Color::NONE),
        )
    };
    // The captions of both controls: the reference draws them in the slanted menu face.
    let caption = |part: StackCountPart, size: style::Length, tracking: f32| {
        (
            text(part, size.into()),
            MenuLabelFace,
            LetterSpacing::Px(tracking),
        )
    };
    let value_column = |row: &mut ChildSpawnerCommands, cap_below: bool| {
        row.spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: space::GUTTER.val(),
            ..default()
        })
        .with_children(|column| {
            spawn_step_arrow(column, true);
            column
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|number| {
                    let (width, height) = if cap_below {
                        (PRICE_FIELD_WIDTH, Val::Auto)
                    } else {
                        (COUNT_FIELD_WIDTH, style::pt(COUNT_FIELD_HEIGHT))
                    };
                    number
                        .spawn((
                            CountButton::Number,
                            Node {
                                width: style::pt(width),
                                min_height: height,
                                flex_shrink: 0.0,
                                flex_direction: FlexDirection::Row,
                                align_items: AlignItems::Center,
                                justify_content: JustifyContent::FlexEnd,
                                padding: UiRect::right(space::GUTTER.val()),
                                ..default()
                            },
                            BackgroundColor(VALUE_BG),
                        ))
                        .with_children(|field| {
                            for part in [
                                StackCountPart::Value,
                                StackCountPart::Cursor,
                                StackCountPart::Tail,
                            ] {
                                field.spawn(caption(part, text_size::TITLE, 0.0));
                            }
                        });
                    if cap_below {
                        number.spawn((
                            caption(StackCountPart::Unit, text_size::TITLE, 0.0),
                            Node {
                                margin: UiRect::left(space::GUTTER.val()),
                                ..default()
                            },
                        ));
                    }
                });
            spawn_step_arrow(column, false);
        });
    };
    if cap_below {
        // The group starts at the left of its box. The maximum stands under
        // the right arrow, level with the minus arrow.
        parent
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::FlexStart,
                column_gap: space::GUTTER.times(3.0).val(),
                ..default()
            })
            .with_children(|row| {
                row.spawn(Node {
                    align_self: AlignSelf::Center,
                    ..default()
                })
                .with_children(|label| {
                    label.spawn((
                        CountButton::Left,
                        caption(
                            StackCountPart::All,
                            text_size::RULE_TITLE,
                            text_size::RULE_TITLE_TRACKING_PX,
                        ),
                    ));
                });
                row.spawn(Node {
                    align_self: AlignSelf::Center,
                    ..default()
                })
                .with_children(|arrow| spawn_side_arrow(arrow, true));
                value_column(row, true);
                row.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: space::GUTTER.val(),
                    ..default()
                })
                .with_children(|right| {
                    // An unseen arrow's height puts the right arrow level with the number.
                    right.spawn(Node {
                        height: style::pt(f32::from(STEP_ARROW.1)),
                        ..default()
                    });
                    right
                        .spawn(Node {
                            flex_direction: FlexDirection::Row,
                            align_items: AlignItems::Center,
                            column_gap: space::GUTTER.times(3.0).val(),
                            min_height: style::pt(COUNT_FIELD_HEIGHT),
                            ..default()
                        })
                        .with_children(|line| {
                            spawn_side_arrow(line, false);
                            line.spawn((
                                CountButton::Right,
                                caption(StackCountPart::One, text_size::TITLE, 0.0),
                            ));
                        });
                    right.spawn(caption(StackCountPart::Max, text_size::TITLE, 0.0));
                });
            });
        return;
    }
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            ..default()
        })
        .with_children(|lines| {
            lines
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    column_gap: space::GUTTER.times(1.25).val(),
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((
                        CountButton::Left,
                        caption(
                            StackCountPart::All,
                            text_size::RULE_TITLE,
                            text_size::RULE_TITLE_TRACKING_PX,
                        ),
                    ));
                    spawn_side_arrow(row, true);
                    value_column(row, false);
                    row.spawn(caption(StackCountPart::Max, text_size::TITLE, 0.0));
                    spawn_side_arrow(row, false);
                    row.spawn((
                        CountButton::Right,
                        caption(StackCountPart::One, text_size::TITLE, 0.0),
                    ));
                });
        });
}

/// Text, tint and background of one text node. Without a count every one is empty.
pub fn part_style(count: Option<&StackCount>, part: StackCountPart) -> (String, Color, Color) {
    let Some(count) = count else {
        return (String::new(), theme::TEXT, Color::NONE);
    };
    match part {
        StackCountPart::All => ("All".into(), theme::TEXT, Color::NONE),
        StackCountPart::Value if count.digitwise => {
            (count.digit_parts().0, Color::WHITE, Color::NONE)
        }
        StackCountPart::Cursor if count.digitwise => {
            (count.digit_parts().1, CURSOR_DIGIT, Color::NONE)
        }
        StackCountPart::Tail if count.digitwise => {
            (count.digit_parts().2, Color::WHITE, Color::NONE)
        }
        StackCountPart::Unit if count.gil => ("G".into(), Color::WHITE, Color::NONE),
        StackCountPart::Cursor | StackCountPart::Tail | StackCountPart::Unit => {
            (String::new(), Color::WHITE, Color::NONE)
        }
        StackCountPart::Value if count.gil => (
            format!("{} G", group_digits(count.value)),
            Color::WHITE,
            Color::NONE,
        ),
        StackCountPart::Value => (count.value.to_string(), Color::WHITE, Color::NONE),
        StackCountPart::Max if count.gil => (
            format!("/{} G", group_digits(count.max)),
            theme::TEXT,
            Color::NONE,
        ),
        // The reference leaves room between the slash and the maximum.
        StackCountPart::Max => (format!("/ {}", count.max), theme::TEXT, Color::NONE),
        StackCountPart::One => (count.min.to_string(), theme::TEXT, Color::NONE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::style::text_size;
    use crate::hud::typography::MenuLabelFace;

    fn held(value: u32, max: u32, hold: CountHold) -> StackCount {
        let mut count = StackCount {
            value,
            ..StackCount::new(max)
        };
        assert!(!count.hold(Some(hold), 2), "the press starts the clock");
        assert!(!count.hold(Some(hold), 60));
        count.hold(Some(hold), 1);
        count
    }

    #[test]
    fn a_step_held_for_more_than_a_second_grows_to_ten_once() {
        let mut count = held(17, 99, CountHold::Up);
        assert_eq!(count.value, 20);
        assert!(!count.hold(Some(CountHold::Up), 600), "it grows once");
        count.up();
        assert_eq!(count.value, 30);
        count.value = 95;
        count.up();
        assert_eq!(count.value, 99, "the maximum still stops it");

        let mut count = held(17, 99, CountHold::Button);
        assert_eq!(count.value, 10, "a held button only drops the ones");
        count.down();
        assert_eq!(count.value, 1);
        assert_eq!(held(7, 99, CountHold::Down).value, 1);
    }

    #[test]
    fn a_release_or_another_direction_sets_the_step_back() {
        for next in [None, Some(CountHold::Down)] {
            let mut count = held(17, 99, CountHold::Up);
            assert!(!count.hold(next, 60));
            count.up();
            assert_eq!(count.value, 21);
        }
    }

    #[test]
    fn a_gil_price_keeps_its_digit_step() {
        let mut price = StackCount::price(17, 99);
        price.hold(Some(CountHold::Up), 2);
        assert!(!price.hold(Some(CountHold::Up), 90));
        price.up();
        assert_eq!(price.value, 18);
    }

    #[test]
    fn the_four_keys_set_one_number_inside_its_range() {
        let mut count = StackCount::new(12);
        count.down();
        assert_eq!(count.value, 1, "Down stops at 1");
        count.up();
        count.up();
        assert_eq!(count.value, 3);
        count.down();
        assert_eq!(count.value, 2);
        count.all();
        assert_eq!(count.value, 12);
        count.up();
        assert_eq!(count.value, 12, "Up stops at the maximum");
        count.floor();
        assert_eq!(count.value, 1);
    }

    #[test]
    fn a_price_runs_from_zero_and_reads_in_gil() {
        let mut price = StackCount::price(0, 99_999_999);
        price.down();
        assert_eq!(price.value, 0, "Down stops at 0");
        price.up();
        price.up();
        price.up();
        assert_eq!(price.value, 3);
        let drawn: String = [
            StackCountPart::Value,
            StackCountPart::Cursor,
            StackCountPart::Tail,
            StackCountPart::Unit,
        ]
        .into_iter()
        .map(|part| part_style(Some(&price), part).0)
        .collect();
        assert_eq!(drawn, "3G");
        let (_, cursor, _) = part_style(Some(&price), StackCountPart::Cursor);
        assert_eq!(cursor, CURSOR_DIGIT, "the cursor digit is orange");
        let (_, _, bg) = part_style(Some(&price), StackCountPart::Value);
        assert_eq!(bg, Color::NONE, "the value field carries the background");
        assert_eq!(
            part_style(Some(&price), StackCountPart::Max).0,
            "/99,999,999 G"
        );
        assert_eq!(part_style(Some(&price), StackCountPart::One).0, "0");
        price.all();
        assert_eq!(price.value, 99_999_999);
        price.floor();
        assert_eq!(price.value, 0);
        assert_eq!(StackCount::price(120_000_000, 99_999_999).value, 99_999_999);
    }

    #[test]
    fn a_price_steps_the_digit_under_its_cursor() {
        let mut price = StackCount::price(0, 99_999_999);
        for _ in 0..5 {
            price.up();
        }
        price.left();
        assert_eq!(price.cursor, 1);
        price.down();
        assert_eq!(price.value, 5, "a step below zero changes nothing");
        price.up();
        price.up();
        assert_eq!(price.value, 25);
        assert_eq!(price.digit_parts(), (String::new(), "2".into(), "5".into()));
    }

    #[test]
    fn left_past_the_highest_digit_takes_the_maximum_and_right_past_ones_returns_to_zero() {
        let mut price = StackCount::price(0, 99_999_999);
        for _ in 0..7 {
            price.left();
        }
        assert_eq!(price.cursor, 7);
        assert_eq!(
            price.digit_parts(),
            (String::new(), "0".into(), "0,000,000".into())
        );
        price.left();
        assert_eq!((price.value, price.cursor), (99_999_999, 7));
        price.up();
        assert_eq!(price.value, 99_999_999, "Up stops at the maximum");
        for _ in 0..7 {
            price.right();
        }
        assert_eq!((price.cursor, price.value), (0, 99_999_999));
        price.right();
        assert_eq!((price.cursor, price.value), (0, 0));
        price.right();
        assert_eq!(price.value, 0);
    }

    #[test]
    fn a_count_keeps_its_whole_number_keys() {
        let mut count = StackCount::new(12);
        count.left();
        assert_eq!(count.value, 12);
        count.right();
        assert_eq!(count.value, 1);
        count.up();
        assert_eq!((count.value, count.cursor), (2, 0));
        assert!(part_style(Some(&count), StackCountPart::Cursor)
            .0
            .is_empty());
    }

    /// Sizes are the reference triangles and marks at 1280x720, each within 0.9 to 1.1: side arrows
    /// 9.4 by 10.25, up and down 10.6 by 9.75, plus 5.6 by 7.9, minus 6 by 2.5.
    #[test]
    fn the_arrows_and_step_marks_are_drawn_shapes_at_the_reference_sizes() {
        use bevy::ecs::system::RunSystemOnce;
        use std::collections::BTreeSet;
        #[derive(Component)]
        struct Part;

        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(|parent| spawn(parent, |_| Part));
            })
            .unwrap();
        let spans: Vec<(Entity, Color)> = world
            .query::<(&ChildOf, &BackgroundColor)>()
            .iter(&world)
            .map(|(child, fill)| (child.parent(), fill.0))
            .collect();
        let shapes = |color: Color| {
            let owners: BTreeSet<Entity> = spans
                .iter()
                .filter(|(_, fill)| *fill == color)
                .map(|(owner, _)| *owner)
                .collect();
            owners
                .into_iter()
                .map(|owner| {
                    let node = world.get::<Node>(owner).unwrap();
                    (node.width, node.height)
                })
                .collect::<Vec<_>>()
        };
        let arrows = shapes(ARROW);
        assert_eq!(arrows.len(), 4);
        for size in [(9.5, 11.0), (11.0, 10.0)] {
            let size = (style::pt(size.0), style::pt(size.1));
            assert_eq!(arrows.iter().filter(|&&arrow| arrow == size).count(), 2);
        }
        let marks = shapes(theme::TEXT);
        assert_eq!(marks.len(), 2);
        for size in [(6.0, 8.0), (6.0, 2.5)] {
            assert!(marks.contains(&(style::pt(size.0), style::pt(size.1))));
        }
    }

    #[test]
    fn the_count_captions_take_the_slanted_menu_face() {
        use bevy::ecs::system::RunSystemOnce;
        #[derive(Component)]
        struct Part(StackCountPart);

        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(|parent| spawn(parent, Part));
            })
            .unwrap();
        let drawn: Vec<(StackCountPart, bool, FontSize)> = world
            .query::<(&Part, Has<MenuLabelFace>, &TextFont)>()
            .iter(&world)
            .map(|(part, menu, font)| (part.0, menu, font.font_size))
            .collect();
        let of = |want: StackCountPart| {
            let (_, menu, size) = drawn.iter().find(|(part, ..)| *part == want).unwrap();
            (*menu, *size)
        };
        assert_eq!(
            of(StackCountPart::All),
            (true, text_size::RULE_TITLE.into())
        );
        for part in [
            StackCountPart::Value,
            StackCountPart::Max,
            StackCountPart::One,
        ] {
            assert_eq!(of(part), (true, text_size::TITLE.into()), "{part:?}");
        }
    }

    #[test]
    fn the_price_control_takes_the_same_caption_face() {
        use bevy::ecs::system::RunSystemOnce;
        #[derive(Component)]
        struct Part;

        let mut world = World::new();
        world
            .run_system_once(|mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(|parent| spawn_cap_below(parent, |_| Part));
            })
            .unwrap();
        let faces: Vec<bool> = world
            .query_filtered::<Has<MenuLabelFace>, With<Part>>()
            .iter(&world)
            .collect();
        assert!(!faces.is_empty() && faces.iter().all(|menu| *menu));
    }

    #[test]
    fn the_drawn_row_reads_as_the_reference_control() {
        let mut count = StackCount::new(12);
        count.up();
        let row: String = [
            StackCountPart::All,
            StackCountPart::Value,
            StackCountPart::Max,
            StackCountPart::One,
        ]
        .into_iter()
        .map(|part| part_style(Some(&count), part).0)
        .collect();
        assert_eq!(row, "All2/ 121");
        assert!(part_style(None, StackCountPart::Value).0.is_empty());
    }

    /// Bevy's text measuring and UI layout on a 1280 by 720 target without a window, with the
    /// fallback face that every text of the client has.
    fn measured_app() -> App {
        use bevy::app::{HierarchyPropagatePlugin, PropagateSet, TaskPoolPlugin};
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
        use bevy::ui::ui_surface::UiSurface;
        use bevy::ui::update::propagate_ui_target_cameras;
        use bevy::ui::{
            sync_font_size_to_em_size, ui_layout_system, ComputedUiRenderTargetInfo,
            ComputedUiTargetCamera, UiSystems,
        };

        let mut app = App::new();
        app.add_plugins((
            TaskPoolPlugin::default(),
            HierarchyPropagatePlugin::<ComputedUiTargetCamera>::new(PostUpdate),
            HierarchyPropagatePlugin::<ComputedUiRenderTargetInfo>::new(PostUpdate),
            kuluu_render_ui::japanese_font::JapaneseFallbackPlugin::default(),
        ))
        .insert_resource(UiScale(1.0))
        .insert_resource(bevy::text::RemSize(style::ROOT_SIZE))
        .init_resource::<UiSurface>()
        .init_resource::<Assets<Font>>()
        .init_resource::<bevy::text::TextPipeline>()
        .init_resource::<bevy::text::FontCx>()
        .init_resource::<bevy::text::LayoutCx>()
        .init_resource::<bevy::text::ScaleCx>()
        .add_systems(
            PostUpdate,
            (
                ApplyDeferred,
                propagate_ui_target_cameras,
                sync_font_size_to_em_size,
                bevy::text::load_font_assets_into_font_collection,
            )
                .chain()
                .before(UiSystems::Content),
        )
        .add_systems(
            PostUpdate,
            (
                bevy::text::detect_text_needs_rerender,
                bevy::ui::widget::measure_text_system,
            )
                .chain()
                .in_set(UiSystems::Content),
        )
        .add_systems(PostUpdate, ui_layout_system.in_set(UiSystems::Layout))
        .configure_sets(PostUpdate, UiSystems::Content.before(UiSystems::Layout))
        .configure_sets(
            PostUpdate,
            (
                PropagateSet::<ComputedUiTargetCamera>::default(),
                PropagateSet::<ComputedUiRenderTargetInfo>::default(),
            )
                .after(propagate_ui_target_cameras)
                .before(UiSystems::Content),
        );
        let size = UVec2::new(1280, 720);
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: size,
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                viewport: Some(Viewport {
                    physical_size: size,
                    ..default()
                }),
                ..default()
            },
        ));
        app
    }

    /// The left and right edges of a laid-out node.
    fn edges(app: &App, node: Entity) -> (f32, f32) {
        let width = app.world().get::<ComputedNode>(node).unwrap().size().x;
        let centre = app
            .world()
            .get::<bevy::ui::UiGlobalTransform>(node)
            .unwrap()
            .translation
            .x;
        (centre - width / 2.0, centre + width / 2.0)
    }

    /// An empty Cursor or Tail that keeps a width pushes the number left out of its field, and a
    /// stale measure leaves a longer number wider than its node; each is asserted apart.
    #[test]
    fn the_count_stands_inside_its_field_after_the_number_changes() {
        use bevy::ecs::system::RunSystemOnce;
        #[derive(Component)]
        struct Part(StackCountPart);

        let mut app = measured_app();
        let face = app
            .world_mut()
            .resource_mut::<Assets<Font>>()
            .add(Font::from_bytes(
                kuluu_render_ui::ui_font::MENU_FONT.to_vec(),
            ));
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(|parent| spawn(parent, Part));
            })
            .unwrap();
        let parts: Vec<(Entity, StackCountPart)> = app
            .world_mut()
            .query::<(Entity, &Part)>()
            .iter(app.world())
            .map(|(entity, part)| (entity, part.0))
            .collect();
        for &(entity, _) in &parts {
            app.world_mut().get_mut::<TextFont>(entity).unwrap().font = face.clone().into();
        }
        let entity_of = |want| parts.iter().find(|(_, part)| *part == want).unwrap().0;

        let mut count = StackCount::new(999);
        let mut value_widths = Vec::new();
        for value in [1, 10, 100, 2] {
            count.value = value;
            for &(entity, part) in &parts {
                app.world_mut().get_mut::<Text>(entity).unwrap().0 =
                    part_style(Some(&count), part).0;
            }
            app.update();
            app.update();

            for part in [StackCountPart::Cursor, StackCountPart::Tail] {
                let (left, right) = edges(&app, entity_of(part));
                assert_eq!(right - left, 0.0, "empty {part:?} at {value}");
            }
            let number = entity_of(StackCountPart::Value);
            let field = app.world().get::<ChildOf>(number).unwrap().parent();
            let (left, right) = edges(&app, number);
            let (field_left, field_right) = edges(&app, field);
            assert!(left >= field_left, "{value}: {left} < {field_left}");
            let inset = field_right - right;
            assert!(
                (inset - space::GUTTER.pt()).abs() <= 1.0,
                "{value}: inset {inset}"
            );
            value_widths.push(right - left);
        }
        assert!(value_widths[0] < value_widths[1] && value_widths[1] < value_widths[2]);
        assert!(value_widths[3] < value_widths[1], "{value_widths:?}");
    }
}
