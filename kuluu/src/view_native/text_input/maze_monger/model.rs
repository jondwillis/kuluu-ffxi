//! The state of one open Maze tabula picker and what each input does to it.
//! The behaviour is in docs/maze-monger-research-20261202.md (F6 to F9) and
//! was checked against the reference (kuluu-next-f6s0.27.58.4).

use std::collections::BTreeMap;

use ffxi_dat::item_dat::{MazeItemData, MAZE_CELL_BLOCKED};
use ffxi_proto::maze::{
    PlacedRune, Tabula, TabulaExdata, Unlocks, GRID_CELLS, GRID_SIDE, MAX_PLACED_RUNES, RUNE_BASE,
    VOUCHER_BASE,
};

/// Rows the list shows at once.
pub const LIST_ROWS: usize = 10;

const SIDE: u8 = GRID_SIDE;

/// The piece shape of each rune category, as the shape filter draws it.
pub const SHAPES: [&[(u8, u8)]; 11] = [
    &[(0, 0), (1, 0)],
    &[(0, 0), (1, 0), (0, 1)],
    &[(0, 0), (1, 0), (2, 0)],
    &[(1, 0), (0, 1), (1, 1), (2, 1)],
    &[(0, 0), (1, 0), (0, 1), (1, 1)],
    &[(2, 0), (0, 1), (1, 1), (2, 1)],
    &[(0, 0), (0, 1), (1, 1), (2, 1)],
    &[(1, 0), (2, 0), (0, 1), (1, 1)],
    &[(0, 0), (1, 0), (1, 1), (2, 1)],
    &[(0, 0), (1, 0), (2, 0), (3, 0)],
    &[(1, 0), (0, 1), (1, 1), (2, 1), (1, 2)],
];

/// A held rune at rotation 0 is its filter shape turned this many clockwise
/// quarter turns.
const HELD_BASE_TURNS: u8 = 3;

/// The cells of a shape at `rotation`, row-major, with the box starting at 0,0.
pub fn oriented(shape: u8, rotation: u8) -> Vec<(u8, u8)> {
    let mut cells = SHAPES
        .get(shape as usize)
        .copied()
        .unwrap_or(SHAPES[0])
        .to_vec();
    for _ in 0..(HELD_BASE_TURNS + rotation) % 4 {
        let height = cells.iter().map(|c| c.1).max().unwrap_or(0) + 1;
        for cell in &mut cells {
            *cell = (height - 1 - cell.1, cell.0);
        }
    }
    cells.sort_by_key(|&(x, y)| (y, x));
    cells
}

fn size(cells: &[(u8, u8)]) -> (u8, u8) {
    (
        cells.iter().map(|c| c.0).max().unwrap_or(0) + 1,
        cells.iter().map(|c| c.1).max().unwrap_or(0) + 1,
    )
}

/// What the picker reads from the installed items.
#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub items: BTreeMap<u16, CatalogItem>,
}

#[derive(Debug, Clone)]
pub struct CatalogItem {
    pub name: String,
    pub description: String,
    pub data: MazeItemData,
}

impl Catalog {
    fn shape(&self, rune: u16) -> u8 {
        match self.items.get(&rune).map(|i| &i.data) {
            Some(MazeItemData::Rune { shape, .. }) => *shape,
            _ => 0,
        }
    }

    pub fn element(&self, rune: u16) -> u8 {
        match self.items.get(&rune).map(|i| &i.data) {
            Some(MazeItemData::Rune { element, .. }) if *element < 8 => *element,
            _ => 8,
        }
    }

    fn allows(&self, voucher: u16, rune: u16) -> bool {
        let bit = usize::from(rune - RUNE_BASE);
        match self.items.get(&voucher).map(|i| &i.data) {
            Some(MazeItemData::Voucher { rune_mask }) => {
                rune_mask.get(bit / 64).copied().unwrap_or(0) >> (bit % 64) & 1 == 1
            }
            _ => false,
        }
    }

    /// The tabula's cell map; all open when the item is unknown.
    pub fn cells(&self, tabula: u16) -> [u8; GRID_CELLS as usize] {
        match self.items.get(&tabula).map(|i| &i.data) {
            Some(MazeItemData::Tabula { cells }) => *cells,
            _ => [0xff; GRID_CELLS as usize],
        }
    }

