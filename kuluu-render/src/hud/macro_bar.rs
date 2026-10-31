//! Macro palette model and the Ctrl/Alt macro bar (kuluu-next-zdd.8.1).
//!
//! Observed in artifacts/zdd8-macros-20261031 frames 58-60, 69-74: holding
//! Ctrl or Alt in the world shows one row of ten buttons at the top. The help
//! bar names the cursor macro ("MacroPalette" when empty) and the active set
//! ("Macro Set Book01 (#1)"). The cursor starts on slot 1 for each hold.
//! The host loads [`MacroLibrary`] per character; the client input owner
//! drives [`MacroBarState`] and runs the macros.
use std::collections::HashMap;

use bevy::prelude::*;

use crate::hud::item_ui::{framed_box, text_font, theme};

pub const MACRO_LINES: usize = 6;
/// Ctrl1-0 then Alt1-0.
pub const MACROS_PER_SET: usize = 20;
pub const SLOTS_PER_ROW: u8 = 10;
pub const SETS_PER_BOOK: u8 = 10;
pub const BOOKS: u8 = 40;
pub const BAR_EMPTY_TITLE: &str = crate::hud::macro_menu::MACRO_HELP_TITLE;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Macro {
    pub name: String,
    pub lines: [String; MACRO_LINES],
}

impl Macro {
    pub fn is_empty(&self) -> bool {
        self.name.is_empty() && self.lines.iter().all(String::is_empty)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroRow {
    Ctrl,
    Alt,
}

impl MacroRow {
    /// The first index of this row in a set's 20 macros.
    pub fn base(self) -> usize {
        match self {
            MacroRow::Ctrl => 0,
            MacroRow::Alt => SLOTS_PER_ROW as usize,
        }
    }

    /// The bottom-right key label of slot `i` (0-based): "Ctrl1".."Ctrl0",
    /// "Alt 1".."Alt 0" (frames 08, 58).
    pub fn slot_label(self, i: u8) -> String {
        let digit = (i + 1) % 10;
        match self {
            MacroRow::Ctrl => format!("Ctrl{digit}"),
            MacroRow::Alt => format!("Alt {digit}"),
        }
    }
}

/// One character's macro palette: 40 books of 10 sets of 20 macros, the book
/// names, and the active book and set (0-based).
#[derive(Resource, Debug, Clone, Default)]
pub struct MacroLibrary {
    pub char_id: Option<u32>,
    /// Keyed by `book * 10 + set`; an absent set is empty.
    pub sets: HashMap<u16, Vec<Macro>>,
    pub book_names: Vec<String>,
    pub book: u8,
    pub set: u8,
    /// Set indices edited since the host last saved them.
    pub dirty: Vec<u16>,
}

impl MacroLibrary {
    pub fn set_index(book: u8, set: u8) -> u16 {
        u16::from(book) * u16::from(SETS_PER_BOOK) + u16::from(set)
    }

    /// The macro at `slot` (0..20) of the active set.
    pub fn active_macro(&self, slot: usize) -> Option<&Macro> {
        self.sets
            .get(&Self::set_index(self.book, self.set))?
            .get(slot)
            .filter(|m| !m.is_empty())
    }

    /// Replace one macro and mark its set for saving.
    pub fn store_macro(&mut self, book: u8, set: u8, slot: usize, value: Macro) {
        let index = Self::set_index(book, set);
        let macros = self
            .sets
            .entry(index)
            .or_insert_with(|| vec![Macro::default(); MACROS_PER_SET]);
        if let Some(target) = macros.get_mut(slot) {
            *target = value;
        }
        if !self.dirty.contains(&index) {
            self.dirty.push(index);
        }
    }

    pub fn book_name(&self, book: u8) -> String {
        self.book_names
            .get(usize::from(book))
            .filter(|n| !n.is_empty())
            .cloned()
            .unwrap_or_else(|| format!("Book{:02}", book + 1))
    }

    /// The help text naming the active set: "Macro Set Book01 (#1)".
    pub fn set_caption(&self) -> String {
        format!(
            "Macro Set {} (#{})",
            self.book_name(self.book),
            self.set + 1
        )
    }

    /// Step the active set within the book, wrapping 1..10 (frame 60).
    pub fn step_set(&mut self, forward: bool) {
        self.set = if forward {
            (self.set + 1) % SETS_PER_BOOK
        } else {
            (self.set + SETS_PER_BOOK - 1) % SETS_PER_BOOK
        };
    }
}

/// The bar shown while Ctrl or Alt is held; `row` is `None` when hidden.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MacroBarState {
    pub row: Option<MacroRow>,
    pub cursor: u8,
}

impl MacroBarState {
    /// Show `row` with the cursor on slot 1, as each hold starts (frame 58).
    pub fn show(&mut self, row: MacroRow) {
        if self.row != Some(row) {
            *self = Self {
                row: Some(row),
                cursor: 0,
            };
        }
    }

