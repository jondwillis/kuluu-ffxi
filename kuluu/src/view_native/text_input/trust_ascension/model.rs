//! The Celestite editor's state: the slot list (`fe_equip`), the owned list
//! (`fe_inven`) and which of them holds the keys. No Bevy UI.
//!
//! Identified binary FFXiMain 2026-11-02: the slot window handles its events at
//! 0x10117750, the list window at 0x10118260 and 0x1011830e, and the shared
//! commit is 0x10117b70. The observed keys, cursor rules, bytes and messages
//! are in docs/trust-ascension-editor-reference-observations-implement-084c-w54-20261224.json.

use ffxi_dat::item_dat::CelestiteGate;
use ffxi_proto::trust_ascension::{SLOTS, TYPES};
use kuluu_snapshot::CelestiteValues;

/// Highest Celestite index with an item record.
pub const CELESTITE_COUNT: u8 = 31;

/// Rows the list window draws at once.
pub const LIST_ROWS: usize = 11;

/// What the install says about one Celestite index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CelestiteInfo {
    pub name: String,
    pub description: String,
    pub gate: Option<CelestiteGate>,
}

/// The install's Celestite records; entry n is index n, and entry 0 is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CelestiteCatalogue(pub Vec<CelestiteInfo>);

impl CelestiteCatalogue {
    pub fn get(&self, index: u8) -> Option<&CelestiteInfo> {
        self.0.get(usize::from(index)).filter(|_| index > 0)
    }

    /// Whether the item's level and type gate admit this character in `kind`.
    pub fn admits(&self, index: u8, kind: usize, main_level: u8) -> bool {
        self.get(index)
            .and_then(|info| info.gate)
            .is_some_and(|gate| main_level >= gate.level && gate.types & (1 << (kind + 1)) != 0)
    }
}

/// The facts an input is judged against.
pub struct EditorContext<'a> {
    /// None until an s2c 0x08F arrives in this zone.
    pub table: Option<&'a CelestiteValues>,
    pub main_level: u8,
    pub catalogue: &'a CelestiteCatalogue,
}

impl EditorContext<'_> {
    /// The list window's rows: every owned index, ascending.
    pub fn owned(&self) -> Vec<u8> {
        let Some(table) = self.table else {
            return Vec::new();
        };
        (1..=CELESTITE_COUNT)
            .filter(|&n| table.owned[usize::from(n / 8)] >> (n % 8) & 1 == 1)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    Slots,
    List,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorInput {
    Up,
    Down,
    /// Pages the list; the slot window ignores it.
    Left,
    Right,
    PrevType,
    NextType,
    Confirm,
    Cancel,
    SwitchWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorEffect {
    MoveSound,
    ConfirmSound,
    CancelSound,
    ErrorSound,
    SwitchSound,
    /// "That command cannot be used outside of your Mog House."
    RefuseOutside,
    Register {
        kind: u8,
        slots: [u8; SLOTS],
    },
    Close,
}

/// How the list window draws one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    /// Picked, waiting for a slot.
    Pending,
    /// In one of this type's slots.
    Equipped,
    Usable,
    Unusable,
}

/// One open editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editor {
    /// 0 tank to 5 support.
    pub kind: usize,
    /// In the Mog House and not a monipulator when the editor opened.
    pub editable: bool,
    pub focus: Focus,
    pub slot: usize,
    pub row: usize,
    /// The first list row on screen.
    pub top: usize,
    /// The slot picked first, waiting for a list row.
    pub recorded: Option<usize>,
    /// The Celestite picked first, waiting for a slot.
    pub pending: Option<u8>,
}

impl Editor {
    pub fn new(kind: usize, editable: bool) -> Self {
        Self {
            kind,
            editable,
            focus: Focus::Slots,
            slot: 0,
            row: 0,
            top: 0,
            recorded: None,
            pending: None,
        }
    }

    fn equipped(&self, context: &EditorContext, slot: usize) -> u8 {
        context
            .table
            .map_or(0, |table| table.equipped[self.kind][slot])
    }

    /// The level badge of a slot; 0 is locked.
    pub fn slot_level(&self, context: &EditorContext, slot: usize) -> u8 {
        context.table.map_or(0, |table| table.kind[self.kind][slot])
    }

    pub fn row_state(&self, context: &EditorContext, index: u8) -> RowState {
        if self.pending == Some(index) {
            RowState::Pending
        } else if (0..SLOTS).any(|slot| self.equipped(context, slot) == index) {
            RowState::Equipped
        } else if context
            .catalogue
            .admits(index, self.kind, context.main_level)
        {
            RowState::Usable
        } else {
            RowState::Unusable
        }
    }

    /// The c2s 0x0C5 that puts `index` (0 clears) in `slot`. A Celestite already
    /// in another slot of the type moves. The table itself does not change until
    /// the server sends it again.
    fn register(&self, context: &EditorContext, slot: usize, index: u8) -> Option<EditorEffect> {
        let mut slots = context.table?.equipped[self.kind];
        if index != 0 {
            if let Some(at) = slots.iter().position(|&held| held == index) {
                slots[at] = 0;
            }
        }
        slots[slot] = index;
        Some(EditorEffect::Register {
            kind: self.kind as u8,
            slots,
        })
    }

    /// The pick of `index` into `slot`: the same Celestite clears it.
    fn commit(&self, context: &EditorContext, slot: usize, index: u8) -> Option<[EditorEffect; 2]> {
        let index = if self.equipped(context, slot) == index {
            0
        } else {
            index
        };
        self.register(context, slot, index)
            .map(|send| [send, EditorEffect::ConfirmSound])
    }

