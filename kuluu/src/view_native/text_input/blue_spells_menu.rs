use super::catalogue_menu::{active_action, magic_sort_page, MagicSortPage, MagicState};
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use super::window_cues::{blue_editor_cue, LevelCues};
use super::*;

use ffxi_dat::blue_magic_set_costs::{
    BlueMagicDescriptions, BlueMagicRelativeIndex, BlueMagicSetCosts,
};
use ffxi_dat::spell_catalog::SpellId;
use kuluu_render::hud::blue_spell_editor::{
    self as editor, BlueSpellPage, BlueSpellView, ChoiceLine, Cursor, Data, Detail, Edit, Focus,
    Row, ViewData,
};
use kuluu_render::hud::catalogue_menu::MagicCategory;
use kuluu_render::hud::item_dat_root::ItemDatRoot;
use kuluu_render::hud::list_view::ScrollGripDrag;
use kuluu_render::hud::menu_navigation::{MenuProviders, MenuRoute};
use kuluu_render::hud::status_sidebar::{status_sidebar_model, StatusSidebarModel};
use kuluu_render::hud::status_text::StatusText;
use kuluu_render::spell_catalog::OriginalSpellCatalog;
use kuluu_session::blue_magic_sources::BlueMagicSourceId;
use kuluu_snapshot::{BlueMagicTableSource, SceneSnapshot, SelfBlueMagicSources, Stage};
use std::sync::Arc;

/// Action id of the Set Spells row on the Blue Magic Options page.
pub(super) const SET_SPELLS_ACTION: u64 = 2;
/// Original job code of Blue Mage.
const BLUE_JOB: u8 = ffxi_proto::self_blue_magic::BLUE_MAGE_JOB;

/// Owns the Blue Magic Set Spells editor keys and its published view.
///
/// `MagicMenuPlugin` registers these systems so one plugin owns the Blue Magic Options page
/// and the editor opened from it. The editor never edits locally: every edit is one request
/// whose effect shows only once the received selection changes. The editor does not wait for
/// that answer and does not send the request again; the map transport repeats a datagram that
/// the server has not acknowledged
/// (docs/blue-set-request-retry-static-read-implement-084c-w829-20261227.json).
#[derive(Resource, Default)]
pub(super) struct BlueSpellsState {
    cursor: Cursor,
    costs: CostSource,
}

#[derive(Default)]
struct CostSource {
    root: Option<Arc<ffxi_dat::DatRoot>>,
    costs: Option<Arc<BlueMagicSetCosts>>,
    descriptions: Option<Arc<BlueMagicDescriptions>>,
}

/// The job the editor binds: main Blue Mage selects the Main table, otherwise sub Blue Mage
/// the Sub table. The level is the matching CLISTATUS level. Nothing binds until the
/// ability recasts have been received.
fn binding(snapshot: &SceneSnapshot) -> Option<(usize, u8)> {
    if !snapshot.ability_recasts_received {
        return None;
    }
    let jobs = snapshot.received_clistatus_jobs?;
    if jobs.main_job == BLUE_JOB {
        Some((0, jobs.main_level))
    } else if jobs.sub_job == BLUE_JOB {
        Some((1, jobs.sub_level))
    } else {
        None
    }
}

/// The slot count and point maximum for `level`, with the received point adjustment.
fn capacity(snapshot: &SceneSnapshot, level: u8) -> (usize, u16) {
    let (slots, base) = editor::capacity(level);
    let bonus = snapshot
        .progression
        .merit
        .map_or(0, |merit| merit.blue_magic_points);
    (slots, base + u16::from(bonus))
}

/// The received selection of the bound table, when it is a Blue Magic record of the current
/// session and zone.
fn received(snapshot: &SceneSnapshot, table: usize) -> Option<([u8; 20], [u8; 2])> {
    let source: &SelfBlueMagicSources = snapshot.self_blue_magic_sources.as_ref()?;
    let current = snapshot.stage == Stage::InZone
        && snapshot.self_char_id == Some(source.self_id)
        && snapshot.zone_id == Some(source.zone_id);
    if !current {
        return None;
    }
    match source.tables.get(table)? {
        BlueMagicTableSource::ReceivedBlue {
            selected,
            opaque_prefix,
        } => Some((*selected, opaque_prefix.unwrap_or([0; 2]))),
        _ => None,
    }
}

/// Whether the Options row can open the editor now.
pub(super) fn editable(snapshot: &SceneSnapshot) -> bool {
    binding(snapshot).is_some_and(|(table, _)| received(snapshot, table).is_some())
}

fn editor_data(
    snapshot: &SceneSnapshot,
    catalog: &OriginalSpellCatalog,
    costs: Option<&BlueMagicSetCosts>,
    order: &[u16],
    filter: Option<u8>,
) -> Option<(Data, usize, [u8; 2])> {
    let (table, level) = binding(snapshot)?;
    let (selected, prefix) = received(snapshot, table)?;
    let (slots, max_points) = capacity(snapshot, level);
    let mut learned: Vec<_> = snapshot
        .spells_known
        .iter()
        .copied()
        .filter(|&id| {
            catalog
                .entry(SpellId(id))
                .is_ok_and(|entry| entry.category as u8 == MagicCategory::Blue.discriminator())
        })
        .filter_map(|id| {
            let index = editor::relative_index(id)?;
            let record = costs.and_then(|costs| costs.lookup(BlueMagicRelativeIndex(index)));
            Some(editor::Choice {
                id,
                cost: record.as_ref().map(|record| record.point_cost),
                family: record
                    .as_ref()
                    .map(|record| record.opaque_metadata[1])
                    .filter(|&family| (1..=editor::FAMILIES.len()).contains(&usize::from(family))),
                above_level: spell_above_level(catalog, id, level),
            })
        })
        .collect();
    settable_in_order(&mut learned, order);
    Some((
        Data {
            slots,
            max_points,
            selected,
            learned,
            filter,
        },
        table,
        prefix,
    ))
}