    /// The grid cells a placed rune covers: its anchor is its lowest cell.
    pub fn covered(&self, placed: &PlacedRune) -> Vec<u8> {
        let shape = oriented(self.shape(placed.rune), placed.rotation);
        let (x, y) = self.origin_of(placed);
        cells_at(&shape, x, y)
    }

    /// The box corner of a placed rune.
    fn origin_of(&self, placed: &PlacedRune) -> (u8, u8) {
        let shape = oriented(self.shape(placed.rune), placed.rotation);
        let (first_x, first_y) = shape[0];
        (
            (placed.cell % SIDE).saturating_sub(first_x),
            (placed.cell / SIDE).saturating_sub(first_y),
        )
    }
}

fn cells_at(shape: &[(u8, u8)], x: u8, y: u8) -> Vec<u8> {
    shape
        .iter()
        .filter(|&&(dx, dy)| x + dx < SIDE && y + dy < SIDE)
        .map(|&(dx, dy)| (y + dy) * SIDE + x + dx)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Vouchers,
    Runes,
    Holding {
        rune: u16,
        rotation: u8,
    },
    Filter,
    /// The question before a different voucher removes the runes.
    Confirm {
        voucher: u16,
        yes: bool,
    },
    /// A tabula that cannot be edited.
    View,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Cancel,
    Rotate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    Move,
    Confirm,
    Cancel,
    Error,
    Rotate,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outcome {
    pub cues: Vec<Cue>,
    pub close: Option<Close>,
}

/// Closing an editable tabula that changed sends the new extdata.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Close {
    pub commit: Option<TabulaExdata>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Filter,
    Voucher(u16),
    Rune(u16),
}

#[derive(Debug, Clone)]
pub struct Picker {
    pub tabula_item: u16,
    pub tabula: Tabula,
    original: TabulaExdata,
    unlocks: Unlocks,
    pub mode: Mode,
    pub cursor: usize,
    /// The first list row on screen.
    pub top: usize,
    /// Rows the list window draws: Left and Right move by this many.
    pub page_rows: usize,
    pub filter: Option<u8>,
    pub filter_cursor: u8,
    /// The held rune's box corner. It keeps its place between runes.
    pub position: (u8, u8),
}

impl Picker {
    pub fn new(tabula_item: u16, exdata: &TabulaExdata, unlocks: Unlocks, editable: bool) -> Self {
        let tabula = Tabula::decode(exdata);
        let mut picker = Self {
            tabula_item,
            tabula,
            original: *exdata,
            unlocks,
            mode: if editable { Mode::Vouchers } else { Mode::View },
            cursor: 0,
            top: 0,
            page_rows: LIST_ROWS,
            filter: None,
            filter_cursor: 0,
            position: (0, 0),
        };
        picker.select_current_voucher();
        picker
    }

    pub fn editable(&self) -> bool {
        self.mode != Mode::View
    }

    fn voucher_rows(&self) -> Vec<Row> {
        (0..u64::BITS)
            .filter(|bit| self.unlocks.vouchers >> bit & 1 == 1)
            .map(|bit| Row::Voucher(VOUCHER_BASE + bit as u16))
            .collect()
    }

    fn rune_rows(&self, catalog: &Catalog) -> Vec<Row> {
        let runes = self
            .unlocks
            .runes
            .iter()
            .enumerate()
            .flat_map(|(word, &bits)| {
                (0..u64::BITS)
                    .filter(move |bit| bits >> bit & 1 == 1)
                    .map(move |bit| RUNE_BASE + (word as u32 * u64::BITS + bit) as u16)
            });
        std::iter::once(Row::Filter)
            .chain(
                runes
                    .filter(|&rune| {
                        catalog.items.contains_key(&rune)
                            && self.filter.is_none_or(|f| catalog.shape(rune) == f)
                    })
                    .map(Row::Rune),
            )
            .collect()
    }

