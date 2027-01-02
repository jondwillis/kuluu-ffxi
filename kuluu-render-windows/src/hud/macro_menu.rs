//! Macros command-menu shell.
//!
//! Observed in the reference: Macros opens Edit Macro and
//! Edit Equip. Set. Books are 2 pages of 20 and equipment sets 10 pages of 20.
//! Up/Down wrap inside a page; Left/Right turn the page, keep the row, and
//! wrap. Each list opens an Options level. The macro and equipment set
//! owners act on its rows.
use std::sync::LazyLock;

use bevy::prelude::*;

use kuluu_render_ui::input_mode::{InputMode, MenuKind};

pub const MACRO_ENTRIES: &[&str] = &["Edit Macro", "Edit Equip. Set"];
pub const MACRO_BOOK_OPTIONS: &[&str] = &["Confirm", "Change Name", "Copy", "Paste", "Delete"];
pub const EQUIP_SET_OPTIONS: &[&str] = &[
    "Edit",
    "Change Name",
    "Copy",
    "Paste",
    "Delete",
    "Use Current",
    "Equip",
    "Style Lock",
];

/// Rows of [`EQUIP_SET_OPTIONS`], in the order the reference lists them.
pub mod equip_set_option {
    pub const EDIT: usize = 0;
    pub const CHANGE_NAME: usize = 1;
    pub const COPY: usize = 2;
    pub const PASTE: usize = 3;
    pub const DELETE: usize = 4;
    pub const USE_CURRENT: usize = 5;
    pub const EQUIP: usize = 6;
    pub const STYLE_LOCK: usize = 7;
}

pub const PAGE_ROWS: usize = 20;
pub const BOOK_PAGES: u8 = 2;
pub const SET_PAGES: u8 = 10;

/// The reference help-bar title for the Macros row and its option levels.
pub const MACRO_HELP_TITLE: &str = "MacroPalette";
pub const MACROS_ROOT_HELP: &str =
    "Edit equipment sets and the user-defined macros in your macro palettes.";

fn leak_labels(count: usize, label: impl Fn(usize) -> String) -> Vec<&'static str> {
    (1..=count)
        .map(|n| &*Box::leak(label(n).into_boxed_str()))
        .collect()
}

static BOOK_LABELS: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| leak_labels(BOOK_PAGES as usize * PAGE_ROWS, |n| format!("Book{n:02}")));
static SET_LABELS: LazyLock<Vec<&'static str>> =
    LazyLock::new(|| leak_labels(SET_PAGES as usize * PAGE_ROWS, |n| format!("Set{n:03}")));

fn page_slice(labels: &'static [&'static str], page: u8) -> &'static [&'static str] {
    let start = page as usize * PAGE_ROWS;
    labels.get(start..start + PAGE_ROWS).unwrap_or(&[])
}

/// Rows of the macro kinds; `None` for other kinds.
pub fn macro_entries(kind: MenuKind) -> Option<&'static [&'static str]> {
    Some(match kind {
        MenuKind::Macros => MACRO_ENTRIES,
        MenuKind::MacroBooks { page } => page_slice(&BOOK_LABELS, page),
        MenuKind::MacroBookOptions { .. } => MACRO_BOOK_OPTIONS,
        MenuKind::EquipSets { page } => page_slice(&SET_LABELS, page),
        MenuKind::EquipSetOptions { .. } => EQUIP_SET_OPTIONS,
        _ => return None,
    })
}

pub fn macro_title(kind: MenuKind) -> Option<&'static str> {
    Some(match kind {
        MenuKind::Macros | MenuKind::MacroBooks { .. } => "Macro",
        MenuKind::EquipSets { .. } => "Equipment",
        MenuKind::MacroBookOptions { .. } | MenuKind::EquipSetOptions { .. } => "Options",
        _ => return None,
    })
}

/// Book Paste is drawn dim until a book is copied; the cursor still lands on
/// it.
pub fn macro_entry_dimmed(kind: MenuKind, label: &str, clipboard: bool) -> bool {
    matches!(kind, MenuKind::MacroBookOptions { .. }) && label == "Paste" && !clipboard
}

/// The same list kind on the next or previous page, wrapping.
pub fn turn_page(kind: MenuKind, forward: bool) -> Option<MenuKind> {
    let step = |page: u8, pages: u8| {
        if forward {
            (page + 1) % pages
        } else {
            (page + pages - 1) % pages
        }
    };
    Some(match kind {
        MenuKind::MacroBooks { page } => MenuKind::MacroBooks {
            page: step(page, BOOK_PAGES),
        },
        MenuKind::EquipSets { page } => MenuKind::EquipSets {
            page: step(page, SET_PAGES),
        },
        _ => return None,
    })
}