/// Drops the spells that take no slot and orders the rest as the Magic list retains them,
/// so a learned spell is last and an Auto sort shows. A spell that order has not taken in
/// yet follows in id order.
fn settable_in_order(learned: &mut Vec<editor::Choice>, order: &[u16]) {
    learned.retain(|choice| choice.cost != Some(0));
    learned.sort_by_cached_key(|choice| {
        let retained = order.iter().position(|&id| id == choice.id);
        (retained.unwrap_or(usize::MAX), choice.id)
    });
    learned.dedup_by_key(|choice| choice.id);
}

fn edit_command(
    data: &Data,
    source: BlueMagicSourceId,
    table: usize,
    prefix: [u8; 2],
    edit: Edit,
) -> Option<AgentCommand> {
    let (slot, command) = match edit {
        Edit::Assign { slot, index } | Edit::Duplicate { slot, index } => (Some(slot), index),
        Edit::Remove { slot } => (Some(slot), 0),
        Edit::RemoveAll => (None, 0),
    };
    Some(AgentCommand::EditBlueMagicSet {
        source: Some(source),
        table: u8::try_from(table).ok()?,
        opaque_prefix: prefix,
        selected: data.selected,
        slot,
        command,
    })
}

/// What one key did on the editor.
#[derive(Debug, Default, PartialEq, Eq)]
struct KeyResult {
    used: bool,
    edit: Option<Edit>,
}

/// One key on the editor. An unused cancel leaves the editor to the shared menu, which pops
/// it; the received selection is never reverted because no edit is staged locally.
fn editor_key(key: &Key, bindings: &Bindings, cursor: &mut Cursor, data: &Data) -> KeyResult {
    let rows = data.rows();
    let pressed = |action| bindings.matches_logical(action, key);
    let used = KeyResult {
        used: true,
        edit: None,
    };
    if cursor.families.is_some() {
        if pressed(Action::NavCancel) {
            cursor.families = None;
        } else if pressed(Action::NavUp) {
            cursor.move_family(-1);
        } else if pressed(Action::NavDown) {
            cursor.move_family(1);
        } else if pressed(Action::NavConfirm) {
            cursor.apply_family();
        }
        return used;
    }
    if pressed(Action::NavCancel) {
        if cursor.prompt.is_some() {
            cursor.prompt = None;
            return used;
        }
        if cursor.drop_held().is_some() {
            return used;
        }
        if cursor.focus == Focus::Choices && !cursor.spell_first {
            cursor.close_choices();
            return used;
        }
        return KeyResult::default();
    }
    if pressed(Action::SelectActiveWindow) {
        if cursor.prompt.is_none() {
            cursor.switch_list();
        }
        return used;
    }
    let (dx, dy) = if pressed(Action::NavUp) {
        (0, -1)
    } else if pressed(Action::NavDown) {
        (0, 1)
    } else if pressed(Action::NavLeft) {
        (-1, 0)
    } else if pressed(Action::NavRight) {
        (1, 0)
    } else {
        (0, 0)
    };
    if dx != 0 || dy != 0 {
        match (cursor.focus, cursor.prompt) {
            (Focus::Slots, _) if dy != 0 => cursor.move_slot(dy, data.slots),
            (Focus::Slots, _) => cursor.page_slot(dx > 0, data.slots),
            // The side-by-side `comyn` box.
            (Focus::Choices, Some(yes)) => {
                cursor.prompt = Some(ConfirmShape::SideBySide.yes_after_key(yes, bindings, key));
            }
            (Focus::Choices, None) if dy != 0 => cursor.move_row(dy, rows.len()),
            (Focus::Choices, None) => cursor.page_rows(dx > 0, rows.len()),
        }
        return used;
    }
    if !pressed(Action::NavConfirm) {
        return KeyResult::default();
    }
    match cursor.focus {
        Focus::Slots => {
            if let Some(id) = cursor.drop_held() {
                let edit = data.place(cursor.slot, id);
                return KeyResult { used: true, edit };
            }
            if data.slots > 0 {
                cursor.open_choices(data);
            }
        }
        Focus::Choices => match (cursor.prompt, rows.get(cursor.row).copied()) {
            (Some(true), _) => {
                cursor.prompt = None;
                return KeyResult {
                    used: true,
                    edit: Some(Edit::RemoveAll),
                };
            }
            (Some(false), _) => cursor.prompt = None,
            (None, Some(Row::RemoveAll)) => cursor.prompt = Some(false),
            (None, Some(Row::Type)) => cursor.open_families(),
            (None, Some(Row::Spell(id))) if cursor.spell_first => {
                if data.holdable(id) {
                    cursor.hold(id);
                }
            }
            (None, Some(Row::Spell(id))) => {
                let edit = data.confirm(cursor.slot, id);
                if edit.is_some() {
                    cursor.close_choices();
                }
                return KeyResult { used: true, edit };
            }
            (None, _) => {}
        },
    }
    used
}

