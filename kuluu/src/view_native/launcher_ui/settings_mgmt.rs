//! Settings Management on the character list: save a character's settings
//! to a storage slot, load a slot into a character, and reset a character's
//! settings. The reference observation is
//! docs/lobby-session-paired-observations-20261128.json; the wording comes
//! from the lobby text table (`ffxi_dat::xistring::LOBBY_TEXT_FILE_ID`).
//!
//! Flow: Load or Save on the list (numpad + focuses Load) opens the File
//! Slot picker for the highlighted character. A local slot asks Yes or No,
//! cursor on No, then reports with an OK notice. The Server slot has no
//! Kuluu counterpart. A save to it fails at once, as on the reference trial
//! host; a load fails the same way, which the reference was not seen doing.
//! Shift+Alt+Ctrl+D on a character asks to reset its settings.

use bevy::ecs::system::SystemParam;
use bevy::feathers::controls::FeathersButton;
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::ThemedText;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy::picking::events::PointerPress;
use bevy::picking::hover::Hovered;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::text::LetterSpacing;
use bevy::ui::Pressed;
use bevy::ui_widgets::{Activate, Button};
use kuluu_render::hud::style::{self, space, text_size, Length};
use kuluu_render::hud::typography::MenuLabelFace;
use kuluu_session::lobby_client::CharSlot;

use super::char_list::CharCursor;
use super::common::{hint, row, DefaultFocusTarget};
use super::lobby::cues::{Cue, LobbyCues};
use super::lobby::cursor_row::{self, AnswerLabel, AnswerPointer, AnswerRow};
use super::lobby::help_bar::{self, LobbyHelpText};
use super::lobby::question_box;
use super::lobby::{screen_root, LobbyInputSet, LobbyPromptOpen};
use super::lobby_dialog::{
    dialog_text, light_focused_answer, lobby_text, spawn_answer, spawn_box_screen,
    spawn_notice_screen, DialogChoice, LobbyNotice, PendingLobbyNotice,
};
use super::{CharListData, DefaultCharName, LauncherState};
use crate::settings_backup::{self, SettingsPaths, Slot};
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::DatRootRes;

/// Lobby text entries for Settings Management on game 30261102_0.
mod entry {
    pub const SAVE_PROMPT: [usize; 2] = [199, 200];
    pub const LOAD_PROMPT: [usize; 2] = [201, 202];
    pub const SLOT_LINE: usize = 203;
    pub const SAVED: usize = 219;
    pub const UNABLE_TO_SAVE: usize = 220;
    pub const READ: usize = 221;
    pub const UNABLE_TO_READ: usize = 222;
    pub const DELETED: usize = 223;
    pub const UNABLE_TO_DELETE: usize = 224;
    pub const SAVE_NOT_FOUND: usize = 239;
    pub const LOAD_NOT_FOUND: usize = 240;
    pub const LOAD_HELP: usize = 258;
    pub const SAVE_HELP: usize = 259;
    /// Load help for Server, then slots A to D; save help follows at +5.
    pub const LOAD_ROW_HELP: usize = 260;
    pub const SAVE_ROW_HELP: usize = 265;
}

/// The box of a question, the same as the other lobby confirms.
const CONFIRM_HEIGHT: Length = space::MARGIN.times(9.0);
/// The mark of an empty slot's line, whose hyphens the face draws narrow.
const EMPTY_SLOT_MARK: &str = "---";
/// Extra spacing on an empty slot's line, which brings it to the reference
/// width (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
const EMPTY_SLOT_TRACKING_PX: f32 = 1.75;

/// The reset prompt as the reference showed it; the lobby table does not
/// hold it.
const RESET_PROMPT: &str = "Reset the settings file stored on your hard disk drive that contains %s's macros and map markers etc., to its initial state?";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SettingsMode {
    Load,
    Save,
    Reset,
}

/// A picker row: the Server slot or a local one.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
enum PickerRow {
    Server,
    Local(Slot),
}

impl PickerRow {
    const ALL: [PickerRow; 5] = [
        PickerRow::Server,
        PickerRow::Local(Slot::A),
        PickerRow::Local(Slot::B),
        PickerRow::Local(Slot::C),
        PickerRow::Local(Slot::D),
    ];

    fn index(self) -> usize {
        Self::ALL.iter().position(|r| *r == self).unwrap_or(0)
    }

    fn label(self) -> String {
        match self {
            PickerRow::Server => "Server".to_owned(),
            PickerRow::Local(slot) => format!("Slot {}", slot.letter()),
        }
    }
}

/// The operation in progress and its character.
#[derive(Resource, Debug, Clone)]
pub(super) struct SettingsTask {
    pub mode: SettingsMode,
    pub character: CharSlot,
    slot: Option<Slot>,
    /// The picker row to focus when the picker opens again.
    row: usize,
}

impl SettingsTask {
    pub(super) fn new(mode: SettingsMode, character: CharSlot) -> Self {
        Self {
            mode,
            character,
            slot: None,
            row: 0,
        }
    }
}

#[cfg(test)]
impl SettingsTask {
    pub(super) fn sample(mode: SettingsMode) -> Self {
        let character = CharSlot {
            char_id: 28,
            name: "Lobbykone".into(),
            ..CharSlot::default()
        };
        let mut task = Self::new(mode, character);
        task.slot = (mode != SettingsMode::Reset).then_some(Slot::A);
        task
    }
}

/// The list button to focus once the list is shown again.
#[derive(Resource, Debug, Default)]
struct ReturnToOptions(Option<SettingsMode>);

/// Focuses the button in [`ReturnToOptions`] after the list's default
/// focus, so Escape from the picker keeps the reference's Options cursor.
fn return_to_options_system(
    mut back: ResMut<ReturnToOptions>,
    buttons: Query<(Entity, &ListButton)>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
) {
    let Some(mode) = back.0 else {
        return;
    };
    if let Some((e, _)) = buttons.iter().find(|(_, b)| b.0 == mode) {
        focus.set(e, FocusCause::Navigated);
        visible.0 = true;
        back.0 = None;
    }
}

/// A list button that opens the File Slot picker.
#[derive(Component, Debug, Clone, Copy)]
pub(super) struct ListButton(pub(super) SettingsMode);

/// A pointer press on a Load or Save pill. While the characters have the keys, a press only
/// acts as the window key
/// (docs/charts/ui-menus-window-key-panes.md#character-selection).
#[derive(Resource, Default)]
pub(super) struct BoxPress {
    /// The box had the keys when the frame began, before any press in it.
    had_keys: bool,
    /// The held press came while it did not, so its click opens nothing.
    first: bool,
    /// The roster has still to act on that press, or on a pointer that moved into the box.
    pending: bool,
}

#[cfg(test)]
impl BoxPress {
    /// A press that came while the characters had the keys.
    pub(super) fn press_first(&mut self) {
        self.first = true;
        self.pending = true;
    }
}

/// Notes the box's state ahead of the frame's pointer events, and drops the last press once no
/// pill is held.
fn note_box_keys(
    focus: Res<InputFocus>,
    pills: Query<(Entity, Has<Pressed>), With<ListButton>>,
    mut press: ResMut<BoxPress>,
) {
    press.had_keys = focus.get().is_some_and(|e| pills.contains(e));
    press.pending = false;
    if !pills.iter().any(|(_, held)| held) {
        press.first = false;
    }
}

