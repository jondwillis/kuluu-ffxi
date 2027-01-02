//! The auto-translate phrase picker of a line under edit, the chat line or a
//! macro line: Tab opens the category list, or one flat list of the entries
//! and player names that start with the word before the cursor. Enter opens a
//! category or puts one token or name in the line. The keys and the lists are
//! those observed for kuluu-next-3l5b; the names are
//! docs/charts/chat-name-completion.md.

use super::item_name_cache::ItemNameCache;
use super::*;
use crate::view_native::DatRootRes;

use ffxi_dat::key_item::KeyItemTable;
use ffxi_dat::phrase_dictionary::PhraseGroup;
use ffxi_proto::autotranslate::{draft_item_token, draft_key_item_token, draft_token};
use kuluu_render::hud::macro_editor::{edit_window_on_top, MacroEditDraft, FIELD_LINE1};
use kuluu_render::hud::phrase_picker::{PhrasePickerView, PHRASE_PAGE_ROWS};
use kuluu_snapshot::SceneSnapshot;

/// The longest word, in bytes, that player names are offered for.
const NAME_WORD_MAX: usize = crate::recent_tell_store::NAME_MAX_LEN;
/// Member slots of the reference's party table: a party and its alliance.
const PARTY_SLOTS: usize = 18;
/// Columns of a list label; a longer one ends in `...`.
const LABEL_COLUMNS: usize = 24;
const ELLIPSIS: &str = "...";
/// The two categories after the dictionary's own, built from the character and
/// the item-name cache.
const RUNTIME_CATEGORIES: [&str; 2] = ["Key Items", "Items"];
/// The place of Items among [`RUNTIME_CATEGORIES`].
const ITEMS_CATEGORY: usize = 1;
/// The Key Items list leaves these ids out and holds no more than this.
const HIDDEN_KEY_ITEMS: std::ops::RangeInclusive<u16> = 0x181..=0x183;
const KEY_ITEM_ROWS_MAX: usize = 254;
/// The reference lists no key item of these categories. Only these two and
/// "Permanent Key Items" have been observed
/// (docs/key-item-name-sections-implement-084c-w510-20261225.json).
const UNLISTED_KEY_ITEM_CATEGORIES: [&str; 2] = ["Magical Maps", "Active Effects"];

/// Owns picker focus, navigation and confirmation while the list is open.
/// Without it Tab does nothing in the chat line or a macro line.
pub struct PhrasePickerPlugin;

impl Plugin for PhrasePickerPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.init_resource::<PhrasePicker>()
            .init_resource::<PhrasePickerView>()
            .init_resource::<ItemNameCache>()
            .add_systems(
                Update,
                (
                    load_dictionary,
                    snapshot_runtime_lists
                        .before(super::chat::ChatInputDispatchSet)
                        .before(super::macros::MacroEditInputSet)
                        .run_if(in_state(AppPhase::InGame)),
                    (close_without_a_line, publish_view)
                        .chain()
                        .after(super::chat::ChatInputDispatchSet)
                        .after(super::macros::MacroEditInputSet)
                        .run_if(in_state(AppPhase::InGame)),
                ),
            )
            .add_systems(OnExit(AppPhase::InGame), close_picker);
    }
}

/// What a list row does.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Row {
    Category(usize),
    Phrase { category: u8, index: u8 },
    Item(u16),
    KeyItem(u16),
    Name,
    Typed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Item {
    text: String,
    row: Row,
}

#[derive(Debug)]
struct OpenList {
    /// The list a category was opened from, which Escape returns to; `None` on
    /// the list Tab opened.
    parent: Option<Box<OpenList>>,
    items: Vec<Item>,
    cursor: usize,
}

#[derive(Resource, Debug, Default)]
pub struct PhrasePicker {
    groups: Vec<PhraseGroup>,
    open: Option<OpenList>,
    zone_generation: u64,
    /// The runtime categories as they were while the picker was closed.
    key_items: Vec<(u16, String)>,
    items: Vec<(u16, String)>,
    /// [`player_names`] as it was while the picker was closed.
    names: Vec<String>,
}

