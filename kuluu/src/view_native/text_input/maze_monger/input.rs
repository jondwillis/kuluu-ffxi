//! Keys and clicks of the open picker, its sounds and commit, and what the
//! window shows.

use bevy::ecs::system::SystemParam;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::ButtonState;
use bevy::prelude::*;
use ffxi_dat::menu_text::{
    MenuTextTable, MAZE_RUNE_HELP_FILE_ID, MENU_HELP_FILE_ID, NOTICE_MESSAGE_FILE_ID,
};
use ffxi_proto::maze::{tabula_editable, TabulaExdata, Unlocks, RUNE_BASE, VOUCHER_BASE};
use kuluu_render::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use kuluu_render::hud::maze_monger::{
    CellState, ListRow, MazeCellClicked, MazeFilterClicked, MazePageRows, MazePickerView,
    MazeRowClicked, Piece, RowTone, Window,
};
use kuluu_render::hud::yes_no_prompt::YesNoPrompt;
use kuluu_snapshot::SceneSnapshot;

use super::super::{
    AgentCommand, Bindings, CommandTx, InputMode, KeyEventStreams, MenuKind, SceneState,
    WorldKeyClaims,
};
use super::model::{
    Catalog, CatalogItem, Cue, Input, Mode, Outcome, Picker, Row, LIST_ROWS, SHAPES,
};
use super::plugin::MazePickerRequest;
use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::Action;

/// Menu help strings of the picker's help line.
const HELP_TYPE_ROW: u16 = 676;
const HELP_VOUCHER: u16 = 677;
const HELP_RUNE: u16 = 678;
const HELP_FORBIDDEN_RUNE: u16 = 679;
/// The notice asking before a voucher change removes the runes.
const NOTICE_VOUCHER_CHANGE: u16 = 246;
/// System sounds: refused placement and rune rotation.
const SE_ERROR: u32 = 4;
const SE_ROTATE: u32 = 15;
/// Entries of the rune help table per rune, one per voucher.
const HELP_VOUCHERS_PER_RUNE: u16 = 64;
/// The item ids that can hold tabula, voucher or rune data.
const MAZE_ITEMS: std::ops::Range<u16> = 28672..29312;

/// The game text and item data the picker reads, loaded once a tabula is used
/// or shown.
#[derive(Default)]
struct Texts {
    catalog: Catalog,
    rune_help: MenuTextTable,
    menu_help: MenuTextTable,
    notice: MenuTextTable,
}

struct OpenPicker {
    picker: Picker,
    index: u8,
    zone: (Option<u16>, u64),
}

#[derive(Resource, Default)]
pub struct MazeSession {
    open: Option<OpenPicker>,
    texts: Option<Texts>,
    /// The voucher question this plugin put in the shared Yes | No window.
    question: Option<String>,
}

fn zone_of(snapshot: &SceneSnapshot) -> (Option<u16>, u64) {
    (snapshot.zone_id, snapshot.zone_generation)
}

fn unlocks_of(snapshot: &SceneSnapshot) -> Unlocks {
    snapshot
        .maze_unlocks
        .as_ref()
        .map(|u| Unlocks {
            vouchers: u.vouchers,
            runes: u.runes,
        })
        .unwrap_or_default()
}

fn load_texts(session: &mut MazeSession, dat_root: &ItemDatRoot, icons: &mut ItemIconCache) {
    if session.texts.is_some() {
        return;
    }
    let (Some(table), Some(root)) = (icons.table(dat_root), dat_root.0.as_ref()) else {
        return;
    };
    let items = MAZE_ITEMS
        .filter_map(|id| {
            let data = table.maze_data(id)?;
            let item = table.lookup(id)?;
            Some((
                id,
                CatalogItem {
                    name: item.name,
                    description: item.description,
                    data,
                },
            ))
        })
        .collect();
    session.texts = Some(Texts {
        catalog: Catalog { items },
        rune_help: MenuTextTable::open_from_root(root, MAZE_RUNE_HELP_FILE_ID),
        menu_help: MenuTextTable::open_from_root(root, MENU_HELP_FILE_ID),
        notice: MenuTextTable::open_from_root(root, NOTICE_MESSAGE_FILE_ID),
    });
}

/// The picker's sounds, sent through the shared sound messages.
#[derive(SystemParam)]
pub struct MazeSounds<'w> {
    table: Option<Res<'w, SystemSfxTable>>,
    sfx: MessageWriter<'w, SfxEvent>,
}

