//! Status > Trust Ascension: the type list (`fe_main`) and the Celestite editor
//! behind its six type rows (`fe_equip`, `fe_inven`).
//!
//! The reference flows are in docs/trust-ascension-research-20261202.md and in
//! [`model`]. Item names, descriptions and gates come from the install; owned
//! Celestite, slot levels and slot contents from s2c 0x08F. Row 1 hands off to
//! the Alter Ego Points owner with [`OpenAlterEgoPoints`] and is dim without it.

mod model;
#[cfg(test)]
mod tests;

use bevy::input::keyboard::Key;
use bevy::prelude::*;
use ffxi_dat::item_dat::ItemTable;
use ffxi_proto::trust_ascension::{CELESTITE_ITEM_BASE, SLOTS};
use kuluu_render::audio_state::{SfxEvent, SystemSfxTable};
use kuluu_render::dat_root::SharedDatRoot;
use kuluu_render::hud::list_view::ScrollGripDrag;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::status_panel::{
    trust_ascension_open, CELESTITE_CASE_KEY_ITEM, CIPHER_BRACELET_KEY_ITEM,
};
use kuluu_render::hud::status_text::StatusText;
use kuluu_render::hud::trust_ascension_panel::{
    scrolled_by_pointer, CelestiteRow, CelestiteSlot, CelestiteTone, TrustAscensionPanelSystems,
    TrustAscensionPanelView,
};
use kuluu_render::{Action as KeyAction, Bindings, InputMode, MenuKind, MenuStack, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{SceneSnapshot, Stage};

use model::{
    CelestiteCatalogue, CelestiteInfo, Editor, EditorContext, EditorEffect, EditorInput, Focus,
    RowState, CELESTITE_COUNT, LIST_ROWS,
};

use super::alter_ego_points::ALTER_EGO_GROUPS;
use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{CommandFeedback, MessageResource};
use crate::view_native::input::CommandTx;
use crate::view_native::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("native-trust-ascension");

/// The route's root page, `fe_main`.
pub const TRUST_ASCENSION_MENU: MenuPageId = MenuPageId::ROOT;
/// The page under the Celestite windows.
const EDITOR: MenuPageId = MenuPageId(1);

/// Entry of [`MessageResource::Errors`]: "That command cannot be used outside
/// of your Mog House."
const OUTSIDE_MOG_HOUSE: u16 = 178;

/// The rows of `fe_main` and their 75.DAT help lines. Row 0 is Alter Ego
/// Points; the rest are the alter ego types in order.
const TRUST_ROWS: [(&str, u16); 7] = [
    ("Alter Ego Points", 1096),
    ("Tank", 1100),
    ("Melee Fighter", 1101),
    ("Ranged Fighter", 1102),
    ("Offensive Caster", 1103),
    ("Healer", 1104),
    ("Support", 1105),
];
/// 75.DAT help of the editor, one line per type from tank.
const EDITOR_HELP: u16 = 1106;

/// The highest Kind with a badge; a higher one opens the slot without one.
const TOP_BADGE_LEVEL: u8 = 15;

const POINTS_ACTION: MenuActionId = MenuActionId(1);
/// Type t's row sends this plus t.
const EDITOR_ACTION: u64 = 10;

/// Row 1 of `fe_main` was chosen.
#[derive(Message, Debug, Clone, Copy)]
pub struct OpenAlterEgoPoints;

/// A key for the open editor, from the provider menu input.
#[derive(Message, Debug, Clone, Copy)]
pub struct TrustEditorKey(EditorInput);

/// Ctrl+Alt turns Left and Right into the previous and next alter ego type.
fn chorded(input: EditorInput, held: Option<&ButtonInput<KeyCode>>) -> EditorInput {
    let chord = held.is_some_and(|keys| {
        keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight])
            && keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight])
    });
    match input {
        EditorInput::Left if chord => EditorInput::PrevType,
        EditorInput::Right if chord => EditorInput::NextType,
        other => other,
    }
}

/// The editor's reading of `key`, or None unless the editor holds the keys.
pub fn editor_key(key: &Key, bindings: &Bindings, stack: &MenuStack) -> Option<TrustEditorKey> {
    if stack.current()?.kind != kind(EDITOR) {
        return None;
    }
    [
        (KeyAction::NavUp, EditorInput::Up),
        (KeyAction::NavDown, EditorInput::Down),
        (KeyAction::NavLeft, EditorInput::Left),
        (KeyAction::NavRight, EditorInput::Right),
        (KeyAction::NavConfirm, EditorInput::Confirm),
        (KeyAction::NavCancel, EditorInput::Cancel),
        (KeyAction::SelectActiveWindow, EditorInput::SwitchWindow),
    ]
    .into_iter()
    .find(|(action, _)| bindings.matches_logical(*action, key))
    .map(|(_, input)| TrustEditorKey(input))
}

