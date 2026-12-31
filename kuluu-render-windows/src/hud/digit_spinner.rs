//! The one numeric-amount picker. Retail draws `All <arrow> <digits> <arrow>`
//! for every amount it asks for — an auction price
//! (untracked note auction-house.md "Price Set", an unverified lead) and
//! a stack quantity
//! (untracked note 2026-07-17-moghouse-menu.md
//! "Send flow" step 4) are the same control over different bounds. Model here,
//! cell layout here; each screen only places the cells.
//!
//! `All` is a readout, not a column to steer into: the columns are the decimal
//! places, and the marker lights when the amount they add up to covers the
//! whole cap. The auction Price Set uses [`SpinnerMode::PriceSet`], where Left
//! past the widest column sets that amount.

use bevy::prelude::Color;
use ffxi_vocab::gil::{group_digits, GROUP_SEPARATOR, GROUP_SIZE};

/// Digit columns rendered/steppable: the AH price validator caps at
/// 999,999,999 (GP_CLI_COMMAND_AUC::validate, ffxi_proto::decode::auction::
/// AUCTION_PRICE_MAX), i.e. nine decimal digits.
pub const PRICE_DIGITS: u32 = 9;

/// Text cells one drawn row needs: every digit place plus the separators
/// between its groups.
pub const SPINNER_CELLS: usize = PRICE_DIGITS as usize + (PRICE_DIGITS as usize - 1) / GROUP_SIZE;

/// What the amount counts, which decides the unit drawn after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinnerUnit {
    Count,
    Gil,
}

impl SpinnerUnit {
    pub fn suffix(self) -> &'static str {
        match self {
            SpinnerUnit::Count => "",
            SpinnerUnit::Gil => GIL_UNIT,
        }
    }
}

/// How the column arrows and the digit steps of a spinner behave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpinnerMode {
    /// The arrows stop at the widest column and at the ones. A step clamps the
    /// amount to `min..=cap`. Stack quantities, trade and delivery gil, and the
    /// auction Bid price use it.
    #[default]
    Clamp,
    /// The reference auction Price Set. Left past the widest column takes the
    /// cap and Right past the ones takes the floor, keeping the column. A step
    /// that would leave `min..=cap` does nothing. The field keeps all nine
    /// places, the active digit is orange and fixed `+`/`-` marks stand
    /// above and below the digits.
    PriceSet,
}

/// One text node of a drawn spinner row, in [`slots`] order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpinnerSlot {
    /// Lights once the amount covers the whole cap.
    All,
    /// The chrome arrow toward higher places.
    Less,
    Cell(usize),
    /// The chrome arrow toward the ones digit, carrying the unit.
    Suffix,
    Cap,
    /// The node that holds the digit cells; only its background is styled.
    Field,
    /// The step marks above and below the digits, drawn in Price Set mode.
    Plus,
    Minus,
    /// The amount Right past the ones column takes, drawn after the arrow in
    /// Price Set mode.
    Floor,
}

/// Every digit/separator cell of the row, most significant first.
pub fn cells() -> impl Iterator<Item = SpinnerSlot> {
    (0..SPINNER_CELLS).map(SpinnerSlot::Cell)
}

/// The whole row on one line, the reference stack quantity's shape
/// (`All < 1 / 2 >`).
pub fn slots() -> impl Iterator<Item = SpinnerSlot> {
    [SpinnerSlot::All, SpinnerSlot::Less]
        .into_iter()
        .chain(cells())
        .chain([SpinnerSlot::Cap, SpinnerSlot::Suffix])
}

/// The row minus its cap, for a box too narrow to hold a nine-digit cap beside
/// the amount. That layout draws [`SpinnerSlot::Cap`] on the line below, which
/// is how the reference Price Set fits `/999,999,999 G` under the price
/// (untracked note auction-house.md).
pub fn slots_without_cap() -> impl Iterator<Item = SpinnerSlot> {
    [SpinnerSlot::All, SpinnerSlot::Less]
        .into_iter()
        .chain(cells())
        .chain([SpinnerSlot::Suffix])
}

