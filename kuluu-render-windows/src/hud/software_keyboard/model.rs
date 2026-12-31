//! Keys, cursor and the text-entry actions, with no Bevy UI.

use bevy::prelude::*;
use ffxi_dat::menu_layout::MenuElement;

/// The menu name of the Full layout on non-Japanese clients.
pub const MENU_NAME: &str = "keypadus";

const ROWS: usize = 5;
/// Character keys of a row; the keys past them on the right are function keys.
const CHARACTER_COLUMNS: usize = 15;

/// The character keys, row by row. The reference draws the non-ASCII ones dim.
/// Shifted legends are unobserved: Shift changes the case of letters only.
const CHARACTERS: [&str; ROWS] = [
    "1234567890.,'\"&",
    "abcdefghijklm@#",
    "nopqrstuvwxyz()",
    "àáâäçèéêëìíîï[]",
    "ñòóôöùúûüœß«»!?",
];

/// The function keys in reading order, the order the reference places them.
const FUNCTION_KEYS: [KeyAction; 6] = [
    KeyAction::Backspace,
    KeyAction::Phrases,
    KeyAction::Tab,
    KeyAction::Shift,
    KeyAction::Space,
    KeyAction::Enter,
];

/// A semantic edit of the line that owns text entry. The chat line and the
/// macro line editor consume it; no key binding is involved.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub enum TextEntryAction {
    Insert(String),
    Backspace,
    CursorLeft,
    CursorRight,
    /// Open the auto-translate list, or step it when it is open.
    AutoTranslate,
    Commit,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardDirection {
    Left,
    Right,
    Up,
    Down,
}

/// One pad press on the open keyboard.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SoftwareKeyboardPress {
    Move(KeyboardDirection),
    Select,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Character(char),
    Backspace,
    /// The menu key, which opens the auto-translate categories.
    Phrases,
    Tab,
    Shift,
    Space,
    Enter,
}

impl KeyAction {
    pub fn legend(self, shift: bool) -> String {
        match self {
            Self::Character(c) if shift => c.to_ascii_uppercase().to_string(),
            Self::Character(c) => c.to_string(),
            Self::Backspace => "\u{2190}".to_string(),
            Self::Phrases => "\u{2261}".to_string(),
            Self::Tab => "TAB".to_string(),
            Self::Shift => "SHIFT".to_string(),
            Self::Space => "SPACE".to_string(),
            Self::Enter => "\u{21b5}".to_string(),
        }
    }