    /// The last open slot of this type, where the slot cursor stops; 0 when
    /// none is open.
    fn last_open(&self, context: &EditorContext) -> usize {
        (0..SLOTS)
            .rev()
            .find(|&slot| self.slot_level(context, slot) > 0)
            .unwrap_or(0)
    }

    /// Moves the list by one window, keeping the cursor on its screen row.
    fn page(&mut self, back: bool, count: usize) -> bool {
        let top = if back {
            self.top.saturating_sub(LIST_ROWS)
        } else {
            (self.top + LIST_ROWS).min(count.saturating_sub(LIST_ROWS))
        };
        if top == self.top {
            return false;
        }
        self.row = top + (self.row - self.top);
        self.top = top;
        true
    }

    /// Moves the list cursor and scrolls it into view.
    fn set_row(&mut self, row: usize) {
        self.row = row;
        self.top = self.top.clamp(row.saturating_sub(LIST_ROWS - 1), row);
    }

    pub fn input(&mut self, input: EditorInput, context: &EditorContext) -> Vec<EditorEffect> {
        let owned = context.owned();
        self.set_row(self.row.min(owned.len().saturating_sub(1)));
        match input {
            EditorInput::Up | EditorInput::Down => {
                // Neither window wraps.
                let (at, last) = match self.focus {
                    Focus::Slots => (self.slot, self.last_open(context)),
                    Focus::List => (self.row, owned.len().saturating_sub(1)),
                };
                let to = if input == EditorInput::Up {
                    at.saturating_sub(1)
                } else {
                    (at + 1).min(last)
                };
                if to == at {
                    return Vec::new();
                }
                match self.focus {
                    Focus::Slots => self.slot = to,
                    Focus::List => self.set_row(to),
                }
                vec![EditorEffect::MoveSound]
            }
            EditorInput::Left | EditorInput::Right => {
                let paged =
                    self.focus == Focus::List && self.page(input == EditorInput::Left, owned.len());
                if paged {
                    vec![EditorEffect::MoveSound]
                } else {
                    Vec::new()
                }
            }
            // The list window swallows the type keys.
            EditorInput::PrevType | EditorInput::NextType => {
                if self.focus == Focus::List {
                    return Vec::new();
                }
                let step = if input == EditorInput::PrevType {
                    TYPES - 1
                } else {
                    1
                };
                self.kind = (self.kind + step) % TYPES;
                self.slot = self.slot.min(self.last_open(context));
                vec![EditorEffect::MoveSound]
            }
            EditorInput::SwitchWindow => {
                if self.recorded.is_some() || self.pending.is_some() {
                    return Vec::new();
                }
                self.focus = match self.focus {
                    Focus::Slots => Focus::List,
                    Focus::List => Focus::Slots,
                };
                vec![EditorEffect::SwitchSound]
            }
            EditorInput::Cancel => {
                let waiting = match self.focus {
                    Focus::Slots => self.pending.take().map(|_| Focus::List),
                    Focus::List => self.recorded.take().map(|_| Focus::Slots),
                };
                match waiting {
                    Some(focus) => {
                        self.focus = focus;
                        vec![EditorEffect::CancelSound]
                    }
                    // Closing pops the menu level, which sounds by itself.
                    None => vec![EditorEffect::Close],
                }
            }
            EditorInput::Confirm => match self.focus {
                Focus::Slots => self.confirm_slot(context, &owned),
                Focus::List => self.confirm_row(context, &owned),
            },
        }
    }

    fn confirm_slot(&mut self, context: &EditorContext, owned: &[u8]) -> Vec<EditorEffect> {
        if self.slot_level(context, self.slot) == 0 {
            return vec![EditorEffect::ErrorSound];
        }
        if let Some(index) = self.pending {
            if !self.editable {
                return vec![EditorEffect::RefuseOutside, EditorEffect::ErrorSound];
            }
            return match self.commit(context, self.slot, index) {
                Some(effects) => {
                    self.pending = None;
                    self.focus = Focus::List;
                    effects.to_vec()
                }
                None => vec![EditorEffect::ErrorSound],
            };
        }
        if self.recorded.is_none() {
            self.recorded = Some(self.slot);
            let held = self.equipped(context, self.slot);
            self.set_row(owned.iter().position(|&n| n == held).unwrap_or(0));
            self.focus = Focus::List;
        }
        vec![EditorEffect::ConfirmSound]
    }

    fn confirm_row(&mut self, context: &EditorContext, owned: &[u8]) -> Vec<EditorEffect> {
        let Some(&index) = owned.get(self.row) else {
            return Vec::new();
        };
        if !self.editable {
            return vec![EditorEffect::RefuseOutside, EditorEffect::ErrorSound];
        }
        if self.row_state(context, index) == RowState::Unusable {
            return vec![EditorEffect::ErrorSound];
        }
        if let Some(slot) = self.recorded {
            return match self.commit(context, slot, index) {
                Some(effects) => {
                    self.recorded = None;
                    self.focus = Focus::Slots;
                    effects.to_vec()
                }
                None => vec![EditorEffect::ErrorSound],
            };
        }
        if self.pending.is_some() {
            return Vec::new();
        }
        self.pending = Some(index);
        if let Some(slot) = (0..SLOTS).find(|&slot| self.equipped(context, slot) == index) {
            self.slot = slot;
        }
        self.focus = Focus::Slots;
        vec![EditorEffect::ConfirmSound]
    }
}