/// Zero-based book or set index under a list cursor.
pub fn list_index(page: u8, cursor: usize) -> u8 {
    (page as usize * PAGE_ROWS + cursor) as u8
}

fn set_label(set: u8) -> String {
    format!("Set{:03}", set as usize + 1)
}

/// The help line over the Edit Equip. Set container list
/// (docs/equip-set-and-macro-list-observation-implement-084c-w260-20261225.json).
const SELECT_STORAGE: &str = "Select a form of storage.";

/// The help-bar title of the set editor: the grid, the piece list and the
/// container list. The reference scrolls it in the title box.
const EQUIP_SETS_EDITOR_TITLE: &str = "Equipment Sets";

/// Settled reference help-bar (title, text) for the macro kinds. `library`
/// supplies the book names; without it the rows show "BookNN". `sets` supplies the stored set names.
pub fn macro_help(
    kind: MenuKind,
    cursor: usize,
    library: Option<&crate::hud::macro_bar::MacroLibrary>,
    sets: Option<&super::equip_set::EquipmentSets>,
) -> Option<(String, String)> {
    let set_name = |set: u8| {
        sets.and_then(|sets| sets.get(set))
            .map_or_else(|| set_label(set), |stored| stored.name.clone())
    };
    let label = macro_entries(kind)
        .and_then(|rows| rows.get(cursor))
        .copied()
        .unwrap_or("");
    let titled = |title: &str, text: &str| Some((title.to_string(), text.to_string()));
    match kind {
        MenuKind::Macros => titled(
            MACRO_HELP_TITLE,
            match label {
                "Edit Macro" => "Edit the user-defined macros in your macro palettes.",
                "Edit Equip. Set" => "Edit equipment sets.",
                _ => "",
            },
        ),
        // A name that is being typed shows here only once it is stored
        // (docs/charts/ui-menus-equipment-set-editor.md).
        MenuKind::MacroBooks { page } => {
            let book = list_index(page, cursor);
            let title = match library {
                Some(lib) => lib.book_label(book),
                None => label.to_string(),
            };
            Some((title, format!("Macro Book (#{})", usize::from(book) + 1)))
        }
        MenuKind::EquipSets { page } => Some((
            set_name(list_index(page, cursor)),
            format!(
                "Equipment Set (#{})",
                page as usize * PAGE_ROWS + cursor + 1
            ),
        )),
        MenuKind::MacroBookOptions { .. } => titled(
            MACRO_HELP_TITLE,
            match label {
                "Confirm" => "Edit macro book.",
                "Change Name" => "Edit name of macro book.",
                "Copy" => "Copy macro book.",
                "Paste" => "Paste macro book.",
                "Delete" => "Delete macro book.",
                _ => "",
            },
        ),
        MenuKind::EquipSetOptions { set } => titled(
            &set_name(set),
            match label {
                "Edit" => "Edit this equipment set.",
                "Change Name" => "Name this equipment set.",
                "Copy" => "Temporarily copy set.",
                "Paste" => "Paste copied set.",
                "Delete" => "Delete set.",
                "Use Current" => "Overwrite this set with the equipment you are currently wearing.",
                "Equip" => "Equip this set.",
                "Style Lock" => "Set appearance of own equipment to that of this item set.",
                _ => "",
            },
        ),
        // The grid help names the selected slot, as the reference's Edit
        // frame showed. A question keeps its Options row help (unobserved).
        MenuKind::EquipSetEdit { .. } => titled(
            EQUIP_SETS_EDITOR_TITLE,
            kuluu_render_core::equip_slot::EquipmentIndex::from_index(cursor as u8)
                .map_or("", super::equipment_screen::slot_help),
        ),
        MenuKind::EquipSetPiece { .. } => titled(
            EQUIP_SETS_EDITOR_TITLE,
            if super::equip_set::is_piece_action_row(cursor) {
                ""
            } else {
                kuluu_snapshot::prompt_text::SELECT_AN_ITEM
            },
        ),
        MenuKind::EquipSetStorage { .. } => titled(EQUIP_SETS_EDITOR_TITLE, SELECT_STORAGE),
        MenuKind::EquipSetConfirm { set, ask } => {
            use super::equip_set::EquipSetAsk;
            let row = match ask {
                EquipSetAsk::Paste => equip_set_option::PASTE,
                EquipSetAsk::Delete => equip_set_option::DELETE,
                EquipSetAsk::UseCurrent => equip_set_option::USE_CURRENT,
            };
            macro_help(MenuKind::EquipSetOptions { set }, row, library, sets)
        }
        MenuKind::MacroBookConfirm { book, ask } => {
            use super::macro_editor::MacroBookAsk;
            let row = match ask {
                MacroBookAsk::Paste => 3,
                MacroBookAsk::Delete => 4,
            };
            macro_help(MenuKind::MacroBookOptions { book }, row, library, sets)
        }
        _ => None,
    }
}