/// A pointer that moves into the box while the characters have the keys acts as the window key,
/// once for each entry (docs/charts/input-window-pointer.md#windows-with-panes).
fn enter_box_by_pointer(
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    boxes: Query<
        (
            &ComputedNode,
            &bevy::ui::UiGlobalTransform,
            &InheritedVisibility,
        ),
        With<RosterOptions>,
    >,
    mut last_place: Local<Option<Vec2>>,
    mut inside: Local<bool>,
    mut press: ResMut<BoxPress>,
) {
    let place = windows.single().ok().and_then(Window::cursor_position);
    let moved = std::mem::replace(&mut *last_place, place) != place;
    let holds = place.is_some_and(|at| {
        boxes.iter().any(|(node, origin, visible)| {
            kuluu_render::hud::window_pane::pane_holds(at, node, origin, visible)
        })
    });
    if !holds || press.had_keys {
        *inside = holds;
    } else if moved && !std::mem::replace(&mut *inside, true) {
        press.pending = true;
    }
}

/// Records a primary press on a pill for [`start`] and the roster.
fn press_pill(ev: On<PointerPress>, mut press: ResMut<BoxPress>) {
    if ev.button == PointerButton::Primary && !press.had_keys {
        press.first = true;
        press.pending = true;
    }
}

/// The Load and Save pills as the two rows of the roster's Options box. The
/// box has the keys while one of them has the focus.
#[derive(SystemParam)]
pub(super) struct OptionsRows<'w, 's> {
    pills: Query<'w, 's, (Entity, &'static ListButton)>,
    focus: ResMut<'w, InputFocus>,
    visible: Option<ResMut<'w, InputFocusVisible>>,
    /// The row the box was left on. A new roster has new pills, so it starts on Load.
    kept: Local<'s, Option<Entity>>,
    press: Option<ResMut<'w, BoxPress>>,
}

impl OptionsRows<'_, '_> {
    /// Whether the roster has the box. The Delete Character list has none.
    pub(super) fn exist(&self) -> bool {
        !self.pills.is_empty()
    }

    pub(super) fn have_keys(&mut self) -> bool {
        let held = self.focus.get().filter(|e| self.pills.contains(*e));
        if held.is_some() {
            *self.kept = held;
        }
        held.is_some()
    }

    /// Whether a pill was pressed while the characters had the keys, once for each such press.
    pub(super) fn take_press(&mut self) -> bool {
        self.press
            .as_deref_mut()
            .is_some_and(|press| std::mem::take(&mut press.pending))
    }

    pub(super) fn take_keys(&mut self) {
        let kept = self.kept.filter(|e| self.pills.contains(*e));
        if let Some(row) = kept.or_else(|| self.pill(|mode| mode == SettingsMode::Load)) {
            self.point_at(row);
        }
    }

    pub(super) fn give_keys_back(&mut self) {
        self.focus.clear();
    }

    /// Up and Down each go to the other row.
    pub(super) fn step(&mut self) {
        let from = self
            .focus
            .get()
            .and_then(|e| self.pills.get(e).ok())
            .map(|(_, pill)| pill.0);
        if let Some(row) = self.pill(|mode| Some(mode) != from) {
            self.point_at(row);
        }
    }

    fn pill(&self, is: impl Fn(SettingsMode) -> bool) -> Option<Entity> {
        self.pills
            .iter()
            .find_map(|(e, pill)| is(pill.0).then_some(e))
    }

    fn point_at(&mut self, row: Entity) {
        self.focus.set(row, FocusCause::Navigated);
        if let Some(visible) = self.visible.as_deref_mut() {
            visible.0 = true;
        }
        *self.kept = Some(row);
    }
}

#[derive(Component)]
struct SettingsRoot;

/// The roster's Options box, which the File Slot window takes the place of.
#[derive(Component)]
pub(super) struct RosterOptions;

/// Above the roster, so a click meant for this screen never reaches a slot.
const SETTINGS_LAYER: i32 = 1;

pub(crate) struct SettingsManagementPlugin;

impl Plugin for SettingsManagementPlugin {
    fn build(&self, app: &mut App) {
        super::composition::provide_step(app, super::composition::LauncherStep::SettingsManagement);
        app.add_message::<LauncherNav>()
            .init_resource::<BoxPress>()
            .add_systems(
                First,
                (note_box_keys, enter_box_by_pointer)
                    .chain()
                    .run_if(in_state(LauncherState::CharList)),
            )
            .add_systems(
                OnEnter(LauncherState::SettingsSlots),
                (spawn_picker, hide_roster_options),
            )
            .add_systems(
                OnExit(LauncherState::SettingsSlots),
                (despawn_root, show_roster_options),
            )
            .add_systems(
                OnEnter(LauncherState::SettingsConfirm),
                (spawn_confirm, hide_roster_options),
            )
            .add_systems(
                OnExit(LauncherState::SettingsConfirm),
                (despawn_root, show_roster_options),
            )
            .add_systems(
                OnEnter(LauncherState::SettingsNotice),
                (spawn_result_notice, hide_roster_options),
            )
            .add_systems(
                OnExit(LauncherState::SettingsNotice),
                (despawn_root, show_roster_options),
            )
            .add_systems(
                Update,
                (
                    picker_keys_system,
                    light_focused_answer,
                    picker_help_system,
                    picker_cue_system,
                )
                    .chain()
                    .run_if(in_state(LauncherState::SettingsSlots)),
            )
            .add_systems(
                Update,
                (
                    confirm_keys_system,
                    light_focused_answer,
                    confirm_help_system,
                )
                    .chain()
                    .run_if(in_state(LauncherState::SettingsConfirm)),
            )
            .add_systems(
                Update,
                (
                    list_keys_system.in_set(LobbyInputSet::Screen),
                    list_help_system,
                    light_list_pills_system.after(return_to_options_system),
                )
                    .run_if(in_state(LauncherState::CharList)),
            )
            .init_resource::<ReturnToOptions>()
            .add_systems(
                Update,
                return_to_options_system
                    .after(super::common::focus_default_target_system)
                    .run_if(in_state(LauncherState::CharList)),
            )
            .add_systems(
                Update,
                gate_list_buttons.before(super::common::reconcile_focus_system),
            )
            .add_message::<CharacterSettingsReplaced>()
            .add_systems(Update, forget_replaced_settings_system);
    }
}

/// The Load and Save pair under the roster, the reference's Settings
/// Management Options. They act on the highlighted character.
pub(super) fn spawn_list_buttons(panel: &mut ChildSpawnerCommands) {
    spawn_list_button_pair(panel, ["Load settings", "Save settings"], row());
    panel.spawn((ListHelp, hint(String::new())));
}

/// The reference roster's Load over Save, as the File Slot window's pills.
pub(super) fn spawn_list_button_pills(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: space::GUTTER.val(),
            ..default()
        })
        .with_children(|column| {
            for (mode, label) in [(SettingsMode::Load, "Load"), (SettingsMode::Save, "Save")] {
                cursor_row::spawn_sized(
                    column,
                    cursor_row::small_pill(),
                    slot_lettering(label),
                    false,
                )
                .insert((ListButton(mode), Button, TabIndex(0), Hovered::default()))
                .observe(press_pill)
                .observe(move |_ev: On<Activate>, mut commands: Commands| {
                    commands.run_system_cached_with(start, mode);
                });
            }
        });
}

