use std::collections::BTreeSet;

use bevy::ecs::system::SystemParam;
use bevy::input::gamepad::{Gamepad, GamepadConnectionEvent};
use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use bevy::input::gamepad::GamepadButton;
use kuluu_render::hud::config_page::{ConfigFieldValues, ConfigKey};
use kuluu_render::hud::death_prompt::is_dead;
use kuluu_render::hud::macro_bar::{MacroBarState, MacroRow};
use kuluu_render::hud::menu_navigation::{MenuPageId, MenuRoute};
use kuluu_render::hud::software_keyboard::{
    KeyboardDirection, KeyboardOwner, SoftwareKeyboardPress, SoftwareKeyboardState,
};
use kuluu_render::hud_hide::HudHidden;
use kuluu_render::keybinds::pad::{apply_axial_stick_deadzone, apply_stick_deadzone};
use kuluu_render::{Action, Bindings, InputMode, MenuKind, PadAction, PadBindings, SceneState};

use super::held_repeat::{FrameClock, Repeat};
use super::text_input::software_keyboard::TextFields;
use super::text_input::window_card_page::shows_card;

/// Owns gamepad device selection, stick and button reading, launcher
/// navigation from the pad, and release of held pad state when play ends.
///
/// The bootstrap registers [`PadStickIntent`], [`PadPressed`] and
/// [`PadKeyEvent`] as contracts, because keyboard and menu consumers read
/// them whether or not a pad is in use. Omitting this plugin leaves them at
/// rest.
pub struct GamepadInputPlugin;

impl Plugin for GamepadInputPlugin {
    fn build(&self, app: &mut App) {
        use super::AppPhase;
        app.init_resource::<PrimaryGamepad>()
            .init_resource::<PadStickIntent>()
            .init_resource::<PadPressed>()
            .add_message::<PadKeyEvent>()
            .add_message::<OpenSoftwareKeyboard>()
            .add_systems(
                PreUpdate,
                track_primary_gamepad_system.before(bevy::input::InputSystems),
            )
            .add_systems(
                Update,
                gamepad_launcher_nav_system.run_if(in_state(AppPhase::Launcher)),
            )
            // After InputSystems, which refreshes the Gamepad components.
            .add_systems(
                PreUpdate,
                (gamepad_stick_system, gamepad_action_system)
                    .after(bevy::input::InputSystems)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), drain_pad_state);
    }
}

/// The pad asked for the software keyboard. No keyboard key sends this.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct OpenSoftwareKeyboard;

/// Config > Misc. 4 > Software Keyboard, whose value 0 is Off.
const SOFTWARE_KEYBOARD: ConfigKey = ConfigKey::new("software_keyboard");

/// What pad function 12 does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Function12 {
    Screenshot,
    OpenSoftwareKeyboard,
    Nothing,
}

/// The reference takes a screenshot while the windows are hidden. Otherwise it
/// opens the software keyboard from the field with no menu open, or on a macro
/// line under edit, unless the option is Off
/// (docs/software-keyboard-research-20261202.md s2,
/// docs/macro-picker-gamepad-survey-131d-w532-20261209.json). An open chat line
/// takes no press (docs/macro-chat-draft-survey-8d0c-w135-20261209.json).
fn function_12(windows_hidden: bool, takes_keyboard: bool, keyboard_on: bool) -> Function12 {
    if windows_hidden {
        Function12::Screenshot
    } else if takes_keyboard && keyboard_on {
        Function12::OpenSoftwareKeyboard
    } else {
        Function12::Nothing
    }
}

/// Pins gamepad-reading systems to one physical device, rather than each
/// calling `gamepads.iter().next()` independently. Steam Input can mirror one
/// physical Deck controller as two simultaneous `Gamepad` entities (see the
/// doc comment on `gamepad_launcher_nav_system`); if the launcher's and the
/// in-game systems each pick a different one of the pair, a mirrored press
/// can still read as `just_pressed` on the *other* entity on the very first
/// in-game frame after a screen transition (e.g. login's character-select
/// confirm bleeding into an in-game Commands confirm). Latching to the
/// first-ever-connected entity and holding it across screens closes that gap.
/// Disconnecting it hands control to the earliest-connected pad still present.
#[derive(Resource, Default)]
pub(super) struct PrimaryGamepad {
    primary: Option<Entity>,
    /// Connected pads in connection order, primary included.
    connected: Vec<Entity>,
}

pub(super) fn track_primary_gamepad_system(
    mut primary: ResMut<PrimaryGamepad>,
    mut connections: MessageReader<GamepadConnectionEvent>,
) {
    for ev in connections.read() {
        tracing::info!(
            target: "launcher_input",
            gamepad = ?ev.gamepad,
            connected = ev.connected(),
            "gamepad connection"
        );
        if ev.connected() {
            if !primary.connected.contains(&ev.gamepad) {
                primary.connected.push(ev.gamepad);
            }
            if primary.primary.is_none() {
                primary.primary = Some(ev.gamepad);
            }
        } else {
            primary.connected.retain(|&e| e != ev.gamepad);
            if primary.primary == Some(ev.gamepad) {
                primary.primary = primary.connected.first().copied();
            }
        }
    }
}

fn primary_gamepad<'a>(
    primary: &PrimaryGamepad,
    gamepads: &'a Query<&Gamepad>,
) -> Option<&'a Gamepad> {
    primary.primary.and_then(|e| gamepads.get(e).ok())
}

/// Stick state past the reference's per-axis dead zone, refreshed every render frame and consumed
/// by `dispatch_movement_system` / `camera_polish_system` as true analog
/// axes — never digitized into synthetic key holds. `movement` is
/// (right, forward) in the camera/lock frame; `camera` is (yaw, pitch) with
/// `PadBindings::invert_camera_y` already applied.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq)]
pub struct PadStickIntent {
    pub movement: Vec2,
    pub camera: Vec2,
}

/// `Action`s the pad fired this frame, consumed by `handle_input_system`
/// alongside `Bindings::just_pressed`. Direct dispatch instead of pulsing
/// synthetic `KeyCode`s into `ButtonInput` — a synthesized press has no
/// matching OS release event, so it poisoned held-key state (kuluu-obha).
#[derive(Resource, Default, Debug)]
pub struct PadPressed {
    fired: BTreeSet<Action>,
    cancel: bool,
    target_step: Option<super::dpad_target::TargetStep>,
    logout: bool,
    macro_toggle: Option<MacroRow>,
    macro_dismiss: bool,
    macro_step: Option<NavDir>,
    macro_confirm: bool,
    /// The two palette triggers, Ctrl then Alt.
    triggers: [bool; 2],
}

impl PadPressed {
    /// Fires `action` for this frame, as a pad button would.
    pub(super) fn fire(&mut self, action: Action) {
        self.fired.insert(action);
    }

    /// Queues a d-pad target step for this frame, as the pad system would.
    #[cfg(test)]
    pub(super) fn step_target(&mut self, step: Option<super::dpad_target::TargetStep>) {
        self.target_step = step;
    }

    pub fn just_pressed(&self, action: Action) -> bool {
        self.fired.contains(&action)
    }

    /// The d-pad Left or Right press that steps the world target this frame.
    pub fn target_step(&self) -> Option<super::dpad_target::TargetStep> {
        self.target_step
    }

    /// The pad Logout function went down in the world this frame.
    pub fn logout_just_pressed(&self) -> bool {
        self.logout
    }

    /// The macro palette whose pad function went down in the world this frame.
    pub fn macro_toggle(&self) -> Option<MacroRow> {
        self.macro_toggle
    }

    /// Cancel went down while a macro palette was latched open.
    pub fn macro_dismiss(&self) -> bool {
        self.macro_dismiss
    }

    /// The direction that moves an open palette this frame. Up and Down count
    /// only while a palette trigger is down.
    pub(super) fn macro_step(&self) -> Option<NavDir> {
        self.macro_step.filter(|dir| match dir {
            NavDir::Left | NavDir::Right => true,
            NavDir::Up | NavDir::Down => self.macro_held(),
        })
    }

    /// Whether a palette trigger is down, in any input mode.
    pub(super) fn macro_held(&self) -> bool {
        self.triggers.contains(&true)
    }

    /// Whether the trigger of the Ctrl palette is down, in any input mode.
    pub(super) fn ctrl_trigger_held(&self) -> bool {
        self.triggers[0]
    }

    /// The two palette triggers, Ctrl then Alt, in any input mode.
    pub(super) fn triggers_held(&self) -> [bool; 2] {
        self.triggers
    }

    /// Whether both palette triggers are down, in any input mode.
    pub(super) fn both_triggers_held(&self) -> bool {
        !self.triggers.contains(&false)
    }

    #[cfg(test)]
    pub(super) fn with_triggers(triggers: [bool; 2]) -> Self {
        Self {
            triggers,
            ..Self::default()
        }
    }

    /// Confirm went down while a macro palette was latched open.
    pub fn macro_confirm(&self) -> bool {
        self.macro_confirm
    }

    /// The pad Cancel function went down this frame, in any input mode.
    /// The event cancel input reads it whatever the mode-specific effect is.
    pub fn cancel_just_pressed(&self) -> bool {
        self.cancel
    }

    #[cfg(test)]
    pub(crate) fn cancel_pressed() -> Self {
        Self {
            cancel: true,
            ..Self::default()
        }
    }
}

/// A synthesized key event (a pad press, or a held menu direction key repeating) for `text_input_system`'s raw-event handlers,
/// carried on its own message channel so Bevy's `keyboard_input_system` never
/// sees it (a synthetic press in the global `KeyboardInput` queue also lands
/// in `ButtonInput<KeyCode>` the next frame, with no release to clear it).
#[derive(Message, Debug, Clone)]
pub struct PadKeyEvent(pub KeyboardInput);