    /// The whole list of the current mode; the view-only list is the attached runes.
    pub fn rows(&self, catalog: &Catalog) -> Vec<Row> {
        match self.mode {
            Mode::Vouchers | Mode::Confirm { .. } => self.voucher_rows(),
            Mode::Runes | Mode::Holding { .. } | Mode::Filter => self.rune_rows(catalog),
            Mode::View => self
                .tabula
                .runes
                .iter()
                .map(|r| Row::Rune(r.rune))
                .collect(),
        }
    }

    pub fn row(&self, catalog: &Catalog) -> Option<Row> {
        self.rows(catalog).into_iter().nth(self.cursor)
    }

    pub fn usable(&self, catalog: &Catalog, rune: u16) -> bool {
        self.tabula
            .voucher
            .is_some_and(|voucher| catalog.allows(voucher, rune))
    }

    pub fn placed(&self, rune: u16) -> Option<PlacedRune> {
        self.tabula.runes.iter().copied().find(|r| r.rune == rune)
    }

    /// The cells the held rune covers.
    pub fn held_cells(&self, catalog: &Catalog) -> Option<(u16, Vec<u8>)> {
        let Mode::Holding { rune, rotation } = self.mode else {
            return None;
        };
        let shape = oriented(catalog.shape(rune), rotation);
        Some((rune, cells_at(&shape, self.position.0, self.position.1)))
    }

    fn fits(&self, catalog: &Catalog, rune: u16, rotation: u8) -> Option<PlacedRune> {
        if self.tabula.runes.len() >= MAX_PLACED_RUNES {
            return None;
        }
        let cells = cells_at(
            &oriented(catalog.shape(rune), rotation),
            self.position.0,
            self.position.1,
        );
        let map = catalog.cells(self.tabula_item);
        let taken: Vec<u8> = self
            .tabula
            .runes
            .iter()
            .flat_map(|r| catalog.covered(r))
            .collect();
        let free = cells
            .iter()
            .all(|&c| map[c as usize] != MAZE_CELL_BLOCKED && !taken.contains(&c));
        let cell = *cells.iter().min()?;
        free.then_some(PlacedRune {
            cell,
            rune,
            rotation,
        })
    }

    fn clamp_position(&mut self, catalog: &Catalog) {
        if let Mode::Holding { rune, rotation } = self.mode {
            let (width, height) = size(&oriented(catalog.shape(rune), rotation));
            self.position.0 = self.position.0.min(SIDE - width);
            self.position.1 = self.position.1.min(SIDE - height);
        }
    }

    fn select_current_voucher(&mut self) {
        let current = self.tabula.voucher;
        self.cursor = self
            .voucher_rows()
            .iter()
            .position(|row| matches!(row, Row::Voucher(v) if Some(*v) == current))
            .unwrap_or(0);
        self.top = 0;
        self.show_cursor();
    }

    fn show_cursor(&mut self) {
        if self.cursor < self.top {
            self.top = self.cursor;
        } else if self.cursor >= self.top + LIST_ROWS {
            self.top = self.cursor + 1 - LIST_ROWS;
        }
    }

    /// Moves the list cursor. Up and Down stop at the ends; Left and Right
    /// page, keeping the cursor on the same screen row. In a window that draws
    /// fewer rows they move the cursor by the rows drawn.
    fn move_list(&mut self, catalog: &Catalog, input: Input) -> bool {
        let len = self.rows(catalog).len();
        if len == 0 {
            return false;
        }
        let before = (self.cursor, self.top);
        match input {
            Input::Up => self.cursor = self.cursor.saturating_sub(1),
            Input::Down => self.cursor = (self.cursor + 1).min(len - 1),
            Input::Left if self.page_rows < LIST_ROWS => {
                self.cursor = self.cursor.saturating_sub(self.page_rows);
            }
            Input::Right if self.page_rows < LIST_ROWS => {
                self.cursor = (self.cursor + self.page_rows).min(len - 1);
            }
            Input::Left | Input::Right => {
                let row = self.cursor - self.top;
                self.top = if input == Input::Left {
                    self.top.saturating_sub(LIST_ROWS)
                } else {
                    (self.top + LIST_ROWS).min(len.saturating_sub(LIST_ROWS))
                };
                self.cursor = (self.top + row).min(len - 1);
            }
            _ => {}
        }
        self.show_cursor();
        before != (self.cursor, self.top)
    }