fn kind(page: MenuPageId) -> MenuKind {
    MenuKind::Provided {
        route: MenuRoute::TrustAscension,
        page,
    }
}

#[derive(Resource, Default)]
struct Catalogue(CelestiteCatalogue);

/// The open editor; None while its page is not on the stack.
#[derive(Resource, Default)]
struct OpenEditor(Option<Editor>);

pub struct TrustAscensionPlugin;

impl Plugin for TrustAscensionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::TrustAscension, OWNER)
            .expect("Trust Ascension requires one route owner");
        app.init_resource::<Catalogue>()
            .init_resource::<OpenEditor>()
            .init_resource::<TrustAscensionPanelView>()
            .add_message::<ProviderMenuAction>()
            .add_message::<CommandFeedbackEmitted>()
            .add_message::<OpenAlterEgoPoints>()
            .add_message::<TrustEditorKey>()
            .add_message::<SfxEvent>()
            .add_systems(
                Update,
                load_catalogue.run_if(resource_exists_and_changed::<SharedDatRoot>),
            )
            .add_systems(
                Update,
                (
                    publish.in_set(MenuNavigationSet::Providers),
                    (apply_actions, apply_keys, scroll_list)
                        .chain()
                        .in_set(NativeProviderMenuSet::Effects),
                    update_panel
                        .after(NativeProviderMenuSet::Effects)
                        .before(TrustAscensionPanelSystems),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn load_catalogue(root: Res<SharedDatRoot>, mut catalogue: ResMut<Catalogue>) {
    let Some(root) = root.get() else {
        catalogue.0 = CelestiteCatalogue::default();
        return;
    };
    let items = ItemTable::open_from_root(root);
    catalogue.0 = CelestiteCatalogue(
        (0..=CELESTITE_COUNT)
            .map(|index| {
                let id = CELESTITE_ITEM_BASE + u16::from(index);
                let item = items.lookup(id).filter(|_| index > 0);
                item.map_or_else(CelestiteInfo::default, |item| CelestiteInfo {
                    name: item.name,
                    description: item.description,
                    gate: items.celestite_gate(id),
                })
            })
            .collect(),
    );
}

fn reset(
    mut providers: ResMut<MenuProviders>,
    mut editor: ResMut<OpenEditor>,
    mut view: ResMut<TrustAscensionPanelView>,
) {
    providers.clear_route(MenuRoute::TrustAscension);
    editor.0 = None;
    view.set_if_neq(TrustAscensionPanelView::default());
}

fn row(id: u64, label: &str, help: &str, enabled: bool, action: MenuRowAction) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id: MenuRowId(id),
        label: label.into(),
        help: help.into(),
        enabled,
        action,
    }
}

/// `fe_main`. Alter Ego Points needs the cipher bracelet and its owner; the
/// types need the Celestite Case.
fn trust_page(
    snap: &SceneSnapshot,
    help: Option<&StatusText>,
    points_owner: bool,
) -> MenuPageContent {
    let bracelet = snap.key_items.contains(&CIPHER_BRACELET_KEY_ITEM);
    let case = snap.key_items.contains(&CELESTITE_CASE_KEY_ITEM);
    let rows = TRUST_ROWS
        .iter()
        .enumerate()
        .map(|(i, (label, line))| {
            let help = help
                .and_then(|text| text.help.get(*line))
                .unwrap_or_default();
            let (enabled, action) = match i.checked_sub(1) {
                None => (bracelet && points_owner, POINTS_ACTION),
                Some(kind) => (case, MenuActionId(EDITOR_ACTION + kind as u64)),
            };
            row(
                1 + i as u64,
                label,
                help,
                enabled,
                MenuRowAction::Domain(action),
            )
        })
        .collect();
    MenuPageContent {
        title: "Trust Ascension".into(),
        rows,
        vertical: MenuVerticalPolicy::Wrap,
        presentation: MenuPresentation {
            untitled_list: true,
            ..default()
        },
    }
}