/// One control, one type size, so the amount reads the same in every window.
pub const SPINNER_TEXT_PX: f32 = 15.0;
/// The cap line under a Price Set field and its step marks.
const SPINNER_SMALL_TEXT_PX: f32 = 12.0;

/// Spawn one drawn row as a flex row of text nodes, each tagged with the
/// caller's own marker so its update system can fill them from [`slot_style`].
pub fn spawn_row<M: bevy::prelude::Component>(
    parent: &mut bevy::prelude::ChildSpawnerCommands,
    slots: impl Iterator<Item = SpinnerSlot>,
    mark: impl Fn(SpinnerSlot) -> M,
) {
    use bevy::prelude::*;
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|row| {
            for slot in slots {
                row.spawn((
                    mark(slot),
                    Text::new(""),
                    crate::hud::item_ui::text_font(SPINNER_TEXT_PX),
                    TextColor(crate::hud::item_ui::theme::TEXT),
                    BackgroundColor(Color::NONE),
                ));
            }
        });
}

/// The Price Set control: `All ◄ [digits] G ► 0`, with the step marks above
/// and below the digits and the cap on the line below. Every node carries the
/// caller's marker, including [`SpinnerSlot::Field`], which has no text.
pub fn spawn_price_set<M: bevy::prelude::Component>(
    parent: &mut bevy::prelude::ChildSpawnerCommands,
    mark: impl Fn(SpinnerSlot) -> M,
) {
    use crate::hud::stack_count::CountButton;
    use bevy::prelude::*;
    let text = |slot: SpinnerSlot, size: f32| {
        (
            mark(slot),
            Text::new(""),
            crate::hud::item_ui::text_font(size),
            TextColor(crate::hud::item_ui::theme::TEXT),
            BackgroundColor(Color::NONE),
        )
    };
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            ..default()
        })
        .with_children(|control| {
            control
                .spawn(Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    ..default()
                })
                .with_children(|row| {
                    row.spawn((CountButton::Left, text(SpinnerSlot::All, SPINNER_TEXT_PX)));
                    row.spawn((CountButton::Left, text(SpinnerSlot::Less, SPINNER_TEXT_PX)));
                    row.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        align_items: AlignItems::Center,
                        ..default()
                    })
                    .with_children(|column| {
                        column.spawn((
                            CountButton::More,
                            text(SpinnerSlot::Plus, SPINNER_SMALL_TEXT_PX),
                        ));
                        column
                            .spawn((
                                mark(SpinnerSlot::Field),
                                CountButton::Number,
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    ..default()
                                },
                                BackgroundColor(Color::NONE),
                            ))
                            .with_children(|field| {
                                for cell in cells() {
                                    field.spawn(text(cell, SPINNER_TEXT_PX));
                                }
                            });
                        column.spawn((
                            CountButton::Fewer,
                            text(SpinnerSlot::Minus, SPINNER_SMALL_TEXT_PX),
                        ));
                    });
                    row.spawn((
                        CountButton::Right,
                        text(SpinnerSlot::Suffix, SPINNER_TEXT_PX),
                    ));
                    row.spawn((
                        CountButton::Right,
                        text(SpinnerSlot::Floor, SPINNER_TEXT_PX),
                    ));
                });
            control.spawn(text(SpinnerSlot::Cap, SPINNER_SMALL_TEXT_PX));
        });
}

/// What cell `i` draws: a decimal place, or the separator that follows the
/// `above` places to its left.
enum CellKind {
    Digit(u32),
    Separator { above: u32 },
}