/// Turns the focused Load or Save pill orange, and both plain once focus
/// leaves them.
fn light_list_pills_system(
    focus: Res<InputFocus>,
    mut rows: Query<(Entity, &mut BackgroundColor, &Children), (With<AnswerRow>, With<ListButton>)>,
    mut pointers: Query<&mut Visibility, With<AnswerPointer>>,
    mut labels: Query<&mut TextColor, With<AnswerLabel>>,
) {
    for (row, color, children) in &mut rows {
        let lit = focus.get() == Some(row);
        cursor_row::paint(lit, color, children, &mut pointers, &mut labels);
    }
}

/// The Load and Save buttons alone, labelled `labels` in that order.
fn spawn_list_button_pair(
    panel: &mut ChildSpawnerCommands,
    labels: [&'static str; 2],
    container: impl Bundle,
) {
    panel.spawn(container).with_children(|r| {
        for (mode, label) in [SettingsMode::Load, SettingsMode::Save]
            .into_iter()
            .zip(labels)
        {
            r.spawn_empty()
                .apply_scene(bsn! {
                    @FeathersButton {
                        @caption: bsn! {
                            Text::new(label)
                            ThemedText
                        },
                    }
                    Node { flex_grow: 1.0 }
                    InheritableFont { font: {Handle::<Font>::default()} }
                })
                .insert(ListButton(mode))
                .observe(move |_ev: On<Activate>, mut commands: Commands| {
                    commands.run_system_cached_with(start, mode);
                });
        }
    });
}

/// The help of the focused Load or Save button, if one has focus.
pub(super) fn focused_button_help(
    focus: &InputFocus,
    buttons: &Query<&ListButton>,
    dat: Option<&DatRootRes>,
) -> Option<String> {
    focus
        .get()
        .and_then(|e| buttons.get(e).ok())
        .map(|b| button_help(dat, b.0))
}

/// The help line under the Load and Save pair.
#[derive(Component)]
struct ListHelp;

/// Shows the focused Load or Save button's help, and nothing otherwise.
fn list_help_system(
    focus: Res<InputFocus>,
    buttons: Query<&ListButton>,
    mut help: Query<&mut Text, With<ListHelp>>,
    dat: Option<Res<DatRootRes>>,
) {
    if !focus.is_changed() {
        return;
    }
    let line = focus
        .get()
        .and_then(|e| buttons.get(e).ok())
        .map(|b| button_help(dat.as_deref(), b.0))
        .unwrap_or_default();
    for mut text in &mut help {
        if **text != line {
            **text = line.clone();
        }
    }
}

/// Whether the character list's own controls may act. A screen or box drawn
/// over it leaves the Load and Save buttons on screen.
fn list_has_the_input(state: &LauncherState, prompt: Option<&LobbyPromptOpen>) -> bool {
    *state == LauncherState::CharList && !prompt.is_some_and(|prompt| prompt.0)
}

/// Keeps the Load and Save buttons in the focus order only while the list has
/// the input. The pad ring and focus activation reach nothing without a
/// `TabIndex`, and [`super::common::reconcile_focus_system`] drops focus from
/// a button that loses it.
fn gate_list_buttons(
    state: Option<Res<State<LauncherState>>>,
    prompt: Option<Res<LobbyPromptOpen>>,
    buttons: Query<(Entity, Has<TabIndex>), With<ListButton>>,
    mut commands: Commands,
) {
    let Some(state) = state else {
        return;
    };
    let open = list_has_the_input(state.get(), prompt.as_deref());
    for (button, focusable) in &buttons {
        if open == focusable {
            continue;
        }
        if open {
            commands.entity(button).insert(TabIndex(0));
        } else {
            commands.entity(button).remove::<TabIndex>();
        }
    }
}

/// Starts `mode` for the highlighted character. The New character row has
/// no character, so it only sounds the refusal there. A click on a button
/// under a prompt does nothing.
fn start(
    In(mode): In<SettingsMode>,
    mut commands: Commands,
    state: Res<State<LauncherState>>,
    prompt: Option<Res<LobbyPromptOpen>>,
    chars: Res<CharListData>,
    cursor: Option<Res<CharCursor>>,
    mut default_name: ResMut<DefaultCharName>,
    mut next: ResMut<NextState<LauncherState>>,
    mut cues: LobbyCues,
    press: Option<Res<BoxPress>>,
) {
    if !list_has_the_input(state.get(), prompt.as_deref()) || press.is_some_and(|p| p.first) {
        return;
    }
    let pressed_row = mode != SettingsMode::Reset;
    let Some(character) = cursor.and_then(|c| chars.0.get(c.0).cloned()) else {
        if pressed_row {
            cues.play(Cue::Refuse);
        }
        return;
    };
    if pressed_row {
        cues.play(Cue::Confirm);
    }
    default_name.0 = Some(character.name.clone());
    commands.insert_resource(SettingsTask::new(mode, character));
    next.set(match mode {
        SettingsMode::Reset => LauncherState::SettingsConfirm,
        _ => LauncherState::SettingsSlots,
    });
}

/// Numpad + moves focus to Load, and Left and Right move within the pair. The
/// roster reads those keys itself, for its Options box. Shift+Alt+Ctrl+D asks
/// to reset the highlighted character's settings. A prompt over the roster
/// takes these keys, and its name entry uses Numpad +.
fn list_keys_system(
    mut events: MessageReader<KeyboardInput>,
    prompt: Option<Res<LobbyPromptOpen>>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Query<(Entity, &ListButton)>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
    mut commands: Commands,
    roster: Query<(), With<RosterOptions>>,
) {
    if prompt.is_some_and(|prompt| prompt.0) {
        events.clear();
        return;
    }
    let in_a_row = roster.is_empty();
    let held = |a: KeyCode, b: KeyCode| keys.pressed(a) || keys.pressed(b);
    for ev in events.read() {
        if ev.state != ButtonState::Pressed || ev.repeat {
            continue;
        }
        match ev.key_code {
            KeyCode::ArrowLeft | KeyCode::ArrowRight
                if in_a_row && focus.get().is_some_and(|e| buttons.contains(e)) =>
            {
                let want = if ev.key_code == KeyCode::ArrowLeft {
                    SettingsMode::Load
                } else {
                    SettingsMode::Save
                };
                if let Some((e, _)) = buttons.iter().find(|(_, b)| b.0 == want) {
                    focus.set(e, FocusCause::Navigated);
                    visible.0 = true;
                }
            }
            KeyCode::NumpadAdd if in_a_row => {
                if let Some((e, _)) = buttons.iter().find(|(_, b)| b.0 == SettingsMode::Load) {
                    focus.set(e, FocusCause::Navigated);
                    visible.0 = true;
                }
            }
            KeyCode::KeyD
                if held(KeyCode::ShiftLeft, KeyCode::ShiftRight)
                    && held(KeyCode::AltLeft, KeyCode::AltRight)
                    && held(KeyCode::ControlLeft, KeyCode::ControlRight) =>
            {
                commands.run_system_cached_with(start, SettingsMode::Reset);
            }
            _ => {}
        }
    }
}

/// Makes the per-character stores read a replaced character's files again.
/// Each store loads on its next login when it is idle.
fn forget_replaced_settings_system(
    mut replaced: MessageReader<CharacterSettingsReplaced>,
    config: Option<ResMut<crate::view_native::config_pages::ConfigStoreRes>>,
    markers: Option<ResMut<crate::marker_store::MarkerStoreRes>>,
    macros: Option<ResMut<kuluu_render::hud::macro_bar::MacroLibrary>>,
) {
    let mut any = false;
    for CharacterSettingsReplaced(id) in replaced.read() {
        tracing::info!(
            char_id = id,
            "character settings replaced; stores reload on login"
        );
        any = true;
    }
    if !any {
        return;
    }
    if let Some(mut config) = config {
        config.forget_loaded();
    }
    if let Some(mut markers) = markers {
        markers.loaded = crate::marker_store::MarkerLoad::Idle;
    }
    if let Some(mut macros) = macros {
        macros.char_id = None;
    }
}

/// The help line on the list's Load or Save button.
pub(super) fn button_help(dat: Option<&DatRootRes>, mode: SettingsMode) -> String {
    match mode {
        SettingsMode::Save => lobby_text(dat, entry::SAVE_HELP, "Save character settings file."),
        _ => lobby_text(dat, entry::LOAD_HELP, "Load character settings file."),
    }
}

fn row_help(dat: Option<&DatRootRes>, mode: SettingsMode, row: PickerRow) -> String {
    let base = match mode {
        SettingsMode::Save => entry::SAVE_ROW_HELP,
        _ => entry::LOAD_ROW_HELP,
    };
    let verb = if mode == SettingsMode::Save {
        "Save settings file to"
    } else {
        "Load settings file from"
    };
    let fallback = match row {
        PickerRow::Server => format!("{verb} the PlayOnline server."),
        PickerRow::Local(slot) => {
            format!("{verb} the PlayOnline HDD storage slot {}.", slot.letter())
        }
    };
    lobby_text(dat, base + row.index(), &fallback)
}

fn settings_paths(dat: Option<&DatRootRes>) -> anyhow::Result<SettingsPaths> {
    let install = dat
        .and_then(DatRootRes::get)
        .map(|root| root.root().to_path_buf());
    SettingsPaths::default_for(install)
}

/// The "Options / File Slot" window at the top right. With `pickable`, its
/// rows take focus and pick a slot; without, it only shows the chosen one.
fn spawn_slot_window(screen: &mut ChildSpawnerCommands, lit: PickerRow, pickable: bool) {
    let (mut node, fill, chrome) = kuluu_render::hud::chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.right = space::MARGIN.times(2.0).val();
    node.top = space::MARGIN.times(5.0).val();
    node.width = space::PANEL_WIDTH.val();
    node.align_items = AlignItems::Center;
    node.padding = UiRect::all(space::GUTTER.times(2.0).val());
    node.row_gap = space::PANEL_COLUMN_GAP.val();
    screen.spawn((node, fill, chrome)).with_children(|window| {
        kuluu_render::hud::chrome::spawn_title_row(window, |row| {
            style::spawn_title(row, (), "Options");
        });
        window.spawn(slot_lettering("File Slot"));
        for row_kind in PickerRow::ALL {
            let mut row = cursor_row::spawn_sized(
                window,
                cursor_row::small_pill(),
                slot_lettering(row_kind.label()),
                row_kind == lit,
            );
            if !pickable {
                // Focus on an answer must not clear the chosen slot's bar.
                row.remove::<AnswerRow>();
                continue;
            }
            row.insert((row_kind, Button, TabIndex(0), Hovered::default()))
                .insert_if(DefaultFocusTarget, || row_kind == lit)
                .observe(move |_ev: On<Activate>, mut commands: Commands| {
                    commands.run_system_cached_with(pick_row, row_kind);
                });
        }
    });
}

/// The bold oblique menu lettering of the File Slot window.
fn slot_lettering(text: impl Into<String>) -> impl Bundle {
    (
        Text::new(text.into()),
        style::text_font(text_size::PILL),
        MenuLabelFace,
        TextColor(style::theme::TEXT),
        style::text_outline(),
    )
}

pub(super) fn spawn_picker(
    mut commands: Commands,
    task: Res<SettingsTask>,
    dat: Option<Res<DatRootRes>>,
) {
    let first = PickerRow::ALL[task.row.min(PickerRow::ALL.len() - 1)];
    let help = row_help(dat.as_deref(), task.mode, first);
    commands
        .spawn((SettingsRoot, GlobalZIndex(SETTINGS_LAYER), screen_root()))
        .with_children(|screen| {
            screen.spawn(Node {
                flex_grow: 1.0,
                ..default()
            });
            spawn_slot_window(screen, first, true);
            help_bar::spawn(screen, &help);
        });
}

/// Picking a row: the Server slot and an empty slot to load from end in a
/// notice; a local slot otherwise asks Yes or No.
fn pick_row(
    In(row_kind): In<PickerRow>,
    mut task: ResMut<SettingsTask>,
    mut notice: ResMut<PendingLobbyNotice>,
    mut next: ResMut<NextState<LauncherState>>,
    dat: Option<Res<DatRootRes>>,
    mut cues: LobbyCues,
) {
    cues.play(Cue::Confirm);
    task.row = row_kind.index();
    let dat = dat.as_deref();
    let slot = match row_kind {
        PickerRow::Server => {
            let (index, fallback) = match task.mode {
                SettingsMode::Save => (entry::UNABLE_TO_SAVE, "Unable to save settings file."),
                _ => (entry::UNABLE_TO_READ, "Unable to read settings file."),
            };
            let help = row_help(dat, task.mode, row_kind);
            notice.0 = Some(plain_notice(lobby_text(dat, index, fallback), Some(help)));
            next.set(LauncherState::SettingsNotice);
            return;
        }
        PickerRow::Local(slot) => slot,
    };
    task.slot = Some(slot);
    if task.mode == SettingsMode::Load {
        let empty = settings_paths(dat)
            .and_then(|paths| settings_backup::read_slot(&paths, slot))
            .map(|saved| saved.is_none())
            .unwrap_or(false);
        if empty {
            let text = lobby_text(
                dat,
                entry::LOAD_NOT_FOUND,
                "Unable to load settings file. File not found.",
            );
            let help = row_help(dat, task.mode, row_kind);
            notice.0 = Some(plain_notice(text, Some(help)));
            next.set(LauncherState::SettingsNotice);
            return;
        }
    }
    next.set(LauncherState::SettingsConfirm);
}

fn plain_notice(text: String, help: Option<String>) -> LobbyNotice {
    LobbyNotice {
        text,
        enter: None,
        retry_name: false,
        help,
    }
}

/// Up and Down move between picker rows. Escape returns to the list with
/// focus back on the Load or Save button that opened the picker.
fn picker_keys_system(
    mut events: MessageReader<KeyboardInput>,
    task: Res<SettingsTask>,
    mut back: ResMut<ReturnToOptions>,
    rows: Query<(Entity, &PickerRow)>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
    mut next: ResMut<NextState<LauncherState>>,
    state: Res<State<LauncherState>>,
    mut cues: LobbyCues,
) {
    if state.is_changed() {
        events.clear();
        return;
    }
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let step: isize = match ev.logical_key {
            Key::ArrowUp => -1,
            Key::ArrowDown => 1,
            Key::Escape => {
                cues.play(Cue::Cancel);
                back.0 = Some(task.mode);
                next.set(LauncherState::CharList);
                return;
            }
            _ => continue,
        };
        let current = focus
            .get()
            .and_then(|e| rows.get(e).ok())
            .map_or(0, |(_, r)| r.index() as isize);
        let want = (current + step).clamp(0, PickerRow::ALL.len() as isize - 1) as usize;
        if let Some((e, _)) = rows.iter().find(|(_, r)| r.index() == want) {
            focus.set(e, FocusCause::Navigated);
            visible.0 = true;
        }
    }
}

