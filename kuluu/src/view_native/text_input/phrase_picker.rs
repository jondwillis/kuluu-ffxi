//! The auto-translate phrase picker of the chat line: Tab opens the category
//! list, or one flat list of the entries that start with the word before the
//! cursor. Enter opens a category or puts one token in the draft. The keys
//! and the lists are those observed for kuluu-next-3l5b.

use super::*;
use crate::view_native::DatRootRes;

use ffxi_dat::phrase_dictionary::PhraseGroup;
use ffxi_proto::autotranslate::draft_token;
use kuluu_render::hud::phrase_picker::{PhrasePickerView, PHRASE_PAGE_ROWS};

/// Columns of a list label; a longer one ends in `...`.
const LABEL_COLUMNS: usize = 24;
const ELLIPSIS: &str = "...";
/// The two categories after the dictionary's own. Their entries are not yet
/// observed, so they open nothing (kuluu-next-kg6z).
const RUNTIME_CATEGORIES: [&str; 2] = ["Key Items", "Items"];

/// Owns picker focus, navigation and confirmation while the list is open.
/// Without it Tab does nothing in the chat line.
pub struct PhrasePickerPlugin;

impl Plugin for PhrasePickerPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.init_resource::<PhrasePicker>()
            .init_resource::<PhrasePickerView>()
            .add_systems(
                Update,
                (
                    load_dictionary,
                    (close_without_a_chat_line, publish_view)
                        .chain()
                        .after(super::chat::ChatInputDispatchSet)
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

/// The reference capitalises the typed word in its own row only.
fn row_label(item: &Item) -> String {
    let mut letters = item.text.chars();
    match (&item.row, letters.next()) {
        (Row::Typed, Some(first)) => first.to_uppercase().chain(letters).collect(),
        _ => item.text.clone(),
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
            .map(|(index, name)| Item {
                text: category_label(name),
                row: Row::Category(index),
            })
            .collect()
    }

    fn phrases(&self, category: usize) -> Vec<Item> {
        let Some(group) = self.groups.get(category) else {
            return Vec::new();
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

    /// Entries and category names that start with `word`, ignoring case, one
    /// row for each text. A category name sorts by its bare name.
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
        sorted(found)
    }

    /// Opens the list for a draft. The word before the cursor leaves the draft
    /// at once: the reference does not put it back on Escape.
    fn open_for(&mut self, buffer: &mut ChatBuffer) {
        if self.groups.is_empty() {
            return;
        }
        let word = buffer.take_word_before_cursor();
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
            Row::Typed => {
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

    /// Takes a chat line key. `false` leaves it to the editor.
    pub(super) fn handle_key(
        &mut self,
        key: &Key,
        bindings: &Bindings,
        buffer: &mut ChatBuffer,
    ) -> bool {
        if self.open.is_none() {
            if *key != Key::Tab {
                return false;
            }
            self.open_for(buffer);
            return true;
        }
        if bindings.matches_logical(Action::ChatSubmit, key) {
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
            preview: list.items.get(list.cursor).map(|item| item.text.clone()),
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

fn close_without_a_chat_line(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    mut picker: ResMut<PhrasePicker>,
) {
    let generation = state.snapshot.zone_generation;
    let zoned = std::mem::replace(
        &mut picker.bypass_change_detection().zone_generation,
        generation,
    ) != generation;
    if picker.open.is_some() && (zoned || !matches!(*mode, InputMode::Chat(_))) {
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
            assert!(picker.handle_key(key, &bindings, buffer), "{key:?}");
        }
    }

    #[test]
    fn categories_then_sorted_phrases_then_one_token() {
        let mut picker = picker();
        let mut buffer = ChatBuffer::with_prefix("/p ");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(picker.view().position, Some((1, 4)));
        assert_eq!(
            picker.view().preview.as_deref(),
            Some("\u{3010}Greetings\u{3011}")
        );
        keys(&mut picker, &mut buffer, &[Key::ArrowUp]);
        assert_eq!(picker.view().position, Some((4, 4)));
        keys(&mut picker, &mut buffer, &[Key::ArrowDown, Key::Enter]);
        assert_eq!(
            picker.view().rows,
            ["All right!", "Hello!", "Nice to meet you."]
        );
        keys(&mut picker, &mut buffer, &[Key::PageDown]);
        assert_eq!(picker.view().position, Some((3, 3)));
        keys(&mut picker, &mut buffer, &[Key::Escape]);
        assert_eq!(picker.view().position, Some((1, 4)));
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
    fn a_word_with_no_match_opens_the_categories() {
        let mut picker = picker();
        let mut buffer = ChatBuffer::with_prefix("zzqx");
        keys(&mut picker, &mut buffer, &[Key::Tab]);
        assert_eq!(buffer.text, "");
        assert_eq!(picker.view().position, Some((1, 4)));
        keys(&mut picker, &mut buffer, &[Key::Backspace]);
        assert!(picker.open.is_none());
    }
}
