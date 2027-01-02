//! Macro palette model and the Ctrl/Alt macro bar.
//!
//! Holding Ctrl or Alt in the world shows one row of ten buttons at the top. The help
//! bar names the cursor macro ("MacroPalette" when empty) and the active set
//! ("Macro Set Book01 (#1)"). The cursor starts on slot 1 for each hold.
//! The host loads [`MacroLibrary`] per character; the client input owner
//! drives [`MacroBarState`] and runs the macros.
//!
//! Config > Misc. 2 picks the palette's size and position. Compact keeps ten slots and the row
//! height at about 55% of the Full slot pitch and clips longer titles. Dynamic starts at the left
//! margin and moves right of the HP/MP/TP panel's span while that panel or the battlefield
//! time-limit box shows (docs/battlefield-time-limit-box-20261202.md section 5). Static always
//! starts right of the span. The host publishes [`MacroPaletteLayout`].
use std::collections::HashMap;

use bevy::prelude::*;

use crate::hud::combat_vitals::CombatVitalsFrame;
use crate::hud::combat_vitals_presentation::CombatVitalsPresentationSet;
use crate::hud::item_ui::{text_font, theme};
use crate::hud::menu_cell_art::{self, SharedCursorArtPlugin, FOCUS_TINT};
use crate::hud::menu_field::{self, MenuField, MenuFieldPlugin};
use crate::hud::objective_utility::{ObjectiveCountdownShown, ObjectiveUtilitySet};
use crate::hud::style::{space, Length};
use crate::hud::typography::MenuLabelFace;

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

/// The longest book name the text row takes, in bytes (16-byte file field).
pub const BOOK_NAME_MAX: usize = 15;