impl MazeSounds<'_> {
    fn play(&mut self, cue: Cue) {
        let table = self.table.as_deref();
        let id = match cue {
            Cue::Move => table.and_then(|t| t.ui_menu_move),
            Cue::Confirm => table.and_then(|t| t.ui_menu_confirm),
            Cue::Cancel => table.and_then(|t| t.ui_menu_cancel),
            Cue::Error => Some(SE_ERROR),
            Cue::Rotate => Some(SE_ROTATE),
        };
        if let Some(id) = id {
            self.sfx.write(SfxEvent::new(id));
        }
    }
}

/// Clicks on the picker's rows, cells and filter shapes.
#[derive(SystemParam)]
pub struct MazeClicks<'w, 's> {
    rows: MessageReader<'w, 's, MazeRowClicked>,
    cells: MessageReader<'w, 's, MazeCellClicked>,
    filters: MessageReader<'w, 's, MazeFilterClicked>,
}

/// The keys and clicks of one frame.
#[derive(SystemParam)]
pub struct MazeEvents<'w, 's> {
    keys: KeyEventStreams<'w, 's>,
    clicks: MazeClicks<'w, 's>,
    bindings: Res<'w, Bindings>,
    claims: ResMut<'w, WorldKeyClaims>,
}

/// Where the picker's data comes from.
#[derive(SystemParam)]
pub struct MazeData<'w> {
    state: Res<'w, SceneState>,
    dat_root: Option<Res<'w, ItemDatRoot>>,
    icons: Option<ResMut<'w, ItemIconCache>>,
}

fn input_for(bindings: &Bindings, event: &KeyboardInput) -> Option<Input> {
    // The reference rotates with the numpad minus key, which is also the menu
    // key; the main-row minus is accepted too.
    if matches!(event.key_code, KeyCode::NumpadSubtract | KeyCode::Minus) {
        return Some(Input::Rotate);
    }
    let key = &event.logical_key;
    [
        (Action::NavCancel, Input::Cancel),
        (Action::NavConfirm, Input::Confirm),
        (Action::NavUp, Input::Up),
        (Action::NavDown, Input::Down),
        (Action::NavLeft, Input::Left),
        (Action::NavRight, Input::Right),
    ]
    .into_iter()
    .find_map(|(action, input)| bindings.matches_logical(action, key).then_some(input))
}

fn is_picker_level(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack)
        if stack.current().is_some_and(|l| l.kind == MenuKind::MazeTabula))
}