/// The page under the editor: the help bar's title and line. The panel draws
/// the windows.
fn editor_page(editor: &Editor, help: Option<&StatusText>) -> MenuPageContent {
    let help = help
        .and_then(|text| text.help.get(EDITOR_HELP + editor.kind as u16))
        .unwrap_or_default();
    MenuPageContent {
        title: "Trust Ascension".into(),
        rows: vec![row(1, "", help, true, MenuRowAction::ReadOnly)],
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation {
            surface: MenuSurface::FeatureOwned,
            retain_route_root: true,
            ..default()
        },
    }
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    status_text: Option<Res<StatusText>>,
    editor: Res<OpenEditor>,
    mut providers: ResMut<MenuProviders>,
) {
    let Some(snap) = scene
        .as_deref()
        .map(|scene| &scene.snapshot)
        .filter(|snap| {
            input.is_some() && snap.stage == Stage::InZone && trust_ascension_open(snap)
        })
    else {
        providers.clear_route(MenuRoute::TrustAscension);
        return;
    };
    let points_owner = providers
        .projection(MenuRoute::AlterEgo, ALTER_EGO_GROUPS)
        .is_some();
    let help = status_text.as_deref();
    let closed = Editor::new(0, false);
    let pages = [
        (TRUST_ASCENSION_MENU, trust_page(snap, help, points_owner)),
        (
            EDITOR,
            editor_page(editor.0.as_ref().unwrap_or(&closed), help),
        ),
    ];
    for (id, content) in pages {
        providers
            .publish_presented(MenuRoute::TrustAscension, OWNER, id, content)
            .expect("Trust Ascension owns its pages");
    }
}

fn send(command: Option<&CommandTx>, request: AgentCommand) {
    if let Some(command) = command {
        if let Err(error) = command.0.try_send(request) {
            tracing::warn!(%error, "Trust Ascension request not queued");
        }
    }
}

/// Whether the Trust Ascension windows can change anything: in a Mog House, and
/// not as a monipulator.
pub(super) fn edit_allowed(snap: &SceneSnapshot) -> bool {
    snap.self_in_mog_house() && !snap.is_monipulator()
}

/// Opens the editor of one type. The reference asks for the table when none has
/// arrived, and reads the Mog House flag once, at open.
fn open_editor(stack: &mut MenuStack, kind_index: usize, snap: &SceneSnapshot) -> Editor {
    stack.push(kind(EDITOR));
    Editor::new(kind_index, edit_allowed(snap))
}

fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    scene: Option<Res<SceneState>>,
    command: Option<Res<CommandTx>>,
    mut mode: Option<ResMut<InputMode>>,
    mut editor: ResMut<OpenEditor>,
    mut points: MessageWriter<OpenAlterEgoPoints>,
) {
    for action in actions.read() {
        if action.selection.projection.route != MenuRoute::TrustAscension
            || providers.resolve(action.selection).is_err()
        {
            continue;
        }
        let (Some(scene), Some(InputMode::Menu(stack))) = (scene.as_deref(), mode.as_deref_mut())
        else {
            continue;
        };
        if action.action == POINTS_ACTION {
            points.write(OpenAlterEgoPoints);
            continue;
        }
        let Some(kind_index) = action
            .action
            .0
            .checked_sub(EDITOR_ACTION)
            .map(|kind| kind as usize)
        else {
            continue;
        };
        editor.0 = Some(open_editor(stack, kind_index, &scene.snapshot));
        if scene.snapshot.progression.celestite.is_none() {
            send(command.as_deref(), AgentCommand::RequestCelestite);
        }
    }
}

fn context<'a>(snap: &'a SceneSnapshot, catalogue: &'a CelestiteCatalogue) -> EditorContext<'a> {
    EditorContext {
        table: snap.progression.celestite.as_ref(),
        main_level: kuluu_render::snapshot::self_jobs(snap).map_or(0, |jobs| jobs.main_level),
        catalogue,
    }
}

fn apply_keys(
    mut keys: MessageReader<TrustEditorKey>,
    scene: Option<Res<SceneState>>,
    catalogue: Res<Catalogue>,
    command: Option<Res<CommandTx>>,
    sounds: Option<Res<SystemSfxTable>>,
    mut mode: Option<ResMut<InputMode>>,
    mut editor: ResMut<OpenEditor>,
    (mut sfx, mut feedback): (
        MessageWriter<SfxEvent>,
        MessageWriter<CommandFeedbackEmitted>,
    ),
    held: Option<Res<ButtonInput<KeyCode>>>,
) {
    let Some(InputMode::Menu(stack)) = mode.as_deref_mut() else {
        keys.clear();
        editor.0 = None;
        return;
    };
    // The editor lives as long as its page is on the stack.
    if !stack.levels.iter().any(|level| level.kind == kind(EDITOR)) {
        keys.clear();
        editor.0 = None;
        return;
    }
    let Some(scene) = scene.as_deref() else {
        return;
    };
    let context = context(&scene.snapshot, &catalogue.0);
    let table = sounds.as_deref();
    for &TrustEditorKey(input) in keys.read() {
        let Some(open) = editor.0.as_mut() else {
            continue;
        };
        for effect in open.input(chorded(input, held.as_deref()), &context) {
            let sound = match effect {
                EditorEffect::MoveSound => table.and_then(|t| t.ui_menu_move),
                EditorEffect::ConfirmSound => table.and_then(|t| t.ui_menu_confirm),
                EditorEffect::CancelSound => table.and_then(|t| t.ui_menu_cancel),
                EditorEffect::ErrorSound => table.and_then(|t| t.ui_menu_error),
                EditorEffect::SwitchSound => table.and_then(|t| t.ui_window_switch),
                EditorEffect::RefuseOutside => {
                    feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                        MessageResource::Errors,
                        OUTSIDE_MOG_HOUSE,
                    )));
                    None
                }
                EditorEffect::Register { kind, slots } => {
                    send(
                        command.as_deref(),
                        AgentCommand::RegisterCelestite { kind, slots },
                    );
                    None
                }
                EditorEffect::Close => {
                    stack.pop();
                    None
                }
            };
            if let Some(se_id) = sound {
                sfx.write(SfxEvent::new(se_id));
            }
        }
    }
}