/// A copied macro book: its name and its ten sets of twenty macros.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MacroBookCopy {
    pub name: String,
    pub sets: Vec<Vec<Macro>>,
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
    /// The book copied from Book Options Copy, pasted by Paste.
    pub book_clipboard: Option<MacroBookCopy>,
    /// The set copied from the grid's Options while they act on the whole set.
    pub set_clipboard: Option<Vec<Macro>>,
    /// The book whose row takes typed text, and its text so far.
    pub naming: Option<(u8, String)>,
    /// Whether the book names changed since the host last saved them.
    pub book_names_dirty: bool,
    /// The host keeps edits for the session only and writes no macro file.
    pub read_only: bool,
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

    /// [`Self::book_name`] as the player reads it: a stored auto-translate tag or
    /// double-byte pair shows its text.
    pub fn book_label(&self, book: u8) -> String {
        ffxi_proto::text::display(&self.book_name(book))
    }

    /// The help text naming the active set: "Macro Set Book01 (#1)".
    pub fn set_caption(&self) -> String {
        format!(
            "Macro Set {} (#{})",
            self.book_label(self.book),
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

    /// The name the reference gives an unnamed book: "Book01" for book 1.
    pub fn default_book_name(book: u8) -> String {
        format!("Book{:02}", book + 1)
    }

    /// The macros a new or reset set holds. Observed in saved reference
    /// `mcr.dat` files.
    pub fn default_set() -> Vec<Macro> {
        const DEFAULTS: [(&str, &[&str]); MACROS_PER_SET] = [
            ("Find", &["/party <t> sighted!"]),
            ("Pos", &["/party Current position: <pos>!"]),
            ("Help", &["/say Help! I'm being chased by <t> at: <pos>!"]),
            (
                "Link",
                &["/say Warning! I'm being chased by multiple enemies!"],
            ),
            ("", &[]),
            ("NameSW", &["/names"]),
            ("InviteSW", &["/invite"]),
            ("AnonSW", &["/anon"]),
            ("NoMP", &["/party I'm out of MP!"]),
            ("TP", &["/party TP ready for use!"]),
            ("Yes", &["/yes"]),
            ("No", &["/no"]),
            ("Wave", &["/wave"]),
            ("PartyAdd", &["/pcmd add"]),
            (
                "JoinPT",
                &[
                    "/join",
                    "/wait 3",
                    "/cm party",
                    "Thanks for letting me join your party!",
                    "/joy motion",
                ],
            ),
            (
                "SoloPlay",
                &[
                    "/say Sorry. I want to play solo.",
                    "/decline",
                    "/pcmd leave",
                    "/bow motion",
                ],
            ),
            (
                "Nominate",
                &["/nominate party \"Go which way?\" \"Left?\" \"Right?\""],
            ),
            ("LeftAns", &["/vote 1"]),
            ("RightAns", &["/vote 2"]),
            (
                "Entice",
                &[
                    "/party Luring <t>!",
                    "/magic \"Dia\" <t>",
                    "/wait 4",
                    "/attack <t>",
                ],
            ),
        ];
        DEFAULTS
            .iter()
            .map(|(name, lines)| {
                let mut entry = Macro {
                    name: (*name).to_string(),
                    ..Default::default()
                };
                for (slot, line) in lines.iter().enumerate() {
                    entry.lines[slot] = (*line).to_string();
                }
                entry
            })
            .collect()
    }

    /// The book row text; a book being renamed shows its text and cursor.
    pub fn row_label(&self, book: u8) -> String {
        match &self.naming {
            Some((b, text)) if *b == book => format!("{}_", ffxi_proto::text::display(text)),
            _ => self.book_label(book),
        }
    }

    fn set_book_name(&mut self, book: u8, name: String) {
        let index = usize::from(book);
        if self.book_names.len() <= index {
            self.book_names.resize(index + 1, String::new());
        }
        self.book_names[index] = if name == Self::default_book_name(book) {
            String::new()
        } else {
            name
        };
        self.book_names_dirty = true;
    }

    /// Name a book; an empty name returns it to "BookNN".
    pub fn rename_book(&mut self, book: u8, name: String) {
        let name = if name.is_empty() {
            Self::default_book_name(book)
        } else {
            name
        };
        self.set_book_name(book, name);
    }

    /// Copy a book's name and ten sets for a later Paste.
    pub fn copy_book(&mut self, book: u8) {
        let sets = (0..SETS_PER_BOOK)
            .map(|set| {
                self.sets
                    .get(&Self::set_index(book, set))
                    .cloned()
                    .unwrap_or_else(|| vec![Macro::default(); MACROS_PER_SET])
            })
            .collect();
        self.book_clipboard = Some(MacroBookCopy {
            name: self.book_name(book),
            sets,
        });
    }

    /// Replace a book's name and ten sets with the clipboard copy.
    pub fn paste_book(&mut self, book: u8) {
        let Some(copy) = self.book_clipboard.clone() else {
            return;
        };
        for (set, macros) in copy.sets.iter().enumerate() {
            let index = Self::set_index(book, set as u8);
            self.sets.insert(index, macros.clone());
            if !self.dirty.contains(&index) {
                self.dirty.push(index);
            }
        }
        self.set_book_name(book, copy.name);
    }

    pub fn copy_set(&mut self, book: u8, set: u8) {
        self.set_clipboard = Some(
            self.sets
                .get(&Self::set_index(book, set))
                .cloned()
                .unwrap_or_else(|| vec![Macro::default(); MACROS_PER_SET]),
        );
    }

    /// Replace the twenty macros of a set with the copied set.
    pub fn paste_set(&mut self, book: u8, set: u8) {
        if let Some(copy) = self.set_clipboard.clone() {
            self.replace_set(book, set, copy);
        }
    }

    pub fn delete_set(&mut self, book: u8, set: u8) {
        self.replace_set(book, set, vec![Macro::default(); MACROS_PER_SET]);
    }

    fn replace_set(&mut self, book: u8, set: u8, macros: Vec<Macro>) {
        let index = Self::set_index(book, set);
        self.sets.insert(index, macros);
        if !self.dirty.contains(&index) {
            self.dirty.push(index);
        }
    }

    /// Clear a book's ten sets and return its name to "BookNN".
    pub fn delete_book(&mut self, book: u8) {
        for set in 0..SETS_PER_BOOK {
            let index = Self::set_index(book, set);
            self.sets
                .insert(index, vec![Macro::default(); MACROS_PER_SET]);
            if !self.dirty.contains(&index) {
                self.dirty.push(index);
            }
        }
        self.set_book_name(book, Self::default_book_name(book));
    }
}

/// The bar shown while Ctrl or Alt is held, or while a pad palette function
/// latched it open; `row` is `None` when hidden.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MacroBarState {
    pub row: Option<MacroRow>,
    pub cursor: u8,
    /// The palette a pad trigger left open after its release.
    pub latched: Option<MacroRow>,
    /// The cursor each row was left on, Ctrl then Alt.
    row_cursors: [u8; 2],
}