pub fn maze_input_system(
    events: MazeEvents,
    data: MazeData,
    mut request: ResMut<MazePickerRequest>,
    mut session: ResMut<MazeSession>,
    cmd_tx: Res<CommandTx>,
    mut mode: ResMut<InputMode>,
    mut sounds: MazeSounds,
    page_rows: Res<MazePageRows>,
) {
    let MazeEvents {
        keys: mut events,
        mut clicks,
        bindings,
        mut claims,
    } = events;
    let MazeData {
        state,
        dat_root,
        icons,
    } = data;
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<KeyboardInput> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .cloned()
        .collect();
    let rows: Vec<usize> = clicks.rows.read().map(|c| c.0).collect();
    let cells: Vec<u8> = clicks.cells.read().map(|c| c.0).collect();
    let filters: Vec<u8> = clicks.filters.read().map(|c| c.0).collect();
    let session = &mut *session;

    if let (Some(dat_root), Some(mut icons)) = (dat_root.as_deref(), icons) {
        if request.0.is_some()
            || state
                .snapshot
                .dialog
                .as_ref()
                .is_some_and(|d| d.maze_view.is_some())
        {
            load_texts(session, dat_root, &mut icons);
        }
    }

    if let Some(target) = request.0.take() {
        let snapshot = &state.snapshot;
        let exdata: TabulaExdata = snapshot
            .maze_tabulae
            .iter()
            .find(|t| {
                t.container == target.container
                    && t.index == target.index
                    && t.item_no == target.item_no
            })
            .map(|t| t.exdata)
            .unwrap_or_default();
        session.open = tabula_editable(target.item_no).map(|editable| OpenPicker {
            picker: Picker::new(target.item_no, &exdata, unlocks_of(snapshot), editable),
            index: target.index,
            zone: zone_of(snapshot),
        });
        sounds.play(Cue::Confirm);
        // The confirm that used the item is not also the picker's first key.
        return;
    }

    let Some(open) = session.open.as_mut() else {
        return;
    };
    let left_zone = open.zone != zone_of(&state.snapshot);
    if left_zone || !is_picker_level(&mode) {
        // A zone change, a disconnect or an event that took the input mode
        // drops the edit.
        session.open = None;
        if left_zone && is_picker_level(&mode) {
            *mode = InputMode::World;
        }
        return;
    }
    let empty = Catalog::default();
    let catalog = session.texts.as_ref().map_or(&empty, |t| &t.catalog);
    let mut outcomes: Vec<Outcome> = Vec::new();
    open.picker.page_rows = page_rows.0;
    for event in keys {
        let Some(input) = input_for(&bindings, &event) else {
            continue;
        };
        claims.claim(&event.logical_key);
        let outcome = open.picker.input(catalog, input);
        let closing = outcome.close.is_some();
        outcomes.push(outcome);
        if closing {
            break;
        }
    }
    outcomes.extend(
        rows.into_iter()
            .map(|row| open.picker.click_row(catalog, row)),
    );
    outcomes.extend(
        cells
            .into_iter()
            .map(|cell| open.picker.click_cell(catalog, cell)),
    );
    outcomes.extend(
        filters
            .into_iter()
            .map(|shape| open.picker.click_filter(catalog, shape)),
    );
    let mut close = None;
    for outcome in outcomes {
        for cue in outcome.cues {
            sounds.play(cue);
        }
        close = close.or(outcome.close);
    }
    let Some(close) = close else {
        return;
    };
    if let Some(exdata) = close.commit {
        if let Err(error) = cmd_tx.0.try_send(AgentCommand::MazeTabulaCommit {
            item_no: open.picker.tabula_item,
            slot: open.index,
            exdata,
        }) {
            warn!("maze tabula commit dropped: {error}");
        }
    }
    session.open = None;
    // The shared menu plays the close sound when the level goes.
    if let InputMode::Menu(stack) = &mut *mode {
        if !stack.pop() {
            *mode = InputMode::World;
        }
    }
}

fn cells_of(catalog: &Catalog, tabula: u16) -> [CellState; 25] {
    catalog.cells(tabula).map(|value| match value {
        ffxi_dat::item_dat::MAZE_CELL_BLOCKED => CellState::Blocked,
        element @ 0..=7 => CellState::Element(element),
        _ => CellState::Open,
    })
}

fn piece(catalog: &Catalog, tabula: u16, rune: u16, cells: Vec<u8>, held: bool) -> Piece {
    let element = catalog.element(rune);
    let map = catalog.cells(tabula);
    Piece {
        matched: cells.iter().any(|&c| map[c as usize] == element),
        cells,
        element,
        held,
    }
}