/// Sounds each move of the File Slot window's cursor, whatever moved it.
fn picker_cue_system(
    focus: Res<InputFocus>,
    state: Res<State<LauncherState>>,
    rows: Query<&PickerRow>,
    mut last: Local<Option<usize>>,
    mut cues: LobbyCues,
) {
    if state.is_changed() {
        *last = None;
    }
    let Some(row) = focus.get().and_then(|e| rows.get(e).ok()) else {
        return;
    };
    if last
        .replace(row.index())
        .is_some_and(|was| was != row.index())
    {
        cues.play(Cue::Move);
    }
}

fn picker_help_system(
    focus: Res<InputFocus>,
    task: Res<SettingsTask>,
    rows: Query<&PickerRow>,
    mut help: Query<&mut Text, With<LobbyHelpText>>,
    dat: Option<Res<DatRootRes>>,
) {
    if !focus.is_changed() {
        return;
    }
    let Some(row_kind) = focus.get().and_then(|e| rows.get(e).ok()) else {
        return;
    };
    help_bar::show(&mut help, &row_help(dat.as_deref(), task.mode, *row_kind));
}

/// Hides the roster's Options box under the File Slot window. The reset
/// prompt opens no window, so the box stays.
fn hide_roster_options(
    task: Res<SettingsTask>,
    mut boxes: Query<&mut Visibility, With<RosterOptions>>,
) {
    if task.mode == SettingsMode::Reset {
        return;
    }
    for mut visibility in &mut boxes {
        *visibility = Visibility::Hidden;
    }
}