/// Registers the editor with `MagicMenuPlugin`, which owns the Options page it opens from.
pub(super) fn build(app: &mut App) {
    use crate::view_native::{input::handle_input_system, AppPhase};
    app.init_resource::<BlueSpellsState>()
        .init_resource::<BlueSpellView>()
        .init_resource::<WorldKeyClaims>()
        .add_systems(
            Update,
            (
                open_editor
                    .in_set(NativeProviderMenuSet::Effects)
                    .after(super::world_commands::WorldCommandsSet::Effects),
                editor_system
                    .run_if(editor_open)
                    .after(handle_input_system)
                    .before(super::text_input_system)
                    .before(super::mouse_nav_dispatch_system),
                reset_when_closed.run_if(not(editor_open)),
            )
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), reset_when_closed);
}

fn editor_open(mode: Option<Res<InputMode>>) -> bool {
    mode.is_some_and(|mode| editor_is_open(&mode))
}

/// Drops the cursor's open state and the published view.
fn reset_when_closed(mut state: ResMut<BlueSpellsState>, mut view: ResMut<BlueSpellView>) {
    if state.cursor != state.cursor.closed() {
        state.cursor = state.cursor.closed();
    }
    if view.0.is_some() {
        view.0 = None;
    }
}

/// Opens the editor from the Set Spells row of the Blue Magic Options page.
pub(super) fn open_editor(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    scene: Option<Res<SceneState>>,
    mut mode: ResMut<InputMode>,
) {
    let actions: Vec<_> = actions.read().copied().collect();
    let Some(scene) = scene else {
        return;
    };
    for request in actions {
        let selection = request.selection;
        if selection.projection.route != MenuRoute::Magic
            || request.action.0 != SET_SPELLS_ACTION
            || magic_sort_page(selection.projection.page)
                != Some((MagicCategory::Blue, MagicSortPage::Options))
            || !active_action(&providers, &mode, selection, request.action)
            || !editable(&scene.snapshot)
        {
            continue;
        }
        if let InputMode::Menu(stack) = &mut *mode {
            stack.push(MenuKind::BlueSpells);
        }
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct EditorData<'w> {
    state: ResMut<'w, BlueSpellsState>,
    magic: Res<'w, MagicState>,
    scene: Res<'w, SceneState>,
    catalog: Option<Res<'w, OriginalSpellCatalog>>,
    dat_root: Option<Res<'w, ItemDatRoot>>,
    view: ResMut<'w, BlueSpellView>,
    cmd_tx: Res<'w, CommandTx>,
    status_text: Option<Res<'w, StatusText>>,
    page: Option<Res<'w, BlueSpellPage>>,
    drag: Option<ResMut<'w, ScrollGripDrag>>,
}

fn editor_is_open(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack) if stack.current().is_some_and(|l| l.kind == MenuKind::BlueSpells))
}

fn load_costs(source: &mut CostSource, dat_root: Option<&ItemDatRoot>) {
    let root = dat_root.and_then(|root| root.0.as_ref());
    let same = match (&source.root, root) {
        (Some(have), Some(want)) => Arc::ptr_eq(have, want),
        (None, None) => true,
        _ => false,
    };
    if same {
        return;
    }
    source.root = root.cloned();
    source.costs = root.and_then(|root| BlueMagicSetCosts::open(root).ok().map(Arc::new));
    source.descriptions = root.map(|root| Arc::new(BlueMagicDescriptions::open(root)));
}

/// Reads the editor keys, sends the edits they ask for and publishes the view.
pub(super) fn editor_system(
    mut events: KeyEventStreams,
    bindings: Res<Bindings>,
    mut data: EditorData,
    mut mode: ResMut<InputMode>,
    mut claims: ResMut<WorldKeyClaims>,
    mut cues: LevelCues,
) {
    let EditorData {
        state,
        magic,
        scene,
        catalog,
        dat_root,
        view,
        cmd_tx,
        status_text,
        page,
        drag,
    } = &mut data;
    // OriginalSpellCatalogPlugin owns the catalog; without it the editor has no spells to show.
    let Some(catalog) = catalog.as_deref() else {
        return;
    };
    let state = &mut **state;
    let pad_synth: Vec<KeyboardInput> = events.pad.read().map(|e| e.0.clone()).collect();
    let keys: Vec<Key> = events
        .keyboard
        .read()
        .chain(pad_synth.iter())
        .filter(|ev| ev.state == ButtonState::Pressed)
        .map(|ev| ev.logical_key.clone())
        .collect();
    load_costs(&mut state.costs, dat_root.as_deref());
    let source_id = scene
        .snapshot
        .self_blue_magic_sources
        .as_ref()
        .map(BlueMagicSourceId::of);
    let Some(((data, table, prefix), source_id)) = editor_data(
        &scene.snapshot,
        catalog,
        state.costs.costs.as_deref(),
        magic.retained_order(),
        state.cursor.filter,
    )
    .zip(source_id) else {
        // The session, zone or job binding is gone: the editor closes with it.
        if let InputMode::Menu(stack) = &mut *mode {
            stack.pop();
        }
        state.cursor = state.cursor.closed();
        view.0 = None;
        return;
    };
    state.cursor.shown_rows = page.as_deref().map(|page| page.0);
    state.cursor.clamp(data.slots, data.rows().len());
    if let Some(drag) = drag.as_deref_mut() {
        editor::scroll_by_pointer(&mut state.cursor, data.slots, data.rows().len(), drag);
    }
    for key in keys {
        let before = state.cursor.clone();
        let result = editor_key(&key, &bindings, &mut state.cursor, &data);
        cues.report(blue_editor_cue(
            &key,
            &bindings,
            &before,
            &state.cursor,
            &data,
        ));
        let command = result
            .edit
            .and_then(|edit| edit_command(&data, source_id, table, prefix, edit));
        if let Some(command) = command {
            let _ = cmd_tx.0.try_send(command);
        }
        if result.used {
            claims.claim(&key);
        }
    }
    let status = status_text
        .as_deref()
        .map(|text| status_sidebar_model(&scene.snapshot, text));
    let published = view_of(
        &data,
        binding(&scene.snapshot).map_or(0, |(_, level)| level),
        &state.cursor,
        catalog,
        Texts {
            costs: state.costs.costs.as_deref(),
            descriptions: state.costs.descriptions.as_deref(),
        },
        status,
    );
    if view.0.as_ref() != Some(&published) {
        view.0 = Some(published);
    }
}