fn layout() -> impl Iterator<Item = CellKind> {
    (0..PRICE_DIGITS).rev().flat_map(|p| {
        let group_break = p + 1 < PRICE_DIGITS && (p as usize + 1).is_multiple_of(GROUP_SIZE);
        group_break
            .then_some(CellKind::Separator { above: p + 1 })
            .into_iter()
            .chain(std::iter::once(CellKind::Digit(p)))
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DigitSpinner {
    pub value: u32,
    pub cap: u32,
    pub min: u32,
    /// Active decimal place; 0 is the ones digit.
    pub place: u32,
    /// Bitmask of 10^p places the user has stepped (unverified lead: the reference tints just-edited
    /// digits orange).
    pub edited: u16,
    pub mode: SpinnerMode,
}

fn pow10(p: u32) -> u32 {
    10u32.saturating_pow(p)
}

/// Decimal digit count of `n` (1 for 0).
pub fn digit_count(n: u32) -> u32 {
    let mut count = 1;
    let mut rest = n / 10;
    while rest > 0 {
        count += 1;
        rest /= 10;
    }
    count
}

impl DigitSpinner {
    /// A spinner over `0..=cap`, parked on the ones digit at 0 (unverified lead: the reference opens
    /// showing `[0]`).
    pub fn new(cap: u32) -> Self {
        Self {
            value: 0,
            cap,
            min: 0,
            place: 0,
            edited: 0,
            mode: SpinnerMode::Clamp,
        }
    }

    /// The auction Price Set field over `0..=cap`, opening at 0 on the ones.
    pub fn price_set(cap: u32) -> Self {
        Self::price_set_with_value(cap, 0)
    }

    /// [`Self::price_set`] reopened on `value`.
    pub fn price_set_with_value(cap: u32, value: u32) -> Self {
        Self {
            mode: SpinnerMode::PriceSet,
            ..Self::with_value(cap, value)
        }
    }

    /// A stack-quantity picker over `1..=cap`, opening on 1.
    pub fn item(cap: u32) -> Self {
        Self {
            min: 1,
            ..Self::with_value(cap.max(1), 1)
        }
    }

    pub fn with_value(cap: u32, value: u32) -> Self {
        Self {
            value: value.min(cap),
            ..Self::new(cap)
        }
    }

    /// Highest digit column this spinner offers (bounded by the cap's width).
    fn max_power(&self) -> u32 {
        digit_count(self.cap).min(PRICE_DIGITS) - 1
    }

    /// Take the whole amount outright.
    pub fn set_all(&mut self) {
        self.value = self.cap;
    }

    /// Start the amount over at the picker's floor.
    pub fn set_min(&mut self) {
        self.value = self.min;
    }

    /// The amount to commit.
    pub fn confirm(&self) -> u32 {
        self.value.clamp(self.min, self.cap)
    }

    pub fn is_all(&self) -> bool {
        self.value == self.cap
    }

    /// Toward higher place values, stopping at the widest the cap allows. In
    /// Price Set mode, Left on the widest column takes the whole cap.
    pub fn left(&mut self) {
        if self.mode == SpinnerMode::PriceSet && self.at_widest_place() {
            self.set_all();
        }
        self.place = (self.place + 1).min(self.max_power());
    }

    /// The active column is the widest the cap allows.
    pub fn at_widest_place(&self) -> bool {
        self.place == self.max_power()
    }

    /// The active column is the ones digit.
    pub fn at_ones_place(&self) -> bool {
        self.place == 0
    }

    /// Toward the ones digit. In Price Set mode, Right on the ones takes the
    /// floor.
    pub fn right(&mut self) {
        if self.mode == SpinnerMode::PriceSet && self.at_ones_place() {
            self.set_min();
        }
        self.place = self.place.saturating_sub(1);
    }

    /// Add the active place value (carrying into higher digits), clamped to the
    /// cap — which is how the amount reaches "all". In Price Set mode a step
    /// past the cap does nothing.
    pub fn up(&mut self) {
        let next = self.value.saturating_add(pow10(self.place));
        match self.mode {
            SpinnerMode::Clamp => {
                self.value = next.min(self.cap);
                self.edited |= 1 << self.place;
            }
            SpinnerMode::PriceSet if next <= self.cap => self.value = next,
            SpinnerMode::PriceSet => {}
        }
    }

    /// Subtract the active place value (borrowing from higher digits — 600 on
    /// the tens steps to 590), bounded by the minimum. In Price Set mode a step
    /// below the floor does nothing: 2 on the tens stays 2.
    pub fn down(&mut self) {
        let next = self.value.checked_sub(pow10(self.place));
        match self.mode {
            SpinnerMode::Clamp => {
                self.value = next.unwrap_or(0).max(self.min);
                self.edited |= 1 << self.place;
            }
            SpinnerMode::PriceSet => {
                if let Some(next) = next.filter(|&next| next >= self.min) {
                    self.value = next;
                }
            }
        }
    }

    /// Digit at place `p` of the current value.
    pub fn digit_at(&self, p: u32) -> u32 {
        (self.value / pow10(p)) % 10
    }

    /// Places wide enough for the current value and to keep the active column
    /// visible, most significant first.
    pub fn visible_powers(&self) -> impl DoubleEndedIterator<Item = u32> {
        (0..digit_count(self.value).max(self.place + 1)).rev()
    }
}

/// Text, tint and background for one node of the drawn row. The `All` slot is
/// a readout, not a control. In clamp mode it lights when the digits beside it
/// already add up to the whole cap; in Price Set mode it never changes colour.
pub fn slot_style(
    spinner: &DigitSpinner,
    slot: SpinnerSlot,
    unit: SpinnerUnit,
) -> (String, Color, Color) {
    use crate::hud::item_ui::theme;
    match slot {
        SpinnerSlot::All => (
            "All".to_string(),
            match spinner.mode {
                // The reference Price Set draws `All` white at every value,
                // the cap included.
                SpinnerMode::PriceSet => theme::TEXT,
                SpinnerMode::Clamp if spinner.is_all() => theme::CURSOR,
                SpinnerMode::Clamp => theme::MUTED,
            },
            Color::NONE,
        ),
        SpinnerSlot::Less => (format!(" {ARROW_LEFT} "), theme::TEXT, Color::NONE),
        SpinnerSlot::Cell(i) => cell_style(spinner, i),
        SpinnerSlot::Suffix => (
            format!("{} {ARROW_RIGHT}", unit.suffix()),
            theme::TEXT,
            Color::NONE,
        ),
        SpinnerSlot::Cap => (
            match spinner.mode {
                SpinnerMode::Clamp => format!("/{}", group_digits(spinner.cap)),
                SpinnerMode::PriceSet => format!("/{}{}", group_digits(spinner.cap), unit.suffix()),
            },
            theme::MUTED,
            Color::NONE,
        ),
        SpinnerSlot::Field => (
            String::new(),
            theme::TEXT,
            match spinner.mode {
                SpinnerMode::Clamp => Color::NONE,
                SpinnerMode::PriceSet => SPINNER_FIELD_BG,
            },
        ),
        SpinnerSlot::Plus | SpinnerSlot::Minus | SpinnerSlot::Floor
            if spinner.mode == SpinnerMode::Clamp =>
        {
            (String::new(), theme::TEXT, Color::NONE)
        }
        SpinnerSlot::Plus => (format!("{ARROW_UP}+"), theme::TEXT, Color::NONE),
        SpinnerSlot::Minus => (format!("{ARROW_DOWN}-"), theme::TEXT, Color::NONE),
        SpinnerSlot::Floor => (spinner.min.to_string(), theme::TEXT, Color::NONE),
    }
}

/// Whether cell `i` holds the place being stepped.
pub fn cell_is_active(spinner: &DigitSpinner, cell: usize) -> bool {
    matches!(layout().nth(cell), Some(CellKind::Digit(p)) if p == spinner.place)
}

fn cell_style(spinner: &DigitSpinner, cell: usize) -> (String, Color, Color) {
    use crate::hud::item_ui::theme;
    let width = spinner.visible_powers().count() as u32;
    // A Price Set field keeps the width of all nine places: an unshown cell
    // holds an invisible glyph of its kind, so the digits stay right-aligned.
    let blank = |glyph: &str| match spinner.mode {
        SpinnerMode::Clamp => (String::new(), theme::TEXT, Color::NONE),
        SpinnerMode::PriceSet => (glyph.to_string(), Color::NONE, Color::NONE),
    };
    match layout().nth(cell) {
        None => blank(""),
        Some(CellKind::Separator { above }) if width > above => {
            (GROUP_SEPARATOR.to_string(), theme::TEXT, Color::NONE)
        }
        Some(CellKind::Separator { .. }) => blank(&GROUP_SEPARATOR.to_string()),
        Some(CellKind::Digit(p)) if p >= width => blank("0"),
        Some(CellKind::Digit(p)) => digit_style(spinner, p),
    }
}

/// Text, tint and background for the 10^`power` place.
pub fn digit_style(spinner: &DigitSpinner, power: u32) -> (String, Color, Color) {
    use crate::hud::item_ui::theme;
    if !spinner.visible_powers().any(|p| p == power) {
        return (String::new(), theme::TEXT, Color::NONE);
    }
    let active = spinner.place == power;
    if spinner.mode == SpinnerMode::PriceSet {
        let tint = if active { SPINNER_EDITED } else { theme::TEXT };
        return (spinner.digit_at(power).to_string(), tint, Color::NONE);
    }
    (
        spinner.digit_at(power).to_string(),
        if active {
            Color::WHITE
        } else if spinner.edited & (1 << power) != 0 {
            SPINNER_EDITED
        } else {
            theme::TEXT
        },
        if active {
            SPINNER_ACTIVE_BG
        } else {
            Color::NONE
        },
    )
}

/// The chrome the reference brackets the digits with, and the unit it writes after a
/// gil amount (untracked note auction-house.md
/// "Price Set"). Drawn with the HUD font, which has both triangles.
const ARROW_LEFT: &str = "\u{25c4}";
const ARROW_RIGHT: &str = "\u{25ba}";
const ARROW_UP: &str = "\u{25b2}";
const ARROW_DOWN: &str = "\u{25bc}";
const GIL_UNIT: &str = " G";

// Approximate the active and edited tints in the auction-house.md recording.
const SPINNER_ACTIVE_BG: Color = crate::hud::style::theme::FIELD_ACTIVE_BG;
const SPINNER_EDITED: Color = Color::srgb(1.0, 0.62, 0.25);
/// The red Price Set field. Its active digit takes the orange of
/// [`SPINNER_EDITED`].
const SPINNER_FIELD_BG: Color = SPINNER_ACTIVE_BG;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::auction::PRICE_CAP;

    /// Walk the place cursor to the far left, wherever the cap puts the top
    /// digit.
    fn walk_left(spinner: &mut DigitSpinner) {
        for _ in 0..=PRICE_DIGITS {
            spinner.left();
        }
    }

    fn row(spinner: &DigitSpinner, unit: SpinnerUnit) -> String {
        slots()
            .map(|slot| slot_style(spinner, slot, unit).0)
            .collect()
    }

    /// "All" reports, it does not offer: it lights exactly when the digits
    /// beside it already add up to the whole stack, and there is no way to
    /// steer onto it.
    #[test]
    fn the_all_marker_lights_only_once_the_amount_covers_the_stack() {
        use crate::hud::item_ui::theme;
        let mut spinner = DigitSpinner::item(12);
        assert_eq!(
            slot_style(&spinner, SpinnerSlot::All, SpinnerUnit::Count).1,
            theme::MUTED
        );
        walk_left(&mut spinner);
        assert_eq!(spinner.place, 1, "the walk ends on the cap's top digit");
        spinner.up();
        assert_eq!(spinner.value, 11);
        assert_eq!(
            slot_style(&spinner, SpinnerSlot::All, SpinnerUnit::Count).1,
            theme::MUTED,
            "a partial amount may not claim the stack"
        );
        spinner.up();
        assert_eq!(spinner.value, 12);
        assert_eq!(
            slot_style(&spinner, SpinnerSlot::All, SpinnerUnit::Count).1,
            theme::CURSOR
        );
    }

    #[test]
    fn the_price_set_all_label_stays_white_at_the_cap() {
        use crate::hud::item_ui::theme;
        let mut spinner = DigitSpinner::price_set(999_999_999);
        assert_eq!(
            slot_style(&spinner, SpinnerSlot::All, SpinnerUnit::Gil).1,
            theme::TEXT
        );
        walk_left(&mut spinner);
        assert!(
            spinner.is_all(),
            "Left past the widest column takes the cap"
        );
        assert_eq!(
            slot_style(&spinner, SpinnerSlot::All, SpinnerUnit::Gil).1,
            theme::TEXT
        );
    }

    /// The reference stack-quantity picker, spelled out
    /// (untracked note 2026-07-17-moghouse-menu.md
    /// "Send flow" step 4 shows `All < 1 / 2 >` for a stack of two).
    #[test]
    fn a_quantity_row_reads_like_the_retail_one() {
        assert_eq!(
            row(&DigitSpinner::item(2), SpinnerUnit::Count),
            "All \u{25c4} 1/2 \u{25ba}"
        );
    }

    #[test]
    fn a_gil_row_groups_its_digits_and_carries_the_unit() {
        assert_eq!(
            row(&DigitSpinner::with_value(17_488, 9_007), SpinnerUnit::Gil),
            "All \u{25c4} 9,007/17,488 G \u{25ba}"
        );
    }

    /// Navigation moves the place and nothing else, including at the ends of
    /// the walk where there is no further place to move to.
    #[test]
    fn walking_off_either_end_never_moves_the_value() {
        let mut spinner = DigitSpinner::item(12);
        spinner.up();
        assert_eq!(spinner.value, 2);

        for _ in 0..PRICE_DIGITS + 2 {
            spinner.left();
        }
        assert_eq!(spinner.place, 1, "a stack of twelve is two digits wide");
        assert_eq!(spinner.value, 2, "the left walk leaves the amount alone");

        for _ in 0..PRICE_DIGITS + 2 {
            spinner.right();
        }
        assert_eq!(spinner.place, 0);
        assert_eq!(spinner.value, 2, "the right walk ends on ones, untouched");
    }

    /// "All" is what the top digit saturating at the cap looks like, on a
    /// quantity and on a price alike, so no screen needs a take-all binding.
    #[test]
    fn stepping_the_top_digit_reaches_the_cap_on_a_quantity_and_on_a_price() {
        for mut spinner in [DigitSpinner::item(12), DigitSpinner::new(1_180)] {
            let cap = spinner.cap;
            walk_left(&mut spinner);
            for _ in 0..10 {
                spinner.up();
            }
            assert_eq!(spinner.value, cap);
            assert!(spinner.is_all());
            for _ in 0..10 {
                spinner.down();
            }
            assert_eq!(spinner.value, spinner.min);
            assert!(!spinner.is_all());
        }
    }

    #[test]
    fn quantity_bounds_apply_to_every_digit() {
        let mut spinner = DigitSpinner::item(12);
        spinner.down();
        assert_eq!(spinner.value, 1, "a quantity floors at one, not zero");
        spinner.left();
        spinner.up();
        assert_eq!(spinner.value, 11);
        spinner.up();
        assert_eq!(spinner.value, 12, "the tens digit saturates at the stack");
        spinner.down();
        assert_eq!(spinner.value, 2);
    }

    #[test]
    fn opens_on_ones_at_zero() {
        let s = DigitSpinner::new(PRICE_CAP);
        assert_eq!(s.value, 0);
        assert_eq!(s.place, 0);
    }

    #[test]
    fn digit_steps_add_place_value_and_clamp() {
        let mut s = DigitSpinner::new(PRICE_CAP);
        s.up();
        assert_eq!(s.value, 1);
        s.left();
        s.left();
        s.up();
        assert_eq!(s.value, 101, "hundreds column steps by 100");
        s.down();
        s.down();
        assert_eq!(s.value, 0, "subtraction floors at 0, not the digit");
        assert_eq!(s.edited & 0b101, 0b101, "ones + hundreds marked edited");
    }

    #[test]
    fn down_borrows_across_digits() {
        let mut s = DigitSpinner::with_value(PRICE_CAP, 600);
        s.place = 1;
        s.down();
        assert_eq!(s.value, 590, "600 minus a tens step borrows from the 6");
        s.up();
        s.up();
        assert_eq!(s.value, 610, "590 plus two tens steps carries back");
    }

    #[test]
    fn cap_clamps_up_steps() {
        let mut s = DigitSpinner::new(1_180);
        s.left();
        s.left();
        s.left();
        s.up();
        assert_eq!(s.value, 1_000);
        s.up();
        assert_eq!(s.value, 1_180, "step past the cap clamps to it");
    }

    #[test]
    fn the_place_walk_stops_at_the_caps_width_and_at_ones() {
        let mut s = DigitSpinner::new(80_121);
        for _ in 0..10 {
            s.left();
        }
        assert_eq!(s.place, 4, "left walk stops at the cap's top digit");
        s.up();
        assert_eq!(s.value, 10_000, "the top place steps by its own value");
        for _ in 0..8 {
            s.up();
        }
        assert_eq!(s.value, 80_121, "a step past the cap lands on it exactly");
        for _ in 0..10 {
            s.right();
        }
        assert_eq!(s.place, 0, "right walk stops at ones");
    }

    #[test]
    fn visible_powers_cover_value_and_active_place() {
        let mut s = DigitSpinner::new(PRICE_CAP);
        assert_eq!(s.visible_powers().collect::<Vec<_>>(), vec![0]);
        s.left();
        s.left();
        assert_eq!(s.visible_powers().collect::<Vec<_>>(), vec![2, 1, 0]);
        s.up();
        assert_eq!(s.value, 100);
        assert_eq!(s.digit_at(2), 1);
    }

    fn price_row(spinner: &DigitSpinner) -> Vec<(String, Color)> {
        cells()
            .map(|slot| {
                let (text, tint, _) = slot_style(spinner, slot, SpinnerUnit::Gil);
                (text, tint)
            })
            .collect()
    }

    /// The shown digits of a Price Set row, without the invisible fillers.
    fn shown(spinner: &DigitSpinner) -> String {
        price_row(spinner)
            .into_iter()
            .filter(|(_, tint)| *tint != Color::NONE)
            .map(|(text, _)| text)
            .collect()
    }

    /// The reference column walk: Left past the hundred-millions takes the
    /// cap and Right past the ones takes 0, each keeping the end column.
    #[test]
    fn price_set_arrows_jump_to_the_cap_and_to_zero_past_the_ends() {
        let mut s = DigitSpinner::price_set(PRICE_CAP);
        s.up();
        for _ in 0..8 {
            s.left();
        }
        assert_eq!((s.place, s.value), (8, 1), "the walk moves the column only");
        s.left();
        assert_eq!((s.place, s.value), (8, PRICE_CAP), "past the end is All");
        assert!(s.is_all());
        s.left();
        assert_eq!((s.place, s.value), (8, PRICE_CAP));
        s.down();
        assert_eq!(s.value, 899_999_999);
        for _ in 0..8 {
            s.right();
        }
        assert_eq!((s.place, s.value), (0, 899_999_999));
        s.right();
        assert_eq!((s.place, s.value), (0, 0), "past the ones is the 0 label");
        s.right();
        assert_eq!((s.place, s.value), (0, 0));
    }

    /// Up carries and refuses to pass the cap; Down refuses to pass zero. No
    /// step clamps.
    #[test]
    fn price_set_steps_carry_and_refuse_to_leave_the_range() {
        let mut s = DigitSpinner::price_set_with_value(PRICE_CAP, 19);
        s.up();
        assert_eq!(s.value, 20, "19 + 1 carries");
        let mut s = DigitSpinner::price_set_with_value(PRICE_CAP, 899_999_999);
        s.up();
        assert_eq!(s.value, 900_000_000);
        let mut s = DigitSpinner::price_set_with_value(PRICE_CAP, PRICE_CAP);
        s.up();
        assert_eq!(s.value, PRICE_CAP, "at the cap nothing changes");
        let mut s = DigitSpinner::price_set_with_value(PRICE_CAP, 950_000_000);
        s.place = 8;
        s.up();
        assert_eq!(s.value, 950_000_000, "a step past the cap is ignored");
        let mut s = DigitSpinner::price_set_with_value(PRICE_CAP, 2);
        s.place = 1;
        s.down();
        assert_eq!(s.value, 2, "2 on the tens stays 2");
        let mut s = DigitSpinner::price_set(PRICE_CAP);
        s.down();
        assert_eq!(s.value, 0);
        assert_eq!(s.edited, 0, "Price Set draws no edited tint");
    }

    /// The field keeps nine places; the shown digits pad with zeros up to the
    /// active column and only the active digit is orange.
    #[test]
    fn price_set_field_keeps_nine_places_and_pads_to_the_active_column() {
        let mut s = DigitSpinner::price_set_with_value(PRICE_CAP, 111);
        let full = price_row(&s);
        assert_eq!(full.len(), SPINNER_CELLS);
        assert!(full.iter().all(|(text, _)| !text.is_empty()));
        assert_eq!(shown(&s), "111");
        s.place = 3;
        assert_eq!(shown(&s), "0,111");
        s.place = 8;
        assert_eq!(shown(&s), "000,000,111");
        let tints: Vec<Color> = price_row(&s)
            .into_iter()
            .filter(|(text, _)| *text != GROUP_SEPARATOR.to_string())
            .map(|(_, tint)| tint)
            .collect();
        assert_eq!(tints[0], SPINNER_EDITED, "the active digit is orange");
        assert!(tints[1..]
            .iter()
            .all(|&tint| tint == crate::hud::item_ui::theme::TEXT));
    }

    #[test]
    fn price_set_draws_its_marks_floor_field_and_cap_with_the_unit() {
        let s = DigitSpinner::price_set(PRICE_CAP);
        let text = |slot| slot_style(&s, slot, SpinnerUnit::Gil).0;
        assert_eq!(text(SpinnerSlot::Floor), "0");
        assert!(text(SpinnerSlot::Plus).ends_with('+'));
        assert!(text(SpinnerSlot::Minus).ends_with('-'));
        assert_eq!(text(SpinnerSlot::Cap), "/999,999,999 G");
        assert_eq!(
            slot_style(&s, SpinnerSlot::Field, SpinnerUnit::Gil).2,
            SPINNER_FIELD_BG
        );
        let mut later = DigitSpinner::price_set_with_value(PRICE_CAP, 4_321);
        later.place = 2;
        assert_eq!(
            slot_style(&later, SpinnerSlot::Floor, SpinnerUnit::Gil).0,
            "0",
            "the label does not track the value or the column"
        );
    }

    /// Every other screen keeps the clamping spinner: no marks, no floor
    /// label, no field colour, and the old arrow and step behaviour.
    #[test]
    fn clamp_mode_is_unchanged_by_the_price_set_mode() {
        let mut s = DigitSpinner::new(1_180);
        assert_eq!(s.mode, SpinnerMode::Clamp);
        for slot in [SpinnerSlot::Plus, SpinnerSlot::Minus, SpinnerSlot::Floor] {
            assert!(slot_style(&s, slot, SpinnerUnit::Gil).0.is_empty());
        }
        assert_eq!(
            slot_style(&s, SpinnerSlot::Field, SpinnerUnit::Gil).2,
            Color::NONE
        );
        assert_eq!(
            slot_style(&s, SpinnerSlot::Cap, SpinnerUnit::Gil).0,
            "/1,180"
        );
        s.right();
        assert_eq!(s.value, 0, "Right on the ones leaves the amount");
        walk_left(&mut s);
        s.left();
        assert_eq!(s.value, 0, "Left on the widest column leaves the amount");
        s.up();
        s.up();
        assert_eq!(s.value, 1_180, "a step past the cap clamps");
        assert_eq!(DigitSpinner::item(12).mode, SpinnerMode::Clamp);
    }

    /// The group separators sit where [`ffxi_vocab::gil::group_digits`] puts
    /// them, so a spelled-out row and a formatted amount cannot disagree.
    #[test]
    fn the_cells_group_exactly_as_the_shared_formatter_does() {
        for value in [0, 999, 1_000, 24_999, 1_389_292, PRICE_CAP] {
            let spinner = DigitSpinner::with_value(PRICE_CAP, value);
            let drawn: String = cells()
                .map(|slot| slot_style(&spinner, slot, SpinnerUnit::Count).0)
                .collect();
            assert_eq!(drawn, group_digits(value), "value {value}");
        }
    }
}
