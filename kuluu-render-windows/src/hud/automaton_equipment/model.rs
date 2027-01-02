//! Automaton equipment rules: capacity, list rows, fit and the edits a confirm makes.
//!
//! The rules come from the recorded reference observation (Bead kuluu-next-zdd.57) and the
//! installed puppet item DAT. Capacity per element is the frame's value plus the head's;
//! attachments use it up.

use ffxi_dat::item_dat::{ItemTable, PuppetItem};
use kuluu_snapshot::SelfAutomaton;

/// Element names in the order puppet item blocks pack them.
pub const ELEMENTS: [&str; 8] = [
    "Fire", "Ice", "Wind", "Earth", "Thunder", "Water", "Light", "Dark",
];
/// Packed-element index shown at each capacity row position: fire, earth, light, ice,
/// thunder, dark, wind, water.
pub const CAPACITY_ORDER: [usize; 8] = [0, 3, 6, 1, 4, 7, 2, 5];
/// Packed-element index shown at each detail grid position: fire, wind, thunder, light,
/// water, earth, ice, dark.
pub const DETAIL_ORDER: [usize; 8] = [0, 2, 4, 6, 5, 3, 1, 7];

pub const SLOT_HEAD: usize = 0;
pub const SLOT_FRAME: usize = 1;
pub const SLOT_COUNT: usize = 14;
/// Attachment slots, from the first after the frame to the last grid cell.
pub const ATTACHMENT_COUNT: usize = ffxi_proto::automaton::ATTACHMENT_SLOTS;
pub const GRID_COLUMNS: usize = 4;
/// Rows the list pane shows at once.
pub const LIST_ROWS: usize = 10;

const ID_FIRST: u16 = 0x2000;
const ID_END: u16 = 0x2200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PuppetEntry {
    pub id: u16,
    pub name: String,
    pub log_name: String,
    pub description: String,
    pub family: u8,
    pub elements: [u8; 8],
}

/// Every head, frame and attachment the item DAT defines, in item id order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PuppetCatalog {
    entries: Vec<PuppetEntry>,
}

impl PuppetCatalog {
    pub fn load(table: &ItemTable) -> Self {
        let entries = (ID_FIRST..ID_END)
            .filter_map(|id| {
                let puppet = table.puppet(id)?;
                let item = table.lookup(id)?;
                Some(PuppetEntry::new(id, puppet, item))
            })
            .collect();
        Self { entries }
    }

    pub fn from_entries(mut entries: Vec<PuppetEntry>) -> Self {
        entries.sort_by_key(|entry| entry.id);
        Self { entries }
    }

    pub fn get(&self, id: u16) -> Option<&PuppetEntry> {
        self.entries
            .binary_search_by_key(&id, |entry| entry.id)
            .ok()
            .map(|index| &self.entries[index])
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn of_slot(&self, slot: usize) -> impl Iterator<Item = &PuppetEntry> {
        let family = slot_family(slot);
        self.entries.iter().filter(move |entry| match family {
            SlotFamily::Head => entry.family == 0,
            SlotFamily::Frame => entry.family == 1,
            SlotFamily::Attachment => entry.family >= 2,
        })
    }
}

impl PuppetEntry {
    /// The kind of slot that takes the part.
    pub fn slot_family(&self) -> SlotFamily {
        match self.family {
            0 => SlotFamily::Head,
            1 => SlotFamily::Frame,
            _ => SlotFamily::Attachment,
        }
    }