/// Scrolls the Celestite list by the pointer while it has the keys.
fn scroll_list(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    catalogue: Res<Catalogue>,
    drag: Option<ResMut<ScrollGripDrag>>,
    mut editor: ResMut<OpenEditor>,
) {
    let on_top = matches!(mode.as_deref(), Some(InputMode::Menu(stack))
        if stack.current().is_some_and(|level| level.kind == kind(EDITOR)));
    let (true, Some(scene), Some(mut drag)) = (on_top, scene, drag) else {
        return;
    };
    let Some(open) = editor.0.as_ref().filter(|open| open.focus == Focus::List) else {
        return;
    };
    let total = context(&scene.snapshot, &catalogue.0).owned().len();
    let next = scrolled_by_pointer(&mut drag, (open.top, open.row), total, LIST_ROWS);
    if let (Some((top, row)), Some(open)) = (next, editor.0.as_mut()) {
        (open.top, open.row) = (top, row);
    }
}

/// What the windows show for an open editor.
fn view_for(editor: &Editor, context: &EditorContext) -> TrustAscensionPanelView {
    let owned = context.owned();
    let name = |index: u8| {
        context
            .catalogue
            .get(index)
            .map_or_else(String::new, |info| info.name.clone())
    };
    let equipped = |slot: usize| {
        context
            .table
            .map_or(0, |table| table.equipped[editor.kind][slot])
    };
    let slots = (0..SLOTS)
        .map(|slot| match editor.slot_level(context, slot) {
            0 => CelestiteSlot::default(),
            level => CelestiteSlot {
                level: (level <= TOP_BADGE_LEVEL).then_some(level),
                name: name(equipped(slot)),
            },
        })
        .collect();
    let list = owned
        .iter()
        .skip(editor.top)
        .take(LIST_ROWS)
        .map(|&index| CelestiteRow {
            item_no: CELESTITE_ITEM_BASE + u16::from(index),
            name: name(index),
            tone: match editor.row_state(context, index) {
                RowState::Pending => CelestiteTone::Picked,
                RowState::Equipped => CelestiteTone::Equipped,
                RowState::Usable => CelestiteTone::Usable,
                RowState::Unusable => CelestiteTone::Unusable,
            },
        })
        .collect();
    let under_cursor = match editor.focus {
        Focus::Slots if editor.slot_level(context, editor.slot) > 0 => equipped(editor.slot),
        Focus::Slots => 0,
        Focus::List => owned.get(editor.row).copied().unwrap_or(0),
    };
    let item = context.catalogue.get(under_cursor);
    TrustAscensionPanelView {
        heading: TRUST_ROWS[editor.kind + 1].0.into(),
        slots,
        list,
        list_top: editor.top,
        list_total: owned.len(),
        // The slot row stays marked while the list holds the keys.
        slot_cursor: (editor.slot_level(context, editor.slot) > 0).then_some(editor.slot),
        list_cursor: (editor.focus == Focus::List && !owned.is_empty())
            .then(|| editor.row.saturating_sub(editor.top)),
        item_description: item.map_or_else(String::new, |info| info.description.clone()),
    }
}

fn update_panel(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    catalogue: Res<Catalogue>,
    editor: Res<OpenEditor>,
    mut view: ResMut<TrustAscensionPanelView>,
) {
    let next = match (mode.as_deref(), scene.as_deref(), editor.0.as_ref()) {
        (Some(InputMode::Menu(stack)), Some(scene), Some(editor))
            if scene.snapshot.stage == Stage::InZone
                && stack.levels.iter().any(|level| level.kind == kind(EDITOR)) =>
        {
            view_for(editor, &context(&scene.snapshot, &catalogue.0))
        }
        _ => TrustAscensionPanelView::default(),
    };
    view.set_if_neq(next);
}