    pub fn hide(&mut self) {
        self.row = None;
    }

    pub fn step_cursor(&mut self, forward: bool) {
        self.cursor = if forward {
            (self.cursor + 1) % SLOTS_PER_ROW
        } else {
            (self.cursor + SLOTS_PER_ROW - 1) % SLOTS_PER_ROW
        };
    }
}

/// The help bar's title and text while the bar shows, else `None`.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct MacroBarHelp(pub Option<(String, String)>);

pub fn bar_help(state: &MacroBarState, library: &MacroLibrary) -> Option<(String, String)> {
    let row = state.row?;
    let title = library
        .active_macro(row.base() + usize::from(state.cursor))
        .map(|m| m.name.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| BAR_EMPTY_TITLE.to_string());
    Some((title, library.set_caption()))
}

#[derive(Component)]
struct MacroBarRoot;

#[derive(Component, Clone, Copy)]
struct MacroBarCell(u8);

#[derive(Component, Clone, Copy)]
struct MacroBarName(u8);

#[derive(Component, Clone, Copy)]
struct MacroBarKey(u8);

const CELL_W: f32 = 84.0;
const CELL_H: f32 = 36.0;

/// Presents [`MacroBarState`] over [`MacroLibrary`] and publishes the help
/// bar content. Input and execution belong to the client's macro owner.
pub struct MacroBarPlugin;

impl Plugin for MacroBarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MacroLibrary>()
            .init_resource::<MacroBarState>()
            .init_resource::<MacroBarHelp>()
            .add_systems(Startup, spawn_macro_bar)
            .add_systems(Update, update_macro_bar);
    }
}

fn spawn_macro_bar(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            MacroBarRoot,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(48.0),
                left: Val::Px(8.0),
                flex_direction: FlexDirection::Row,
                column_gap: Val::Px(2.0),
                display: Display::None,
                ..default()
            },
            ZIndex(crate::hud::item_ui::WINDOW_Z),
        ))
        .with_children(|row| {
            for i in 0..SLOTS_PER_ROW {
                let (mut node, bg, border) = framed_box();
                node.width = Val::Px(CELL_W);
                node.height = Val::Px(CELL_H);
                node.flex_direction = FlexDirection::Column;
                node.justify_content = JustifyContent::SpaceBetween;
                row.spawn((MacroBarCell(i), node, bg, border))
                    .with_children(|cell| {
                        cell.spawn((
                            MacroBarName(i),
                            Text::new(""),
                            text_font(12.0),
                            TextColor(theme::TEXT),
                            TextLayout::no_wrap(),
                        ));
                        cell.spawn((
                            MacroBarKey(i),
                            Text::new(""),
                            text_font(10.0),
                            TextColor(theme::MUTED),
                            Node {
                                align_self: AlignSelf::FlexEnd,
                                ..default()
                            },
                        ));
                    });
            }
        });
}

