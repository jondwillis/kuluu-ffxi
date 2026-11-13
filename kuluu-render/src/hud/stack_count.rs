//! The stack count control of a shop list: one number from 1 to a maximum.
//!
//! The reference draws `All < n /max > 1` with a plus arrow above the number
//! and a minus arrow below it. Up and Down step the number by one. Left takes
//! the maximum, which the word All marks. Right returns to 1, which the digit
//! at the right end marks (docs/shop-transaction-observations.json).

use bevy::prelude::*;

use crate::hud::item_ui::{text_font, theme};

/// The count a player sets before a purchase or a sale of a stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackCount {
    pub value: u32,
    pub max: u32,
}

impl StackCount {
    /// A count that starts at 1. A maximum below 1 becomes 1.
    pub fn new(max: u32) -> Self {
        Self {
            value: 1,
            max: max.max(1),
        }
    }

    pub fn up(&mut self) {
        self.value = (self.value + 1).min(self.max);
    }

    pub fn down(&mut self) {
        self.value = self.value.saturating_sub(1).max(1);
    }

    pub fn all(&mut self) {
        self.value = self.max;
    }

    pub fn one(&mut self) {
        self.value = 1;
    }
}

/// One text node of the drawn control.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StackCountPart {
    All,
    Less,
    Plus,
    Value,
    Minus,
    Max,
    More,
    One,
}

const LABEL_TEXT_PX: f32 = 10.0;
const VALUE_TEXT_PX: f32 = 13.0;
const ARROW_TEXT_PX: f32 = 9.0;
const ARROW: Color = Color::srgb(0.93, 0.42, 0.55);
const VALUE_BG: Color = Color::srgba(0.85, 0.25, 0.35, 0.85);

/// Spawn the control as flex children of `parent`. The plus and minus arrows
/// share a column with the number, so they stay over and under it at any
/// scale. Every node is empty until [`part_style`] fills it.
pub fn spawn<M: Component>(parent: &mut ChildSpawnerCommands, mark: impl Fn(StackCountPart) -> M) {
    let text = |part: StackCountPart, px: f32| {
        (
            mark(part),
            Text::new(""),
            text_font(px),
            TextColor(theme::TEXT),
            BackgroundColor(Color::NONE),
        )
    };
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|row| {
            row.spawn(text(StackCountPart::All, LABEL_TEXT_PX));
            row.spawn(text(StackCountPart::Less, ARROW_TEXT_PX));
            row.spawn(Node {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|column| {
                column.spawn(text(StackCountPart::Plus, ARROW_TEXT_PX));
                column.spawn(text(StackCountPart::Value, VALUE_TEXT_PX));
                column.spawn(text(StackCountPart::Minus, ARROW_TEXT_PX));
            });
            row.spawn(text(StackCountPart::Max, VALUE_TEXT_PX));
            row.spawn(text(StackCountPart::More, ARROW_TEXT_PX));
            row.spawn(text(StackCountPart::One, LABEL_TEXT_PX));
        });
}

/// Text, tint and background of one node. Without a count every node is
/// empty, so the control takes no room.
pub fn part_style(count: Option<&StackCount>, part: StackCountPart) -> (String, Color, Color) {
    let Some(count) = count else {
        return (String::new(), theme::TEXT, Color::NONE);
    };
    match part {
        StackCountPart::All => ("All ".into(), theme::TEXT, Color::NONE),
        StackCountPart::Less => ("\u{25c4} ".into(), ARROW, Color::NONE),
        StackCountPart::Plus => ("\u{25b2}+".into(), ARROW, Color::NONE),
        StackCountPart::Value => (format!(" {} ", count.value), Color::WHITE, VALUE_BG),
        StackCountPart::Minus => ("\u{25bc}-".into(), ARROW, Color::NONE),
        StackCountPart::Max => (format!(" /{} ", count.max), theme::TEXT, Color::NONE),
        StackCountPart::More => ("\u{25ba} ".into(), ARROW, Color::NONE),
        StackCountPart::One => ("1".into(), theme::TEXT, Color::NONE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        count.one();
        assert_eq!(count.value, 1);
    }

    #[test]
    fn the_drawn_row_reads_as_the_reference_control() {
        let mut count = StackCount::new(12);
        count.up();
        let row: String = [
            StackCountPart::All,
            StackCountPart::Less,
            StackCountPart::Value,
            StackCountPart::Max,
            StackCountPart::More,
            StackCountPart::One,
        ]
        .into_iter()
        .map(|part| part_style(Some(&count), part).0)
        .collect();
        assert_eq!(row, "All \u{25c4}  2  /12 \u{25ba} 1");
        assert!(part_style(None, StackCountPart::Value).0.is_empty());
    }
}