/// Reopening Edit Macro or Edit Equip. Set returns to the last book or set
/// (frames 23 and 37). Hosts order it in
/// [`super::command_menu::CommandMenuMemorySet`].
pub struct MacroMenuMemoryPlugin;

/// Last (page, row) of each list while it was on top.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacroMenuMemory {
    pub book: (u8, usize),
    pub set: (u8, usize),
}

impl Plugin for MacroMenuMemoryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MacroMenuMemory>().add_systems(
            Update,
            remember_macro_lists.in_set(super::command_menu::CommandMenuMemorySet),
        );
    }
}

fn remember_macro_lists(
    mut mode: ResMut<InputMode>,
    mut memory: ResMut<MacroMenuMemory>,
    mut was_on_top: Local<Option<MenuKind>>,
) {
    let top = match mode.bypass_change_detection() {
        InputMode::Menu(stack) => stack
            .current()
            .filter(|l| {
                matches!(
                    l.kind,
                    MenuKind::MacroBooks { .. } | MenuKind::EquipSets { .. }
                )
            })
            .map(|l| (l.kind, l.cursor)),
        _ => None,
    };
    let Some((kind, cursor)) = top else {
        *was_on_top = None;
        return;
    };
    let same_list =
        |a: MenuKind, b: MenuKind| std::mem::discriminant(&a) == std::mem::discriminant(&b);
    let opened = !was_on_top.is_some_and(|prev| same_list(prev, kind));
    *was_on_top = Some(kind);
    let (page, slot) = match kind {
        MenuKind::MacroBooks { page } => (page, &mut memory.book),
        MenuKind::EquipSets { page } => (page, &mut memory.set),
        _ => return,
    };
    if opened && page == 0 && cursor == 0 {
        let (page, row) = *slot;
        if (page, row) != (0, 0) {
            let restored = match kind {
                MenuKind::MacroBooks { .. } => MenuKind::MacroBooks { page },
                _ => MenuKind::EquipSets { page },
            };
            *was_on_top = Some(restored);
            if let InputMode::Menu(stack) = &mut *mode {
                if let Some(level) = stack.current_mut() {
                    level.kind = restored;
                    level.cursor = row;
                }
            }
        }
        return;
    }
    *slot = (page, cursor);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equip_set_option_rows_name_their_labels() {
        use equip_set_option::*;
        let rows = [
            (EDIT, "Edit"),
            (CHANGE_NAME, "Change Name"),
            (COPY, "Copy"),
            (PASTE, "Paste"),
            (DELETE, "Delete"),
            (USE_CURRENT, "Use Current"),
            (EQUIP, "Equip"),
        ];
        for (row, label) in rows {
            assert_eq!(EQUIP_SET_OPTIONS[row], label);
        }
    }

    #[test]
    fn pages_hold_twenty_numbered_rows() {
        let books = macro_entries(MenuKind::MacroBooks { page: 1 }).unwrap();
        assert_eq!((books.len(), books[0], books[19]), (20, "Book21", "Book40"));
        let sets = macro_entries(MenuKind::EquipSets { page: 9 }).unwrap();
        assert_eq!((sets[0], sets[19]), ("Set181", "Set200"));
    }

    #[test]
    fn pages_wrap_both_ways() {
        let books = |page| MenuKind::MacroBooks { page };
        assert_eq!(turn_page(books(1), true), Some(books(0)));
        assert_eq!(turn_page(books(0), false), Some(books(1)));
        let sets = |page| MenuKind::EquipSets { page };
        assert_eq!(turn_page(sets(0), false), Some(sets(9)));
        assert_eq!(turn_page(MenuKind::Macros, true), None);
    }

    #[test]
    fn a_renamed_set_heads_the_help_bar() {
        use crate::hud::equip_set::EquipmentSets;
        let mut sets = EquipmentSets::default();
        sets.rename(21, "Set022ABC".into());
        sets.naming = Some((21, "typing".into()));
        let title = |kind, row| macro_help(kind, row, None, Some(&sets)).unwrap().0;
        assert_eq!(title(MenuKind::EquipSets { page: 1 }, 1), "Set022ABC");
        assert_eq!(title(MenuKind::EquipSetOptions { set: 21 }, 0), "Set022ABC");
        assert_eq!(title(MenuKind::EquipSets { page: 1 }, 2), "Set023");
    }

    #[test]
    fn a_book_name_heads_the_help_bar_only_once_it_is_stored() {
        let mut library = crate::hud::macro_bar::MacroLibrary {
            naming: Some((19, "Book20ABC".into())),
            ..Default::default()
        };
        let title = |library: &_| {
            let books = MenuKind::MacroBooks { page: 0 };
            macro_help(books, 19, Some(library), None).unwrap().0
        };
        assert_eq!(title(&library), "Book20");
        library.rename_book(19, "Book20ABC".into());
        assert_eq!(title(&library), "Book20ABC");
    }

    #[test]
    fn help_matches_the_settled_reference_bar() {
        assert_eq!(
            macro_help(MenuKind::MacroBooks { page: 0 }, 19, None, None),
            Some(("Book20".into(), "Macro Book (#20)".into()))
        );
        assert_eq!(
            macro_help(MenuKind::EquipSets { page: 9 }, 19, None, None),
            Some(("Set200".into(), "Equipment Set (#200)".into()))
        );
        assert_eq!(
            macro_help(MenuKind::EquipSetOptions { set: 199 }, 5, None, None),
            Some((
                "Set200".into(),
                "Overwrite this set with the equipment you are currently wearing.".into()
            ))
        );
        assert_eq!(
            macro_help(MenuKind::Macros, 1, None, None),
            Some((MACRO_HELP_TITLE.into(), "Edit equipment sets.".into()))
        );
    }

    #[test]
    fn the_piece_list_help_is_empty_on_remove_and_keep_only() {
        let piece = MenuKind::EquipSetPiece { set: 0, slot: 0 };
        let help = |row| macro_help(piece, row, None, None).unwrap();
        for (row, text) in [
            (0, "Select an item."),
            (1, ""),
            (2, ""),
            (3, "Select an item."),
            (12, "Select an item."),
        ] {
            assert_eq!(help(row), ("Equipment Sets".into(), text.into()), "{row}");
        }
    }

    #[test]
    fn the_piece_list_asks_for_an_item_and_the_grid_names_its_slot() {
        let help = |kind| macro_help(kind, 0, None, None).unwrap().1;
        assert_eq!(
            help(MenuKind::EquipSetPiece { set: 0, slot: 0 }),
            "Select an item."
        );
        assert_eq!(
            help(MenuKind::EquipSetStorage { set: 0, slot: 0 }),
            "Select a form of storage."
        );
        assert_eq!(
            help(MenuKind::EquipSetEdit { set: 0 }),
            super::super::equipment_screen::slot_help(
                kuluu_render_core::equip_slot::EquipmentIndex::Main
            )
        );
    }

    #[test]
    fn the_set_editor_levels_are_titled_equipment_sets_and_options_keeps_the_set() {
        let title = |kind| macro_help(kind, 0, None, None).unwrap().0;
        for kind in [
            MenuKind::EquipSetEdit { set: 0 },
            MenuKind::EquipSetPiece { set: 0, slot: 0 },
            MenuKind::EquipSetStorage { set: 0, slot: 0 },
        ] {
            assert_eq!(title(kind), "Equipment Sets", "{kind:?}");
        }
        assert_eq!(title(MenuKind::EquipSetOptions { set: 0 }), "Set001");
    }

    fn app() -> App {
        let mut app = App::new();
        app.insert_resource(InputMode::World)
            .add_plugins(MacroMenuMemoryPlugin);
        app
    }

    fn top(app: &App) -> (MenuKind, usize) {
        match app.world().resource::<InputMode>() {
            InputMode::Menu(stack) => {
                let level = stack.current().unwrap();
                (level.kind, level.cursor)
            }
            _ => panic!("menu closed"),
        }
    }

    fn with_stack(app: &mut App, f: impl FnOnce(&mut kuluu_render_ui::input_mode::MenuStack)) {
        if let InputMode::Menu(stack) = &mut *app.world_mut().resource_mut::<InputMode>() {
            f(stack);
        }
    }

    #[test]
    fn reopening_a_list_restores_its_page_and_row() {
        let mut app = app();
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Menu(kuluu_render_ui::input_mode::MenuStack::root());
        with_stack(&mut app, |s| s.push(MenuKind::Macros));
        with_stack(&mut app, |s| s.push(MenuKind::MacroBooks { page: 0 }));
        app.update();
        assert_eq!(top(&app), (MenuKind::MacroBooks { page: 0 }, 0));
        with_stack(&mut app, |s| {
            let level = s.current_mut().unwrap();
            level.kind = MenuKind::MacroBooks { page: 1 };
            level.cursor = 19;
        });
        app.update();
        with_stack(&mut app, |s| {
            s.pop();
        });
        app.update();
        with_stack(&mut app, |s| s.push(MenuKind::MacroBooks { page: 0 }));
        app.update();
        assert_eq!(top(&app), (MenuKind::MacroBooks { page: 1 }, 19));
        // Equipment sets keep their own memory.
        with_stack(&mut app, |s| {
            s.pop();
            s.push(MenuKind::EquipSets { page: 0 });
        });
        app.update();
        assert_eq!(top(&app), (MenuKind::EquipSets { page: 0 }, 0));
    }
}