/// The player names completion offers, in the reference's order: recent Tell
/// recipients newest first, the target, then the party table, the own party
/// ahead of the rest of the alliance.
fn player_names(recent: &[String], target: Option<u32>, snapshot: &SceneSnapshot) -> Vec<String> {
    let target = target.and_then(|id| {
        let entity = snapshot.entities.iter().find(|entity| entity.id == id)?;
        entity.name.as_ref()
    });
    let own_party = snapshot
        .party
        .iter()
        .find(|member| Some(member.id) == snapshot.self_char_id)
        .map_or(0, |member| member.party_no);
    let mut members: Vec<_> = snapshot
        .party
        .iter()
        .filter(|member| Some(member.id) != snapshot.self_char_id)
        .collect();
    members.sort_by_key(|member| (member.party_no != own_party, member.party_no));
    // The player holds the first slot, with or without a party.
    let slots = snapshot
        .char_name
        .iter()
        .chain(members.iter().filter_map(|member| member.name.as_ref()))
        .take(PARTY_SLOTS);
    recent
        .iter()
        .chain(target)
        .chain(slots)
        .filter(|name| !name.is_empty())
        .cloned()
        .collect()
}

/// The owned key items the picker lists, in the client's table order.
fn key_item_rows(owned: &[u16], table: &KeyItemTable) -> Vec<(u16, String)> {
    let mut rows: Vec<(u16, String)> = owned
        .iter()
        .filter(|id| !HIDDEN_KEY_ITEMS.contains(id))
        .filter(|&&id| {
            !table
                .category(id)
                .is_some_and(|category| UNLISTED_KEY_ITEM_CATEGORIES.contains(&category))
        })
        .filter_map(|&id| Some((id, table.lookup(id)?.to_owned())))
        .collect();
    rows.sort_by_key(|&(id, _)| table.row_rank(id));
    rows.truncate(KEY_ITEM_ROWS_MAX);
    rows
}

fn bracketed(name: &str) -> String {
    format!("\u{3010}{name}\u{3011}")
}

/// A category row. The reference brackets the two runtime lists with
/// tortoise-shell brackets, which Kuluu draws as square ones.
fn category_label(name: &str) -> String {
    if RUNTIME_CATEGORIES.contains(&name) {
        format!("[{name}]")
    } else {
        bracketed(name)
    }
}

/// The text of a row in the line under edit: its label, but the typed word as
/// it was typed.
fn preview(item: &Item) -> String {
    match item.row {
        Row::Typed => item.text.clone(),
        _ => row_label(item),
    }
}