fn spell_above_level(catalog: &OriginalSpellCatalog, id: u16, level: u8) -> bool {
    above_level(
        catalog
            .catalog()
            .ok()
            .and_then(|catalog| catalog.metadata(SpellId(id)).ok())
            .and_then(|metadata| metadata.required_level_for_job(BLUE_JOB)),
        level,
    )
}

/// Whether a spell's Blue Mage level is above the bound job's level. A spell without a
/// readable level counts as allowed.
fn above_level(required: Option<u16>, level: u8) -> bool {
    required.is_some_and(|required| required != u16::MAX && required > u16::from(level))
}

/// Installed Blue Magic records and their description table.
#[derive(Clone, Copy, Default)]
struct Texts<'a> {
    costs: Option<&'a BlueMagicSetCosts>,
    descriptions: Option<&'a BlueMagicDescriptions>,
}

fn view_of(
    data: &Data,
    level: u8,
    cursor: &Cursor,
    catalog: &OriginalSpellCatalog,
    texts: Texts,
    status: Option<StatusSidebarModel>,
) -> ViewData {
    let name = |id: u16| {
        catalog
            .entry(SpellId(id))
            .map(|entry| entry.name.to_string())
            .unwrap_or_default()
    };
    let slots = data.selected[..data.slots.min(editor::SLOT_MAX)]
        .iter()
        .map(|&index| (index != 0).then(|| name(editor::SPELL_ID_BASE + u16::from(index))))
        .collect();
    let icon_of = |id: u16| {
        catalog
            .catalog()
            .ok()
            .and_then(|catalog| catalog.metadata(SpellId(id)).ok())
            .map(|metadata| metadata.icon_selectors())
    };
    let slot_icons = data.selected[..data.slots.min(editor::SLOT_MAX)]
        .iter()
        .map(|&index| {
            (index != 0)
                .then(|| icon_of(editor::SPELL_ID_BASE + u16::from(index)))
                .flatten()
        })
        .collect();
    let rows = data.rows();
    let choices = rows
        .iter()
        .map(|row| match *row {
            Row::Type => ChoiceLine {
                label: "Type >".into(),
                set: false,
                enabled: true,
                above_level: false,
                icon: None,
            },
            Row::RemoveAll => ChoiceLine {
                label: "(Remove All)".into(),
                set: false,
                enabled: true,
                above_level: false,
                icon: None,
            },
            Row::Spell(id) => ChoiceLine {
                label: name(id),
                set: data.slot_of(id).is_some(),
                enabled: data.selectable(cursor.slot, id),
                above_level: spell_above_level(catalog, id, level),
                icon: icon_of(id),
            },
        })
        .collect();
    let focused = match cursor.focus {
        Focus::Choices => rows.get(cursor.row).copied(),
        Focus::Slots => data
            .selected
            .get(cursor.slot)
            .filter(|&&index| index != 0)
            .map(|&index| Row::Spell(editor::SPELL_ID_BASE + u16::from(index))),
    };
    let detail = match focused {
        Some(Row::Spell(id)) => Some(detail_of(data, catalog, texts, id)),
        _ => None,
    };
    ViewData {
        cursor: cursor.clone(),
        status,
        slots,
        slot_icons,
        used: data.used(),
        max: data.max_points,
        choices,
        detail,
        help: editor::help(
            cursor.focus == Focus::Choices,
            (cursor.focus == Focus::Choices)
                .then(|| rows.get(cursor.row).copied())
                .flatten(),
        )
        .into(),
    }
}