    /// Selecting a list row with the pointer: highlight it, then confirm.
    pub fn click_row(&mut self, catalog: &Catalog, row: usize) -> Outcome {
        let index = self.top + row;
        if !matches!(self.mode, Mode::Vouchers | Mode::Runes) || index >= self.rows(catalog).len() {
            return Outcome::default();
        }
        self.cursor = index;
        self.hover(catalog);
        self.input(catalog, Input::Confirm)
    }

    /// Selecting a grid cell with the pointer moves the held rune there and
    /// places it.
    pub fn click_cell(&mut self, catalog: &Catalog, cell: u8) -> Outcome {
        if !matches!(self.mode, Mode::Holding { .. }) {
            return Outcome::default();
        }
        self.position = (cell % SIDE, cell / SIDE);
        self.clamp_position(catalog);
        self.input(catalog, Input::Confirm)
    }

    pub fn click_filter(&mut self, catalog: &Catalog, shape: u8) -> Outcome {
        if self.mode != Mode::Filter {
            return Outcome::default();
        }
        self.filter_cursor = shape.min(SHAPES.len() as u8 - 1);
        self.input(catalog, Input::Confirm)
    }

    /// Highlighting an attached rune previews it where it sits.
    fn hover(&mut self, catalog: &Catalog) {
        if self.mode != Mode::Runes {
            return;
        }
        if let Some(Row::Rune(rune)) = self.row(catalog) {
            if let Some(placed) = self.placed(rune) {
                self.position = catalog.origin_of(&placed);
            }
        }
    }

    pub fn input(&mut self, catalog: &Catalog, input: Input) -> Outcome {
        let mut out = Outcome::default();
        match self.mode {
            Mode::View => {
                if input == Input::Cancel {
                    out.close = Some(Close { commit: None });
                }
            }
            Mode::Vouchers => match input {
                Input::Confirm => self.confirm_voucher(catalog, &mut out),
                Input::Cancel => {
                    let changed = self.tabula.encode() != self.original;
                    out.close = Some(Close {
                        commit: (changed && self.tabula.voucher.is_some())
                            .then(|| self.tabula.encode()),
                    });
                }
                _ => {
                    if self.move_list(catalog, input) {
                        out.cues.push(Cue::Move);
                    }
                }
            },
            Mode::Confirm { voucher, yes } => match input {
                Input::Left | Input::Right => {
                    self.mode = Mode::Confirm { voucher, yes: !yes };
                    out.cues.push(Cue::Move);
                }
                Input::Confirm => {
                    out.cues.push(Cue::Confirm);
                    if yes {
                        self.tabula.runes.clear();
                        self.set_voucher(voucher);
                    } else {
                        self.mode = Mode::Vouchers;
                    }
                }
                Input::Cancel => {
                    out.cues.push(Cue::Cancel);
                    self.mode = Mode::Vouchers;
                }
                _ => {}
            },
            Mode::Runes => match input {
                Input::Confirm => self.confirm_rune(catalog, &mut out),
                Input::Cancel => {
                    out.cues.push(Cue::Cancel);
                    self.mode = Mode::Vouchers;
                    self.select_current_voucher();
                }
                _ => {
                    if self.move_list(catalog, input) {
                        out.cues.push(Cue::Move);
                        self.hover(catalog);
                    }
                }
            },
            Mode::Filter => match input {
                Input::Up | Input::Down => {
                    let next = if input == Input::Up {
                        self.filter_cursor.saturating_sub(1)
                    } else {
                        (self.filter_cursor + 1).min(SHAPES.len() as u8 - 1)
                    };
                    if next != self.filter_cursor {
                        self.filter_cursor = next;
                        out.cues.push(Cue::Move);
                    }
                }
                Input::Confirm => {
                    out.cues.push(Cue::Confirm);
                    self.filter = Some(self.filter_cursor);
                    self.mode = Mode::Runes;
                }
                Input::Cancel => {
                    out.cues.push(Cue::Cancel);
                    self.mode = Mode::Runes;
                }
                _ => {}
            },
            Mode::Holding { rune, rotation } => {
                self.hold_input(catalog, input, rune, rotation, &mut out)
            }
        }
        out
    }