    fn new(id: u16, puppet: PuppetItem, item: ffxi_dat::item_dat::ItemStatic) -> Self {
        Self {
            id,
            name: item.name,
            log_name: item.log_name,
            description: item.description,
            family: puppet.family,
            elements: puppet.elements,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotFamily {
    Head,
    Frame,
    Attachment,
}

pub fn slot_family(slot: usize) -> SlotFamily {
    match slot {
        SLOT_HEAD => SlotFamily::Head,
        SLOT_FRAME => SlotFamily::Frame,
        _ => SlotFamily::Attachment,
    }
}

/// Element capacity: the equipped frame's values plus the equipped head's.
pub fn capacity(catalog: &PuppetCatalog, automaton: &SelfAutomaton) -> [u8; 8] {
    let value = |slot, element| {
        automaton
            .item_in_slot(slot)
            .and_then(|id| catalog.get(id))
            .map_or(0, |entry| entry.elements[element])
    };
    std::array::from_fn(|e| value(SLOT_HEAD, e).saturating_add(value(SLOT_FRAME, e)))
}

/// Element capacity the attachments use, leaving out `except` when given.
pub fn used(catalog: &PuppetCatalog, automaton: &SelfAutomaton, except: Option<usize>) -> [u8; 8] {
    let mut total = [0u8; 8];
    for slot in SLOT_FRAME + 1..SLOT_COUNT {
        if Some(slot) == except {
            continue;
        }
        if let Some(entry) = automaton.item_in_slot(slot).and_then(|id| catalog.get(id)) {
            for (sum, cost) in total.iter_mut().zip(entry.elements) {
                *sum = sum.saturating_add(cost);
            }
        }
    }
    total
}

/// Whether the attachment fits in `slot` once the slot's present attachment is out.
pub fn attachment_fits(
    catalog: &PuppetCatalog,
    automaton: &SelfAutomaton,
    slot: usize,
    id: u16,
) -> bool {
    let Some(entry) = catalog.get(id) else {
        return false;
    };
    let cap = capacity(catalog, automaton);
    let base = used(catalog, automaton, Some(slot));
    (0..8).all(|e| base[e].saturating_add(entry.elements[e]) <= cap[e])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListRow {
    /// The Element filter header above an attachment list.
    Filter,
    RemoveAll,
    Item(u16),
}

/// What the list pane shows. With the slot cursor active it lists every unlocked part; with
/// a slot chosen it lists the parts for that slot, attachments under the filter and Remove
/// All rows. A filter keeps the attachments that spend capacity in that element.
pub fn list_rows(
    catalog: &PuppetCatalog,
    automaton: &SelfAutomaton,
    slot: usize,
    slot_chosen: bool,
    filter: Option<usize>,
) -> Vec<ListRow> {
    let unlocked = |entry: &&PuppetEntry| automaton.has_unlocked(entry.id);
    if !slot_chosen {
        return [0, 1, 2]
            .into_iter()
            .flat_map(|probe| {
                let rows: Vec<ListRow> = catalog
                    .of_slot([SLOT_HEAD, SLOT_FRAME, SLOT_FRAME + 1][probe])
                    .filter(unlocked)
                    .map(|entry| ListRow::Item(entry.id))
                    .collect();
                rows
            })
            .collect();
    }
    let mut rows = Vec::new();
    // The Element filter lives on through the slot list, but only attachments carry it.
    let attachment = slot_family(slot) == SlotFamily::Attachment;
    if attachment {
        rows.push(ListRow::Filter);
        rows.push(ListRow::RemoveAll);
    }
    rows.extend(
        catalog
            .of_slot(slot)
            .filter(unlocked)
            .filter(|entry| {
                !attachment
                    || filter.is_none_or(|element| {
                        entry.elements.get(element).is_some_and(|&cost| cost > 0)
                    })
            })
            .map(|entry| ListRow::Item(entry.id)),
    );
    rows
}

/// A set request a confirm produces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetEdit {
    pub slot: u8,
    pub value: u8,
    pub previous: u8,
}

fn set_byte(slot: usize, id: u16) -> u8 {
    let base = if slot < SLOT_FRAME + 1 {
        SelfAutomaton::HEAD_BASE
    } else {
        SelfAutomaton::ATTACHMENT_BASE
    };
    (id - base) as u8
}

/// The edit that choosing `row` for `slot` makes. Choosing the equipped part empties an
/// attachment slot; a head or frame is replaced. An attachment that does not fit does nothing.
pub fn confirm_item(
    catalog: &PuppetCatalog,
    automaton: &SelfAutomaton,
    slot: usize,
    id: u16,
) -> Option<SetEdit> {
    let previous = *automaton.set.get(slot)?;
    let value = set_byte(slot, id);
    let attachment = slot_family(slot) == SlotFamily::Attachment;
    if attachment {
        if automaton.item_in_slot(slot) == Some(id) {
            return Some(SetEdit {
                slot: slot as u8,
                value: 0,
                previous,
            });
        }
        if !attachment_fits(catalog, automaton, slot, id) {
            return None;
        }
    }
    (value != previous).then_some(SetEdit {
        slot: slot as u8,
        value,
        previous,
    })
}

/// The slot that holds the part, if any.
pub fn slot_holding(automaton: &SelfAutomaton, id: u16) -> Option<usize> {
    (0..SLOT_COUNT).find(|&slot| automaton.item_in_slot(slot) == Some(id))
}

/// Whether the part-first order takes `id` before a slot is chosen. An attachment that no slot
/// holds needs room in the capacity that is left; every other part is taken.
pub fn holdable(catalog: &PuppetCatalog, automaton: &SelfAutomaton, id: u16) -> bool {
    let Some(entry) = catalog.get(id) else {
        return false;
    };
    if entry.slot_family() != SlotFamily::Attachment || slot_holding(automaton, id).is_some() {
        return true;
    }
    let cap = capacity(catalog, automaton);
    let base = used(catalog, automaton, None);
    (0..8).all(|e| base[e].saturating_add(entry.elements[e]) <= cap[e])
}

/// The edit that puts the held part `id` in `slot`. The attachment slot that holds it already is
/// emptied; the head or frame that is on already makes no edit. No capacity is tested here; the
/// server answers.
pub fn place(automaton: &SelfAutomaton, slot: usize, id: u16) -> Option<SetEdit> {
    let previous = *automaton.set.get(slot)?;
    let held = automaton.item_in_slot(slot) == Some(id);
    let value = match slot_family(slot) {
        SlotFamily::Attachment if held => 0,
        _ if held => return None,
        _ => set_byte(slot, id),
    };
    Some(SetEdit {
        slot: u8::try_from(slot).ok()?,
        value,
        previous,
    })
}

/// The single Remove All request: every attachment slot's current value, in slot order.
/// The head and frame keep their values and are not part of the array.
pub fn remove_all(automaton: &SelfAutomaton) -> Option<[u8; ATTACHMENT_COUNT]> {
    let attachments = std::array::from_fn(|index| automaton.set[SLOT_FRAME + 1 + index]);
    attachments
        .iter()
        .any(|&value| value != 0)
        .then_some(attachments)
}

/// The help-bar text for the slot cursor or the list row under the cursor.
pub fn help(slot: usize, row: Option<ListRow>) -> &'static str {
    match row {
        Some(ListRow::Filter) => "Narrow down list of attachments by elemental type.",
        Some(ListRow::RemoveAll) => "",
        _ => match slot_family(slot) {
            SlotFamily::Head => "Select a head.",
            SlotFamily::Frame => "Select a frame.",
            SlotFamily::Attachment => "Select an attachment.",
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Focus {
    #[default]
    Slots,
    List,
}

/// Cursor state of the automaton screen.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Cursor {
    pub focus: Focus,
    pub slot: usize,
    pub row: usize,
    pub offset: usize,
    /// The Remove All prompt: `Some(true)` while Yes is highlighted.
    pub prompt: Option<bool>,
    /// The chosen element filter on the attachment list.
    pub filter: Option<usize>,
    /// The highlighted row while the Element picker is open.
    pub picker: Option<usize>,
    /// The window key gave the keys to the list of every part: the part is picked first and its
    /// slot after it.
    pub part_first: bool,
    /// The part that waits for its slot in the part-first order.
    pub held: Option<Held>,
}

/// A part that waits for its slot, with the slots that take it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    pub id: u16,
    pub family: SlotFamily,
}

impl Cursor {
    /// Whether the list shows the parts of the chosen slot, and not every part.
    pub fn slot_chosen(&self) -> bool {
        self.focus == Focus::List && !self.part_first
    }

    /// The window key: it gives the keys to the other pane and moves neither cursor. Nothing
    /// happens while a slot or a part waits for its partner.
    pub fn switch_pane(&mut self) {
        match self.focus {
            Focus::Slots if self.held.is_none() => {
                self.focus = Focus::List;
                self.part_first = true;
            }
            Focus::List if self.part_first => {
                self.focus = Focus::Slots;
                self.part_first = false;
            }
            _ => {}
        }
    }

    /// Whether `pane` is without the keys and the window key can give them to it.
    pub fn pane_waits(&self, pane: Focus) -> bool {
        let boxed = self.picker.is_some() || self.prompt.is_some();
        let free = match self.focus {
            Focus::Slots => self.held.is_none(),
            Focus::List => self.part_first,
        };
        !boxed && free && pane != self.focus
    }

    /// Makes a part wait for its slot; the slots take the keys. A head or a frame fixes the slot.
    /// An attachment goes to the slot `holder` that has it, and never to the head row.
    pub fn hold(&mut self, held: Held, holder: Option<usize>) {
        self.held = Some(held);
        self.focus = Focus::Slots;
        self.slot = match held.family {
            SlotFamily::Head => SLOT_HEAD,
            SlotFamily::Frame => SLOT_FRAME,
            SlotFamily::Attachment => holder.unwrap_or(self.slot).max(SLOT_FRAME + 1),
        };
    }

    /// Puts the cursor on `slot` for the held part. False when the slot does not take it.
    pub fn point_slot(&mut self, slot: usize) -> bool {
        let takes = slot < SLOT_COUNT
            && self
                .held
                .is_some_and(|held| held.family == slot_family(slot));
        if takes {
            self.slot = slot;
        }
        takes
    }

    /// Ends the wait of the held part; the list takes the keys back.
    pub fn drop_held(&mut self) -> Option<u16> {
        let held = self.held.take()?;
        self.focus = Focus::List;
        Some(held.id)
    }

    pub fn slot_position(slot: usize) -> (usize, usize) {
        match slot {
            SLOT_HEAD | SLOT_FRAME => (0, slot),
            _ => (
                (slot - SLOT_FRAME - 1) / GRID_COLUMNS + 1,
                (slot - SLOT_FRAME - 1) % GRID_COLUMNS,
            ),
        }
    }

    fn slot_at(row: usize, column: usize) -> Option<usize> {
        match row {
            0 => (column < 2).then_some(column),
            _ => Some(SLOT_FRAME + 1 + (row - 1) * GRID_COLUMNS + column),
        }
    }

    /// Moves the slot cursor; the head row holds two cells and the grid four columns. A held head
    /// or frame keeps the cursor on its slot, and a held attachment keeps it off the head row.
    pub fn move_slot(&mut self, dx: i32, dy: i32) {
        let held = self.held.map(|held| held.family);
        if matches!(held, Some(SlotFamily::Head | SlotFamily::Frame)) {
            return;
        }
        let (mut row, mut column) = Self::slot_position(self.slot);
        let rows = 4i32;
        if dy != 0 {
            let mut next = row as i32;
            for _ in 0..rows {
                next = (next + dy).rem_euclid(rows);
                let head_row = next == 0;
                if !(head_row && held.is_some()) && Self::slot_at(next as usize, column).is_some() {
                    row = next as usize;
                    break;
                }
            }
        }
        if dx != 0 {
            let width = if row == 0 { 2 } else { GRID_COLUMNS } as i32;
            column = (column as i32 + dx).rem_euclid(width) as usize;
        }
        if let Some(slot) = Self::slot_at(row, column) {
            self.slot = slot;
        }
    }

    fn scroll_to(&mut self, len: usize) {
        let max = len.saturating_sub(LIST_ROWS);
        if self.row < self.offset {
            self.offset = self.row;
        } else if self.row >= self.offset + LIST_ROWS {
            self.offset = self.row + 1 - LIST_ROWS;
        }
        self.offset = self.offset.min(max);
    }

    /// Opens the list for the chosen slot: the cursor lands on the equipped part scrolled
    /// to the top, else on the Element filter, Remove All or the first part.
    pub fn open_list(&mut self, rows: &[ListRow], equipped: Option<u16>) {
        self.focus = Focus::List;
        self.row = equipped
            .and_then(|id| rows.iter().position(|row| *row == ListRow::Item(id)))
            .or_else(|| rows.iter().position(|row| *row == ListRow::Filter))
            .or_else(|| rows.iter().position(|row| *row == ListRow::RemoveAll))
            .unwrap_or(0);
        self.offset = if equipped.is_some() { self.row } else { 0 };
        self.scroll_to(rows.len());
    }

    pub fn close_list(&mut self) {
        self.focus = Focus::Slots;
        self.row = 0;
        self.offset = 0;
        self.prompt = None;
        self.picker = None;
    }

    /// The list cursor stops at the first and last rows.
    pub fn move_row(&mut self, dy: i32, len: usize) {
        if len == 0 {
            return;
        }
        self.row = (self.row as i32 + dy).clamp(0, len as i32 - 1) as usize;
        self.scroll_to(len);
    }

    /// Puts the list cursor on a row, scrolling it into view.
    pub fn select_row(&mut self, row: usize, len: usize) {
        if len > 0 {
            self.row = row.min(len - 1);
            self.scroll_to(len);
        }
    }

    /// Puts the list cursor on a row and scrolls that row to the top of the list.
    pub fn scroll_row_to_top(&mut self, row: usize, len: usize) {
        if len > 0 {
            self.row = row.min(len - 1);
            self.offset = self.row;
            self.scroll_to(len);
        }
    }

    /// Opens the Element picker on the active filter, or Fire when none is set.
    pub fn open_picker(&mut self) {
        self.picker = Some(self.filter.unwrap_or(0));
    }

    /// Moves the picker cursor; it wraps at the ends.
    pub fn move_picker(&mut self, dy: i32) {
        if let Some(row) = self.picker {
            let len = ELEMENTS.len() as i32;
            self.picker = Some((row as i32 + dy).rem_euclid(len) as usize);
        }
    }

    /// Applies the highlighted element and closes the picker.
    pub fn apply_picker(&mut self) {
        if let Some(element) = self.picker.take() {
            self.filter = Some(element);
        }
    }

    pub fn cancel_picker(&mut self) {
        self.picker = None;
    }

    /// Left and Right turn the list by one screen and put the cursor on its top row.
    pub fn page(&mut self, forward: bool, len: usize) {
        let max = len.saturating_sub(LIST_ROWS);
        self.offset = if forward {
            (self.offset + LIST_ROWS).min(max)
        } else {
            self.offset.saturating_sub(LIST_ROWS)
        };
        self.row = self.offset;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: u16, family: u8, elements: [u8; 8]) -> PuppetEntry {
        PuppetEntry {
            id,
            name: format!("item{id:x}"),
            log_name: String::new(),
            description: String::new(),
            family,
            elements,
        }
    }

    /// Harlequin head and frame, Valoredge head and a fire attachment, as measured.
    fn catalog() -> PuppetCatalog {
        PuppetCatalog::from_entries(vec![
            entry(0x2001, 0, [2, 2, 2, 2, 2, 2, 0, 0]),
            entry(0x2002, 0, [3, 0, 2, 3, 2, 0, 2, 0]),
            entry(0x2020, 1, [3; 8]),
            entry(0x2101, 2, [1, 0, 0, 0, 0, 0, 0, 0]),
            entry(0x2102, 2, [0, 0, 0, 0, 0, 0, 0, 7]),
        ])
    }

    fn automaton() -> SelfAutomaton {
        let mut set = [0u8; 14];
        set[0] = 0x01;
        set[1] = 0x20;
        SelfAutomaton {
            sub: false,
            opaque_prefix: [0; 2],
            set,
            unlocked_heads: 0b110,
            unlocked_frames: 0b1,
            unlocked_attachments: [0b110, 0, 0, 0, 0, 0, 0, 0],
            name: "Mk.IV".into(),
            hp: [1, 1],
            mp: [1, 1],
            skills: [[0, 0]; 3],
            attributes: [0; 7],
        }
    }

    #[test]
    fn capacity_adds_head_to_frame_and_matches_the_reference_frames() {
        let (catalog, mut automaton) = (catalog(), automaton());
        let shown = |a: &SelfAutomaton| {
            let cap = capacity(&catalog, a);
            CAPACITY_ORDER.map(|e| cap[e])
        };
        assert_eq!(shown(&automaton), [5, 5, 3, 5, 5, 3, 5, 5]);
        automaton.set[0] = 0x02;
        assert_eq!(shown(&automaton), [6, 6, 5, 3, 5, 3, 5, 3]);
    }

    #[test]
    fn attachments_use_capacity_and_the_dark_one_does_not_fit() {
        let (catalog, mut automaton) = (catalog(), automaton());
        assert!(attachment_fits(&catalog, &automaton, 2, 0x2101));
        assert!(!attachment_fits(&catalog, &automaton, 2, 0x2102));
        automaton.set[2] = 0x01;
        assert_eq!(used(&catalog, &automaton, None)[0], 1);
        assert_eq!(used(&catalog, &automaton, Some(2))[0], 0);
    }

    #[test]
    fn lists_hold_unlocked_parts_and_attachment_lists_add_filter_and_remove_all() {
        let (catalog, automaton) = (catalog(), automaton());
        assert_eq!(
            list_rows(&catalog, &automaton, SLOT_HEAD, true, None),
            vec![ListRow::Item(0x2001), ListRow::Item(0x2002)]
        );
        assert_eq!(
            list_rows(&catalog, &automaton, 2, true, None),
            vec![
                ListRow::Filter,
                ListRow::RemoveAll,
                ListRow::Item(0x2101),
                ListRow::Item(0x2102)
            ]
        );
        assert_eq!(
            list_rows(&catalog, &automaton, 0, false, None),
            vec![
                ListRow::Item(0x2001),
                ListRow::Item(0x2002),
                ListRow::Item(0x2020),
                ListRow::Item(0x2101),
                ListRow::Item(0x2102)
            ]
        );
        assert_eq!(
            list_rows(&catalog, &automaton, 2, true, Some(0)),
            vec![ListRow::Filter, ListRow::RemoveAll, ListRow::Item(0x2101)]
        );
        assert_eq!(
            list_rows(&catalog, &automaton, 2, true, Some(7)),
            vec![ListRow::Filter, ListRow::RemoveAll, ListRow::Item(0x2102)]
        );
        assert_eq!(
            list_rows(&catalog, &automaton, 2, true, Some(1)),
            vec![ListRow::Filter, ListRow::RemoveAll]
        );
        assert_eq!(
            list_rows(&catalog, &automaton, SLOT_HEAD, true, Some(1)),
            vec![ListRow::Item(0x2001), ListRow::Item(0x2002)],
            "an attachment filter leaves the head list whole"
        );
    }

    #[test]
    fn confirm_makes_the_edits_the_reference_sent() {
        let (catalog, mut automaton) = (catalog(), automaton());
        assert_eq!(
            confirm_item(&catalog, &automaton, SLOT_HEAD, 0x2002),
            Some(SetEdit {
                slot: 0,
                value: 2,
                previous: 1
            })
        );
        assert_eq!(confirm_item(&catalog, &automaton, SLOT_HEAD, 0x2001), None);
        assert_eq!(
            confirm_item(&catalog, &automaton, 2, 0x2101),
            Some(SetEdit {
                slot: 2,
                value: 1,
                previous: 0
            })
        );
        assert_eq!(confirm_item(&catalog, &automaton, 2, 0x2102), None);
        assert_eq!(remove_all(&automaton), None);
        automaton.set[2] = 0x01;
        assert_eq!(
            confirm_item(&catalog, &automaton, 2, 0x2101),
            Some(SetEdit {
                slot: 2,
                value: 0,
                previous: 1
            })
        );
        automaton.set[3] = 0x22;
        assert_eq!(
            remove_all(&automaton),
            Some([1, 0x22, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
        );
    }

    #[test]
    fn a_part_can_wait_when_it_is_set_or_fits() {
        let (catalog, mut automaton) = (catalog(), automaton());
        let holdable = |automaton: &SelfAutomaton, id| holdable(&catalog, automaton, id);
        for id in [0x2001, 0x2002, 0x2020, 0x2101] {
            assert!(holdable(&automaton, id), "{id:x}");
        }
        assert!(!holdable(&automaton, 0x2102));
        assert!(!holdable(&automaton, 0x2103), "no record");
        automaton.set[5] = 0x02;
        assert!(holdable(&automaton, 0x2102), "a slot holds it");
    }

    #[test]
    fn a_held_part_is_placed_without_a_limit_and_empties_its_own_slot() {
        let mut automaton = automaton();
        automaton.set[3] = 0x02;
        let edit = |slot, id| place(&automaton, slot, id).map(|edit| (edit.slot, edit.value));
        assert_eq!(edit(2, 0x2102), Some((2, 2)));
        assert_eq!(edit(3, 0x2102), Some((3, 0)));
        assert_eq!(edit(SLOT_HEAD, 0x2002), Some((0, 2)));
        assert_eq!(edit(SLOT_HEAD, 0x2001), None);
        assert_eq!(edit(SLOT_FRAME, 0x2020), None);
    }

    #[test]
    fn the_window_key_switches_panes_unless_one_waits() {
        let mut cursor = Cursor {
            slot: 4,
            row: 3,
            ..Cursor::default()
        };
        cursor.switch_pane();
        assert_eq!((cursor.focus, cursor.slot_chosen()), (Focus::List, false));
        cursor.switch_pane();
        assert_eq!(
            cursor,
            Cursor {
                slot: 4,
                row: 3,
                ..Cursor::default()
            }
        );
        cursor.open_list(&[ListRow::Filter], None);
        let waiting = cursor.clone();
        cursor.switch_pane();
        assert_eq!(cursor, waiting, "a slot waits");
        cursor.close_list();
        cursor.switch_pane();
        let held = Held {
            id: 0x2101,
            family: SlotFamily::Attachment,
        };
        cursor.hold(held, None);
        let waiting = cursor.clone();
        cursor.switch_pane();
        assert_eq!(cursor, waiting, "a part waits");
        assert_eq!(cursor.drop_held(), Some(0x2101));
        assert_eq!((cursor.focus, cursor.part_first), (Focus::List, true));
    }

    #[test]
    fn a_held_part_keeps_the_slot_cursor_on_the_slots_that_take_it() {
        let held = |family| Held { id: 0x2101, family };
        let mut cursor = Cursor {
            slot: 7,
            ..Cursor::default()
        };
        cursor.hold(held(SlotFamily::Frame), None);
        assert_eq!(cursor.slot, SLOT_FRAME);
        cursor.move_slot(1, 0);
        cursor.move_slot(0, 1);
        assert_eq!(cursor.slot, SLOT_FRAME);
        cursor.hold(held(SlotFamily::Attachment), None);
        assert_eq!(cursor.slot, 2, "off the head row");
        cursor.move_slot(0, -1);
        assert_eq!(cursor.slot, 10, "past the head row");
        cursor.move_slot(0, 1);
        assert_eq!(cursor.slot, 2);
        cursor.hold(held(SlotFamily::Attachment), Some(9));
        assert_eq!(cursor.slot, 9, "the slot that holds it");
    }

    #[test]
    fn slot_cursor_walks_the_head_row_and_the_attachment_grid() {
        let mut cursor = Cursor::default();
        cursor.move_slot(1, 0);
        assert_eq!(cursor.slot, SLOT_FRAME);
        cursor.move_slot(1, 0);
        assert_eq!(cursor.slot, SLOT_HEAD);
        cursor.move_slot(0, 1);
        assert_eq!(cursor.slot, 2);
        cursor.move_slot(1, 0);
        cursor.move_slot(0, 1);
        assert_eq!(cursor.slot, 7);
        cursor.slot = 5;
        cursor.move_slot(0, -1);
        assert_eq!(
            cursor.slot, 13,
            "column 3 has no head cell, so the cursor wraps to the last row"
        );
    }

    #[test]
    fn list_cursor_starts_on_the_equipped_part_at_the_top() {
        let rows: Vec<ListRow> = std::iter::once(ListRow::Filter)
            .chain(std::iter::once(ListRow::RemoveAll))
            .chain((0..20).map(|n| ListRow::Item(0x2100 + n)))
            .collect();
        let mut cursor = Cursor::default();
        cursor.open_list(&rows, None);
        assert_eq!((cursor.row, cursor.offset), (0, 0));
        cursor.move_row(-1, rows.len());
        assert_eq!(cursor.row, 0, "the list cursor stops at the first row");
        cursor.open_list(&rows, Some(0x2100));
        assert_eq!((cursor.row, cursor.offset), (2, 2));
        cursor.page(true, rows.len());
        assert_eq!((cursor.row, cursor.offset), (12, 12));
        cursor.page(false, rows.len());
        assert_eq!((cursor.row, cursor.offset), (2, 2));
        cursor.move_row(-1, rows.len());
        assert_eq!(cursor.row, 1);
        cursor.move_row(100, rows.len());
        assert_eq!(cursor.row, rows.len() - 1);
    }

    #[test]
    fn element_picker_wraps_applies_and_keeps_the_filter_across_the_list() {
        let mut cursor = Cursor::default();
        cursor.open_picker();
        assert_eq!(cursor.picker, Some(0));
        cursor.move_picker(-1);
        assert_eq!(cursor.picker, Some(7));
        cursor.move_picker(1);
        assert_eq!(cursor.picker, Some(0));
        cursor.move_picker(1);
        cursor.apply_picker();
        assert_eq!((cursor.filter, cursor.picker), (Some(1), None));
        cursor.open_picker();
        assert_eq!(cursor.picker, Some(1));
        cursor.move_picker(1);
        cursor.cancel_picker();
        assert_eq!((cursor.filter, cursor.picker), (Some(1), None));
        cursor.close_list();
        assert_eq!((cursor.filter, cursor.picker), (Some(1), None));
    }
}