/// One step of launcher focus movement, in screen space: `+y` is down, the
/// convention `ComputedNode`/`UiGlobalTransform` centers are scored in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NavDir {
    Up,
    Down,
    Left,
    Right,
}

impl NavDir {
    pub(super) fn as_vec2(self) -> Vec2 {
        match self {
            NavDir::Up => Vec2::new(0.0, -1.0),
            NavDir::Down => Vec2::new(0.0, 1.0),
            NavDir::Left => Vec2::new(-1.0, 0.0),
            NavDir::Right => Vec2::new(1.0, 0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PageDir {
    Prev,
    Next,
}

/// Pad intent for the launcher, consumed by `launcher_ui::common`. A message
/// rather than direct focus manipulation so the keyboard and mouse paths keep
/// their own, unchanged handlers.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LauncherNav {
    Move(NavDir),
    Confirm,
    Cancel,
    /// The deliberate second button (North/Y): arms a destructive action on
    /// the focused widget. Dropped when the player bound it to Confirm or Cancel.
    Secondary,
    Page(PageDir),
}

/// Deflection past the deadzone that arms a fresh stick-driven move, and the
/// lower one it must fall back under to re-arm. A stick parked exactly at the
/// activation edge would otherwise cross it every frame and walk the ring.
const STICK_NAV_ACTIVATE: f32 = 0.55;
const STICK_NAV_RELEASE: f32 = 0.33;

/// Maps a stick deflection past its deadzone to a nav direction. A pad
/// stick's +y is up; screen space's is down.
pub(super) fn stick_nav_dir(stick: Vec2, deadzone: f32, currently_held: bool) -> Option<NavDir> {
    let v = apply_stick_deadzone(stick, deadzone);
    let threshold = if currently_held {
        STICK_NAV_RELEASE
    } else {
        STICK_NAV_ACTIVATE
    };
    if v.length() < threshold {
        return None;
    }
    if v.x.abs() >= v.y.abs() {
        Some(if v.x > 0.0 {
            NavDir::Right
        } else {
            NavDir::Left
        })
    } else {
        Some(if v.y > 0.0 { NavDir::Up } else { NavDir::Down })
    }
}

/// Edge-plus-repeat state for one shared direction slot, so a held d-pad or stick
/// moves on the repeat clock instead of every frame.
#[derive(Resource, Default, Debug)]
pub(super) struct LauncherNavRepeat {
    held: Option<NavDir>,
    clock: Repeat,
    carry: f32,
    stick_held: bool,
}

impl LauncherNavRepeat {
    /// Marks `dir` as held now without a step, so the delay starts over.
    /// A menu close or page flip under a held button does this.
    pub(super) fn rearm(&mut self, dir: Option<NavDir>) {
        self.held = dir;
        self.clock = Repeat::default();
        if dir.is_some() {
            self.clock.restart();
        }
    }

    /// Advances the held direction by `ticks` of 1/60 s and returns a step on the
    /// press and on the repeat clock.
    fn update(&mut self, dir: Option<NavDir>, ticks: u32) -> Option<NavDir> {
        if self.held != dir {
            self.held = dir;
            self.clock = Repeat::default();
        }
        if self.clock.step(dir.is_some(), ticks) {
            dir
        } else {
            None
        }
    }

    /// One pad frame. The reference has one clock for the pad: a press or release of
    /// any pad button starts the held direction's delay over.
    fn pad_step(
        &mut self,
        gamepad: &Gamepad,
        dir: Option<NavDir>,
        clock: &FrameClock,
    ) -> Option<NavDir> {
        let ticks = clock.ticks(&mut self.carry);
        let buttons_changed = gamepad.get_just_pressed().next().is_some()
            || gamepad.get_just_released().next().is_some();
        if buttons_changed && self.held == dir {
            self.rearm(dir);
            None
        } else {
            self.update(dir, ticks)
        }
    }
}

fn pad_button(bindings: &PadBindings, action: PadAction) -> Option<GamepadButton> {
    bindings
        .button(action)
        .or_else(|| PadBindings::retail().button(action))
}

/// Turns the pad into [`LauncherNav`] intent for every launcher screen. Pure
/// producer: the focus ring, activation and paging all live in
/// `launcher_ui::common`, so no screen needs its own pad code. Paging uses
/// the shoulder bumpers, not the analog triggers (`*Trigger2`); their
/// in-game `PadAction` roles do not apply on launcher screens.
pub(super) fn gamepad_launcher_nav_system(
    gamepads: Query<&Gamepad>,
    primary: Res<PrimaryGamepad>,
    pad_bindings: Res<PadBindings>,
    clock: FrameClock,
    mut repeat: ResMut<LauncherNavRepeat>,
    mut nav: MessageWriter<LauncherNav>,
) {
    let Some(gamepad) = primary_gamepad(&primary, &gamepads) else {
        *repeat = LauncherNavRepeat::default();
        return;
    };

    let dpad = [
        (GamepadButton::DPadUp, NavDir::Up),
        (GamepadButton::DPadDown, NavDir::Down),
        (GamepadButton::DPadLeft, NavDir::Left),
        (GamepadButton::DPadRight, NavDir::Right),
    ]
    .into_iter()
    .find(|(button, _)| gamepad.pressed(*button))
    .map(|(_, dir)| dir);

    let stick = stick_nav_dir(
        gamepad.left_stick(),
        pad_bindings.stick_deadzone,
        repeat.stick_held,
    );
    repeat.stick_held = stick.is_some();

    if let Some(dir) = repeat.pad_step(gamepad, dpad.or(stick), &clock) {
        nav.write(LauncherNav::Move(dir));
    }

    for (action, msg) in [
        (PadAction::Confirm, LauncherNav::Confirm),
        (PadAction::Cancel, LauncherNav::Cancel),
    ] {
        if pad_button(&pad_bindings, action).is_some_and(|b| gamepad.just_pressed(b)) {
            nav.write(msg);
        }
    }

    let secondary = GamepadButton::North;
    let taken = [PadAction::Confirm, PadAction::Cancel]
        .into_iter()
        .any(|action| pad_button(&pad_bindings, action) == Some(secondary));
    if !taken && gamepad.just_pressed(secondary) {
        nav.write(LauncherNav::Secondary);
    }

    for (button, page) in [
        (GamepadButton::LeftTrigger, PageDir::Prev),
        (GamepadButton::RightTrigger, PageDir::Next),
    ] {
        if gamepad.just_pressed(button) {
            nav.write(LauncherNav::Page(page));
        }
    }
}

pub(super) fn drain_launcher_nav(mut repeat: ResMut<LauncherNavRepeat>) {
    *repeat = LauncherNavRepeat::default();
}

pub(super) fn gamepad_stick_system(
    gamepads: Query<&Gamepad>,
    primary: Res<PrimaryGamepad>,
    pad_bindings: Res<PadBindings>,
    mut intent: ResMut<PadStickIntent>,
) {
    let Some(gamepad) = primary_gamepad(&primary, &gamepads) else {
        *intent = PadStickIntent::default();
        return;
    };
    let dz = pad_bindings.stick_deadzone;
    let mut camera = apply_axial_stick_deadzone(gamepad.right_stick(), dz);
    if pad_bindings.invert_camera_y {
        camera.y = -camera.y;
    }
    *intent = PadStickIntent {
        movement: apply_axial_stick_deadzone(gamepad.left_stick(), dz),
        camera,
    };
}

/// What one retail pad function does when its button fires: `Action`s pushed
/// into [`PadPressed`] for `handle_input_system`'s `ButtonInput`-style
/// readers, and at most one action synthesized as a raw key event for
/// `text_input_system`'s modal router. Fishing actions ride along with their
/// world equivalents because `FishingInputPlugin` consumes the fishing set
/// first (claiming the frame's world input) while a cast is live, exactly
/// like the shared Enter/arrow keybinds.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct PadEffect {
    pub presses: &'static [Action],
    pub key: Option<Action>,
}

pub(super) fn pad_action_effect(action: PadAction, in_world: bool) -> PadEffect {
    let none = PadEffect::default();
    match (action, in_world) {
        (PadAction::Confirm, true) => PadEffect {
            presses: &[Action::ConfirmAction, Action::FishingHook],
            key: Some(Action::ConfirmAction),
        },
        (PadAction::Confirm, false) => PadEffect {
            presses: &[],
            key: Some(Action::NavConfirm),
        },
        (PadAction::Cancel, true) => PadEffect {
            presses: &[Action::ClearTarget, Action::FishingCancel],
            key: None,
        },
        (PadAction::Cancel, false) => PadEffect {
            presses: &[],
            key: Some(Action::NavCancel),
        },
        (PadAction::MainMenu, true) => PadEffect {
            presses: &[Action::OpenMenu],
            key: None,
        },
        (PadAction::MainMenu, false) => none,
        // At rest the reference cycles the log window, then the status icons, then neither, as the
        // keyboard window key does.
        (PadAction::ActiveWindow, true) => PadEffect {
            presses: &[],
            key: Some(Action::SelectActiveWindow),
        },
        (PadAction::ActiveWindow, false) => PadEffect {
            presses: &[Action::TogglePassiveCursor],
            key: None,
        },
        (PadAction::Autorun, true) => PadEffect {
            presses: &[Action::ToggleAutorun],
            key: None,
        },
        (PadAction::Autorun, false) => none,
        (PadAction::HealLock, true) => PadEffect {
            presses: &[Action::ToggleLockOn],
            key: None,
        },
        (PadAction::HealLock, false) => none,
        (PadAction::ViewToggle, _) => PadEffect {
            presses: &[Action::ToggleFirstPerson],
            key: None,
        },
        (PadAction::HideWindows, _) => PadEffect {
            presses: &[Action::ToggleHud],
            key: None,
        },
        (PadAction::OpenChat, true) => PadEffect {
            presses: &[],
            key: Some(Action::OpenChat),
        },
        (PadAction::OpenChat, false) => none,
        (PadAction::TargetNearbyNpc, true) => PadEffect {
            presses: &[Action::TargetNearestNpc],
            key: None,
        },
        (PadAction::TargetNearbyNpc, false) => none,
        // These carry no `Action`: [`PadPressed`] flags them for their owners,
        // and function 12 goes through [`function_12`].
        (
            PadAction::CtrlMacroBar
            | PadAction::AltMacroBar
            | PadAction::Logout
            | PadAction::Screenshot,
            _,
        ) => none,
    }
}

/// In a window with its own use for the window key, the reference's Active Window press does
/// what Numpad + does: the macro edit window opens the Line Edit Options
/// (docs/macro-picker-gamepad-survey-131d-w532-20261209.json), and a list with an Options box
/// moves focus into and out of the box (docs/charts/input-gamepad-options-box.md).
const WINDOW_KEY_EFFECT: PadEffect = PadEffect {
    presses: &[],
    key: Some(Action::SelectActiveWindow),
};

/// On either page of the root menu the reference's Main Menu button turns the page and keeps the
/// row, as the main menu key does. In the Party submenu it does nothing; other submenus are
/// unobserved (docs/paired-readings-implement-d433-w241-20261227.json). Over the combat list it
/// opens the root menu (docs/pad-combat-reference-20261228.json, `main_menu_button_in_combat`).
const ROOT_PAGE_EFFECT: PadEffect = PadEffect {
    presses: &[],
    key: Some(Action::OpenMenu),
};

/// In a window that shows the item description card, the reference's Main Menu button turns the
/// card's page, as the main menu key does, and it turns the text of a Records of Eminence detail
/// (docs/charts/input-window-gamepad.md).
const CARD_PAGE_EFFECT: PadEffect = PadEffect {
    presses: &[],
    key: Some(Action::OpenMenu),
};

fn root_menu_on_top(mode: &InputMode) -> bool {
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    stack
        .current()
        .is_some_and(|level| level.kind == MenuKind::Root)
}

/// Where a palette can open: at rest, and over the Commands list, which the
/// reference shows for a whole fight
/// (docs/pad-combat-reference-20261228.json, `palette_in_combat`).
pub(super) fn palette_scope(mode: &InputMode) -> bool {
    matches!(mode, InputMode::World) || commands_list_alone(mode)
}

/// Whether the Commands list is the only open menu.
fn commands_list_alone(mode: &InputMode) -> bool {
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    stack.levels.len() == 1
        && stack.current().is_some_and(|level| {
            matches!(
                level.kind,
                MenuKind::Provided {
                    route: MenuRoute::WorldCommands,
                    page: MenuPageId::ROOT,
                }
            )
        })
}

/// The two palette triggers, Ctrl then Alt.
#[derive(Default, Debug)]
struct PalettePulls {
    down: [bool; 2],
    waiting_since: Option<u64>,
}

impl PalettePulls {
    /// The palette to toggle this frame. A pull toggles at once. A trigger
    /// still down with no palette open opens its own when the whole-second
    /// counter advances (docs/charts/macros-gamepad-trigger-palette.md).
    fn update(
        &mut self,
        down: [bool; 2],
        allowed: bool,
        open: bool,
        second: u64,
    ) -> Option<MacroRow> {
        const ROWS: [MacroRow; 2] = [MacroRow::Ctrl, MacroRow::Alt];
        let was = std::mem::replace(&mut self.down, down);
        let row = |at: usize| ROWS[at];
        if let Some(at) = (0..2).find(|at| down[*at] && !was[*at]) {
            self.waiting_since = None;
            return allowed.then(|| row(at));
        }
        let Some(at) = (0..2).find(|at| down[*at]).filter(|_| allowed && !open) else {
            self.waiting_since = None;
            return None;
        };
        if second > *self.waiting_since.get_or_insert(second) {
            self.waiting_since = None;
            return Some(row(at));
        }
        None
    }
}

/// The open palette and the triggers that open it.
#[derive(SystemParam)]
pub(super) struct PaletteSeam<'w, 's> {
    bar: Option<Res<'w, MacroBarState>>,
    pulls: Local<'s, PalettePulls>,
    time: Res<'w, Time<Real>>,
}

fn line_edit_opens(mode: &InputMode) -> bool {
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    stack
        .current()
        .is_some_and(|level| matches!(level.kind, MenuKind::MacroEdit { .. }))
}

/// The menus with a use for the window key: an Options box, a second pane or a grid. The reference
/// sends the same command for the pad button and the window key to whatever window has the focus
/// (docs/window-key-hint-reference-20261228.json). A menu that takes typed text is left out,
/// because a letter bound to the window key would go into the text.
fn window_key_window(mode: &InputMode) -> bool {
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    stack.current().is_some_and(|level| {
        matches!(
            level.kind,
            MenuKind::Items
                | MenuKind::BlueSpells
                | MenuKind::EmoteList
                | MenuKind::MacroEditor { .. }
                | MenuKind::Equipment
                | MenuKind::EquipInventory
                | MenuKind::EquipSlot(_)
                | MenuKind::EquipmentChoice
                | MenuKind::EquipSetEdit { .. }
                | MenuKind::Automaton
                | MenuKind::Provided {
                    route: MenuRoute::Magic
                        | MenuRoute::Abilities
                        | MenuRoute::ViewHouse
                        | MenuRoute::Synthesis
                        | MenuRoute::Customization
                        | MenuRoute::TrustAscension,
                    ..
                }
        )
    }) || (stack.search_area.is_some()
        && stack.search_criteria.is_none()
        && stack.search_comment.is_none())
}

/// Whether the item card's page key does something in the open menu: the lists that show the card,
/// and the Records of Eminence detail, whose text the same key turns.
fn card_page_window(mode: &InputMode) -> bool {
    let InputMode::Menu(stack) = mode else {
        return false;
    };
    stack.current().is_some_and(|level| {
        matches!(
            level.kind,
            MenuKind::Items
                | MenuKind::Equipment
                | MenuKind::EquipInventory
                | MenuKind::EquipSlot(_)
                | MenuKind::Provided {
                    route: MenuRoute::Quests,
                    ..
                }
        )
    })
}

/// Whether the lock-or-rest button keeps its world meaning over the open menu, as the key does.
fn lock_reaches_world(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack) if stack.leaves_lock_key_to_world())
}