    fn set_voucher(&mut self, voucher: u16) {
        self.tabula.voucher = Some(voucher);
        self.mode = Mode::Runes;
        self.filter = None;
        self.cursor = 0;
        self.top = 0;
    }

    fn confirm_voucher(&mut self, catalog: &Catalog, out: &mut Outcome) {
        let Some(Row::Voucher(voucher)) = self.row(catalog) else {
            return;
        };
        out.cues.push(Cue::Confirm);
        match self.tabula.voucher {
            Some(current) if current != voucher => {
                self.mode = Mode::Confirm {
                    voucher,
                    yes: false,
                };
            }
            _ => self.set_voucher(voucher),
        }
    }

    fn confirm_rune(&mut self, catalog: &Catalog, out: &mut Outcome) {
        match self.row(catalog) {
            Some(Row::Filter) => {
                out.cues.push(Cue::Confirm);
                // Opening the filter shows every shape again.
                self.filter = None;
                self.mode = Mode::Filter;
            }
            Some(Row::Rune(rune)) => {
                out.cues.push(Cue::Confirm);
                if !self.usable(catalog, rune) {
                    out.cues.push(Cue::Error);
                    return;
                }
                let mut rotation = 0;
                if let Some(placed) = self.placed(rune) {
                    self.position = catalog.origin_of(&placed);
                    rotation = placed.rotation;
                    self.tabula.runes.retain(|r| r.rune != rune);
                }
                self.mode = Mode::Holding { rune, rotation };
                self.clamp_position(catalog);
            }
            _ => {}
        }
    }