/// "Aquans - Magical" from the set-cost record's family byte and its physical flag.
fn family_line(costs: Option<&BlueMagicSetCosts>, id: u16) -> Option<String> {
    let index = editor::relative_index(id)?;
    let record = costs?.lookup(BlueMagicRelativeIndex(index))?;
    let [_, family, _, physical] = record.opaque_metadata;
    let name = editor::FAMILIES.get(usize::from(family).checked_sub(1)?)?;
    let kind = if physical == 0 { "Magical" } else { "Physical" };
    Some(format!("{name} - {kind}"))
}

/// Body lines of the Blue Magic description entry: description, stat line, Job Trait line.
fn description_of(texts: Texts, id: u16) -> Option<String> {
    let index = editor::relative_index(id)?;
    let record = texts.costs?.lookup(BlueMagicRelativeIndex(index))?;
    Some(texts.descriptions?.lines(&record).join("\n"))
}

fn detail_of(data: &Data, catalog: &OriginalSpellCatalog, texts: Texts, id: u16) -> Detail {
    let costs = texts.costs;
    let entry = catalog.entry(SpellId(id)).ok();
    let metadata = catalog
        .catalog()
        .ok()
        .and_then(|catalog| catalog.metadata(SpellId(id)).ok());
    Detail {
        family: family_line(costs, id),
        name: entry
            .as_ref()
            .map(|e| e.name.to_string())
            .unwrap_or_default(),
        level: metadata
            .as_ref()
            .and_then(|m| m.required_level_for_job(BLUE_JOB))
            .filter(|&level| level != u16::MAX),
        mp: entry.as_ref().map(|e| e.base_mp_cost),
        points: data
            .learned
            .iter()
            .find(|choice| choice.id == id)
            .and_then(|choice| choice.cost),
        description: description_of(texts, id).unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::audio_state::MenuCue;
    use kuluu_render::hud::blue_spell_editor::Choice;
    use kuluu_render::keybinds::KeyBind;

    fn data(set: &[(usize, u8)]) -> Data {
        let mut selected = [0; 20];
        for &(slot, index) in set {
            selected[slot] = index;
        }
        Data {
            slots: 20,
            max_points: 55,
            selected,
            learned: (1..=12)
                .map(|index| Choice {
                    id: 512 + index,
                    cost: Some(if index == 1 { 3 } else { 1 }),
                    family: Some(if index <= 4 { 1 } else { 2 }),
                    above_level: false,
                })
                .collect(),
            filter: None,
        }
    }

    fn press(cursor: &mut Cursor, data: &Data, key: Key) -> KeyResult {
        editor_key(&key, &Bindings::default(), cursor, data)
    }

    #[test]
    fn the_remove_all_question_moves_with_left_and_right_only() {
        let data = data(&[(0, 1)]);
        let mut cursor = Cursor {
            focus: Focus::Choices,
            prompt: Some(false),
            ..Default::default()
        };
        for (key, want) in [
            (Key::ArrowUp, false),
            (Key::ArrowDown, false),
            (Key::ArrowLeft, true),
            (Key::ArrowLeft, false),
            (Key::ArrowRight, true),
        ] {
            press(&mut cursor, &data, key.clone());
            assert_eq!(cursor.prompt, Some(want), "{key:?}");
        }
    }

    #[test]
    fn the_window_key_puts_the_spell_before_its_slot() {
        let bindings = Bindings::from_pairs([
            (Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyF)),
            (Action::NavConfirm, KeyBind::new(KeyCode::Enter)),
            (Action::NavCancel, KeyBind::new(KeyCode::Escape)),
        ]);
        let data = data(&[(0, 1)]);
        let mut cursor = Cursor {
            slot: 3,
            row: 3,
            ..Default::default()
        };
        let press = |cursor: &mut Cursor, key: Key| {
            let before = cursor.clone();
            let result = editor_key(&key, &bindings, cursor, &data);
            let cue = blue_editor_cue(&key, &bindings, &before, cursor, &data);
            (result, cue)
        };
        let window = || Key::Character("f".into());

        let (_, cue) = press(&mut cursor, window());
        assert_eq!((cursor.focus, cursor.row), (Focus::Choices, 3));
        assert_eq!(cue, Some(MenuCue::Switch));
        let (_, cue) = press(&mut cursor, window());
        assert_eq!((cursor.focus, cursor.slot), (Focus::Slots, 3));
        assert_eq!(cue, Some(MenuCue::Switch));

        press(&mut cursor, window());
        let Some(Row::Spell(id)) = data.rows().get(3).copied() else {
            panic!("row 3 is a spell");
        };
        let (_, cue) = press(&mut cursor, Key::Enter);
        assert_eq!((cursor.focus, cursor.held), (Focus::Slots, Some(id)));
        assert_eq!(cue, Some(MenuCue::Confirm));
        let (_, cue) = press(&mut cursor, window());
        assert_eq!((cursor.focus, cue), (Focus::Slots, Some(MenuCue::Refuse)));
        let (result, cue) = press(&mut cursor, Key::Escape);
        assert!(result.used);
        assert_eq!((cursor.focus, cursor.held), (Focus::Choices, None));
        assert_eq!(cue, Some(MenuCue::Cancel));

        press(&mut cursor, Key::Enter);
        let (result, cue) = press(&mut cursor, Key::Enter);
        assert_eq!(result.edit, data.place(3, id));
        assert!(result.edit.is_some());
        assert_eq!((cursor.focus, cursor.held), (Focus::Choices, None));
        assert_eq!(cue, Some(MenuCue::Confirm));

        let (result, cue) = press(&mut cursor, Key::Escape);
        assert!(!result.used, "the shared menu closes the editor");
        assert_eq!(cue, None);
    }

    #[test]
    fn a_slot_that_waits_for_its_spell_ignores_the_window_key() {
        let bindings =
            Bindings::from_pairs([(Action::SelectActiveWindow, KeyBind::new(KeyCode::KeyF))]);
        let data = data(&[]);
        let mut cursor = Cursor::default();
        cursor.open_choices(&data);
        let before = cursor.clone();
        let key = Key::Character("f".into());
        editor_key(&key, &bindings, &mut cursor, &data);
        assert_eq!(cursor, before);
        assert_eq!(
            blue_editor_cue(&key, &bindings, &before, &cursor, &data),
            None
        );
    }

    #[test]
    fn description_comes_from_the_record_entry_and_is_empty_without_one() {
        let mut bytes = Vec::new();
        for index in 0..=u8::MAX {
            let entry = if index == 1 { 1 } else { 9 };
            bytes.extend([index, 3, entry, 0, 42, 0]);
        }
        let costs = BlueMagicSetCosts::from_bytes(&bytes).unwrap();
        let descriptions = BlueMagicDescriptions::from_entries(vec![
            "Poisons.\nMND+2\nJob Trait: Clear Mind (4)".into(),
        ]);
        let texts = Texts {
            costs: Some(&costs),
            descriptions: Some(&descriptions),
        };
        assert_eq!(
            description_of(texts, 513).as_deref(),
            Some("Poisons.\nMND+2\nJob Trait: Clear Mind (4)")
        );
        assert_eq!(description_of(texts, 514).as_deref(), Some(""));
        assert_eq!(description_of(Texts::default(), 513), None);
    }

    #[test]
    fn enter_on_a_spell_asks_for_one_assignment_and_returns_to_the_slots() {
        let data = data(&[]);
        let mut cursor = Cursor::default();
        assert!(press(&mut cursor, &data, Key::Enter).used);
        assert_eq!(cursor.focus, Focus::Choices);
        // Type header first, then Remove All, then Venom Shell's row.
        press(&mut cursor, &data, Key::ArrowDown);
        press(&mut cursor, &data, Key::ArrowDown);
        let result = press(&mut cursor, &data, Key::Enter);
        assert_eq!(result.edit, Some(Edit::Assign { slot: 0, index: 1 }));
        assert_eq!((cursor.focus, cursor.slot), (Focus::Slots, 0));
    }

    #[test]
    fn selecting_the_set_spell_again_removes_it() {
        let data = data(&[(0, 1)]);
        let mut cursor = Cursor::default();
        press(&mut cursor, &data, Key::Enter);
        assert_eq!(cursor.row, 2);
        let result = press(&mut cursor, &data, Key::Enter);
        assert_eq!(result.edit, Some(Edit::Remove { slot: 0 }));
    }

    #[test]
    fn enter_on_a_spell_set_in_another_slot_requests_it_and_closes_the_list() {
        let data = data(&[(0, 1)]);
        let mut cursor = Cursor::default();
        press(&mut cursor, &data, Key::ArrowDown);
        press(&mut cursor, &data, Key::Enter);
        press(&mut cursor, &data, Key::ArrowDown);
        press(&mut cursor, &data, Key::ArrowDown);
        assert_eq!(data.rows().get(cursor.row), Some(&Row::Spell(513)));
        let result = press(&mut cursor, &data, Key::Enter);
        assert_eq!(result.edit, Some(Edit::Duplicate { slot: 1, index: 1 }));
        assert_eq!((cursor.focus, cursor.slot), (Focus::Slots, 1));
    }

    #[test]
    fn a_spell_over_the_point_budget_sends_nothing_and_keeps_the_list_open() {
        let mut data = data(&[(0, 2)]);
        data.max_points = 3;
        let mut cursor = Cursor::default();
        press(&mut cursor, &data, Key::ArrowDown);
        press(&mut cursor, &data, Key::Enter);
        press(&mut cursor, &data, Key::ArrowDown);
        press(&mut cursor, &data, Key::ArrowDown);
        assert_eq!(data.rows().get(cursor.row), Some(&Row::Spell(513)));
        let result = press(&mut cursor, &data, Key::Enter);
        assert!(result.used && result.edit.is_none());
        assert_eq!(cursor.focus, Focus::Choices);
    }

    #[test]
    fn each_key_of_the_editor_reports_one_cue() {
        use kuluu_render::audio_state::MenuCue::{Cancel, Confirm, Move, Refuse};
        const TOO_HIGH: u16 = 513;
        let mut data = data(&[]);
        for choice in &mut data.learned {
            choice.above_level = choice.id == TOO_HIGH;
        }
        let row_of = |id| data.rows().iter().position(|row| *row == Row::Spell(id));
        let mut cursor = Cursor::default();
        let heard = |cursor: &mut Cursor, key: Key| {
            let before = cursor.clone();
            press(cursor, &data, key.clone());
            blue_editor_cue(&key, &Bindings::default(), &before, cursor, &data)
        };
        assert_eq!(heard(&mut cursor, Key::ArrowDown), Some(Move));
        assert_eq!(heard(&mut cursor, Key::Escape), None);
        assert_eq!(heard(&mut cursor, Key::Enter), Some(Confirm));
        cursor.row = row_of(TOO_HIGH).unwrap();
        assert_eq!(heard(&mut cursor, Key::Enter), Some(Refuse));
        assert_eq!(heard(&mut cursor, Key::Escape), Some(Cancel));
    }

    #[test]
    fn remove_all_confirmation_defaults_to_no_and_yes_asks_for_one_request() {
        let data = data(&[(0, 5), (4, 2)]);
        let mut cursor = Cursor::default();
        press(&mut cursor, &data, Key::Enter);
        cursor.row = 1;
        press(&mut cursor, &data, Key::Enter);
        assert_eq!(cursor.prompt, Some(false));
        // Enter on No closes the prompt without a request.
        assert_eq!(press(&mut cursor, &data, Key::Enter).edit, None);
        assert_eq!(cursor.prompt, None);
        press(&mut cursor, &data, Key::Enter);
        // Escape closes the prompt, keeps the list open and sends nothing.
        let escape = press(&mut cursor, &data, Key::Escape);
        assert!(escape.used && escape.edit.is_none());
        assert_eq!((cursor.prompt, cursor.focus), (None, Focus::Choices));
        press(&mut cursor, &data, Key::Enter);
        press(&mut cursor, &data, Key::ArrowLeft);
        assert_eq!(cursor.prompt, Some(true));
        let yes = press(&mut cursor, &data, Key::Enter);
        assert_eq!(yes.edit, Some(Edit::RemoveAll));
        assert_eq!(cursor.focus, Focus::Choices);
    }

    #[test]
    fn remove_all_asks_and_sends_with_nothing_set() {
        let data = data(&[]);
        let mut cursor = Cursor::default();
        press(&mut cursor, &data, Key::Enter);
        cursor.row = 1;
        press(&mut cursor, &data, Key::Enter);
        assert_eq!(cursor.prompt, Some(false));
        press(&mut cursor, &data, Key::ArrowLeft);
        let yes = press(&mut cursor, &data, Key::Enter);
        assert_eq!((cursor.prompt, yes.edit), (None, Some(Edit::RemoveAll)));
    }

    #[test]
    fn escape_steps_back_from_choices_to_slots_then_leaves_to_the_shared_menu() {
        let data = data(&[(0, 1)]);
        let mut cursor = Cursor::default();
        press(&mut cursor, &data, Key::Enter);
        assert!(press(&mut cursor, &data, Key::Escape).used);
        assert_eq!(cursor.focus, Focus::Slots);
        assert!(!press(&mut cursor, &data, Key::Escape).used);
    }

    #[test]
    fn type_window_opens_from_the_header_applies_a_family_and_escape_keeps_the_filter() {
        let mut data = data(&[]);
        let mut cursor = Cursor::default();
        press(&mut cursor, &data, Key::Enter);
        // Enter on the Type header opens the window on the first family.
        press(&mut cursor, &data, Key::Enter);
        assert_eq!(cursor.families, Some(0));
        press(&mut cursor, &data, Key::ArrowDown);
        assert_eq!(cursor.families, Some(1));
        assert!(press(&mut cursor, &data, Key::Escape).used);
        assert_eq!((cursor.families, cursor.filter), (None, None));
        assert_eq!(cursor.focus, Focus::Choices);
        press(&mut cursor, &data, Key::Enter);
        assert_eq!(cursor.families, Some(1));
        press(&mut cursor, &data, Key::Enter);
        assert_eq!(
            (cursor.families, cursor.filter, cursor.row),
            (None, Some(2), 0)
        );
        data.filter = cursor.filter;
        assert_eq!(data.rows().len(), 2 + 8);
    }

    #[test]
    fn slot_keys_clamp_down_and_page_left_right() {
        let data = data(&[]);
        let mut cursor = Cursor::default();
        for _ in 0..25 {
            press(&mut cursor, &data, Key::ArrowDown);
        }
        assert_eq!(cursor.slot, 19);
        press(&mut cursor, &data, Key::ArrowLeft);
        assert_eq!(cursor.slot, 9);
        press(&mut cursor, &data, Key::ArrowRight);
        press(&mut cursor, &data, Key::ArrowRight);
        assert_eq!(cursor.slot, 19);
    }

    #[test]
    fn choice_rows_follow_the_retained_magic_order_without_spells_that_take_no_slot() {
        let choice = |id, cost| Choice {
            id,
            cost: Some(cost),
            family: None,
            above_level: false,
        };
        let learned = vec![
            choice(513, 3),
            choice(577, 2),
            choice(700, 6),
            choice(736, 0),
        ];
        let rows_for = |order: &[u16]| {
            let mut data = data(&[]);
            data.learned = learned.clone();
            settable_in_order(&mut data.learned, order);
            data.rows()[2..].to_vec()
        };
        let spells = |ids: [u16; 3]| ids.map(Row::Spell).to_vec();
        // Learned last: the retained order holds the new spell after the rest.
        assert_eq!(rows_for(&[513, 700, 736, 577]), spells([513, 700, 577]));
        // Auto sorted.
        assert_eq!(rows_for(&[577, 513, 700, 736]), spells([577, 513, 700]));
        // A spell the order has not taken in yet follows.
        assert_eq!(rows_for(&[700]), spells([700, 513, 577]));
    }

    #[test]
    fn edit_commands_carry_the_received_record() {
        let data = data(&[(1, 5)]);
        let source = BlueMagicSourceId {
            self_id: 7,
            zone_id: 231,
            epoch: 2,
            revision: 3,
        };
        assert_eq!(
            edit_command(
                &data,
                source,
                1,
                [0xa5, 0x5a],
                Edit::Assign { slot: 3, index: 2 }
            ),
            Some(AgentCommand::EditBlueMagicSet {
                source: Some(source),
                table: 1,
                opaque_prefix: [0xa5, 0x5a],
                selected: data.selected,
                slot: Some(3),
                command: 2,
            })
        );
        assert!(matches!(
            edit_command(&data, source, 0, [0; 2], Edit::RemoveAll),
            Some(AgentCommand::EditBlueMagicSet {
                slot: None,
                command: 0,
                ..
            })
        ));
        assert!(matches!(
            edit_command(&data, source, 0, [0; 2], Edit::Remove { slot: 1 }),
            Some(AgentCommand::EditBlueMagicSet {
                slot: Some(1),
                command: 0,
                ..
            })
        ));
    }

    fn bound_snapshot(main: u8, sub: u8) -> SceneSnapshot {
        use kuluu_snapshot::{CurrentJobOrigin, CurrentJobPair};
        SceneSnapshot {
            stage: Stage::InZone,
            self_char_id: Some(7),
            zone_id: Some(231),
            ability_recasts_received: true,
            received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
                main_job: main,
                main_level: 99,
                sub_job: sub,
                sub_level: 49,
            }),
            self_blue_magic_sources: Some(SelfBlueMagicSources {
                self_id: 7,
                zone_id: 231,
                epoch: 1,
                revision: 1,
                jobs: Some(CurrentJobPair {
                    main,
                    sub,
                    origin: CurrentJobOrigin::Login,
                }),
                tables: [
                    BlueMagicTableSource::ReceivedBlue {
                        selected: [3; 20],
                        opaque_prefix: Some([1, 2]),
                    },
                    BlueMagicTableSource::Unknown,
                ],
            }),
            ..SceneSnapshot::default()
        }
    }

    #[test]
    fn the_received_adjustment_raises_the_point_maximum() {
        let mut snapshot = bound_snapshot(16, 3);
        assert_eq!(capacity(&snapshot, 8), (6, 10));
        snapshot.progression.merit = Some(kuluu_snapshot::MeritValues {
            blue_magic_points: 0,
            ..Default::default()
        });
        assert_eq!(capacity(&snapshot, 99), (20, 55));
        snapshot.progression.merit = Some(kuluu_snapshot::MeritValues {
            blue_magic_points: 63,
            ..Default::default()
        });
        assert_eq!(capacity(&snapshot, 99), (20, 118));
        assert_eq!(capacity(&snapshot, 0), (0, 63));
    }

    #[test]
    fn nothing_binds_before_the_ability_recasts_arrive() {
        let snapshot = SceneSnapshot {
            ability_recasts_received: false,
            ..bound_snapshot(16, 3)
        };
        assert_eq!(binding(&snapshot), None);
        assert!(!editable(&snapshot));
    }

    #[test]
    fn the_set_spells_row_needs_a_received_record_of_this_session_and_zone() {
        let mut snapshot = bound_snapshot(16, 3);
        assert!(editable(&snapshot));
        assert_eq!(received(&snapshot, 0), Some(([3; 20], [1, 2])));
        snapshot.zone_id = Some(230);
        assert!(!editable(&snapshot));
        snapshot.zone_id = Some(231);
        snapshot.self_blue_magic_sources = None;
        assert!(!editable(&snapshot));
        // Sub Blue Mage binds the Sub table, whose record is unknown here.
        let sub = bound_snapshot(3, 16);
        assert_eq!(binding(&sub), Some((1, 49)));
        assert!(!editable(&sub));
        assert!(!editable(&bound_snapshot(3, 4)));
    }

    #[test]
    fn a_spell_above_the_bound_level_is_marked() {
        assert!(!above_level(Some(1), 5));
        assert!(!above_level(Some(5), 5));
        assert!(above_level(Some(8), 5));
        assert!(!above_level(Some(u16::MAX), 5));
        assert!(!above_level(None, 5));
    }

    #[test]
    fn binding_prefers_main_blue_then_sub_blue() {
        let mut snapshot = SceneSnapshot::default();
        assert_eq!(binding(&snapshot), None);
        let mut jobs = kuluu_snapshot::CliStatusJobContext {
            main_job: 3,
            main_level: 49,
            sub_job: 16,
            sub_level: 24,
        };
        snapshot.received_clistatus_jobs = Some(jobs);
        assert_eq!(binding(&snapshot), None);
        snapshot.ability_recasts_received = true;
        assert_eq!(binding(&snapshot), Some((1, 24)));
        jobs.main_job = 16;
        jobs.main_level = 99;
        snapshot.received_clistatus_jobs = Some(jobs);
        assert_eq!(binding(&snapshot), Some((0, 99)));
        jobs.main_job = 1;
        jobs.sub_job = 1;
        snapshot.received_clistatus_jobs = Some(jobs);
        assert_eq!(binding(&snapshot), None);
    }
}