impl MacroBarState {
    /// Show `row` with the cursor where the last hold of that row left it.
    pub fn show(&mut self, row: MacroRow) {
        if self.row != Some(row) {
            self.row = Some(row);
            self.cursor = self.row_cursors[usize::from(row == MacroRow::Alt)];
        }
    }

    pub fn hide(&mut self) {
        self.row = None;
    }

    /// Latch `row` open; the same row again closes it.
    pub fn toggle_latch(&mut self, row: MacroRow) {
        self.latched = (self.latched != Some(row)).then_some(row);
    }

    pub fn step_cursor(&mut self, forward: bool) {
        self.cursor = if forward {
            (self.cursor + 1) % SLOTS_PER_ROW
        } else {
            (self.cursor + SLOTS_PER_ROW - 1) % SLOTS_PER_ROW
        };
        if let Some(row) = self.row {
            self.row_cursors[usize::from(row == MacroRow::Alt)] = self.cursor;
        }
    }
}

/// The help bar's title and text while the bar shows, else `None`.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct MacroBarHelp(pub Option<(String, String)>);

pub fn bar_help(state: &MacroBarState, library: &MacroLibrary) -> Option<(String, String)> {
    let row = state.row?;
    let title = library
        .active_macro(row.base() + usize::from(state.cursor))
        .map(|m| ffxi_proto::text::display(&m.name))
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

/// Compact slot pitch over Full, from the paired reference frames.
const COMPACT_SCALE: f32 = 0.55;
/// Space between the HP/MP/TP panel and a palette that sits beside it.
const VITALS_GAP: Length = space::GUTTER;

/// Config > Misc. 2 Macro Palette Size.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MacroPaletteSize {
    #[default]
    Full,
    Compact,
}

impl MacroPaletteSize {
    pub fn cell_width(self) -> Length {
        match self {
            Self::Full => menu_field::CELL_WIDTH,
            Self::Compact => menu_field::CELL_WIDTH
                .plus(menu_field::CELL_GAP)
                .times(COMPACT_SCALE)
                .plus(-menu_field::CELL_GAP),
        }
    }
}

/// Config > Misc. 2 Macro Palette Position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MacroPalettePosition {
    #[default]
    Dynamic,
    Static,
}

/// The confirmed Config choices. The default is the observed Full Dynamic.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MacroPaletteLayout {
    pub size: MacroPaletteSize,
    pub position: MacroPalettePosition,
}

impl MacroPaletteLayout {
    /// Whether the row starts right of the HP/MP/TP panel's span.
    pub fn reserves_vitals(self, vitals_shown: bool, countdown_shown: bool) -> bool {
        match self.position {
            MacroPalettePosition::Dynamic => vitals_shown || countdown_shown,
            MacroPalettePosition::Static => true,
        }
    }

    /// Distance from the viewport's left edge to the palette's frame.
    pub fn left_inset(self, vitals_shown: bool, countdown_shown: bool) -> Length {
        if self.reserves_vitals(vitals_shown, countdown_shown) {
            space::MARGIN
                .plus(crate::hud::combat_vitals_presentation::PANEL_WIDTH)
                .plus(VITALS_GAP)
        } else {
            space::MARGIN
        }
    }
}