    fn hold_input(
        &mut self,
        catalog: &Catalog,
        input: Input,
        rune: u16,
        rotation: u8,
        out: &mut Outcome,
    ) {
        match input {
            Input::Up | Input::Down | Input::Left | Input::Right => {
                let before = self.position;
                let (x, y) = &mut self.position;
                match input {
                    Input::Up => *y = y.saturating_sub(1),
                    Input::Down => *y += 1,
                    Input::Left => *x = x.saturating_sub(1),
                    _ => *x += 1,
                }
                self.clamp_position(catalog);
                if before != self.position {
                    out.cues.push(Cue::Move);
                }
            }
            Input::Rotate => {
                self.mode = Mode::Holding {
                    rune,
                    rotation: (rotation + 1) % 4,
                };
                self.clamp_position(catalog);
                out.cues.push(Cue::Rotate);
            }
            Input::Confirm => {
                out.cues.push(Cue::Confirm);
                match self.fits(catalog, rune, rotation) {
                    Some(placed) => {
                        let at = self.tabula.runes.partition_point(|r| r.cell < placed.cell);
                        self.tabula.runes.insert(at, placed);
                        self.mode = Mode::Runes;
                    }
                    None => out.cues.push(Cue::Error),
                }
            }
            Input::Cancel => {
                out.cues.push(Cue::Cancel);
                self.mode = Mode::Runes;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const M01: u16 = 28672;
    const V01: u16 = VOUCHER_BASE;
    const V02: u16 = VOUCHER_BASE + 1;
    const DOMINO: u16 = RUNE_BASE + 19;
    const CORNER: u16 = RUNE_BASE + 20;
    const LINE: u16 = RUNE_BASE + 28;
    const FORBIDDEN: u16 = RUNE_BASE + 37;

    fn item(data: MazeItemData) -> CatalogItem {
        CatalogItem {
            name: String::new(),
            description: String::new(),
            data,
        }
    }

    fn catalog() -> Catalog {
        let mut cells = [0xff; 25];
        cells[6] = MAZE_CELL_BLOCKED;
        cells[18] = MAZE_CELL_BLOCKED;
        let mut mask = [0; 8];
        mask[0] = (1 << 37) - 1;
        let mut items = BTreeMap::new();
        items.insert(M01, item(MazeItemData::Tabula { cells }));
        for voucher in [V01, V02] {
            items.insert(voucher, item(MazeItemData::Voucher { rune_mask: mask }));
        }
        for (rune, element, shape) in [
            (DOMINO, 0xff, 0),
            (CORNER, 0, 1),
            (LINE, 0, 2),
            (FORBIDDEN, 0xff, 0),
        ] {
            items.insert(rune, item(MazeItemData::Rune { element, shape }));
        }
        Catalog { items }
    }

    fn unlocks() -> Unlocks {
        let mut runes = [0; 8];
        for rune in [DOMINO, CORNER, LINE, FORBIDDEN] {
            runes[0] |= 1 << (rune - RUNE_BASE);
        }
        Unlocks {
            vouchers: 0b11,
            runes,
        }
    }

    fn run(picker: &mut Picker, inputs: &[Input]) -> Outcome {
        let catalog = catalog();
        inputs
            .iter()
            .map(|&input| picker.input(&catalog, input))
            .last()
            .unwrap_or_default()
    }

    fn open() -> Picker {
        Picker::new(M01, &[0; 24], unlocks(), true)
    }

    fn hold(picker: &mut Picker, rune: u16) {
        let catalog = catalog();
        let at = picker
            .rows(&catalog)
            .iter()
            .position(|r| *r == Row::Rune(rune))
            .unwrap();
        while picker.cursor < at {
            picker.input(&catalog, Input::Down);
        }
        while picker.cursor > at {
            picker.input(&catalog, Input::Up);
        }
        picker.input(&catalog, Input::Confirm);
    }

    #[test]
    fn held_rotation_zero_is_the_filter_shape_turned_back() {
        assert_eq!(oriented(0, 0), [(0, 0), (0, 1)]);
        assert_eq!(oriented(1, 0), [(0, 0), (0, 1), (1, 1)]);
        assert_eq!(oriented(1, 1), [(0, 0), (1, 0), (0, 1)]);
        assert_eq!(oriented(1, 2), [(0, 0), (1, 0), (1, 1)]);
        assert_eq!(oriented(1, 3), [(1, 0), (0, 1), (1, 1)]);
        assert_eq!(oriented(2, 0), [(0, 0), (0, 1), (0, 2)]);
    }

    /// The reference's placement run of kuluu-next-f6s0.27.58: its commit bytes
    /// are pinned in `ffxi_proto::maze`.
    #[test]
    fn the_reference_placement_run_encodes_the_recorded_extdata() {
        let catalog = catalog();
        let mut picker = open();
        run(&mut picker, &[Input::Confirm]);
        hold(&mut picker, CORNER);
        run(
            &mut picker,
            &[Input::Rotate, Input::Right, Input::Right, Input::Right],
        );
        run(&mut picker, &[Input::Confirm]);
        hold(&mut picker, DOMINO);
        picker.position = (0, 1);
        run(&mut picker, &[Input::Confirm]);
        hold(&mut picker, LINE);
        run(&mut picker, &[Input::Rotate]);
        picker.position = (2, 4);
        run(&mut picker, &[Input::Confirm]);
        let hex: String = picker
            .tabula
            .encode()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(hex, "010200141528740000000000000000000010010000000000");
        assert_eq!(picker.tabula.runes.len(), 3);
        assert_eq!(
            picker
                .tabula
                .runes
                .iter()
                .map(|r| catalog.covered(r))
                .collect::<Vec<_>>(),
            [vec![3, 4, 8], vec![5, 10], vec![22, 23, 24]]
        );
        let close = run(&mut picker, &[Input::Cancel, Input::Cancel]).close;
        assert_eq!(
            close,
            Some(Close {
                commit: Some(picker.tabula.encode())
            })
        );
    }

    #[test]
    fn left_and_right_move_by_the_rows_a_cut_window_draws() {
        let catalog = catalog();
        let mut picker = open();
        run(&mut picker, &[Input::Confirm]);
        assert_eq!(picker.rows(&catalog).len(), 5);
        picker.page_rows = 2;
        let start = picker.cursor;
        run(&mut picker, &[Input::Right]);
        assert_eq!(picker.cursor, start + 2);
        run(&mut picker, &[Input::Right, Input::Right]);
        assert_eq!(picker.cursor, 4);
        run(&mut picker, &[Input::Left]);
        assert_eq!(picker.cursor, 2);
    }

    #[test]
    fn a_blocked_or_taken_cell_refuses_with_the_error_cue() {
        let mut picker = open();
        run(&mut picker, &[Input::Confirm]);
        hold(&mut picker, DOMINO);
        picker.position = (1, 1);
        let refused = run(&mut picker, &[Input::Confirm]);
        assert_eq!(refused.cues, [Cue::Confirm, Cue::Error]);
        assert!(matches!(picker.mode, Mode::Holding { .. }));
        run(&mut picker, &[Input::Cancel]);
        assert!(picker.tabula.runes.is_empty());
    }

    #[test]
    fn a_forbidden_rune_is_not_picked_up() {
        let mut picker = open();
        run(&mut picker, &[Input::Confirm]);
        hold(&mut picker, FORBIDDEN);
        assert_eq!(picker.mode, Mode::Runes);
    }

    #[test]
    fn closing_without_a_change_commits_nothing() {
        let mut picker = open();
        let out = run(&mut picker, &[Input::Cancel]);
        assert_eq!(out.close, Some(Close { commit: None }));
        let mut view = Picker::new(M01, &[0; 24], unlocks(), false);
        assert!(view.rows(&catalog()).is_empty());
        assert_eq!(
            run(&mut view, &[Input::Confirm, Input::Down]),
            Outcome::default()
        );
        assert_eq!(
            run(&mut view, &[Input::Cancel]).close,
            Some(Close { commit: None })
        );
        let attached = Tabula {
            voucher: Some(V01),
            runes: vec![PlacedRune {
                cell: 12,
                rune: DOMINO,
                rotation: 0,
            }],
        };
        let shown = Picker::new(M01, &attached.encode(), unlocks(), false);
        assert_eq!(shown.rows(&catalog()), [Row::Rune(DOMINO)]);
    }

    #[test]
    fn changing_the_voucher_asks_and_yes_removes_the_runes() {
        let mut picker = open();
        run(&mut picker, &[Input::Confirm]);
        hold(&mut picker, DOMINO);
        run(
            &mut picker,
            &[Input::Confirm, Input::Cancel, Input::Down, Input::Confirm],
        );
        assert_eq!(
            picker.mode,
            Mode::Confirm {
                voucher: V02,
                yes: false
            }
        );
        run(&mut picker, &[Input::Confirm]);
        assert_eq!(picker.mode, Mode::Vouchers);
        assert_eq!(picker.tabula.runes.len(), 1);
        run(&mut picker, &[Input::Confirm, Input::Left, Input::Confirm]);
        assert_eq!(picker.tabula.voucher, Some(V02));
        assert!(picker.tabula.runes.is_empty());
        assert_eq!(picker.mode, Mode::Runes);
    }

    #[test]
    fn the_filter_narrows_and_reopening_it_shows_everything() {
        let catalog = catalog();
        let mut picker = open();
        run(&mut picker, &[Input::Confirm, Input::Confirm]);
        assert_eq!(picker.mode, Mode::Filter);
        run(&mut picker, &[Input::Down, Input::Confirm]);
        assert_eq!(picker.rows(&catalog), [Row::Filter, Row::Rune(CORNER)]);
        run(&mut picker, &[Input::Confirm]);
        assert_eq!(picker.rows(&catalog).len(), 5);
        run(&mut picker, &[Input::Cancel]);
        assert_eq!(picker.filter, None);
    }

    #[test]
    fn highlighting_an_attached_rune_moves_to_it() {
        let mut picker = open();
        run(&mut picker, &[Input::Confirm]);
        hold(&mut picker, CORNER);
        picker.position = (3, 0);
        run(&mut picker, &[Input::Confirm]);
        picker.position = (0, 0);
        run(&mut picker, &[Input::Up]);
        assert_eq!(picker.position, (0, 0), "the domino is not attached");
        run(&mut picker, &[Input::Down]);
        assert_eq!(picker.position, (3, 0));
    }
}