fn name_of(catalog: &Catalog, item: u16) -> String {
    catalog
        .items
        .get(&item)
        .map(|i| i.name.clone())
        .unwrap_or_default()
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

fn help_line(table: &MenuTextTable, id: u16) -> String {
    table.get(id).unwrap_or_default().to_string()
}

fn window_of(texts: &Texts, picker: &Picker) -> (Window, String) {
    let catalog = &texts.catalog;
    let all = picker.rows(catalog);
    let held = picker.held_cells(catalog);
    let rows = all
        .iter()
        .skip(picker.top)
        .take(LIST_ROWS)
        .map(|row| match *row {
            Row::Filter => ListRow::Filter,
            Row::Voucher(item) => ListRow::Item {
                item_no: item,
                label: name_of(catalog, item),
                tone: if picker.tabula.voucher == Some(item) {
                    RowTone::Current
                } else {
                    RowTone::Plain
                },
            },
            Row::Rune(item) => ListRow::Item {
                item_no: item,
                label: name_of(catalog, item),
                tone: if held.as_ref().is_some_and(|(rune, _)| *rune == item) {
                    RowTone::Held
                } else if picker.placed(item).is_some() {
                    RowTone::Current
                } else if !picker.usable(catalog, item) {
                    RowTone::Disabled
                } else {
                    RowTone::Plain
                },
            },
        })
        .collect();

    let highlighted = picker.row(catalog);
    let (detail, mut help) = match (picker.mode, highlighted) {
        (mode, Some(Row::Voucher(item))) => (
            catalog
                .items
                .get(&item)
                .map(|i| lines(&i.description))
                .unwrap_or_default(),
            help_line(
                &texts.menu_help,
                if mode == Mode::Filter {
                    HELP_TYPE_ROW
                } else {
                    HELP_VOUCHER
                },
            ),
        ),
        (Mode::View, None) => (Vec::new(), String::new()),
        (Mode::Filter, _) | (_, Some(Row::Filter)) | (_, None) => {
            (Vec::new(), help_line(&texts.menu_help, HELP_TYPE_ROW))
        }
        (_, Some(Row::Rune(item))) => {
            let voucher = picker.tabula.voucher.unwrap_or(VOUCHER_BASE);
            let entry = (item - RUNE_BASE) * HELP_VOUCHERS_PER_RUNE + (voucher - VOUCHER_BASE);
            (
                texts.rune_help.get(entry).map(lines).unwrap_or_default(),
                help_line(
                    &texts.menu_help,
                    if picker.usable(catalog, item) {
                        HELP_RUNE
                    } else {
                        HELP_FORBIDDEN_RUNE
                    },
                ),
            )
        }
    };

    if matches!(
        picker.mode,
        Mode::Holding { .. } | Mode::Confirm { .. } | Mode::View
    ) {
        help.clear();
    }

    let tabula = picker.tabula_item;
    let mut pieces: Vec<Piece> = picker
        .tabula
        .runes
        .iter()
        .map(|r| piece(catalog, tabula, r.rune, catalog.covered(r), false))
        .collect();
    if let Some((rune, cells)) = held {
        pieces.push(piece(catalog, tabula, rune, cells, true));
    }
    let filter = (picker.mode == Mode::Filter).then_some(picker.filter_cursor);
    let window = Window {
        rows,
        cursor: picker
            .editable()
            .then(|| picker.cursor.saturating_sub(picker.top)),
        top: picker.top,
        total: all.len(),
        voucher: picker
            .tabula
            .voucher
            .map(|item| (item, name_of(catalog, item))),
        cells: cells_of(catalog, tabula),
        pieces,
        detail,
        filter,
        filter_shapes: filter
            .map(|_| SHAPES.iter().map(|s| s.to_vec()).collect())
            .unwrap_or_default(),
    };
    (window, help)
}

/// Publishes the open picker, or an event's read-only tabula view, to the
/// window, and the voucher question to the shared Yes | No window.
pub fn publish_view(
    mut session: ResMut<MazeSession>,
    state: Res<SceneState>,
    mode: Res<InputMode>,
    mut view: ResMut<MazePickerView>,
    prompt: Option<ResMut<YesNoPrompt>>,
) {
    let session = &mut *session;
    let shown = session.texts.as_ref().and_then(|texts| {
        if let Some(open) = session.open.as_ref().filter(|_| is_picker_level(&mode)) {
            return Some(window_of(texts, &open.picker));
        }
        let event = state.snapshot.dialog.as_ref()?.maze_view.as_ref()?;
        let picker = Picker::new(
            event.item_no,
            &event.exdata,
            unlocks_of(&state.snapshot),
            false,
        );
        Some(window_of(texts, &picker))
    });
    let next = match shown {
        Some((window, help)) => MazePickerView {
            window: Some(window),
            help,
        },
        None => MazePickerView::default(),
    };
    view.set_if_neq(next);

    let question = session.open.as_ref().and_then(|open| {
        let Mode::Confirm { yes, .. } = open.picker.mode else {
            return None;
        };
        let text = session.texts.as_ref()?.notice.get(NOTICE_VOUCHER_CHANGE)?;
        Some((text.to_string(), usize::from(!yes)))
    });
    let Some(mut prompt) = prompt else {
        return;
    };
    match question {
        Some(question) => {
            session.question = Some(question.0.clone());
            if prompt.0.as_ref() != Some(&question) {
                prompt.0 = Some(question);
            }
        }
        None => {
            if let Some(ours) = session.question.take() {
                if prompt.0.as_ref().is_some_and(|(text, _)| *text == ours) {
                    prompt.0 = None;
                }
            }
        }
    }
}

pub fn reset(
    mut session: ResMut<MazeSession>,
    mut request: ResMut<MazePickerRequest>,
    mut view: ResMut<MazePickerView>,
    prompt: Option<ResMut<YesNoPrompt>>,
) {
    request.0 = None;
    session.open = None;
    if let (Some(ours), Some(mut prompt)) = (session.question.take(), prompt) {
        if prompt.0.as_ref().is_some_and(|(text, _)| *text == ours) {
            prompt.0 = None;
        }
    }
    view.set_if_neq(MazePickerView::default());
}