fn bound_key(bindings: &Bindings, action: Action) -> Option<KeyCode> {
    let bind = bindings.get(action)?;
    if bind.mods != Default::default() {
        return None;
    }
    Some(bind.key)
}

pub(super) fn emit_pad_key(
    writer: &mut MessageWriter<PadKeyEvent>,
    window: Entity,
    bindings: &Bindings,
    action: Action,
) {
    let Some(key_code) = bound_key(bindings, action) else {
        return;
    };
    // A key outside the navigable set, such as the menu key, still routes by its code.
    let logical_key = kuluu_render::keybinds::logical_key_for(key_code)
        .unwrap_or(Key::Unidentified(NativeKey::Unidentified));
    emit_key(writer, window, key_code, logical_key);
}

/// Sends one key press on the pad's channel.
pub(super) fn emit_key(
    writer: &mut MessageWriter<PadKeyEvent>,
    window: Entity,
    key_code: KeyCode,
    logical_key: Key,
) {
    writer.write(PadKeyEvent(KeyboardInput {
        key_code,
        logical_key,
        state: ButtonState::Pressed,
        text: None,
        repeat: false,
        window,
    }));
}

/// What pad presses need to know about the software keyboard. Each part is
/// absent without its owner.
#[derive(SystemParam)]
pub(super) struct KeyboardSeam<'w> {
    open: MessageWriter<'w, OpenSoftwareKeyboard>,
    state: Option<Res<'w, SoftwareKeyboardState>>,
    presses: Option<ResMut<'w, Messages<SoftwareKeyboardPress>>>,
    fields: TextFields<'w>,
}

impl KeyboardSeam<'_> {
    /// Whether a recipient name takes the keys of the delivery box.
    fn types_recipient(&self) -> bool {
        self.fields
            .delivery
            .as_ref()
            .is_some_and(|screen| screen.recipient_buf.is_some())
    }

    fn captures_pad(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.captures_pad)
    }

    fn press(&mut self, press: SoftwareKeyboardPress) {
        if let Some(presses) = self.presses.as_mut() {
            presses.write(press);
        }
    }
}

/// What a pad function does in place of its own part while a typed field has the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FieldEffect {
    OpenSoftwareKeyboard,
    /// Ends the field, or goes to the next line of the search comment.
    Accept,
    /// Opens the auto-translate or completion list.
    Tab,
}

/// The buttons of a typed field (docs/charts/input-window-gamepad.md#text-fields). Y and Start act
/// as Tab, so no letter bound to the window key goes into the text. The right shoulder accepts in
/// a field other than the chat line and a macro line, where function 12 keeps its own rule.
fn field_effect(action: PadAction, field: KeyboardOwner, keyboard_on: bool) -> Option<FieldEffect> {
    match action {
        PadAction::Confirm if keyboard_on => Some(FieldEffect::OpenSoftwareKeyboard),
        PadAction::ActiveWindow | PadAction::Logout => Some(FieldEffect::Tab),
        PadAction::Screenshot if field == KeyboardOwner::Field => Some(FieldEffect::Accept),
        _ => None,
    }
}