fn show_roster_options(mut boxes: Query<&mut Visibility, With<RosterOptions>>) {
    for mut visibility in &mut boxes {
        *visibility = Visibility::Inherited;
    }
}

/// `Slot A (Lobbyrone: 2026, Nov. 28 10:36:57)`, or dashes for an empty
/// slot.
fn slot_line(dat: Option<&DatRootRes>, slot: Slot, saved: Option<(&str, i64)>) -> String {
    let format = lobby_text(dat, entry::SLOT_LINE, "Slot %c (%s: %s)");
    let format = format.trim_start_matches([' ', '\u{3000}']);
    let (name, when) = match saved {
        Some((name, at)) => (name.to_owned(), saved_time(at)),
        None => ("---".to_owned(), "---- --- --. --:--:--".to_owned()),
    };
    xistring_fill(format, slot.letter(), &[&name, &when])
}

/// Fills one `%c` with `letter`, then the `%s` fields in order.
fn xistring_fill(format: &str, letter: char, values: &[&str]) -> String {
    ffxi_dat::xistring::fill_text_fields(&format.replacen("%c", &letter.to_string(), 1), values)
}

/// Local time as the reference printed it: `2026, Nov. 28 10:36:57`.
fn saved_time(unix: i64) -> String {
    use chrono::{Datelike, Local, TimeZone, Timelike};
    const MONTHS: [&str; 12] = [
        "Jan.", "Feb.", "Mar.", "Apr.", "May", "Jun.", "Jul.", "Aug.", "Sep.", "Oct.", "Nov.",
        "Dec.",
    ];
    let Some(t) = Local.timestamp_opt(unix, 0).single() else {
        return "---- --- --. --:--:--".to_owned();
    };
    format!(
        "{}, {} {} {:02}:{:02}:{:02}",
        t.year(),
        MONTHS[t.month0() as usize],
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

/// The prompt text for the task.
fn confirm_text(dat: Option<&DatRootRes>, task: &SettingsTask) -> String {
    let name = task.character.name.as_str();
    let Some(slot) = task.slot.filter(|_| task.mode != SettingsMode::Reset) else {
        return ffxi_dat::xistring::fill_text_fields(RESET_PROMPT, &[name]);
    };
    let ([first, second], fallback) = match task.mode {
        SettingsMode::Save => (
            entry::SAVE_PROMPT,
            [
                "Save %s's settings file, containing macro and",
                "map marker data, to PlayOnline's storage slot %c?",
            ],
        ),
        _ => (
            entry::LOAD_PROMPT,
            [
                "Load %s's settings file, containing macro and",
                "map marker data, from PlayOnline's storage slot %c?",
            ],
        ),
    };
    let line1 = xistring_fill(&lobby_text(dat, first, fallback[0]), slot.letter(), &[name]);
    let line2 = xistring_fill(&lobby_text(dat, second, fallback[1]), slot.letter(), &[]);
    let saved = settings_paths(dat)
        .ok()
        .and_then(|paths| settings_backup::read_slot(&paths, slot).ok().flatten());
    let line3 = slot_line(
        dat,
        slot,
        saved.as_ref().map(|s| (s.name.as_str(), s.saved_at)),
    );
    format!("{line1}\n{line2}\n\n{line3}")
}

/// The slot line under the question, indented.
fn spawn_slot_line(panel: &mut ChildSpawnerCommands, line: String) {
    panel
        .spawn(Node {
            margin: UiRect::left(space::MARGIN.times(2.0).val()),
            ..default()
        })
        .with_children(|indent| {
            let empty = line.contains(EMPTY_SLOT_MARK);
            let mut text = indent.spawn(dialog_text(line));
            if empty {
                text.insert(LetterSpacing::Px(EMPTY_SLOT_TRACKING_PX));
            }
        });
}

pub(super) fn spawn_confirm(
    mut commands: Commands,
    task: Res<SettingsTask>,
    dat: Option<Res<DatRootRes>>,
) {
    let text = confirm_text(dat.as_deref(), &task);
    let chosen = chosen_row(&task);
    let help = chosen.map(|row| row_help(dat.as_deref(), task.mode, row));
    let screen = spawn_box_screen(
        &mut commands,
        (SettingsRoot, GlobalZIndex(SETTINGS_LAYER)),
        question_box::frame_at_least(CONFIRM_HEIGHT),
        help.as_deref(),
        |panel| {
            // The slot line stands apart from the question, indented.
            let (question, slot_line) = match text.split_once("\n\n") {
                Some((question, slot_line)) => (question.to_owned(), Some(slot_line.to_owned())),
                None => (text.clone(), None),
            };
            panel.spawn(dialog_text(question));
            if let Some(line) = slot_line {
                spawn_slot_line(panel, line);
            }
            panel.spawn(cursor_row::answers()).with_children(|answers| {
                spawn_answer(answers, "Yes", 0, false).observe(
                    |_ev: On<Activate>, mut commands: Commands| {
                        commands.run_system_cached(run_task);
                    },
                );
                spawn_answer(answers, "No", 1, true)
                    .insert(DefaultFocusTarget)
                    .observe(
                        |_ev: On<Activate>,
                         task: Res<SettingsTask>,
                         mut next: ResMut<NextState<LauncherState>>| {
                            next.set(after_no(task.mode));
                        },
                    );
            });
        },
    );
    if let Some(chosen) = chosen {
        commands
            .entity(screen)
            .with_children(|screen| spawn_slot_window(screen, chosen, false));
    }
}

/// The local slot the task reads or writes. The reset prompt has none.
fn chosen_row(task: &SettingsTask) -> Option<PickerRow> {
    task.slot
        .filter(|_| task.mode != SettingsMode::Reset)
        .map(PickerRow::Local)
}

/// The result of a task, with the File Slot window still behind its box. The
/// reset prompt opens no window.
pub(super) fn spawn_result_notice(
    mut commands: Commands,
    task: Res<SettingsTask>,
    notice: Res<PendingLobbyNotice>,
) {
    let screen = spawn_notice_screen(
        &mut commands,
        (SettingsRoot, GlobalZIndex(SETTINGS_LAYER)),
        &notice,
    );
    if task.mode == SettingsMode::Reset {
        return;
    }
    let lit = PickerRow::ALL[task.row.min(PickerRow::ALL.len() - 1)];
    commands
        .entity(screen)
        .with_children(|screen| spawn_slot_window(screen, lit, false));
}

/// No returns to the picker, or to the list from the reset prompt.
fn after_no(mode: SettingsMode) -> LauncherState {
    match mode {
        SettingsMode::Reset => LauncherState::CharList,
        _ => LauncherState::SettingsSlots,
    }
}

/// Keeps every help bar on the chosen slot's line, the roster's bar behind
/// the prompt's too, so no other line shows through.
fn confirm_help_system(
    task: Res<SettingsTask>,
    mut help: Query<&mut Text, With<LobbyHelpText>>,
    dat: Option<Res<DatRootRes>>,
) {
    let Some(slot) = task.slot.filter(|_| task.mode != SettingsMode::Reset) else {
        return;
    };
    let line = row_help(dat.as_deref(), task.mode, PickerRow::Local(slot));
    help_bar::show(&mut help, &line);
}

/// Left and Right move between Yes and No. Escape does nothing: the
/// reference ignored it on the reset prompt.
fn confirm_keys_system(
    mut events: MessageReader<KeyboardInput>,
    choices: Query<(Entity, &DialogChoice)>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let want = match ev.logical_key {
            Key::ArrowLeft => 0,
            Key::ArrowRight => 1,
            _ => continue,
        };
        if let Some((e, _)) = choices.iter().find(|(_, c)| c.0 == want) {
            focus.set(e, FocusCause::Navigated);
            visible.0 = true;
        }
    }
}

/// The notice for a finished task, as a lobby table entry and its fallback.
fn result_line(mode: SettingsMode, outcome: &anyhow::Result<bool>) -> (usize, &'static str) {
    match (mode, outcome) {
        (SettingsMode::Save, Ok(true)) => (entry::SAVED, "Settings file saved."),
        (SettingsMode::Save, Ok(false)) => (
            entry::SAVE_NOT_FOUND,
            "Unable to save settings file. File not found.",
        ),
        (SettingsMode::Save, Err(_)) => (entry::UNABLE_TO_SAVE, "Unable to save settings file."),
        (SettingsMode::Load, Ok(true)) => (entry::READ, "Settings file read."),
        (SettingsMode::Load, _) => (entry::UNABLE_TO_READ, "Unable to read settings file."),
        (SettingsMode::Reset, Ok(true)) => (entry::DELETED, "Settings file deleted."),
        (SettingsMode::Reset, _) => (
            entry::UNABLE_TO_DELETE,
            "Unable to delete settings file. File not found.",
        ),
    }
}

/// Runs the confirmed task, reports it with a notice, and makes the in-game
/// stores read the character's settings again on its next login.
fn run_task(
    task: Res<SettingsTask>,
    mut notice: ResMut<PendingLobbyNotice>,
    mut default_name: ResMut<DefaultCharName>,
    mut next: ResMut<NextState<LauncherState>>,
    mut reload: MessageWriter<CharacterSettingsReplaced>,
    dat: Option<Res<DatRootRes>>,
) {
    let dat = dat.as_deref();
    let id = task.character.char_id;
    let outcome = settings_paths(dat).and_then(|paths| match (task.mode, task.slot) {
        (SettingsMode::Save, Some(slot)) => {
            let now = chrono::Local::now().timestamp();
            settings_backup::save_slot(&paths, slot, id, &task.character.name, now)
        }
        (SettingsMode::Load, Some(slot)) => settings_backup::load_slot(&paths, slot, id),
        (SettingsMode::Reset, _) => settings_backup::reset_settings(&paths, id),
        (_, None) => Ok(false),
    });
    if let Err(e) = &outcome {
        tracing::warn!(error = format!("{e:#}"), mode = ?task.mode, "settings management failed");
    }
    let done = matches!(outcome, Ok(true));
    if done && task.mode != SettingsMode::Save {
        reload.write(CharacterSettingsReplaced(id));
    }
    let (index, fallback) = result_line(task.mode, &outcome);
    let help = chosen_row(&task).map(|row| row_help(dat, task.mode, row));
    notice.0 = Some(plain_notice(lobby_text(dat, index, fallback), help));
    default_name.0 = Some(task.character.name.clone());
    next.set(LauncherState::SettingsNotice);
}

/// A character's stored settings changed outside the game, so in-game
/// owners that cache them must load them again on its next login.
#[derive(Message, Debug, Clone, Copy)]
pub(crate) struct CharacterSettingsReplaced(pub u32);

fn despawn_root(mut commands: Commands, q: Query<Entity, With<SettingsRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numpad_plus_focuses_load_unless_a_prompt_is_open() {
        for prompt_open in [false, true] {
            let mut app = App::new();
            app.add_message::<KeyboardInput>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<InputFocus>()
                .init_resource::<InputFocusVisible>()
                .insert_resource(LobbyPromptOpen(prompt_open))
                .add_systems(Update, list_keys_system);
            let load = app.world_mut().spawn(ListButton(SettingsMode::Load)).id();
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::NumpadAdd,
                logical_key: bevy::input::keyboard::Key::Character("+".into()),
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            app.update();
            let focused = app.world().resource::<InputFocus>().get();
            assert_eq!(focused, (!prompt_open).then_some(load));
        }
    }

    #[test]
    fn a_press_on_a_pill_opens_nothing_until_the_box_has_the_keys() {
        for had_keys in [false, true] {
            let mut app = App::new();
            app.add_plugins(bevy::state::app::StatesPlugin)
                .insert_state(LauncherState::CharList)
                .init_resource::<DefaultCharName>()
                .init_resource::<InputFocus>()
                .init_resource::<BoxPress>()
                .insert_resource(CharListData(vec![CharSlot::default()]))
                .insert_resource(CharCursor(0))
                .add_systems(First, note_box_keys);
            let pill = app
                .world_mut()
                .spawn((ListButton(SettingsMode::Save), Pressed))
                .id();
            if had_keys {
                app.world_mut()
                    .resource_mut::<InputFocus>()
                    .set(pill, FocusCause::Navigated);
            }
            app.update();
            let mut press = app.world_mut().resource_mut::<BoxPress>();
            assert_eq!(press.had_keys, had_keys);
            press.first = !had_keys;
            app.world_mut()
                .run_system_cached_with(start, SettingsMode::Save)
                .unwrap();
            app.world_mut().flush();
            assert_eq!(app.world().contains_resource::<SettingsTask>(), had_keys);
            app.world_mut().entity_mut(pill).remove::<Pressed>();
            app.update();
            assert!(!app.world().resource::<BoxPress>().first);
        }
    }

    #[test]
    fn the_file_slot_window_sounds_each_move_of_its_cursor() {
        use super::super::lobby::cues;
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .insert_state(LauncherState::SettingsSlots)
            .init_resource::<InputFocus>()
            .add_systems(Update, picker_cue_system);
        cues::capture(&mut app);
        let rows: Vec<Entity> = PickerRow::ALL
            .into_iter()
            .map(|row| app.world_mut().spawn(row).id())
            .collect();
        for (row, sounds) in [(0, &[][..]), (1, &[1][..]), (1, &[][..]), (0, &[1][..])] {
            app.world_mut()
                .resource_mut::<InputFocus>()
                .set(rows[row], FocusCause::Navigated);
            app.update();
            assert_eq!(cues::played(&mut app), sounds, "row {row}");
        }
    }

    /// The chosen row sounds, whether a key or the pointer chose it.
    #[test]
    fn a_chosen_row_sounds_the_confirm_or_on_an_empty_place_the_refusal() {
        use super::super::lobby::cues;
        for (cursor, sound) in [(0, 2), (1, 4)] {
            let mut app = App::new();
            app.add_plugins(bevy::state::app::StatesPlugin)
                .insert_state(LauncherState::CharList)
                .init_resource::<DefaultCharName>()
                .insert_resource(CharListData(vec![CharSlot::default()]))
                .insert_resource(CharCursor(cursor));
            cues::capture(&mut app);
            app.world_mut()
                .run_system_cached_with(start, SettingsMode::Save)
                .unwrap();
            app.world_mut().flush();
            assert_eq!(cues::played(&mut app), [sound]);
            assert_eq!(app.world().contains_resource::<SettingsTask>(), cursor == 0);
        }
    }

    #[test]
    fn a_save_with_no_settings_reports_file_not_found() {
        let line = |outcome| result_line(SettingsMode::Save, &outcome).0;
        assert_eq!(line(Ok(true)), entry::SAVED);
        assert_eq!(line(Ok(false)), entry::SAVE_NOT_FOUND);
        assert_eq!(line(Err(anyhow::anyhow!("disk"))), entry::UNABLE_TO_SAVE);
    }

    #[test]
    fn the_slot_line_names_the_saver_and_time_or_shows_dashes() {
        assert_eq!(
            slot_line(None, Slot::A, None),
            "Slot A (---: ---- --- --. --:--:--)"
        );
        let line = slot_line(None, Slot::C, Some(("Lobbyrone", 1_764_326_217)));
        assert!(line.starts_with("Slot C (Lobbyrone: 2025, "), "{line}");
    }

    #[test]
    fn the_prompts_name_the_character_and_slot() {
        let task = SettingsTask {
            mode: SettingsMode::Reset,
            character: CharSlot {
                char_id: 27,
                name: "Lobbyrtwo".into(),
                ..CharSlot::default()
            },
            slot: None,
            row: 0,
        };
        assert!(confirm_text(None, &task).contains("contains Lobbyrtwo's macros"));
        assert_eq!(
            xistring_fill(
                "map marker data, to PlayOnline's storage slot %c?",
                'B',
                &[]
            ),
            "map marker data, to PlayOnline's storage slot B?"
        );
        assert_eq!(after_no(SettingsMode::Reset), LauncherState::CharList);
        assert_eq!(after_no(SettingsMode::Save), LauncherState::SettingsSlots);
    }

    #[test]
    fn the_row_help_follows_the_mode() {
        assert_eq!(
            row_help(None, SettingsMode::Save, PickerRow::Local(Slot::A)),
            "Save settings file to the PlayOnline HDD storage slot A."
        );
        assert_eq!(
            row_help(None, SettingsMode::Load, PickerRow::Server),
            "Load settings file from the PlayOnline server."
        );
    }

    fn screen(spawn: impl FnOnce(&mut World)) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(SettingsTask::sample(SettingsMode::Save));
        spawn(app.world_mut());
        app.world_mut().flush();
        app
    }

    fn texts<F: bevy::ecs::query::QueryFilter>(world: &mut World) -> Vec<String> {
        world
            .query_filtered::<&Text, F>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect()
    }

    #[test]
    fn the_picker_is_a_pill_list_in_a_small_window_over_the_help_bar() {
        use super::super::lobby::cursor_row::AnswerRow;
        use super::super::lobby::help_bar::LobbyHelpText;
        use bevy::ecs::system::RunSystemOnce;

        let mut app = screen(|world| {
            world.run_system_once(spawn_picker).unwrap();
        });
        let world = app.world_mut();
        let mut rows: Vec<(usize, bool)> = world
            .query_filtered::<(&PickerRow, Has<DefaultFocusTarget>), With<AnswerRow>>()
            .iter(world)
            .map(|(row, focus)| (row.index(), focus))
            .collect();
        rows.sort();
        assert_eq!(
            rows,
            [(0, true), (1, false), (2, false), (3, false), (4, false)]
        );
        let all = texts::<()>(world);
        assert!(all.contains(&"Options".to_owned()));
        assert!(all.contains(&"File Slot".to_owned()));
        assert_eq!(
            texts::<With<LobbyHelpText>>(world),
            ["Save settings file to the PlayOnline server."]
        );
    }

    /// The reference starts every File Slot label at the same left edge
    /// (docs/lobby-reference-frames-implement-084c-w414-20261225.json).
    #[test]
    fn the_file_slot_pill_labels_start_at_the_left() {
        use super::super::lobby::cursor_row::AnswerRow;
        use bevy::ecs::system::RunSystemOnce;

        let mut app = screen(|world| {
            world.run_system_once(spawn_picker).unwrap();
        });
        let world = app.world_mut();
        let starts: Vec<JustifyContent> = world
            .query_filtered::<&Node, With<AnswerRow>>()
            .iter(world)
            .map(|node| node.justify_content)
            .collect();
        assert_eq!(starts, [JustifyContent::FlexStart; 5]);
    }

    /// The face's hyphens are narrow: an empty slot's dashes are spaced out to
    /// the reference width
    /// (docs/lobby-pill-title-measurements-implement-084c-w401-20261225.json).
    #[test]
    fn the_dashed_slot_line_is_spaced_out_to_the_reference_width() {
        use bevy::ecs::system::RunSystemOnce;
        use bevy::text::LetterSpacing;
        use kuluu_render::hud::style::text_size;
        use kuluu_render::ui_font::list_text_width_px;

        let line = slot_line(None, Slot::A, None);
        let mut world = World::new();
        let spawned = line.clone();
        world
            .run_system_once(move |mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|panel| {
                    spawn_slot_line(panel, spawned.clone());
                });
            })
            .unwrap();
        world.flush();
        let LetterSpacing::Px(tracking) = *world
            .query::<&LetterSpacing>()
            .single(&world)
            .expect("one line")
        else {
            panic!("pixel tracking");
        };
        let width = list_text_width_px(&line, text_size::BODY.pt())
            + tracking * line.chars().count() as f32;
        assert!((0.9..=1.1).contains(&(width / 263.0)), "{width}");
    }

    /// The File Slot window takes the place of the roster's Options box, and
    /// draws over the roster so its clicks never reach a slot.
    #[test]
    fn the_slot_window_replaces_the_options_box_over_the_roster() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = screen(|world| {
            world.spawn((RosterOptions, Visibility::Inherited));
            world.run_system_once(spawn_picker).unwrap();
            world.run_system_once(hide_roster_options).unwrap();
        });
        let world = app.world_mut();
        let options = world
            .query_filtered::<&Visibility, With<RosterOptions>>()
            .single(world)
            .expect("the Options box");
        assert_eq!(*options, Visibility::Hidden);
        let layer = world
            .query_filtered::<&GlobalZIndex, With<SettingsRoot>>()
            .single(world)
            .expect("the picker's layer");
        assert!(layer.0 > 0);

        world.run_system_once(show_roster_options).unwrap();
        let options = world
            .query_filtered::<&Visibility, With<RosterOptions>>()
            .single(world)
            .expect("the Options box");
        assert_eq!(*options, Visibility::Inherited);
    }

    #[test]
    fn the_confirm_asks_in_the_framed_box_with_the_slot_list_behind() {
        use super::super::lobby::cursor_row::AnswerRow;
        use super::super::lobby::help_bar::LobbyHelpText;
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render::hud::style::theme;

        let mut app = screen(|world| {
            world.run_system_once(spawn_confirm).unwrap();
        });
        let world = app.world_mut();
        let mut answers: Vec<(u8, bool)> = world
            .query_filtered::<(&DialogChoice, Has<DefaultFocusTarget>), With<AnswerRow>>()
            .iter(world)
            .map(|(choice, focus)| (choice.0, focus))
            .collect();
        answers.sort();
        assert_eq!(answers, [(0, false), (1, true)], "Yes, then No on focus");

        let frames = world
            .query::<&BorderColor>()
            .iter(world)
            .filter(|edge| **edge == BorderColor::all(theme::FRAME_EDGE))
            .count();
        assert!(frames >= 1, "the question stands in the framed box");

        let all = texts::<()>(world);
        assert!(all.iter().any(|t| t.ends_with("storage slot A?")));
        assert!(all.iter().any(|t| t.starts_with("Slot A (")));
        assert!(all.contains(&"File Slot".to_owned()), "the slot list stays");
        assert_eq!(
            texts::<With<LobbyHelpText>>(world),
            ["Save settings file to the PlayOnline HDD storage slot A."]
        );
    }

    /// The reference keeps the character list and the File Slot window behind
    /// the result notice, with the slot's help line
    /// (docs/lobby-reference-frames-implement-084c-w414-20261225.json).
    #[test]
    fn the_result_notice_stands_over_the_list_and_the_slot_window() {
        use super::super::char_preview::over_roster;
        use super::super::lobby::help_bar::LobbyHelpText;
        use super::super::lobby_dialog::LobbyDialogPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
            .init_state::<LauncherState>()
            .add_message::<KeyboardInput>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .init_resource::<DefaultCharName>()
            .init_resource::<CharListData>()
            .insert_resource(SettingsTask::sample(SettingsMode::Save))
            .add_plugins((SettingsManagementPlugin, LobbyDialogPlugin));
        let options = app
            .world_mut()
            .spawn((RosterOptions, Visibility::Inherited))
            .id();
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::SettingsSlots);
        app.update();

        app.world_mut()
            .run_system_cached_with(pick_row, PickerRow::Server)
            .unwrap();
        app.update();

        let state = app.world().resource::<State<LauncherState>>().get();
        assert!(over_roster(state), "{state:?}");
        assert_eq!(
            app.world().get::<Visibility>(options),
            Some(&Visibility::Hidden)
        );
        let world = app.world_mut();
        assert!(texts::<()>(world).contains(&"File Slot".to_owned()));
        assert_eq!(
            texts::<With<LobbyHelpText>>(world),
            ["Save settings file to the PlayOnline server."]
        );
    }

    #[test]
    fn a_failed_task_reports_over_the_character_list() {
        use super::super::char_preview::over_roster;

        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .add_message::<CharacterSettingsReplaced>()
            .init_resource::<PendingLobbyNotice>()
            .init_resource::<DefaultCharName>()
            // With no slot the task fails before it touches a file.
            .insert_resource(SettingsTask::new(SettingsMode::Save, CharSlot::default()));
        app.world_mut().run_system_cached(run_task).unwrap();

        let NextState::Pending(state) = app.world().resource::<NextState<LauncherState>>() else {
            panic!("the task reports");
        };
        assert!(over_roster(state), "{state:?}");
    }

    /// The rename box leaves the roster drawn, so its Load and Save buttons
    /// stay on screen; neither a click nor the pad ring may use them.
    #[test]
    fn load_and_save_are_out_of_reach_under_a_prompt_over_the_roster() {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .add_message::<KeyboardInput>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .init_resource::<DefaultCharName>()
            .insert_resource(CharListData(vec![CharSlot::default()]))
            .insert_resource(CharCursor(0))
            .init_resource::<LobbyPromptOpen>()
            .add_plugins(SettingsManagementPlugin);
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::CharList);
        let load = app
            .world_mut()
            .spawn((ListButton(SettingsMode::Load), TabIndex(0)))
            .id();
        app.update();
        assert!(app.world().get::<TabIndex>(load).is_some());

        app.world_mut().resource_mut::<LobbyPromptOpen>().0 = true;
        app.update();
        assert!(app.world().get::<TabIndex>(load).is_none());
        app.world_mut()
            .run_system_cached_with(start, SettingsMode::Load)
            .unwrap();
        app.world_mut().flush();
        assert!(!app.world().contains_resource::<SettingsTask>());

        app.world_mut().resource_mut::<LobbyPromptOpen>().0 = false;
        app.update();
        assert!(app.world().get::<TabIndex>(load).is_some());
    }
}