/// The reference capitalises the first letter of every row and of the preview:
/// the dictionary's "limit" shows as "Limit".
fn row_label(item: &Item) -> String {
    let mut letters = item.text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

fn sorted(mut items: Vec<(String, Item)>) -> Vec<Item> {
    items.sort_by_cached_key(|(key, _)| key.to_lowercase());
    items.into_iter().map(|(_, item)| item).collect()
}

impl PhrasePicker {
    fn categories(&self) -> Vec<Item> {
        self.groups
            .iter()
            .map(|group| group.name.as_str())
            .chain(RUNTIME_CATEGORIES)
            .enumerate()
            // The reference leaves out an Items category with no item.
            .filter(|&(index, _)| {
                index != self.groups.len() + ITEMS_CATEGORY || !self.items.is_empty()
            })
            .map(|(index, name)| Item {
                text: category_label(name),
                row: Row::Category(index),
            })
            .collect()
    }

    /// A runtime category keeps the order of its list: key items are in table
    /// order and items are already in name order.
    fn runtime_rows(&self, category: usize) -> Vec<Item> {
        let (list, row): (_, fn(u16) -> Row) = match category.checked_sub(self.groups.len()) {
            Some(0) => (&self.key_items, Row::KeyItem),
            Some(1) => (&self.items, Row::Item),
            _ => return Vec::new(),
        };
        list.iter()
            .map(|(id, name)| Item {
                text: name.clone(),
                row: row(*id),
            })
            .collect()
    }

    fn phrases(&self, category: usize) -> Vec<Item> {
        let Some(group) = self.groups.get(category) else {
            return self.runtime_rows(category);
        };
        sorted(
            group
                .entries
                .iter()
                .map(|entry| {
                    let item = Item {
                        text: entry.text.clone(),
                        row: Row::Phrase {
                            category: group.id,
                            index: entry.index,
                        },
                    };
                    (entry.text.clone(), item)
                })
                .collect(),
        )
    }

    /// Entries, category names, cached item names and owned key item names that
    /// start with `word`, ignoring case. Each of the three sources gives one row
    /// for a text, so an item named like a dictionary entry gets its own row.
    /// Equal texts keep the dictionary row first. A category name sorts by its
    /// bare name.
    fn matches(&self, word: &str) -> Vec<Item> {
        let prefix = word.to_lowercase();
        let starts = |text: &str| text.to_lowercase().starts_with(&prefix);
        let mut seen = std::collections::HashSet::new();
        let mut found = Vec::new();
        for (position, group) in self.groups.iter().enumerate() {
            if starts(&group.name) {
                let item = Item {
                    text: bracketed(&group.name),
                    row: Row::Category(position),
                };
                if seen.insert(item.text.clone()) {
                    found.push((group.name.clone(), item));
                }
            }
            for entry in &group.entries {
                if starts(&entry.text) && seen.insert(entry.text.clone()) {
                    let item = Item {
                        text: entry.text.clone(),
                        row: Row::Phrase {
                            category: group.id,
                            index: entry.index,
                        },
                    };
                    found.push((entry.text.clone(), item));
                }
            }
        }
        let runtime: [(_, fn(u16) -> Row); 2] =
            [(&self.items, Row::Item), (&self.key_items, Row::KeyItem)];
        for (list, row) in runtime {
            let mut seen = std::collections::HashSet::new();
            for (id, name) in list {
                if starts(name) && seen.insert(name) {
                    let item = Item {
                        text: name.clone(),
                        row: row(*id),
                    };
                    found.push((name.clone(), item));
                }
            }
        }
        sorted(found)
    }

    /// The player names that start with `word`, ignoring case, each once and in
    /// their own order. A word over [`NAME_WORD_MAX`] bytes or no word has none.
    fn name_rows(&self, word: &str) -> Vec<Item> {
        if word.is_empty() || word.len() > NAME_WORD_MAX {
            return Vec::new();
        }
        let prefix = word.to_lowercase();
        let mut seen = std::collections::HashSet::new();
        self.names
            .iter()
            .filter(|name| name.to_lowercase().starts_with(&prefix) && seen.insert(*name))
            .map(|name| Item {
                text: name.clone(),
                row: Row::Name,
            })
            .collect()
    }

    /// Opens the list for a draft: the matches and the typed word, or every
    /// category when nothing matches, and then the player names. The word before
    /// the cursor leaves the draft at once: the reference does not put it back on
    /// Escape.
    fn open_for(&mut self, buffer: &mut ChatBuffer) {
        if self.groups.is_empty() {
            return;
        }
        let word = buffer.take_word_before_cursor();
        let names = self.name_rows(&word);
        let mut items = if word.is_empty() {
            Vec::new()
        } else {
            self.matches(&word)
        };
        if items.is_empty() {
            items = self.categories();
        } else {
            items.push(Item {
                text: word,
                row: Row::Typed,
            });
        }
        items.extend(names);
        self.open = Some(OpenList {
            parent: None,
            items,
            cursor: 0,
        });
    }

    fn confirm(&mut self, buffer: &mut ChatBuffer) {
        let Some(list) = self.open.as_ref() else {
            return;
        };
        let Some(item) = list.items.get(list.cursor) else {
            return;
        };
        match item.row {
            Row::Category(category) => {
                let items = self.phrases(category);
                if !items.is_empty() {
                    let parent = self.open.take().map(Box::new);
                    self.open = Some(OpenList {
                        parent,
                        items,
                        cursor: 0,
                    });
                }
            }
            Row::Phrase { category, index } => {
                buffer.insert_text(&draft_token(category, index).to_string());
                self.open = None;
            }
            Row::Item(id) => {
                buffer.insert_text(&draft_item_token(id).to_string());
                self.open = None;
            }
            Row::KeyItem(id) => {
                buffer.insert_text(&draft_key_item_token(id).to_string());
                self.open = None;
            }
            Row::Name | Row::Typed => {
                buffer.insert_text(&item.text);
                self.open = None;
            }
        }
    }

    fn back(&mut self) {
        self.open = self
            .open
            .take()
            .and_then(|list| list.parent)
            .map(|parent| *parent);
    }

    fn step(&mut self, by: isize) {
        if let Some(list) = &mut self.open {
            list.cursor =
                (list.cursor as isize + by).rem_euclid(list.items.len() as isize) as usize;
        }
    }

    fn page(&mut self, forward: bool) {
        if let Some(list) = &mut self.open {
            list.cursor = if forward {
                (list.cursor + PHRASE_PAGE_ROWS).min(list.items.len() - 1)
            } else {
                list.cursor.saturating_sub(PHRASE_PAGE_ROWS)
            };
        }
    }

    /// Closes the list and leaves the line as it is.
    pub(super) fn close(&mut self) {
        self.open = None;
    }

    #[cfg(test)]
    pub(super) fn with_groups(groups: Vec<PhraseGroup>) -> Self {
        Self {
            groups,
            ..Default::default()
        }
    }

    /// Takes a key of the line under edit. `false` leaves it to the editor.
    /// Whether the list is up and owns the line's input.
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub(super) fn handle_key(
        &mut self,
        key: &Key,
        bindings: &Bindings,
        buffer: &mut ChatBuffer,
        shift: bool,
    ) -> bool {
        if self.open.is_none() {
            if *key != Key::Tab {
                return false;
            }
            self.open_for(buffer);
            return true;
        }
        if *key == Key::Tab && shift {
            self.step(-1);
        } else if bindings.matches_logical(Action::ChatSubmit, key) {
            self.confirm(buffer);
        } else if bindings.matches_logical(Action::ChatExit, key) {
            self.back();
        } else if bindings.matches_logical_outside_text(Action::NavUp, key) {
            self.step(-1);
        } else if bindings.matches_logical_outside_text(Action::NavDown, key) || *key == Key::Tab {
            self.step(1);
        } else if *key == Key::PageUp {
            self.page(false);
        } else if *key == Key::PageDown {
            self.page(true);
        } else if bindings.matches_logical(Action::ChatBackspace, key) {
            let categories = self.open.as_ref().is_some_and(|list| {
                list.parent.is_none()
                    && matches!(
                        list.items.first(),
                        Some(Item {
                            row: Row::Category(_),
                            ..
                        })
                    )
            });
            if categories {
                self.open = None;
            }
        }
        true
    }

    fn view(&self) -> PhrasePickerView {
        let Some(list) = &self.open else {
            return PhrasePickerView::default();
        };
        let first = list.cursor / PHRASE_PAGE_ROWS * PHRASE_PAGE_ROWS;
        PhrasePickerView {
            position: Some((list.cursor + 1, list.items.len())),
            rows: list
                .items
                .iter()
                .skip(first)
                .take(PHRASE_PAGE_ROWS)
                .map(|item| clipped(&row_label(item)))
                .collect(),
            preview: list.items.get(list.cursor).map(preview),
        }
    }
}

fn clipped(text: &str) -> String {
    if text.chars().count() <= LABEL_COLUMNS {
        return text.to_owned();
    }
    let kept: String = text.chars().take(LABEL_COLUMNS - ELLIPSIS.len()).collect();
    format!("{kept}{ELLIPSIS}")
}

fn load_dictionary(root: Option<Res<DatRootRes>>, mut picker: ResMut<PhrasePicker>) {
    let Some(root) = root.filter(|root| root.is_changed()) else {
        return;
    };
    picker.open = None;
    picker.groups = root
        .0
        .as_deref()
        .and_then(ffxi_dat::phrase_dictionary::open)
        .unwrap_or_default();
}

/// Takes the runtime lists while the picker is closed, so an open list does not
/// change under the cursor.
fn snapshot_runtime_lists(
    root: Option<Res<DatRootRes>>,
    state: Res<SceneState>,
    cache: Res<ItemNameCache>,
    tells: Option<Res<crate::recent_tell_store::RecentTells>>,
    target: Option<Res<Target>>,
    mut key_names: Local<Option<KeyItemTable>>,
    mut listed: Local<Option<Vec<u16>>>,
    mut picker: ResMut<PhrasePicker>,
) {
    if picker.open.is_some() {
        return;
    }
    let root = root.as_ref().and_then(|root| root.0.as_deref());
    if key_names.is_none() {
        *key_names = root.map(KeyItemTable::open_from_root);
    }
    let picker = picker.bypass_change_detection();
    if cache.is_changed() {
        picker.items = cache.listed();
    }
    let named = state.is_changed()
        || tells.as_ref().is_some_and(|tells| tells.is_changed())
        || target.as_ref().is_some_and(|target| target.is_changed());
    if named {
        picker.names = player_names(
            tells
                .as_deref()
                .map(|tells| tells.names())
                .unwrap_or_default(),
            target.and_then(|target| target.id),
            &state.snapshot,
        );
    }
    let owned = &state.snapshot.key_items;
    let changed = state.is_changed() && listed.as_ref() != Some(owned);
    if let Some(table) = key_names.as_ref().filter(|_| changed) {
        picker.key_items = key_item_rows(owned, table);
        *listed = Some(owned.clone());
    }
}

fn close_without_a_line(
    mode: Res<InputMode>,
    draft: Option<Res<MacroEditDraft>>,
    state: Res<SceneState>,
    mut picker: ResMut<PhrasePicker>,
) {
    let generation = state.snapshot.zone_generation;
    let zoned = std::mem::replace(
        &mut picker.bypass_change_detection().zone_generation,
        generation,
    ) != generation;
    let macro_line = draft.is_some_and(|draft| draft.editing.is_some())
        && edit_window_on_top(&mode).is_some_and(|(_, _, _, field)| field >= FIELD_LINE1);
    if picker.open.is_some() && (zoned || !(matches!(*mode, InputMode::Chat(_)) || macro_line)) {
        picker.open = None;
    }
}

fn publish_view(picker: Res<PhrasePicker>, mut view: ResMut<PhrasePickerView>) {
    view.set_if_neq(picker.view());
}

fn close_picker(mut picker: ResMut<PhrasePicker>, mut view: ResMut<PhrasePickerView>) {
    picker.open = None;
    *view = PhrasePickerView::default();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::phrase_dictionary::Phrase;
    use ffxi_dat::{KeyItemText, KeyItemTextTable};

    fn key_table(rows: &[(u16, u8, &str)], categories: &[&str]) -> KeyItemTable {
        let entries = rows
            .iter()
            .map(|&(id, category, name)| {
                let row = KeyItemText {
                    category: 2,
                    section: Some(category),
                    name: name.into(),
                    plural: String::new(),
                    description: Vec::new(),
                };
                (id, row)
            })
            .collect();
        KeyItemTable::from_text(KeyItemTextTable::from_parts(
            entries,
            categories.iter().map(|&name| name.into()).collect(),
        ))
    }

    fn group(id: u8, name: &str, entries: &[&str]) -> PhraseGroup {
        PhraseGroup {
            id,
            name: name.into(),
            entries: entries
                .iter()
                .enumerate()
                .map(|(i, text)| Phrase {
                    index: i as u8 + 1,
                    text: (*text).into(),
                })
                .collect(),
        }
    }

    fn picker() -> PhrasePicker {
        PhrasePicker {
            groups: vec![
                group(
                    1,
                    "Greetings",
                    &["Nice to meet you.", "All right!", "Hello!"],
                ),
                group(2, "Helpers", &["Help me out!", "Hello!"]),
            ],
            ..Default::default()
        }
    }

    fn keys(picker: &mut PhrasePicker, buffer: &mut ChatBuffer, keys: &[Key]) {
        let bindings = Bindings::default();
        for key in keys {
            assert!(picker.handle_key(key, &bindings, buffer, false), "{key:?}");
        }
    }

    /// Names follow the dictionary matches and the typed word in their own
    /// order, once each, and Shift+Tab steps back with a wrap.
    #[test]
    fn names_follow_the_typed_word_and_shift_tab_steps_back() {
        let mut picker = picker();
        picker.names = ["Hilda", "Helga", "Hilda", "Ayame"]
            .map(String::from)
            .to_vec();
        let mut buffer = ChatBuffer::with_prefix("/t h");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        let rows = picker.view().rows;
        assert_eq!(rows[rows.len() - 3..], ["H", "Hilda", "Helga"]);
        assert!(!rows.contains(&"Ayame".to_string()));
        assert!(picker.handle_key(&Key::Tab, &Bindings::default(), &mut buffer, true));
        assert_eq!(picker.view().position, Some((rows.len(), rows.len())));
        keys(&mut picker, &mut buffer, &[Key::ArrowUp, Key::ArrowUp]);
        assert_eq!(picker.view().preview.as_deref(), Some("h"));
        keys(&mut picker, &mut buffer, &[Key::ArrowDown, Key::Enter]);
        assert_eq!(buffer.text, "/t Hilda");
    }

    #[test]
    fn a_word_over_fifteen_bytes_takes_no_name() {
        let mut picker = picker();
        picker.names = vec!["Abcdefghijklmnop".into()];
        assert_eq!(picker.name_rows("abcdefghijklmno").len(), 1);
        assert!(picker.name_rows("abcdefghijklmnop").is_empty());
        assert!(picker.name_rows("").is_empty());
    }

    #[test]
    fn name_sources_run_from_the_tell_list_to_the_own_party() {
        let member = |id, name: &str, party_no| kuluu_snapshot::PartyMember {
            id,
            act_index: 0,
            name: Some(name.into()),
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct: 0,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no,
            in_mog_house: false,
            is_level_sync: false,
        };
        let snapshot = SceneSnapshot {
            char_name: Some("Self".into()),
            self_char_id: Some(1),
            party: vec![
                member(3, "Allied", 1),
                member(1, "Self", 0),
                member(2, "Near", 0),
            ],
            ..Default::default()
        };
        assert_eq!(
            player_names(&["Told".into()], None, &snapshot),
            ["Told", "Self", "Near", "Allied"]
        );
    }

    #[test]
    fn runtime_categories_insert_item_and_key_item_tokens() {
        let mut picker = picker();
        picker.items = vec![(16535, "Bronze Sword".into())];
        let table = key_table(
            &[(1, 0, "Key 1"), (2, 0, "Key 2"), (0x182, 0, "Key 386")],
            &["Permanent Key Items"],
        );
        picker.key_items = key_item_rows(&[1, 0x182, 2], &table);
        assert_eq!(picker.key_items.len(), 2);
        let mut buffer = ChatBuffer::with_prefix("");
        keys(
            &mut picker,
            &mut buffer,
            &[Key::Tab, Key::ArrowUp, Key::Enter],
        );
        assert_eq!(picker.view().rows, ["Bronze Sword"]);
        keys(&mut picker, &mut buffer, &[Key::Enter]);
        keys(
            &mut picker,
            &mut buffer,
            &[Key::Tab, Key::ArrowUp, Key::ArrowUp, Key::Enter],
        );
        assert_eq!(picker.view().rows, ["Key 1", "Key 2"]);
        keys(&mut picker, &mut buffer, &[Key::Enter]);
        assert_eq!(
            buffer.text,
            format!("{}{}", draft_item_token(16535), draft_key_item_token(1))
        );
    }

    #[test]
    fn an_empty_items_category_is_not_listed() {
        let mut picker = picker();
        let mut buffer = ChatBuffer::with_prefix("");
        keys(&mut picker, &mut buffer, &[Key::Tab, Key::ArrowUp]);
        assert_eq!(picker.view().position, Some((3, 3)));
        assert_eq!(picker.view().preview.as_deref(), Some("[Key Items]"));
        picker.close();
        picker.items = vec![(16535, "Bronze Sword".into())];
        keys(&mut picker, &mut buffer, &[Key::Tab, Key::ArrowUp]);
        assert_eq!(picker.view().position, Some((4, 4)));
        assert_eq!(picker.view().preview.as_deref(), Some("[Items]"));
    }

    #[test]
    fn maps_and_active_effects_are_not_listed() {
        let table = key_table(
            &[
                (402, 1, "map of the Garlaige Citadel"),
                (520, 2, "Moghancement: Experience"),
                (606, 0, "limit breaker"),
            ],
            &["Permanent Key Items", "Magical Maps", "Active Effects"],
        );
        assert_eq!(
            key_item_rows(&[402, 520, 606], &table),
            [(606, "limit breaker".to_string())]
        );
    }

    /// The key items of the character observed in the reference.
    #[test]
    fn the_installed_key_item_rows_are_the_observed_eight() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        if KeyItemTextTable::open_from_root(&root).get(2544).is_none() {
            eprintln!("SKIP: install has no key item 2544");
            return;
        }
        let table = KeyItemTable::open_from_root(&root);
        let owned = [385, 402, 520, 606, 1738, 1739, 1740, 1741, 1742, 1743, 2544];
        let mut picker = picker();
        picker.key_items = key_item_rows(&owned, &table);
        assert_eq!(picker.key_items.len(), 8);
        let mut buffer = ChatBuffer::with_prefix("/s ");
        keys(
            &mut picker,
            &mut buffer,
            &[Key::Tab, Key::ArrowUp, Key::Enter],
        );
        assert_eq!(picker.view().position, Some((1, 8)));
        assert_eq!(picker.view().preview.as_deref(), Some("Limit breaker"));
        assert_eq!(
            picker.view().rows,
            [
                "Limit breaker",
                "Job breaker",
                "Job gesture: warrior",
                "Job gesture: monk",
                "Job gesture: white mage",
                "Job gesture: black mage",
                "Job gesture: red mage",
            ]
        );
        keys(&mut picker, &mut buffer, &[Key::PageDown]);
        assert_eq!(picker.view().preview.as_deref(), Some("Job gesture: thief"));
    }

    #[test]
    fn a_lower_case_entry_shows_a_capital_in_its_row_and_preview() {
        let mut picker = PhrasePicker {
            groups: vec![group(1, "Words", &["limit"])],
            key_items: vec![(606, "limit breaker".into())],
            ..Default::default()
        };
        let mut buffer = ChatBuffer::with_prefix("/s limit");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(picker.view().rows, ["Limit", "Limit breaker", "Limit"]);
        assert_eq!(picker.view().preview.as_deref(), Some("Limit"));
        keys(&mut picker, &mut buffer, &[Key::ArrowDown]);
        assert_eq!(picker.view().preview.as_deref(), Some("Limit breaker"));
    }

    #[test]
    fn categories_then_sorted_phrases_then_one_token() {
        let mut picker = picker();
        let mut buffer = ChatBuffer::with_prefix("/p ");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(picker.view().position, Some((1, 3)));
        assert_eq!(
            picker.view().preview.as_deref(),
            Some("\u{3010}Greetings\u{3011}")
        );
        keys(&mut picker, &mut buffer, &[Key::ArrowUp]);
        assert_eq!(picker.view().position, Some((3, 3)));
        keys(&mut picker, &mut buffer, &[Key::ArrowDown, Key::Enter]);
        assert_eq!(
            picker.view().rows,
            ["All right!", "Hello!", "Nice to meet you."]
        );
        keys(&mut picker, &mut buffer, &[Key::PageDown]);
        assert_eq!(picker.view().position, Some((3, 3)));
        keys(&mut picker, &mut buffer, &[Key::Escape]);
        assert_eq!(picker.view().position, Some((1, 3)));
        keys(&mut picker, &mut buffer, &[Key::Enter, Key::Enter]);
        assert!(picker.open.is_none());
        assert_eq!(buffer.text, format!("/p {}", draft_token(1, 2)));
    }

    #[test]
    fn a_typed_word_lists_its_matches_and_leaves_the_draft() {
        let mut picker = picker();
        let mut buffer = ChatBuffer::with_prefix("/p hel");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(buffer.text, "/p ");
        assert_eq!(
            picker.view().rows,
            ["Hello!", "Help me out!", "\u{3010}Helpers\u{3011}", "Hel"]
        );
        keys(
            &mut picker,
            &mut buffer,
            &[Key::ArrowDown, Key::ArrowDown, Key::Enter],
        );
        assert_eq!(picker.view().rows, ["Hello!", "Help me out!"]);
        keys(&mut picker, &mut buffer, &[Key::Escape]);
        assert_eq!(picker.view().position, Some((3, 4)));
        keys(&mut picker, &mut buffer, &[Key::Escape]);
        assert!(picker.open.is_none());
        assert_eq!(buffer.text, "/p ");
    }

    #[test]
    fn a_typed_prefix_of_a_cached_item_name_completes_to_the_item() {
        let mut picker = picker();
        picker.items = vec![(16535, "Bronze Sword".into()), (18276, "Excalibur".into())];
        let mut buffer = ChatBuffer::with_prefix("/s Excalib");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(picker.view().rows, ["Excalibur", "Excalib"]);
        keys(&mut picker, &mut buffer, &[Key::Enter]);
        assert!(picker.open.is_none());
        assert_eq!(buffer.text, format!("/s {}", draft_item_token(18276)));
    }

    #[test]
    fn item_matches_sort_into_the_one_flat_list_ignoring_case() {
        let mut picker = picker();
        picker.items = vec![(1, "Helm".into()), (2, "Hello!".into())];
        let mut buffer = ChatBuffer::with_prefix("HEL");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        // The item and the dictionary phrase with the same text each keep a row.
        assert_eq!(
            picker.view().rows,
            [
                "Hello!",
                "Hello!",
                "Helm",
                "Help me out!",
                "\u{3010}Helpers\u{3011}",
                "HEL"
            ]
        );
    }

    #[test]
    fn owned_key_item_names_sort_into_the_matches() {
        let mut picker = PhrasePicker {
            groups: vec![group(1, "Words", &["Limit points", "Limit"])],
            key_items: vec![(606, "Limit breaker".into())],
            ..Default::default()
        };
        let mut buffer = ChatBuffer::with_prefix("/s Limit");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(
            picker.view().rows,
            ["Limit", "Limit breaker", "Limit points", "Limit"]
        );
        keys(&mut picker, &mut buffer, &[Key::ArrowDown, Key::Enter]);
        assert_eq!(buffer.text, format!("/s {}", draft_key_item_token(606)));
    }

    #[test]
    fn an_item_with_a_dictionary_text_gets_its_own_row_after_the_phrase() {
        let mut picker = PhrasePicker {
            groups: vec![group(2, "Words", &["Linkshell"])],
            items: vec![(513, "Linkshell".into())],
            ..Default::default()
        };
        let mut buffer = ChatBuffer::with_prefix("/s Linkshell");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(picker.view().rows, ["Linkshell", "Linkshell", "Linkshell"]);
        keys(&mut picker, &mut buffer, &[Key::Enter]);
        assert_eq!(buffer.text, format!("/s {}", draft_token(2, 1)));

        let mut buffer = ChatBuffer::with_prefix("/s Linkshell");
        keys(
            &mut picker,
            &mut buffer,
            &[Key::Tab, Key::ArrowDown, Key::Enter],
        );
        assert_eq!(buffer.text, format!("/s {}", draft_item_token(513)));
    }

    #[test]
    fn a_word_that_only_names_match_lists_the_names_after_the_categories() {
        let mut picker = picker();
        picker.names = vec!["Zzqa".into(), "Zzqb".into()];
        let mut buffer = ChatBuffer::with_prefix("/s zzq");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(picker.view().position, Some((1, 5)));
        let last = &picker.open.as_ref().unwrap().items[3..];
        assert_eq!(
            last.iter().map(|i| &*i.text).collect::<Vec<_>>(),
            ["Zzqa", "Zzqb"]
        );
        keys(&mut picker, &mut buffer, &[Key::ArrowUp, Key::Enter]);
        assert_eq!(buffer.text, "/s Zzqb");
    }

    #[test]
    fn a_word_with_no_match_opens_the_categories() {
        let mut picker = picker();
        let mut buffer = ChatBuffer::with_prefix("zzqx");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(buffer.text, "");
        assert_eq!(picker.view().position, Some((1, 3)));
        keys(&mut picker, &mut buffer, &[Key::Backspace]);
        assert!(picker.open.is_none());
    }
}