/// A held d-pad repeats on the shared clock. Leaving the field under a held
/// button re-arms the delay rather than stepping at once.
fn cursor_step(
    gamepad: &Gamepad,
    menu_repeat: &mut (LauncherNavRepeat, bool),
    clock: &FrameClock,
) -> Option<NavDir> {
    let held = [
        (GamepadButton::DPadUp, NavDir::Up),
        (GamepadButton::DPadDown, NavDir::Down),
        (GamepadButton::DPadLeft, NavDir::Left),
        (GamepadButton::DPadRight, NavDir::Right),
    ]
    .into_iter()
    .find(|(button, _)| gamepad.pressed(*button))
    .map(|(_, dir)| dir);
    let (repeat, was_world) = menu_repeat;
    if std::mem::take(was_world) {
        repeat.rearm(held);
        None
    } else {
        repeat.pad_step(gamepad, held, clock)
    }
}

/// While the software keyboard is on top, the pad moves and presses its keys
/// and does nothing else. A second function 12 press does nothing: what the
/// reference does with it is unobserved.
fn keyboard_presses(
    gamepad: &Gamepad,
    pad_bindings: &PadBindings,
    keyboard: &mut KeyboardSeam,
    menu_repeat: &mut (LauncherNavRepeat, bool),
    clock: &FrameClock,
) {
    for (pad_action, button) in pad_bindings.iter() {
        if !gamepad.just_pressed(button) {
            continue;
        }
        match pad_action {
            PadAction::Confirm => keyboard.press(SoftwareKeyboardPress::Select),
            PadAction::Cancel => keyboard.press(SoftwareKeyboardPress::Cancel),
            _ => {}
        }
    }
    if let Some(dir) = cursor_step(gamepad, menu_repeat, clock) {
        keyboard.press(SoftwareKeyboardPress::Move(match dir {
            NavDir::Up => KeyboardDirection::Up,
            NavDir::Down => KeyboardDirection::Down,
            NavDir::Left => KeyboardDirection::Left,
            NavDir::Right => KeyboardDirection::Right,
        }));
    }
}

/// Retail-layout digital dispatch: each configured [`PadAction`] fires its
/// [`pad_action_effect`], plus the fixed d-pad roles (field targeting in
/// `World` mode, cursor movement in menus — retail `padsin` slots 21-24, unverified here).
/// Reads the same pinned device every other gamepad system does — see
/// `PrimaryGamepad`'s doc comment.
pub(super) fn gamepad_action_system(
    gamepads: Query<&Gamepad>,
    primary: Res<PrimaryGamepad>,
    bindings: Res<Bindings>,
    pad_bindings: Res<PadBindings>,
    mode: Res<InputMode>,
    trade_state: Option<Res<kuluu_render::hud::trade::TradeState>>,
    scene: Option<Res<SceneState>>,
    mut palette: PaletteSeam,
    mut pad_pressed: ResMut<PadPressed>,
    mut pad_key_writer: MessageWriter<PadKeyEvent>,
    hud_hidden: Option<Res<HudHidden>>,
    config: Option<Res<ConfigFieldValues>>,
    mut keyboard: KeyboardSeam,
    windows: Query<Entity, With<PrimaryWindow>>,
    clock: FrameClock,
    mut menu_repeat: Local<(LauncherNavRepeat, bool)>,
) {
    pad_pressed.fired.clear();
    pad_pressed.cancel = false;
    pad_pressed.target_step = None;
    pad_pressed.logout = false;
    pad_pressed.macro_toggle = None;
    pad_pressed.macro_dismiss = false;
    pad_pressed.macro_step = None;
    pad_pressed.macro_confirm = false;
    pad_pressed.triggers = [false; 2];
    let Ok(window) = windows.single() else {
        return;
    };
    let Some(gamepad) = primary_gamepad(&primary, &gamepads) else {
        menu_repeat.0 = LauncherNavRepeat::default();
        return;
    };
    if keyboard.captures_pad() {
        keyboard_presses(
            gamepad,
            &pad_bindings,
            &mut keyboard,
            &mut menu_repeat,
            &clock,
        );
        return;
    }
    // A trade window doesn't change InputMode (text_input.rs checks
    // trade_state.open ahead of the InputMode match), so without this it's
    // treated as World and D-pad/Confirm/Cancel go to combat/target actions
    // instead of navigating trade slots.
    let trading = trade_state.is_some_and(|t| t.open);
    let in_world = matches!(*mode, InputMode::World) && !trading;
    let at_base = mode.at_base() && !trading;
    // The K.O. prompts keep `InputMode::World` too. Their cursor takes the d-pad, Confirm and
    // Cancel; the other functions keep their field roles.
    let dead = scene.as_ref().is_some_and(|scene| is_dead(scene));
    let dialog_without_text = matches!(*mode, InputMode::Dialog(_))
        && !scene.is_some_and(|scene| {
            let dialog = scene.snapshot.dialog.as_ref();
            dialog.is_some_and(|dialog| dialog.text_entry)
        });
    let ko_prompt = in_world && dead;

    let palette_allowed = palette_scope(&mode) && !trading && !dead;
    let bar = palette.bar.as_deref();
    let latched = palette_allowed && bar.is_some_and(|bar| bar.latched.is_some());
    let open = bar.is_some_and(|bar| bar.latched.is_some() || bar.row.is_some());
    // Any travel counts as down; the trigger has no click point here.
    let down = [PadAction::CtrlMacroBar, PadAction::AltMacroBar].map(|action| {
        pad_bindings.button(action).is_some_and(|button| {
            gamepad.pressed(button) || gamepad.get(button).is_some_and(|travel| travel > 0.0)
        })
    });
    let second = palette.time.elapsed().as_secs();
    pad_pressed.macro_toggle = palette.pulls.update(down, palette_allowed, open, second);
    pad_pressed.triggers = down;
    let hidden = hud_hidden.as_ref().is_some_and(|h| h.manual);
    let keyboard_on = config
        .as_ref()
        .is_some_and(|c| c.get_or(SOFTWARE_KEYBOARD, 0) != 0);
    let field = keyboard
        .fields
        .under_edit(&mode)
        .filter(|_| !trading && !hidden);

    for (pad_action, button) in pad_bindings.iter() {
        if !gamepad.just_pressed(button) {
            continue;
        }
        // The auto-translate list takes Confirm before its field does.
        let field_takes = field
            .filter(|_| pad_action != PadAction::Confirm || !keyboard.fields.picker_open())
            .and_then(|field| field_effect(pad_action, field, keyboard_on));
        if let Some(effect) = field_takes {
            match effect {
                FieldEffect::OpenSoftwareKeyboard => {
                    keyboard.open.write(OpenSoftwareKeyboard);
                }
                FieldEffect::Accept => {
                    emit_key(&mut pad_key_writer, window, KeyCode::Enter, Key::Enter)
                }
                FieldEffect::Tab => emit_key(&mut pad_key_writer, window, KeyCode::Tab, Key::Tab),
            }
            continue;
        }
        pad_pressed.cancel |= pad_action == PadAction::Cancel;
        if at_base {
            pad_pressed.logout |= pad_action == PadAction::Logout;
        }
        // An open palette takes both; the target and the list under it keep still.
        if latched && matches!(pad_action, PadAction::Confirm | PadAction::Cancel) {
            pad_pressed.macro_confirm |= pad_action == PadAction::Confirm;
            pad_pressed.macro_dismiss |= pad_action == PadAction::Cancel;
            continue;
        }
        if pad_action == PadAction::Screenshot {
            let macro_line = line_edit_opens(&mode)
                && keyboard
                    .fields
                    .draft
                    .as_ref()
                    .is_some_and(|d| d.editing.is_some());
            match function_12(hidden, at_base || macro_line, keyboard_on) {
                Function12::Screenshot => {
                    pad_pressed.fired.insert(Action::Screenshot);
                }
                Function12::OpenSoftwareKeyboard => {
                    keyboard.open.write(OpenSoftwareKeyboard);
                }
                Function12::Nothing => {}
            }
            continue;
        }
        let takes_window_key = trading
            || line_edit_opens(&mode)
            || window_key_window(&mode)
            || dialog_without_text
            || (matches!(*mode, InputMode::DeliveryBox) && !keyboard.types_recipient());
        let effect = if pad_action == PadAction::ActiveWindow && takes_window_key {
            WINDOW_KEY_EFFECT
        } else if pad_action == PadAction::MainMenu
            && (root_menu_on_top(&mode) || commands_list_alone(&mode))
        {
            ROOT_PAGE_EFFECT
        } else if pad_action == PadAction::MainMenu
            && !trading
            && (card_page_window(&mode)
                || shows_card(&mode, keyboard.types_recipient())
                || dialog_without_text)
        {
            CARD_PAGE_EFFECT
        } else {
            // A focused window at rest takes the same window key, and so does the engaged
            // Commands list, with the log focused over it or not.
            let cycles_windows = pad_action == PadAction::ActiveWindow
                && (matches!(*mode, InputMode::PassiveCursor(_))
                    || matches!(&*mode, InputMode::Menu(stack) if stack.is_engaged_list()));
            // The engaged list stays up for the whole fight, so the functions that neither pick a
            // target nor answer the list keep their field role over it.
            let keeps_field_role = at_base
                && matches!(
                    pad_action,
                    PadAction::Autorun | PadAction::HealLock | PadAction::OpenChat
                )
                || (pad_action == PadAction::HealLock && lock_reaches_world(&mode));
            let drives_prompt =
                ko_prompt && matches!(pad_action, PadAction::Confirm | PadAction::Cancel);
            pad_action_effect(
                pad_action,
                (in_world && !drives_prompt) || cycles_windows || keeps_field_role,
            )
        };
        pad_pressed.fired.extend(effect.presses.iter().copied());
        if let Some(action) = effect.key {
            emit_pad_key(&mut pad_key_writer, window, &bindings, action);
        }
    }

    if latched {
        pad_pressed.macro_step = cursor_step(gamepad, &mut menu_repeat, &clock);
        return;
    }
    if in_world && !ko_prompt {
        menu_repeat.0 = LauncherNavRepeat::default();
        menu_repeat.1 = true;
        for (button, action, step) in [
            (
                GamepadButton::DPadLeft,
                Action::FishingReelLeft,
                super::dpad_target::TargetStep::Left,
            ),
            (
                GamepadButton::DPadRight,
                Action::FishingReelRight,
                super::dpad_target::TargetStep::Right,
            ),
        ] {
            if gamepad.just_pressed(button) {
                pad_pressed.fired.insert(action);
                pad_pressed.target_step = Some(step);
            }
        }
        if gamepad.any_just_pressed([GamepadButton::DPadUp, GamepadButton::DPadDown]) {
            pad_pressed.target_step = Some(super::dpad_target::TargetStep::Own);
        }
        return;
    }
    let step = cursor_step(gamepad, &mut menu_repeat, &clock);
    if let Some(dir) = step {
        let action = match dir {
            NavDir::Up => Action::NavUp,
            NavDir::Down => Action::NavDown,
            NavDir::Left => Action::NavLeft,
            NavDir::Right => Action::NavRight,
        };
        emit_pad_key(&mut pad_key_writer, window, &bindings, action);
    }
}