/// Presents [`MacroBarState`] over [`MacroLibrary`] and publishes the help
/// bar content. Input and execution belong to the client's macro owner.
pub struct MacroBarPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl MacroBarPlugin {
    /// `schedule` spawns the bar and must run at each entry to the game, because the host
    /// despawns `InGameEntity` roots at each exit.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for MacroBarPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MenuFieldPlugin>() {
            app.add_plugins(MenuFieldPlugin);
        }
        if !app.is_plugin_added::<SharedCursorArtPlugin>() {
            app.add_plugins(SharedCursorArtPlugin);
        }
        app.init_resource::<MacroLibrary>()
            .init_resource::<MacroBarState>()
            .init_resource::<MacroBarHelp>()
            .init_resource::<MacroPaletteLayout>()
            .add_systems(self.spawn_schedule, spawn_macro_bar)
            .add_systems(
                Update,
                (update_macro_bar, layout_macro_bar)
                    .chain()
                    .after(CombatVitalsPresentationSet)
                    .after(ObjectiveUtilitySet::Present),
            );
    }
}

/// The reference pointer of the palette is half the size of a list pointer and stands beside the
/// macro name: docs/countdown-palette-charge-line-placements-paired-implement-d433-w159-20261226.json.
const POINTER_BELOW_CELL_TOP: Length = Length::points(9.0);

#[derive(Component)]
struct MacroBarPointer(u8);

fn spawn_macro_bar(mut commands: Commands) {
    let (mut strip, fill, chrome) = menu_field::cell_strip();
    strip.position_type = PositionType::Absolute;
    strip.top = space::BELOW_TOP_ROW.val();
    strip.left = space::MARGIN.val();
    strip.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            MacroBarRoot,
            strip,
            fill,
            chrome,
            ZIndex(crate::hud::item_ui::WINDOW_Z),
        ))
        .with_children(|row| {
            for i in 0..SLOTS_PER_ROW {
                let (state, mut node, fill, border, shadow) = menu_field::cell();
                node.flex_direction = FlexDirection::Column;
                node.align_items = AlignItems::Stretch;
                node.justify_content = JustifyContent::SpaceBetween;
                row.spawn((MacroBarCell(i), state, node, fill, border, shadow))
                    .with_children(|cell| {
                        // The name clips itself: a clipping cell would cut
                        // its pointer.
                        cell.spawn(Node {
                            overflow: Overflow::clip_x(),
                            ..default()
                        })
                        .with_children(|name| {
                            // Upright body face; only the key legend is
                            // oblique in the reference.
                            name.spawn((
                                MacroBarName(i),
                                Text::new(""),
                                text_font(crate::hud::style::text_size::VALUE),
                                TextColor(theme::TEXT),
                                TextLayout::no_wrap(),
                            ));
                        });
                        cell.spawn((
                            MacroBarKey(i),
                            MenuLabelFace,
                            Text::new(""),
                            text_font(crate::hud::style::text_size::SMALL),
                            TextColor(theme::TEXT),
                            Node {
                                align_self: AlignSelf::FlexEnd,
                                ..default()
                            },
                        ));
                        menu_cell_art::spawn_small_pointer(
                            cell,
                            MacroBarPointer(i),
                            menu_field::CELL_BEVEL,
                            POINTER_BELOW_CELL_TOP,
                        );
                    });
            }
        });
}

/// Applies the confirmed size and position to the one row.
fn layout_macro_bar(
    layout: Res<MacroPaletteLayout>,
    vitals: Option<Res<CombatVitalsFrame>>,
    countdown: Option<Res<ObjectiveCountdownShown>>,
    mut root_q: Query<&mut Node, (With<MacroBarRoot>, Without<MacroBarCell>)>,
    mut cell_q: Query<&mut Node, With<MacroBarCell>>,
) {
    let vitals_shown = vitals.as_ref().is_some_and(|frame| frame.0.is_some());
    let countdown_shown = countdown.is_some_and(|shown| shown.0);
    let left = layout.left_inset(vitals_shown, countdown_shown).val();
    let width = layout.size.cell_width().val();
    if let Ok(mut root) = root_q.single_mut() {
        if root.left != left {
            root.left = left;
        }
    }
    for mut cell in &mut cell_q {
        if cell.width != width {
            cell.width = width;
        }
    }
}