#[allow(clippy::type_complexity)]
fn update_macro_bar(
    state: Res<MacroBarState>,
    library: Res<MacroLibrary>,
    mut help: ResMut<MacroBarHelp>,
    mut root_q: Query<&mut Node, With<MacroBarRoot>>,
    mut cell_q: Query<(&MacroBarCell, &mut BackgroundColor)>,
    mut name_q: Query<(&MacroBarName, &mut Text), Without<MacroBarKey>>,
    mut key_q: Query<(&MacroBarKey, &mut Text, &mut TextColor), Without<MacroBarName>>,
) {
    if !state.is_changed() && !library.is_changed() {
        return;
    }
    let next_help = bar_help(&state, &library);
    if help.0 != next_help {
        help.0 = next_help;
    }
    let Ok(mut root) = root_q.single_mut() else {
        return;
    };
    let Some(row) = state.row else {
        root.display = Display::None;
        return;
    };
    root.display = Display::Flex;
    for (cell, mut bg) in &mut cell_q {
        bg.0 = if cell.0 == state.cursor {
            theme::CURSOR_BG
        } else {
            theme::CELL_BG
        };
    }
    for (name, mut text) in &mut name_q {
        let label = library
            .active_macro(row.base() + usize::from(name.0))
            .map(|m| m.name.clone())
            .unwrap_or_default();
        if **text != label {
            **text = label;
        }
    }
    for (key, mut text, mut color) in &mut key_q {
        let label = row.slot_label(key.0);
        if **text != label {
            **text = label;
        }
        color.0 = if key.0 == state.cursor {
            theme::CURSOR
        } else {
            theme::MUTED
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library_with(slot: usize, name: &str) -> MacroLibrary {
        let mut set = vec![Macro::default(); MACROS_PER_SET];
        set[slot].name = name.to_string();
        set[slot].lines[0] = "/echo hi".to_string();
        let mut library = MacroLibrary::default();
        library.sets.insert(MacroLibrary::set_index(0, 0), set);
        library
    }

    #[test]
    fn slot_labels_follow_the_reference_keys() {
        assert_eq!(MacroRow::Ctrl.slot_label(0), "Ctrl1");
        assert_eq!(MacroRow::Ctrl.slot_label(9), "Ctrl0");
        assert_eq!(MacroRow::Alt.slot_label(4), "Alt 5");
    }

    /// Frames 58-60: the help names the cursor macro or MacroPalette, and the set.
    #[test]
    fn help_names_cursor_macro_and_active_set() {
        let library = library_with(0, "Find");
        let mut state = MacroBarState::default();
        assert_eq!(bar_help(&state, &library), None);
        state.show(MacroRow::Ctrl);
        assert_eq!(
            bar_help(&state, &library),
            Some(("Find".to_string(), "Macro Set Book01 (#1)".to_string()))
        );
        state.show(MacroRow::Alt);
        assert_eq!(bar_help(&state, &library).unwrap().0, "MacroPalette");
    }

    #[test]
    fn sets_and_cursor_wrap() {
        let mut library = MacroLibrary::default();
        library.step_set(false);
        assert_eq!(library.set, 9);
        assert_eq!(library.set_caption(), "Macro Set Book01 (#10)");
        library.step_set(true);
        assert_eq!(library.set, 0);
        let mut state = MacroBarState::default();
        state.show(MacroRow::Ctrl);
        state.step_cursor(false);
        assert_eq!(state.cursor, 9);
        state.step_cursor(true);
        assert_eq!(state.cursor, 0);
    }

    #[test]
    fn each_hold_starts_on_slot_one() {
        let mut state = MacroBarState::default();
        state.show(MacroRow::Ctrl);
        state.step_cursor(true);
        state.show(MacroRow::Ctrl);
        assert_eq!(state.cursor, 1, "the same hold keeps the cursor");
        state.hide();
        state.show(MacroRow::Ctrl);
        assert_eq!(state.cursor, 0);
    }
}