/// Zone/logout transitions must not carry pad state across (the
/// bevy-lifecycle-symmetry rule kuluu-obha's stuck-key drain bug violated).
pub(super) fn drain_pad_state(mut intent: ResMut<PadStickIntent>, mut pressed: ResMut<PadPressed>) {
    *intent = PadStickIntent::default();
    pressed.fired.clear();
    pressed.cancel = false;
    pressed.target_step = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::delivery::DeliveryScreenState;
    use kuluu_render::keybinds::pad::STICK_DEADZONE_DEFAULT;

    fn full_up() -> Vec2 {
        Vec2::new(0.0, 1.0)
    }

    #[test]
    fn nav_repeat_release_stops_and_press_fires_again() {
        let mut repeat = LauncherNavRepeat::default();
        repeat.update(Some(NavDir::Down), 2);
        assert_eq!(repeat.update(None, 30), None);
        assert_eq!(repeat.update(Some(NavDir::Down), 2), Some(NavDir::Down));
        assert_eq!(repeat.update(Some(NavDir::Down), 16), None);
        assert_eq!(repeat.update(Some(NavDir::Down), 1), Some(NavDir::Down));
    }

    #[test]
    fn nav_repeat_rearm_restarts_the_delay_without_a_step() {
        let mut repeat = LauncherNavRepeat::default();
        repeat.update(Some(NavDir::Down), 2);
        repeat.update(Some(NavDir::Down), 17);
        repeat.rearm(Some(NavDir::Down));
        assert_eq!(repeat.update(Some(NavDir::Down), 16), None);
        assert_eq!(repeat.update(Some(NavDir::Down), 1), Some(NavDir::Down));
    }

    #[test]
    fn nav_repeat_a_direction_change_steps_and_restarts_the_delay() {
        let mut repeat = LauncherNavRepeat::default();
        repeat.update(Some(NavDir::Down), 2);
        repeat.update(Some(NavDir::Down), 17);
        assert_eq!(repeat.update(Some(NavDir::Up), 2), Some(NavDir::Up));
        assert_eq!(repeat.update(Some(NavDir::Up), 3), None);
    }

    #[test]
    fn stick_inside_deadzone_reports_no_direction() {
        for stick in [
            Vec2::ZERO,
            full_up() * STICK_DEADZONE_DEFAULT,
            full_up() * (STICK_DEADZONE_DEFAULT * 0.5),
        ] {
            assert_eq!(stick_nav_dir(stick, STICK_DEADZONE_DEFAULT, false), None);
            assert_eq!(stick_nav_dir(stick, STICK_DEADZONE_DEFAULT, true), None);
        }
    }

    /// The raw stick value undoes the deadzone renormalization so the
    /// processed magnitude lands between the two thresholds.
    #[test]
    fn stick_hysteresis_needs_activate_then_holds_until_release() {
        let between = (STICK_NAV_ACTIVATE + STICK_NAV_RELEASE) * 0.5;
        let raw = between * (1.0 - STICK_DEADZONE_DEFAULT) + STICK_DEADZONE_DEFAULT;
        let stick = full_up() * raw;
        assert_eq!(stick_nav_dir(stick, STICK_DEADZONE_DEFAULT, false), None);
        assert_eq!(
            stick_nav_dir(stick, STICK_DEADZONE_DEFAULT, true),
            Some(NavDir::Up)
        );
    }

    /// A pad's +y is up; screen space's is down, so the Up step vector
    /// matches the arrow-key convention the focus picker scores in.
    #[test]
    fn stick_reports_the_dominant_axis_direction() {
        assert_eq!(
            stick_nav_dir(Vec2::new(0.9, 0.1), STICK_DEADZONE_DEFAULT, false),
            Some(NavDir::Right)
        );
        assert_eq!(
            stick_nav_dir(Vec2::new(-0.9, 0.1), STICK_DEADZONE_DEFAULT, false),
            Some(NavDir::Left)
        );
        assert_eq!(
            stick_nav_dir(Vec2::new(0.1, 0.9), STICK_DEADZONE_DEFAULT, false),
            Some(NavDir::Up)
        );
        assert_eq!(
            stick_nav_dir(Vec2::new(0.1, -0.9), STICK_DEADZONE_DEFAULT, false),
            Some(NavDir::Down)
        );
        assert_eq!(NavDir::Up.as_vec2(), Vec2::new(0.0, -1.0));
    }

    #[test]
    fn dpad_direction_wins_over_the_stick_in_one_repeat_slot() {
        let dpad = Some(NavDir::Down);
        let stick = stick_nav_dir(Vec2::new(0.0, 1.0), STICK_DEADZONE_DEFAULT, false);
        assert_eq!(stick, Some(NavDir::Up));
        assert_eq!(dpad.or(stick), Some(NavDir::Down));

        let mut repeat = LauncherNavRepeat::default();
        let both = Some(NavDir::Down);
        assert_eq!(repeat.update(both, 1), Some(NavDir::Down));
        assert_eq!(
            repeat.update(both, 1),
            None,
            "d-pad and stick share one repeat slot"
        );
    }

    #[test]
    fn launcher_buttons_follow_pad_bindings_with_retail_fallback() {
        let mut bindings = PadBindings::retail();
        bindings.set(PadAction::Confirm, Some(GamepadButton::North));
        assert_eq!(
            pad_button(&bindings, PadAction::Confirm),
            Some(GamepadButton::North)
        );

        bindings.set(PadAction::Confirm, None);
        bindings.set(PadAction::Cancel, None);
        assert_eq!(
            pad_button(&bindings, PadAction::Confirm),
            PadBindings::retail().button(PadAction::Confirm)
        );
        assert_eq!(
            pad_button(&bindings, PadAction::Cancel),
            PadBindings::retail().button(PadAction::Cancel)
        );
    }

    #[test]
    fn confirm_mirrors_a_bound_key_on_both_channels() {
        let world = pad_action_effect(PadAction::Confirm, true);
        assert!(world.presses.contains(&Action::ConfirmAction));
        assert!(world.presses.contains(&Action::FishingHook));
        assert_eq!(world.key, Some(Action::ConfirmAction));

        let menu = pad_action_effect(PadAction::Confirm, false);
        assert_eq!(menu.presses, &[] as &[Action]);
        assert_eq!(menu.key, Some(Action::NavConfirm));
    }

    /// The window key cycles the windows at rest and toggles the log over the main menu.
    #[test]
    fn active_window_cycles_at_rest_and_toggles_over_the_menu() {
        assert_eq!(
            pad_action_effect(PadAction::ActiveWindow, true).key,
            Some(Action::SelectActiveWindow)
        );
        assert_eq!(
            pad_action_effect(PadAction::ActiveWindow, false).presses,
            &[Action::TogglePassiveCursor]
        );
    }

    #[test]
    fn cancel_clears_target_in_world_and_navigates_in_menus() {
        let world = pad_action_effect(PadAction::Cancel, true);
        assert!(world.presses.contains(&Action::ClearTarget));
        assert!(world.presses.contains(&Action::FishingCancel));
        assert_eq!(world.key, None);

        assert_eq!(
            pad_action_effect(PadAction::Cancel, false).key,
            Some(Action::NavCancel)
        );
    }

    #[test]
    fn retail_world_roles_dispatch_their_actions() {
        for (pad, action) in [
            (PadAction::MainMenu, Action::OpenMenu),
            (PadAction::Autorun, Action::ToggleAutorun),
            (PadAction::HealLock, Action::ToggleLockOn),
            (PadAction::ViewToggle, Action::ToggleFirstPerson),
            (PadAction::HideWindows, Action::ToggleHud),
        ] {
            let effect = pad_action_effect(pad, true);
            assert!(
                effect.presses.contains(&action),
                "{pad:?} must press {action:?}"
            );
            assert_eq!(effect.key, None, "{pad:?}");
        }
    }

    #[test]
    fn function_12_screenshots_hidden_windows_else_opens_the_keyboard() {
        for in_world in [true, false] {
            for keyboard_on in [true, false] {
                assert_eq!(
                    function_12(true, in_world, keyboard_on),
                    Function12::Screenshot
                );
            }
        }
        assert_eq!(
            function_12(false, true, true),
            Function12::OpenSoftwareKeyboard
        );
        assert_eq!(function_12(false, true, false), Function12::Nothing);
        assert_eq!(function_12(false, false, true), Function12::Nothing);
    }

    #[test]
    fn only_the_macro_edit_window_takes_the_line_edit_press() {
        let mut stack = kuluu_render::MenuStack::root();
        assert!(!line_edit_opens(&InputMode::World));
        assert!(!line_edit_opens(&InputMode::Menu(stack.clone())));
        stack.push(MenuKind::MacroEdit {
            book: 0,
            set: 0,
            slot: 0,
        });
        assert!(line_edit_opens(&InputMode::Menu(stack)));
    }

    #[test]
    fn the_main_menu_button_turns_the_page_only_on_the_root_menu() {
        let mut stack = kuluu_render::MenuStack::root();
        assert!(!root_menu_on_top(&InputMode::World));
        assert!(root_menu_on_top(&InputMode::Menu(stack.clone())));
        stack.push(MenuKind::MacroEdit {
            book: 0,
            set: 0,
            slot: 0,
        });
        assert!(!root_menu_on_top(&InputMode::Menu(stack)));
        assert_eq!(ROOT_PAGE_EFFECT.key, Some(Action::OpenMenu));
        assert_eq!(
            pad_action_effect(PadAction::MainMenu, false),
            PadEffect::default()
        );
    }

    #[test]
    fn the_main_menu_button_sends_the_menu_key_to_the_root_menu_and_the_combat_list() {
        let (mut app, pad) = ko_app(100);
        let menu_key = bound_key(app.world().resource::<Bindings>(), Action::OpenMenu)
            .expect("the menu opens on a plain key");
        let button = app
            .world()
            .resource::<PadBindings>()
            .iter()
            .find(|(bound, _)| *bound == PadAction::MainMenu)
            .unwrap()
            .1;
        for stack in [
            kuluu_render::MenuStack::root(),
            kuluu_render::MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::WorldCommands,
                page: MenuPageId::ROOT,
            }),
        ] {
            *app.world_mut().resource_mut::<InputMode>() = InputMode::Menu(stack);
            assert_eq!(tap(&mut app, pad, button), [menu_key]);
        }
    }

    fn button_of(app: &App, action: PadAction) -> GamepadButton {
        app.world()
            .resource::<PadBindings>()
            .button(action)
            .expect("the function has a button")
    }

    #[test]
    fn the_main_menu_button_turns_the_item_card_where_a_window_shows_it() {
        let (mut app, pad) = ko_app(100);
        let menu_key = bound_key(app.world().resource::<Bindings>(), Action::OpenMenu)
            .expect("the menu opens on a plain key");
        let button = button_of(&app, PadAction::MainMenu);
        for (kind, sent) in [
            (MenuKind::Items, vec![menu_key]),
            (MenuKind::Equipment, vec![menu_key]),
            (MenuKind::EquipSlot(3), vec![menu_key]),
            (MenuKind::Status, vec![]),
        ] {
            *app.world_mut().resource_mut::<InputMode>() =
                InputMode::Menu(kuluu_render::MenuStack::direct(kind));
            assert_eq!(tap(&mut app, pad, button), sent, "{kind:?}");
        }
    }

    #[test]
    fn a_dialog_takes_the_window_key_and_the_page_key_unless_it_takes_text() {
        let (mut app, pad) = ko_app(100);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::Dialog(Default::default());
        for text_entry in [false, true] {
            app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
                Some(kuluu_snapshot::DialogState {
                    text_entry,
                    ..Default::default()
                });
            for (function, action) in [
                (PadAction::ActiveWindow, Action::SelectActiveWindow),
                (PadAction::MainMenu, Action::OpenMenu),
            ] {
                let key =
                    bound_key(app.world().resource::<Bindings>(), action).filter(|_| !text_entry);
                let button = button_of(&app, function);
                // The window button is Tab while the dialog takes text.
                let tab =
                    (text_entry && function == PadAction::ActiveWindow).then_some(KeyCode::Tab);
                let sent: Vec<KeyCode> = key.into_iter().chain(tab).collect();
                assert_eq!(
                    tap(&mut app, pad, button),
                    sent,
                    "{function:?} {text_entry}"
                );
            }
        }
    }

    #[test]
    fn a_recipient_name_keeps_the_window_button_out_of_the_delivery_box() {
        let (mut app, pad) = ko_app(100);
        app.init_resource::<DeliveryScreenState>();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::DeliveryBox;
        let button = button_of(&app, PadAction::ActiveWindow);
        assert_eq!(tap(&mut app, pad, button).len(), 1);
        app.world_mut()
            .resource_mut::<DeliveryScreenState>()
            .recipient_buf = Some(String::new());
        assert_eq!(tap(&mut app, pad, button), [KeyCode::Tab]);
    }

    #[test]
    fn the_lock_button_keeps_its_world_meaning_over_the_lists_that_leave_the_key() {
        let (mut app, pad) = ko_app(100);
        let button = button_of(&app, PadAction::HealLock);
        for (kind, fires) in [
            (MenuKind::Root, true),
            (MenuKind::Items, true),
            (MenuKind::Search, false),
        ] {
            *app.world_mut().resource_mut::<InputMode>() =
                InputMode::Menu(kuluu_render::MenuStack::direct(kind));
            tap(&mut app, pad, button);
            let pressed = app.world().resource::<PadPressed>();
            assert_eq!(
                pressed.just_pressed(Action::ToggleLockOn),
                fires,
                "{kind:?}"
            );
        }
    }

    /// The engaged Commands list is up for a whole fight. It takes Confirm, Cancel and the
    /// d-pad; the target functions stay off, and the other field functions work.
    #[test]
    fn the_field_functions_work_over_the_engaged_list() {
        use super::super::text_input::world_commands::fixture::engaged_list;
        let (mut app, pad) = ko_app(100);
        {
            let mut pad_bindings = app.world_mut().resource_mut::<PadBindings>();
            pad_bindings.set(PadAction::OpenChat, Some(GamepadButton::Start));
            pad_bindings.set(PadAction::TargetNearbyNpc, Some(GamepadButton::Select));
        }
        app.insert_resource(engaged_list());
        for (action, sent, fired) in [
            (PadAction::Confirm, Some(Action::NavConfirm), None),
            (PadAction::Cancel, Some(Action::NavCancel), None),
            (PadAction::OpenChat, Some(Action::OpenChat), None),
            (
                PadAction::ActiveWindow,
                Some(Action::SelectActiveWindow),
                None,
            ),
            (PadAction::Autorun, None, Some(Action::ToggleAutorun)),
            (PadAction::HealLock, None, Some(Action::ToggleLockOn)),
            (PadAction::TargetNearbyNpc, None, None),
        ] {
            let button = app
                .world()
                .resource::<PadBindings>()
                .button(action)
                .expect("the function has a button");
            let sent: Vec<KeyCode> = sent
                .and_then(|sent| bound_key(app.world().resource::<Bindings>(), sent))
                .into_iter()
                .collect();
            assert_eq!(tap(&mut app, pad, button), sent, "{action:?}");
            let pressed = app.world().resource::<PadPressed>();
            for field in [
                Action::ToggleAutorun,
                Action::ToggleLockOn,
                Action::ClearTarget,
                Action::ConfirmAction,
                Action::TargetNearestNpc,
            ] {
                assert_eq!(
                    pressed.just_pressed(field),
                    fired == Some(field),
                    "{action:?}: {field:?}"
                );
            }
        }
        assert!(palette_scope(&engaged_list()));
    }

    #[test]
    fn the_window_key_reaches_every_options_box() {
        let (mut app, pad) = ko_app(100);
        let window_key = bound_key(
            app.world().resource::<Bindings>(),
            Action::SelectActiveWindow,
        )
        .expect("the window key is a plain key");
        let button = app
            .world()
            .resource::<PadBindings>()
            .iter()
            .find(|(bound, _)| *bound == PadAction::ActiveWindow)
            .unwrap()
            .1;
        let provided = |route| MenuKind::Provided {
            route,
            page: kuluu_render::hud::menu_navigation::MenuPageId(1),
        };
        for list in [
            MenuKind::Items,
            MenuKind::BlueSpells,
            MenuKind::EmoteList,
            provided(MenuRoute::Magic),
            provided(MenuRoute::Abilities),
            provided(MenuRoute::ViewHouse),
            provided(MenuRoute::TrustAscension),
            provided(MenuRoute::Customization),
            MenuKind::Equipment,
            MenuKind::EquipInventory,
            MenuKind::EquipSlot(0),
            MenuKind::EquipmentChoice,
            MenuKind::Automaton,
        ] {
            *app.world_mut().resource_mut::<InputMode>() =
                InputMode::Menu(kuluu_render::MenuStack::direct(list));
            for press in ["into the box", "back to the list"] {
                assert_eq!(
                    tap(&mut app, pad, button),
                    [window_key],
                    "{list:?}: {press}"
                );
                assert!(!app
                    .world()
                    .resource::<PadPressed>()
                    .just_pressed(Action::TogglePassiveCursor));
            }
        }

        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Menu(kuluu_render::MenuStack::root());
        assert_eq!(tap(&mut app, pad, button), Vec::<KeyCode>::new());
        assert!(app
            .world()
            .resource::<PadPressed>()
            .just_pressed(Action::TogglePassiveCursor));
    }

    #[test]
    fn unimplemented_functions_are_inert() {
        for pad in [
            PadAction::CtrlMacroBar,
            PadAction::AltMacroBar,
            PadAction::Logout,
        ] {
            for in_world in [true, false] {
                assert_eq!(pad_action_effect(pad, in_world), PadEffect::default());
            }
        }
    }

    #[test]
    fn open_chat_only_fires_in_world() {
        assert_eq!(
            pad_action_effect(PadAction::OpenChat, true).key,
            Some(Action::OpenChat)
        );
        assert_eq!(pad_action_effect(PadAction::OpenChat, false).key, None);
    }

    /// The plugin installs one owner of each gamepad system; without it the
    /// pad contracts stay at rest and nothing reads a pad.
    #[test]
    fn the_plugin_owns_every_gamepad_system_once() {
        use crate::view_native::AppPhase;
        fn named(
            app: &mut App,
            schedule: impl bevy::ecs::schedule::ScheduleLabel,
            name: &str,
        ) -> usize {
            app.world_mut().schedule_scope(schedule, |world, schedule| {
                schedule.initialize(world).unwrap();
                schedule
                    .systems()
                    .unwrap()
                    .filter(|(_, system)| system.name().as_string().ends_with(name))
                    .count()
            })
        }
        let base = || {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, bevy::state::app::StatesPlugin))
                .init_state::<AppPhase>();
            app
        };
        let mut with = base();
        with.add_plugins(GamepadInputPlugin);
        assert_eq!(
            named(&mut with, PreUpdate, "track_primary_gamepad_system"),
            1
        );
        assert_eq!(named(&mut with, PreUpdate, "gamepad_stick_system"), 1);
        assert_eq!(named(&mut with, PreUpdate, "gamepad_action_system"), 1);
        assert_eq!(named(&mut with, Update, "gamepad_launcher_nav_system"), 1);
        assert!(with.world().contains_resource::<PrimaryGamepad>());

        let mut without = base();
        without
            .init_resource::<PadStickIntent>()
            .init_resource::<PadPressed>()
            .add_message::<PadKeyEvent>()
            .add_message::<OpenSoftwareKeyboard>();
        assert_eq!(named(&mut without, PreUpdate, "gamepad_stick_system"), 0);
        without.update();
        assert!(!without.world().contains_resource::<PrimaryGamepad>());
        assert_eq!(
            *without.world().resource::<PadStickIntent>(),
            PadStickIntent::default()
        );
    }

    fn ko_app(hp_pct: u8) -> (App, Entity) {
        const SELF_ID: u32 = 7;
        let mut app = App::new();
        app.init_resource::<PrimaryGamepad>()
            .init_resource::<PadBindings>()
            .init_resource::<PadPressed>()
            .insert_resource(Bindings::default())
            .insert_resource(InputMode::World)
            .init_resource::<Time<Real>>()
            .init_resource::<SceneState>()
            .add_message::<PadKeyEvent>()
            .add_message::<OpenSoftwareKeyboard>()
            .add_systems(Update, gamepad_action_system);
        let snapshot = &mut app.world_mut().resource_mut::<SceneState>().snapshot;
        snapshot.self_char_id = Some(SELF_ID);
        snapshot.party = vec![kuluu_snapshot::PartyMember {
            id: SELF_ID,
            act_index: 0,
            name: None,
            hp: 0,
            mp: 0,
            tp: 0,
            hp_pct,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }];
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        app.world_mut().resource_mut::<PrimaryGamepad>().primary = Some(pad);
        app.update();
        (app, pad)
    }

    #[test]
    fn a_held_trigger_reopens_its_palette_on_the_next_second() {
        const LT: [bool; 2] = [true, false];
        const UP: [bool; 2] = [false, false];
        let mut pulls = PalettePulls::default();
        assert_eq!(pulls.update(LT, true, false, 5), Some(MacroRow::Ctrl));
        assert_eq!(pulls.update(LT, true, true, 6), None, "open and held");
        assert_eq!(pulls.update(UP, true, true, 6), None, "it stays on release");
        assert_eq!(pulls.update(LT, true, true, 7), Some(MacroRow::Ctrl));
        assert_eq!(pulls.update(LT, true, false, 7), None, "the wait starts");
        assert_eq!(pulls.update(LT, true, false, 7), None);
        assert_eq!(pulls.update(LT, true, false, 8), Some(MacroRow::Ctrl));
        assert_eq!(
            pulls.update([true, true], true, true, 8),
            Some(MacroRow::Alt)
        );
        pulls.update(UP, true, true, 8);
        assert_eq!(pulls.update(LT, false, false, 9), None, "not allowed here");
    }

    #[test]
    fn an_open_palette_takes_the_pad_from_the_combat_list() {
        let (mut app, pad) = ko_app(100);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::Menu(kuluu_render::MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::WorldCommands,
                page: MenuPageId::ROOT,
            }));
        app.update();
        let trigger = app
            .world()
            .resource::<PadBindings>()
            .button(PadAction::CtrlMacroBar)
            .unwrap();
        tap(&mut app, pad, trigger);
        assert_eq!(
            app.world().resource::<PadPressed>().macro_toggle(),
            Some(MacroRow::Ctrl)
        );
        let mut bar = MacroBarState::default();
        bar.toggle_latch(MacroRow::Ctrl);
        app.insert_resource(bar);
        app.update();
        assert!(tap(&mut app, pad, GamepadButton::DPadRight).is_empty());
        let pressed = app.world().resource::<PadPressed>();
        assert_eq!(pressed.macro_step(), Some(NavDir::Right));
        assert!(pressed.target_step().is_none());
        app.update();
        let confirm = app
            .world()
            .resource::<PadBindings>()
            .button(PadAction::Confirm)
            .unwrap();
        assert!(tap(&mut app, pad, confirm).is_empty());
        assert!(app.world().resource::<PadPressed>().macro_confirm());
    }

    fn tap(app: &mut App, pad: Entity, button: GamepadButton) -> Vec<KeyCode> {
        let mut cursor = app
            .world()
            .resource::<Messages<PadKeyEvent>>()
            .get_cursor_current();
        app.world_mut()
            .get_mut::<Gamepad>(pad)
            .unwrap()
            .digital_mut()
            .press(button);
        app.update();
        let keys = cursor
            .read(app.world().resource::<Messages<PadKeyEvent>>())
            .map(|event| event.0.key_code)
            .collect();
        let mut gamepad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
        gamepad.digital_mut().release(button);
        gamepad.digital_mut().clear();
        keys
    }

    /// On the Steam Deck the d-pad changed the target under "Return to Home Point?" and could
    /// not reach Yes.
    #[test]
    fn the_ko_prompts_take_the_dpad_confirm_and_cancel() {
        let button = |app: &App, action| {
            app.world()
                .resource::<PadBindings>()
                .iter()
                .find(|(bound, _)| *bound == action)
                .unwrap()
                .1
        };
        let key = |app: &App, action| {
            bound_key(app.world().resource::<Bindings>(), action).expect("a plain key")
        };
        let (mut app, pad) = ko_app(0);
        app.update();
        for (dpad, action) in [
            (GamepadButton::DPadUp, Action::NavUp),
            (GamepadButton::DPadDown, Action::NavDown),
            (GamepadButton::DPadLeft, Action::NavLeft),
            (GamepadButton::DPadRight, Action::NavRight),
        ] {
            let expected = key(&app, action);
            assert_eq!(tap(&mut app, pad, dpad), [expected], "{dpad:?}");
            assert!(app.world().resource::<PadPressed>().target_step.is_none());
            app.update();
        }
        for (role, action) in [
            (PadAction::Confirm, Action::NavConfirm),
            (PadAction::Cancel, Action::NavCancel),
        ] {
            let (press, expected) = (button(&app, role), key(&app, action));
            assert_eq!(tap(&mut app, pad, press), [expected], "{role:?}");
            assert!(app.world().resource::<PadPressed>().fired.is_empty());
        }

        let (mut app, pad) = ko_app(100);
        assert!(tap(&mut app, pad, GamepadButton::DPadRight).is_empty());
        assert!(app.world().resource::<PadPressed>().target_step.is_some());
    }

    fn connection_app() -> App {
        let mut app = App::new();
        app.add_message::<GamepadConnectionEvent>()
            .init_resource::<PrimaryGamepad>()
            .add_systems(Update, track_primary_gamepad_system);
        app
    }

    fn connect(app: &mut App, pad: Entity) {
        app.world_mut().write_message(GamepadConnectionEvent::new(
            pad,
            bevy::input::gamepad::GamepadConnection::Connected {
                name: "test pad".into(),
                vendor_id: None,
                product_id: None,
            },
        ));
        app.update();
    }

    fn disconnect(app: &mut App, pad: Entity) {
        app.world_mut().write_message(GamepadConnectionEvent::new(
            pad,
            bevy::input::gamepad::GamepadConnection::Disconnected,
        ));
        app.update();
    }

    fn primary(app: &App) -> Option<Entity> {
        app.world().resource::<PrimaryGamepad>().primary
    }

    #[test]
    fn primary_disconnect_hands_control_to_a_remaining_pad() {
        let mut app = connection_app();
        let a = app.world_mut().spawn_empty().id();
        let b = app.world_mut().spawn_empty().id();
        let c = app.world_mut().spawn_empty().id();
        connect(&mut app, a);
        connect(&mut app, b);
        connect(&mut app, c);
        assert_eq!(primary(&app), Some(a));

        disconnect(&mut app, a);
        assert_eq!(
            primary(&app),
            Some(b),
            "earliest remaining pad, no reconnect"
        );

        disconnect(&mut app, b);
        assert_eq!(primary(&app), Some(c));
        disconnect(&mut app, c);
        assert_eq!(primary(&app), None);
    }

    /// The latch holds while other pads come and go, so screen transitions keep
    /// reading one device.
    #[test]
    fn secondary_changes_keep_the_primary() {
        let mut app = connection_app();
        let a = app.world_mut().spawn_empty().id();
        let b = app.world_mut().spawn_empty().id();
        connect(&mut app, a);
        connect(&mut app, b);
        disconnect(&mut app, b);
        connect(&mut app, b);
        connect(&mut app, a);
        assert_eq!(primary(&app), Some(a));

        disconnect(&mut app, a);
        assert_eq!(primary(&app), Some(b));
        connect(&mut app, a);
        assert_eq!(primary(&app), Some(b), "a returning pad does not take over");
    }

    fn virtual_input_app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::input::InputPlugin)
            .init_resource::<Time<Real>>()
            .init_resource::<PrimaryGamepad>()
            .init_resource::<PadBindings>()
            .init_resource::<Bindings>()
            .init_resource::<PadStickIntent>()
            .init_resource::<PadPressed>()
            .init_resource::<LauncherNavRepeat>()
            .insert_resource(InputMode::World)
            .add_message::<LauncherNav>()
            .add_message::<PadKeyEvent>()
            .add_message::<OpenSoftwareKeyboard>()
            .add_systems(
                PreUpdate,
                track_primary_gamepad_system.before(bevy::input::InputSystems),
            )
            .add_systems(
                PreUpdate,
                (gamepad_stick_system, gamepad_action_system).after(bevy::input::InputSystems),
            )
            .add_systems(Update, gamepad_launcher_nav_system);
        app.world_mut().spawn(PrimaryWindow);
        app
    }

    fn virtual_axis(
        app: &mut App,
        pad: Entity,
        axis: bevy::input::gamepad::GamepadAxis,
        value: f32,
    ) {
        use bevy::input::gamepad::{RawGamepadAxisChangedEvent, RawGamepadEvent};
        app.world_mut()
            .write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
                pad, axis, value,
            )));
    }

    fn virtual_button(app: &mut App, pad: Entity, button: GamepadButton, value: f32) {
        use bevy::input::gamepad::{RawGamepadButtonChangedEvent, RawGamepadEvent};
        app.world_mut()
            .write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(
                pad, button, value,
            )));
    }

    fn launcher_messages(app: &mut App) -> Vec<LauncherNav> {
        app.world_mut()
            .resource_mut::<Messages<LauncherNav>>()
            .drain()
            .collect()
    }

    #[test]
    fn a_typed_field_has_its_own_buttons() {
        use FieldEffect::{Accept, OpenSoftwareKeyboard, Tab};
        let fields = [
            KeyboardOwner::Chat,
            KeyboardOwner::MacroLine,
            KeyboardOwner::Field,
        ];
        for field in fields {
            assert_eq!(
                field_effect(PadAction::ActiveWindow, field, false),
                Some(Tab)
            );
            assert_eq!(field_effect(PadAction::Logout, field, false), Some(Tab));
            assert_eq!(field_effect(PadAction::Confirm, field, false), None);
            assert_eq!(
                field_effect(PadAction::Confirm, field, true),
                Some(OpenSoftwareKeyboard)
            );
            assert_eq!(field_effect(PadAction::Cancel, field, true), None);
            assert_eq!(
                field_effect(PadAction::Screenshot, field, true),
                (field == KeyboardOwner::Field).then_some(Accept)
            );
        }
    }

    #[test]
    fn an_open_software_keyboard_takes_the_pad() {
        let mut app = virtual_input_app();
        let mut state = SoftwareKeyboardState::default();
        state.open(kuluu_render::hud::software_keyboard::KeyboardOwner::Chat);
        app.insert_resource(state)
            .add_message::<SoftwareKeyboardPress>();
        let pad = app.world_mut().spawn_empty().id();
        connect(&mut app, pad);
        virtual_button(&mut app, pad, GamepadButton::South, 1.0);
        virtual_button(&mut app, pad, GamepadButton::DPadRight, 1.0);
        virtual_button(&mut app, pad, GamepadButton::RightTrigger, 1.0);
        app.update();
        let presses: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<SoftwareKeyboardPress>>()
            .drain()
            .collect();
        assert_eq!(
            presses,
            [
                SoftwareKeyboardPress::Select,
                SoftwareKeyboardPress::Move(KeyboardDirection::Right),
            ]
        );
        assert!(app.world().resource::<Messages<PadKeyEvent>>().is_empty());
        assert!(app.world().resource::<PadPressed>().fired.is_empty());
    }

    /// A fully deflected axis reads 127 of 128 steps.
    const FULL_RIGHT: Vec2 = Vec2::new(127.0 / 128.0, 0.0);

    #[test]
    fn a_movement_stick_inside_the_axis_dead_zone_does_not_move() {
        use bevy::input::gamepad::GamepadAxis;
        let mut app = virtual_input_app();
        let pad = app.world_mut().spawn_empty().id();
        connect(&mut app, pad);
        let mut movement = |deflection: f32| {
            virtual_axis(&mut app, pad, GamepadAxis::LeftStickY, deflection);
            app.update();
            app.world().resource::<PadStickIntent>().movement
        };
        assert_eq!(movement(0.3), Vec2::ZERO);
        assert!(movement(0.6).y > 0.5);
        assert!(movement(0.95).y > 0.9);
    }

    #[test]
    fn virtual_pads_transfer_actual_input_without_reconnecting_the_survivor() {
        use bevy::input::gamepad::GamepadAxis;
        let mut app = virtual_input_app();
        let a = app.world_mut().spawn_empty().id();
        let b = app.world_mut().spawn_empty().id();
        connect(&mut app, a);
        connect(&mut app, b);
        let confirm =
            pad_button(app.world().resource::<PadBindings>(), PadAction::Confirm).unwrap();
        virtual_axis(&mut app, a, GamepadAxis::LeftStickX, 1.0);
        virtual_axis(&mut app, b, GamepadAxis::LeftStickX, -1.0);
        virtual_button(&mut app, b, confirm, 1.0);
        app.update();
        assert_eq!(
            app.world().resource::<PadStickIntent>().movement,
            FULL_RIGHT
        );
        assert!(!app
            .world()
            .resource::<PadPressed>()
            .just_pressed(Action::ConfirmAction));
        assert!(!launcher_messages(&mut app).contains(&LauncherNav::Confirm));

        virtual_button(&mut app, b, confirm, 0.0);
        app.update();
        launcher_messages(&mut app);
        disconnect(&mut app, a);
        assert_eq!(primary(&app), Some(b));
        assert!(app.world().get::<Gamepad>(a).is_none());
        assert_eq!(
            app.world().resource::<PadStickIntent>().movement,
            -FULL_RIGHT
        );
        assert_eq!(
            launcher_messages(&mut app),
            vec![LauncherNav::Move(NavDir::Left)]
        );
        virtual_button(&mut app, b, confirm, 1.0);
        app.update();
        assert!(app
            .world()
            .resource::<PadPressed>()
            .just_pressed(Action::ConfirmAction));
        assert_eq!(launcher_messages(&mut app), vec![LauncherNav::Confirm]);

        connect(&mut app, a);
        virtual_axis(&mut app, a, GamepadAxis::LeftStickX, 1.0);
        virtual_button(&mut app, a, confirm, 1.0);
        app.update();
        assert_eq!(primary(&app), Some(b));
        assert_eq!(
            app.world().resource::<PadStickIntent>().movement,
            -FULL_RIGHT
        );
        assert!(!app
            .world()
            .resource::<PadPressed>()
            .just_pressed(Action::ConfirmAction));
        assert!(!launcher_messages(&mut app).contains(&LauncherNav::Confirm));
    }

    /// The Cancel function reports a fresh press in every mode for the event
    /// cancel input, alongside its mode-specific effect.
    #[test]
    fn cancel_press_is_reported_in_every_mode_for_one_frame() {
        for mode in [
            InputMode::World,
            InputMode::Menu(kuluu_render::MenuStack::root()),
        ] {
            let mut app = virtual_input_app();
            app.insert_resource(mode);
            let pad = app.world_mut().spawn_empty().id();
            connect(&mut app, pad);
            let cancel =
                pad_button(app.world().resource::<PadBindings>(), PadAction::Cancel).unwrap();
            virtual_button(&mut app, pad, cancel, 1.0);
            app.update();
            assert!(app.world().resource::<PadPressed>().cancel_just_pressed());
            app.update();
            assert!(!app.world().resource::<PadPressed>().cancel_just_pressed());
        }
    }

    #[test]
    fn virtual_pad_disconnect_clears_held_input_and_reconnect_starts_neutral() {
        use bevy::input::gamepad::GamepadAxis;
        let mut app = virtual_input_app();
        let pad = app.world_mut().spawn_empty().id();
        connect(&mut app, pad);
        let confirm =
            pad_button(app.world().resource::<PadBindings>(), PadAction::Confirm).unwrap();
        virtual_axis(&mut app, pad, GamepadAxis::LeftStickY, 1.0);
        virtual_axis(&mut app, pad, GamepadAxis::RightStickX, 1.0);
        virtual_button(&mut app, pad, confirm, 1.0);
        app.update();
        assert_ne!(
            app.world().resource::<PadStickIntent>().movement,
            Vec2::ZERO
        );
        assert_ne!(app.world().resource::<PadStickIntent>().camera, Vec2::ZERO);
        assert!(app
            .world()
            .resource::<PadPressed>()
            .just_pressed(Action::ConfirmAction));
        launcher_messages(&mut app);

        disconnect(&mut app, pad);
        assert_eq!(primary(&app), None);
        assert_eq!(
            app.world().resource::<PadStickIntent>().movement,
            Vec2::ZERO
        );
        assert_eq!(app.world().resource::<PadStickIntent>().camera, Vec2::ZERO);
        assert!(app.world().resource::<PadPressed>().fired.is_empty());
        assert!(launcher_messages(&mut app).is_empty());
        assert!(!app.world().resource::<LauncherNavRepeat>().stick_held);

        connect(&mut app, pad);
        assert_eq!(primary(&app), Some(pad));
        assert_eq!(
            app.world().resource::<PadStickIntent>().movement,
            Vec2::ZERO
        );
        assert_eq!(app.world().resource::<PadStickIntent>().camera, Vec2::ZERO);
        assert!(app.world().resource::<PadPressed>().fired.is_empty());
        assert!(launcher_messages(&mut app).is_empty());
    }
}