#[allow(clippy::type_complexity)]
fn update_macro_bar(
    state: Res<MacroBarState>,
    library: Res<MacroLibrary>,
    mut help: ResMut<MacroBarHelp>,
    mut root_q: Query<&mut Node, With<MacroBarRoot>>,
    mut cell_q: Query<(&MacroBarCell, &mut MenuField)>,
    mut name_q: Query<(&MacroBarName, &mut Text), Without<MacroBarKey>>,
    mut key_q: Query<(&MacroBarKey, &mut Text, &mut TextColor), Without<MacroBarName>>,
    mut pointer_q: Query<(&MacroBarPointer, &mut Visibility)>,
) {
    if !state.is_changed() && !library.is_changed() {
        return;
    }
    let next_help = bar_help(&state, &library);
    if help.0 != next_help {
        help.0 = next_help;
    }
    for (pointer, mut visibility) in &mut pointer_q {
        visibility.set_if_neq(if state.row.is_some() && pointer.0 == state.cursor {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let Ok(mut root) = root_q.single_mut() else {
        return;
    };
    let Some(row) = state.row else {
        root.display = Display::None;
        for (_, mut field) in &mut cell_q {
            MenuField::set(&mut field, false, false);
        }
        return;
    };
    root.display = Display::Flex;
    for (cell, mut field) in &mut cell_q {
        let on_cursor = cell.0 == state.cursor;
        MenuField::set(&mut field, on_cursor, false);
    }
    for (name, mut text) in &mut name_q {
        let label = library
            .active_macro(row.base() + usize::from(name.0))
            .map(|m| ffxi_proto::text::display(&m.name))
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
            FOCUS_TINT
        } else {
            theme::TEXT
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
    fn compact_slot_pitch_is_about_55_percent_of_full() {
        let pitch = |size: MacroPaletteSize| size.cell_width().plus(menu_field::CELL_GAP).pt();
        let ratio = pitch(MacroPaletteSize::Compact) / pitch(MacroPaletteSize::Full);
        assert!((ratio - 0.55).abs() < 1e-4);
    }

    #[test]
    fn a_second_entry_to_the_game_spawns_the_bar_again() {
        use kuluu_render_core::components::InGameEntity;
        #[derive(bevy::ecs::schedule::ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
        struct Enter;
        let mut app = App::new();
        app.init_schedule(Enter)
            .add_plugins(MacroBarPlugin::new(Enter));
        let world = app.world_mut();
        for _ in 0..2 {
            world.run_schedule(Enter);
            let mut bars = world.query_filtered::<Entity, With<MacroBarRoot>>();
            assert_eq!(bars.iter(world).count(), 1);
            let roots: Vec<Entity> = world
                .query_filtered::<Entity, With<InGameEntity>>()
                .iter(world)
                .collect();
            for root in roots {
                world.despawn(root);
            }
        }
    }

    #[test]
    fn a_held_palette_is_one_framed_strip_of_cells_with_the_pointer_on_the_cursor() {
        let mut app = App::new();
        app.add_plugins(MenuFieldPlugin)
            .init_resource::<MacroLibrary>()
            .init_resource::<MacroBarState>()
            .init_resource::<MacroBarHelp>()
            .add_systems(Startup, spawn_macro_bar)
            .add_systems(Update, update_macro_bar);
        app.world_mut()
            .resource_mut::<MacroBarState>()
            .show(MacroRow::Ctrl);
        app.update();
        let root = app
            .world_mut()
            .query_filtered::<Entity, With<MacroBarRoot>>()
            .single(app.world())
            .unwrap();
        assert!(app
            .world()
            .get::<crate::hud::chrome::PanelChrome>(root)
            .is_some());
        let cells: Vec<Entity> = app.world().get::<Children>(root).unwrap().to_vec();
        assert_eq!(cells.len(), usize::from(SLOTS_PER_ROW));
        for &cell in &cells {
            let node = app.world().get::<Node>(cell).unwrap();
            assert_eq!(node.width, menu_field::CELL_WIDTH.val());
            assert_eq!(node.height, menu_field::CELL_HEIGHT.val());
        }
        let pointed = |app: &App| -> Vec<bool> {
            cells
                .iter()
                .map(|&cell| {
                    let children = app.world().get::<Children>(cell).unwrap();
                    children.iter().any(|child| {
                        app.world().get::<MacroBarPointer>(child).is_some()
                            && app.world().get::<Visibility>(child) == Some(&Visibility::Inherited)
                    })
                })
                .collect()
        };
        assert_eq!(pointed(&app), [&[true][..], &[false; 9]].concat());
        app.world_mut().resource_mut::<MacroBarState>().hide();
        app.update();
        assert_eq!(pointed(&app), [false; 10]);
    }

    #[test]
    fn cell_names_draw_upright_and_key_legends_oblique() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_macro_bar);
        app.update();
        let world = app.world_mut();
        let names: Vec<bool> = world
            .query_filtered::<Has<MenuLabelFace>, With<MacroBarName>>()
            .iter(world)
            .collect();
        assert_eq!(names, [false; SLOTS_PER_ROW as usize]);
        let keys: Vec<bool> = world
            .query_filtered::<Has<MenuLabelFace>, With<MacroBarKey>>()
            .iter(world)
            .collect();
        assert_eq!(keys, [true; SLOTS_PER_ROW as usize]);
    }

    /// Dynamic reserves the span while the vitals panel or the time-limit box
    /// shows, Static always.
    #[test]
    fn position_decides_when_the_row_clears_the_vitals_panel() {
        let dynamic = MacroPaletteLayout::default();
        let fixed = MacroPaletteLayout {
            position: MacroPalettePosition::Static,
            ..dynamic
        };
        let reserved = fixed.left_inset(false, false);
        assert_eq!(dynamic.left_inset(false, false), space::MARGIN);
        assert!(reserved.pt() >= space::MARGIN.pt() + 128.0);
        for (vitals, countdown) in [(true, false), (false, true), (true, true)] {
            assert_eq!(dynamic.left_inset(vitals, countdown), reserved);
            assert_eq!(fixed.left_inset(vitals, countdown), reserved);
        }
    }

    #[test]
    fn the_row_moves_with_the_time_limit_box_and_ignores_an_omitted_one() {
        fn left(app: &mut App) -> Val {
            app.update();
            let world = app.world_mut();
            world
                .query_filtered::<&Node, With<MacroBarRoot>>()
                .single(world)
                .unwrap()
                .left
        }
        let mut app = App::new();
        app.init_resource::<MacroPaletteLayout>()
            .add_systems(Startup, spawn_macro_bar)
            .add_systems(Update, layout_macro_bar);
        assert_eq!(left(&mut app), space::MARGIN.val(), "no box member");

        app.insert_resource(ObjectiveCountdownShown(true));
        let reserved = MacroPaletteLayout::default().left_inset(false, true);
        assert_eq!(left(&mut app), reserved.val());

        app.insert_resource(ObjectiveCountdownShown(false));
        assert_eq!(left(&mut app), space::MARGIN.val());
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

    /// The header follows the cursor slot, so a titled macro names itself and
    /// an untitled slot falls back to MacroPalette (kuluu-next-vxne.17).
    #[test]
    fn help_title_follows_the_cursor_slot() {
        let mut library = library_with(0, "Find");
        library.sets.get_mut(&0).unwrap()[1].name = "Pos".into();
        let mut state = MacroBarState::default();
        state.show(MacroRow::Ctrl);
        state.step_cursor(true);
        assert_eq!(bar_help(&state, &library).unwrap().0, "Pos");
        state.step_cursor(true);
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
    fn each_row_keeps_its_cursor_across_holds() {
        let mut state = MacroBarState::default();
        state.show(MacroRow::Ctrl);
        state.step_cursor(true);
        state.hide();
        state.show(MacroRow::Alt);
        assert_eq!(state.cursor, 0);
        state.step_cursor(false);
        state.hide();
        state.show(MacroRow::Ctrl);
        assert_eq!(state.cursor, 1);
        state.hide();
        state.show(MacroRow::Alt);
        assert_eq!(state.cursor, 9);
    }
}