    pub fn enabled(self) -> bool {
        !matches!(self, Self::Character(c) if !c.is_ascii())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SoftwareKey {
    pub action: KeyAction,
    /// First grid column track and how many the key spans.
    pub column: usize,
    pub span: usize,
    pub row: usize,
    /// Indices of the keys the cursor moves to: left, right, up, down.
    links: [usize; 4],
}

/// The keyboard's grid, built from the client's menu record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardLayout {
    /// Keys in reading order, so index 0 is the key the cursor opens on.
    pub keys: Vec<SoftwareKey>,
    /// Column track widths and row track heights, in the record's layout units.
    pub columns: Vec<u16>,
    pub rows: Vec<u16>,
    /// The first column's x and the first row's y from the window's origin.
    pub origin: (u16, u16),
}

fn tracks(edges: &[u16]) -> Vec<u16> {
    edges.windows(2).map(|pair| pair[1] - pair[0]).collect()
}

impl KeyboardLayout {
    /// `None` when the record does not hold five rows of character keys and
    /// the six function keys, so a different install draws no wrong legends.
    pub fn from_elements(elements: &[MenuElement]) -> Option<Self> {
        let mut shown: Vec<&MenuElement> = elements.iter().filter(|e| e.links.is_some()).collect();
        shown.sort_by_key(|e| (e.y, e.x));

        let mut row_tops: Vec<u16> = shown.iter().map(|e| e.y).collect();
        row_tops.dedup();
        if row_tops.len() != ROWS {
            return None;
        }
        let mut column_edges: Vec<u16> = shown
            .iter()
            .flat_map(|e| [e.x, e.x.saturating_add(e.width)])
            .collect();
        column_edges.sort_unstable();
        column_edges.dedup();
        // Rows meet at the next row's top; the last one ends at its own height.
        let mut row_edges = row_tops.clone();
        row_edges.push(shown.iter().map(|e| e.y.saturating_add(e.height)).max()?);

        let index_of = |id: u8| shown.iter().position(|e| e.id == id);
        let mut functions = FUNCTION_KEYS.into_iter();
        let mut keys = Vec::with_capacity(shown.len());
        let mut in_row = (0, 0);
        for element in &shown {
            let row = row_tops.iter().position(|&y| y == element.y)?;
            if row != in_row.0 {
                if in_row.1 < CHARACTER_COLUMNS {
                    return None;
                }
                in_row = (row, 0);
            }
            let action = match CHARACTERS[row].chars().nth(in_row.1) {
                Some(c) => KeyAction::Character(c),
                None => functions.next()?,
            };
            in_row.1 += 1;
            let column = column_edges.binary_search(&element.x).ok()?;
            // TAB's record is narrow, but the reference draws its pill to the
            // right edge, as wide as the three keys below it.
            let end = match action {
                KeyAction::Tab => column_edges.len() - 1,
                _ => column_edges
                    .binary_search(&element.x.saturating_add(element.width))
                    .ok()?,
            };
            let links = element.links?;
            keys.push(SoftwareKey {
                action,
                column,
                span: end.checked_sub(column).filter(|&span| span > 0)?,
                row,
                links: [
                    index_of(links.left)?,
                    index_of(links.right)?,
                    index_of(links.up)?,
                    index_of(links.down)?,
                ],
            });
        }
        let complete = functions.next().is_none()
            && keys.len() == ROWS * CHARACTER_COLUMNS + FUNCTION_KEYS.len();
        if !complete {
            return None;
        }
        Some(Self {
            keys,
            columns: tracks(&column_edges),
            rows: tracks(&row_edges),
            origin: (*column_edges.first()?, *row_tops.first()?),
        })
    }
}

/// `None` until the install's record loads, and when it is missing: R1 then
/// opens nothing.
#[derive(Resource, Debug, Default, Clone)]
pub struct SoftwareKeyboardLayout(pub Option<KeyboardLayout>);

/// The text line the keyboard edits, which also places the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardOwner {
    Chat,
    MacroLine,
    /// Any other typed field. It takes the keyboard's actions as key presses.
    Field,
}

#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct SoftwareKeyboardState {
    owner: Option<KeyboardOwner>,
    cursor: usize,
    shift: bool,
    /// Whether pad presses go to the keyboard. False while another list, such
    /// as the auto-translate picker, is above it.
    pub captures_pad: bool,
}

impl SoftwareKeyboardState {
    pub fn owner(&self) -> Option<KeyboardOwner> {
        self.owner
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    pub fn shift(&self) -> bool {
        self.shift
    }

    pub fn open(&mut self, owner: KeyboardOwner) {
        *self = Self {
            owner: Some(owner),
            captures_pad: true,
            ..Self::default()
        };
    }

    pub fn close(&mut self) {
        *self = Self::default();
    }

    /// Applies one press. Commit and Cancel also close the keyboard.
    pub fn press(
        &mut self,
        press: SoftwareKeyboardPress,
        layout: &KeyboardLayout,
    ) -> Option<TextEntryAction> {
        self.owner?;
        let action = match press {
            SoftwareKeyboardPress::Move(direction) => {
                self.cursor = layout.keys.get(self.cursor)?.links[direction as usize];
                return None;
            }
            SoftwareKeyboardPress::Cancel => TextEntryAction::Cancel,
            SoftwareKeyboardPress::Select => {
                let key = layout.keys.get(self.cursor)?.action;
                if !key.enabled() {
                    return None;
                }
                match key {
                    KeyAction::Character(_) => TextEntryAction::Insert(key.legend(self.shift)),
                    KeyAction::Space => TextEntryAction::Insert(" ".to_string()),
                    KeyAction::Backspace => TextEntryAction::Backspace,
                    KeyAction::Phrases | KeyAction::Tab => TextEntryAction::AutoTranslate,
                    KeyAction::Enter => TextEntryAction::Commit,
                    KeyAction::Shift => {
                        self.shift = !self.shift;
                        return None;
                    }
                }
            }
        };
        if matches!(action, TextEntryAction::Commit | TextEntryAction::Cancel) {
            self.close();
        }
        Some(action)
    }
}
