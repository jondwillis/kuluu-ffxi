use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::ThemedText;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy::picking::events::PointerOver;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use kuluu_session::lobby_client::CharSlot;

use super::async_work;
use super::common::{
    chip_group, hint, row, spawn_back_titlebar, spawn_breadcrumb, spawn_panel, Crumb,
    DefaultFocusTarget,
};
use super::composition::{provide_step, LauncherStep, LauncherWorkflow, LauncherWorkflows};
use super::lobby::{cursor_row, question_box, screen_root as lobby_screen_root, warning_mark};
use super::lobby_dialog::{dialog_text, spawn_answer};
use super::{
    CharListData, Credentials, DefaultCharName, LauncherState, OpenedLobby, SelectedChar,
    ServerInfo,
};

fn title_case(name: &str) -> String {
    name.split('_')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_ascii_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The published title of an expansion flag name from the lobby mask. A
/// flag without a known title is title-cased.
fn expansion_title(name: &str) -> String {
    let title = match name {
        "RISE_OF_ZILART" => "Rise of the Zilart",
        "CHAINS_OF_PROMATHIA" => "Chains of Promathia",
        "TREASURES_OF_AHT_URGHAN" => "Treasures of Aht Urhgan",
        "WINGS_OF_THE_GODDESS" => "Wings of the Goddess",
        "A_CRYSTALLINE_PROPHECY" => "A Crystalline Prophecy",
        "A_MOOGLE_KUPOD_ETAT" => "A Moogle Kupo d'Etat",
        "A_SHANTOTTO_ASCENSION" => "A Shantotto Ascension",
        "VISIONS_OF_ABYSSEA" => "Vision of Abyssea",
        "SCARS_OF_ABYSSEA" => "Scars of Abyssea",
        "HEROES_OF_ABYSSEA" => "Heroes of Abyssea",
        "SEEKERS_OF_ADOULIN" => "Seekers of Adoulin",
        other => return title_case(other),
    };
    title.to_owned()
}

/// The lobby's 0x05 expansion mask
/// (vendor/server/src/login/view_session.cpp), worded for the character
/// screen.
fn expansions_line(names: &[&str]) -> Option<String> {
    let listed: Vec<String> = names
        .iter()
        .filter(|n| **n != "BASE_GAME")
        .map(|n| expansion_title(n))
        .collect();
    (!listed.is_empty()).then(|| format!("Server expansions: {}", listed.join(", ")))
}

/// Keeps the character panel off the right edge so the backdrop flythrough
/// stays visible beside it.
const CHAR_LIST_RIGHT_INSET_PX: f32 = 40.0;

/// The enhanced profile's compact character list: one panel of character
/// rows with Delete, New character and the settings buttons. Selecting a
/// row enters the world without a prompt.
pub(crate) struct CompactCharListPlugin;

impl Plugin for CompactCharListPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::CharacterList);
        app.add_systems(OnEnter(LauncherState::CharList), spawn_char_list_ui)
            .add_systems(OnExit(LauncherState::CharList), despawn_char_list_ui)
            .add_systems(
                Update,
                (
                    handle_click_system,
                    handle_keyboard_system,
                    keyboard_nav_system,
                    sync_cursor_to_focus_system
                        .after(keyboard_nav_system)
                        .before(redraw_char_list_system),
                    redraw_char_list_system,
                )
                    .run_if(in_state(LauncherState::CharList)),
            );
    }
}

#[derive(Component)]
pub(super) struct CharListRoot;

#[derive(Resource, Default, PartialEq, Eq)]
pub(crate) struct CharCursor(pub usize);

#[derive(Component)]
pub(super) struct CharRowButton(pub usize);

/// Spawns the character list screen. Hover sets the cursor but leaves
/// `InputFocusVisible` alone: hover shares the selection model without
/// painting a focus ring.
pub(super) fn spawn_char_list_ui(
    mut commands: Commands,
    chars: Res<CharListData>,
    default_name: Res<DefaultCharName>,
    server: Res<ServerInfo>,
    creds: Res<Credentials>,
    opened: Res<OpenedLobby>,
    workflows: Res<LauncherWorkflows>,
) {
    let creates = workflows.offers(LauncherWorkflow::CreateCharacter);
    let expansions = opened
        .0
        .lock()
        .ok()
        .and_then(|slot| slot.handle.as_ref().map(|h| h.key().expansion_names()))
        .and_then(|names| expansions_line(&names));
    let new_char_index = chars.0.len();
    let initial_cursor = default_name
        .0
        .as_deref()
        .and_then(|want| chars.0.iter().position(|c| c.name == want))
        .unwrap_or_else(|| {
            if chars.0.is_empty() {
                new_char_index
            } else {
                0
            }
        });
    commands.insert_resource(CharCursor(initial_cursor));

    commands
        .spawn((
            CharListRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::FlexEnd,
                row_gap: Val::Px(8.0),
                padding: UiRect::new(
                    Val::ZERO,
                    Val::Px(CHAR_LIST_RIGHT_INSET_PX),
                    Val::ZERO,
                    super::footer::FOOTER_RESERVED,
                ),
                ..default()
            },
        ))
        .with_children(|root| {
            let sign_label = if creds.user.is_empty() {
                None
            } else {
                Some(creds.user.clone())
            };
            spawn_breadcrumb(root, &server, &[Crumb::Sign(sign_label), Crumb::Characters]);
            spawn_panel(root, 420.0, |panel| {
                spawn_back_titlebar(panel, "Select character");
                if let Some(line) = expansions.as_deref() {
                    panel.spawn(hint(line.to_string()));
                }
                if chars.0.is_empty() {
                    panel.spawn(hint("No characters on this account yet."));
                }

                for (idx, slot) in chars.0.iter().enumerate() {
                    let label = format!("[{}] {}  (id {})", idx + 1, slot.name, slot.char_id);
                    let variant = if idx == initial_cursor {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Normal
                    };
                    // One visually-connected pill: select chip + Delete.
                    panel.spawn(row()).with_children(|r| {
                        r.spawn(chip_group()).with_children(|chip| {
                            chip.spawn_empty().apply_scene(bsn! {
                                @FeathersButton {
                                    @variant: variant,
                                    @caption: bsn! {
                                        Text::new(label)
                                        ThemedText
                                    },
                                }
                                Node { flex_grow: 1.0 }
                                InheritableFont { font: {Handle::<Font>::default()} }
                            }).insert(CharRowButton(idx))
                            .insert_if(DefaultFocusTarget, || idx == initial_cursor)
                            .observe(
                                move |_ev: On<Activate>,
                                      chars: Res<CharListData>,
                                      mut cursor: ResMut<CharCursor>,
                                      mut sel: ResMut<SelectedChar>,
                                      mut next: ResMut<NextState<LauncherState>>| {
                                    cursor.0 = idx;
                                    if let Some(slot) = chars.0.get(idx).cloned() {
                                        sel.0 = Some(slot);
                                        next.set(LauncherState::ConnectInFlight);
                                    }
                                },
                            )
                            .observe(
                                move |ev: On<PointerOver>,
                                      mut cursor: ResMut<CharCursor>,
                                      mut focus: ResMut<InputFocus>| {
                                    if cursor.0 != idx {
                                        cursor.0 = idx;
                                    }
                                    focus.set(ev.entity, FocusCause::Pressed);
                                },
                            );

                            chip.spawn_empty().apply_scene(bsn! {
                                @FeathersButton {
                                    @caption: bsn! {
                                        Text::new("Delete")
                                        ThemedText
                                    },
                                }
                                Node { flex_grow: 1.0 }
                                InheritableFont { font: {Handle::<Font>::default()} }
                            })
                            .insert(DeleteAnswer(0))
                            .observe(
                                move |_ev: On<Activate>,
                                      chars: Res<CharListData>,
                                      mut cursor: ResMut<CharCursor>,
                                      mut sel: ResMut<SelectedChar>,
                                      mut next: ResMut<NextState<LauncherState>>| {
                                    cursor.0 = idx;
                                    if let Some(slot) = chars.0.get(idx).cloned() {
                                        sel.0 = Some(slot);
                                        next.set(LauncherState::CharDeleteConfirm);
                                    }
                                },
                            );
                        });
                    });
                }

                if creates {
                    panel.spawn(row()).with_children(|r| {
                        let new_variant = if new_char_index == initial_cursor {
                            ButtonVariant::Primary
                        } else {
                            ButtonVariant::Normal
                        };
                        r.spawn_empty().apply_scene(bsn! {
                            @FeathersButton {
                                @variant: new_variant,
                                @caption: bsn! {
                                    Text::new("+ New character")
                                    ThemedText
                                },
                            }
                            Node { flex_grow: 1.0 }
                            InheritableFont { font: {Handle::<Font>::default()} }
                        }).insert(CharRowButton(new_char_index))
                        .insert_if(DefaultFocusTarget, || new_char_index == initial_cursor)
                        .observe(
                            move |_ev: On<Activate>,
                                  mut cursor: ResMut<CharCursor>,
                                  mut next: ResMut<NextState<LauncherState>>| {
                                cursor.0 = new_char_index;
                                next.set(LauncherState::CharCreate);
                            },
                        );
                    });
                }
                super::settings_mgmt::spawn_list_buttons(panel);
            });
        });
}

pub(super) fn despawn_char_list_ui(mut commands: Commands, q: Query<Entity, With<CharListRoot>>) {
    for e in q.iter() {
        commands.entity(e).despawn();
    }
    commands.remove_resource::<CharCursor>();
}

pub(super) fn handle_keyboard_system(
    mut events: MessageReader<KeyboardInput>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        if matches!(ev.logical_key, Key::Escape) {
            next.set(LauncherState::Login);
            return;
        }
    }
}

/// Arrow keys move `InputFocus`, not [`CharCursor`] - the cursor follows via
/// [`sync_cursor_to_focus_system`], so the focus ring, the Primary-variant row
/// and the 3D preview cannot disagree whether the keyboard, the pad or the
/// mouse drove the move.
/// Keyboard navigation for the character list. Enter activates only when
/// focus rests outside the rows: a focused row already activates itself
/// through its own `Activate` observer, and this arm is the fallback.
pub(super) fn keyboard_nav_system(
    mut events: MessageReader<KeyboardInput>,
    chars: Res<CharListData>,
    cursor: Res<CharCursor>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
    q_rows: Query<(Entity, &CharRowButton)>,
    mut sel: ResMut<SelectedChar>,
    mut next: ResMut<NextState<LauncherState>>,
    state: Res<State<LauncherState>>,
    workflows: Res<LauncherWorkflows>,
) {
    // Messages stay readable for two frames. The Enter that closed the
    // previous screen must not also enter the world from this one.
    if state.is_changed() {
        events.clear();
        return;
    }
    let creates = workflows.offers(LauncherWorkflow::CreateCharacter);
    // An empty list without the new-character row still needs a modulus.
    let count = (chars.0.len() + usize::from(creates)).max(1);
    let step = |delta: usize, focus: &mut InputFocus, visible: &mut InputFocusVisible| {
        let target = (cursor.0 + delta) % count;
        if let Some((e, _)) = q_rows.iter().find(|(_, row)| row.0 == target) {
            focus.set(e, FocusCause::Navigated);
            visible.0 = true;
        }
    };
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        match &ev.logical_key {
            Key::ArrowUp => step(count - 1, &mut focus, &mut visible),
            Key::ArrowDown => step(1, &mut focus, &mut visible),
            Key::Character(s) if s.eq_ignore_ascii_case("w") => {
                step(count - 1, &mut focus, &mut visible)
            }
            Key::Character(s) if s.eq_ignore_ascii_case("s") => step(1, &mut focus, &mut visible),
            Key::Enter if !focus.get().is_some_and(|e| q_rows.contains(e)) => {
                if creates && cursor.0 == chars.0.len() {
                    next.set(LauncherState::CharCreate);
                } else if let Some(slot) = chars.0.get(cursor.0).cloned() {
                    sel.0 = Some(slot);
                    next.set(LauncherState::ConnectInFlight);
                }
                return;
            }
            _ => {}
        }
    }
}

/// Fills the cursor row. While focus rests on another control, such as a
/// row's Delete button, no row is filled, so only one control looks active.
pub(super) fn redraw_char_list_system(
    cursor: Res<CharCursor>,
    focus: Res<InputFocus>,
    q_buttons: Query<(Entity, &CharRowButton, Option<&ButtonVariant>)>,
    mut commands: Commands,
) {
    if !cursor.is_changed() && !focus.is_changed() {
        return;
    }
    let focus_on_row = focus.get().is_none_or(|e| q_buttons.contains(e));
    for (e, btn, current) in q_buttons.iter() {
        let v = if focus_on_row && btn.0 == cursor.0 {
            ButtonVariant::Primary
        } else {
            ButtonVariant::Normal
        };
        if current != Some(&v) {
            commands.entity(e).insert(v);
        }
    }
}

/// The row highlight and the 3D preview key off [`CharCursor`], not
/// `InputFocus`, so the pad's focus ring has to drag the cursor along - the
/// same thing the `PointerOver` observer does for the mouse. Hover stays
/// authoritative between focus changes.
pub(super) fn sync_cursor_to_focus_system(
    focus: Res<InputFocus>,
    q_rows: Query<&CharRowButton>,
    cursor: Option<ResMut<CharCursor>>,
    mut last: Local<Option<Entity>>,
) {
    let Some(mut cursor) = cursor else {
        return;
    };
    let current = focus.get();
    if *last == current {
        return;
    }
    *last = current;
    let Some(e) = current else {
        return;
    };
    let Ok(row) = q_rows.get(e) else {
        return;
    };
    if cursor.0 != row.0 {
        cursor.0 = row.0;
    }
}

pub(super) fn handle_click_system() {}

/// The delete question with its hold gate and countdown, and the request it sends.
pub(crate) struct CharacterDeletionPlugin;

impl Plugin for CharacterDeletionPlugin {
    fn build(&self, app: &mut App) {
        provide_step(app, LauncherStep::CharacterDeletion);
        app.add_systems(
            OnEnter(LauncherState::CharDeleteConfirm),
            spawn_delete_confirm_ui,
        )
        .add_systems(
            OnExit(LauncherState::CharDeleteConfirm),
            despawn_delete_confirm_ui,
        )
        .add_systems(
            Update,
            (
                delete_stage_ui_system,
                delete_countdown_system,
                (
                    delete_confirm_keyboard_system,
                    super::lobby_dialog::light_focused_answer,
                )
                    .chain(),
            )
                .run_if(in_state(LauncherState::CharDeleteConfirm)),
        );

        app.add_systems(
            OnEnter(LauncherState::CharDeleteInFlight),
            (
                async_work::spawn_char_delete_task,
                async_work::spawn_char_delete_ui,
            ),
        )
        .add_systems(
            OnExit(LauncherState::CharDeleteInFlight),
            async_work::despawn_char_delete_ui,
        )
        .add_systems(
            Update,
            async_work::poll_char_delete_system.run_if(in_state(LauncherState::CharDeleteInFlight)),
        );
    }
}

#[derive(Component)]
pub(super) struct DeleteConfirmRoot;

/// Seconds the deletion countdown starts from. The reference (pin 4cb22de,
/// baseline) drew "deleted in 30 seconds" 0.6 s after Enter on Delete with
/// the hold key down, and 13 seconds at 17.7 s, so it starts at 30 and
/// falls one second at a time.
pub(super) const DELETE_COUNTDOWN_SECS: f64 = 30.0;

/// The question of [`DeleteStage::Gate`], broken into the lines the reference draws, which fit its
/// question box.
const GATE_QUESTION: &str = "Are you sure you want to erase this data?\n\
     To delete your character, hold down\n\
     the L3 button or the \"D\" key and\n\
     select the \"Delete\" button.";

/// The reference's three delete steps: a Yes/No question, a Delete/Cancel
/// gate that needs D or the left stick button held, then a cancellable
/// countdown.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub enum DeleteStage {
    Ask,
    Gate,
    Countdown { ends_at: f64 },
}

impl DeleteStage {
    /// The stage after the Delete button is activated. The reference takes
    /// one second off a running countdown for each press made with the hold
    /// key down (observed on pin 4cb22de: 28 then 27 then 26 seconds across
    /// 0.7 s after one extra press), and draws no 0 frame before it hands
    /// the character to the lobby server.
    fn after_delete_press(self, hold_down: bool, now: f64) -> Self {
        match self {
            Self::Ask => Self::Gate,
            Self::Gate if hold_down => Self::Countdown {
                ends_at: now + DELETE_COUNTDOWN_SECS,
            },
            Self::Countdown { ends_at } if hold_down => Self::Countdown {
                ends_at: ends_at - 1.0,
            },
            other => other,
        }
    }
}

#[derive(Component)]
pub(super) struct DeleteCountdownText;

/// A deletion on its way back to the roster: the roster stays drawn behind
/// it, and each remaining character keeps the slot it held.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeleteReturn {
    /// The `(char_id, roster_index)` of each character before the deletion.
    held: Vec<(u32, usize)>,
}

impl DeleteReturn {
    pub(crate) fn of(chars: &[CharSlot]) -> Self {
        Self {
            held: chars.iter().map(|c| (c.char_id, c.roster_index)).collect(),
        }
    }

    /// Puts each character of a fetched list back on the slot it held. A list
    /// with a character the old one lacked keeps the server's slots.
    pub(crate) fn restore_slots(&self, chars: &mut [CharSlot]) {
        let held = |id: u32| self.held.iter().find(|(held, _)| *held == id);
        if chars.iter().any(|c| held(c.char_id).is_none()) {
            return;
        }
        for character in chars {
            if let Some(&(_, slot)) = held(character.char_id) {
                character.roster_index = slot;
            }
        }
    }
}

/// Ends a deletion's return once a screen that is not part of it is up.
pub(super) fn end_delete_return(mut commands: Commands) {
    commands.remove_resource::<DeleteReturn>();
}

/// One answer button of the prompt: 0 is the confirming answer, 1 the
/// cancelling one.
#[derive(Component, Clone, Copy)]
pub(super) struct DeleteAnswer(usize);

/// Where an arrow key moves the focus among `count` answers, or `None` for
/// any other key. Left and Up step back, Right and Down step forward, and
/// the ends wrap.
fn answer_after_arrow(current: usize, count: usize, key: &Key) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match key {
        Key::ArrowLeft | Key::ArrowUp => Some((current + count - 1) % count),
        Key::ArrowRight | Key::ArrowDown => Some((current + 1) % count),
        _ => None,
    }
}

pub(super) fn spawn_delete_confirm_ui(mut commands: Commands) {
    commands.insert_resource(DeleteStage::Ask);
}

/// Whole seconds left, as the countdown line shows them.
pub(super) fn countdown_seconds(ends_at: f64, now: f64) -> u32 {
    (ends_at - now).max(0.0).ceil() as u32
}

fn countdown_line(seconds: u32) -> String {
    format!(
        "Your character will be deleted in {seconds} seconds.\nSelect cancel to terminate the deletion process."
    )
}

/// Whether the gate's hold is down: the D key or a pad's left stick button.
fn delete_hold_down(keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>) -> bool {
    keys.pressed(KeyCode::KeyD) || pads.iter().any(|pad| pad.pressed(GamepadButton::LeftThumb))
}

/// Rebuilds the screen for each stage. The cursor starts on the
/// non-destructive choice at every step, as in the reference.
pub(super) fn delete_stage_ui_system(
    mut commands: Commands,
    stage: Option<Res<DeleteStage>>,
    sel: Res<SelectedChar>,
    roots: Query<Entity, With<DeleteConfirmRoot>>,
    time: Option<Res<Time<Real>>>,
) {
    let Some(stage) = stage.filter(|stage| stage.is_changed()) else {
        return;
    };
    for root in &roots {
        commands.entity(root).despawn();
    }
    let name = sel
        .0
        .as_ref()
        .map(|s| s.name.clone())
        .unwrap_or_else(|| "?".into());
    let (message, confirm, cancel) = match *stage {
        DeleteStage::Ask => (
            format!("Delete character: {name}?\nThe data will be lost forever. Proceed?"),
            Some("Yes"),
            "No",
        ),
        DeleteStage::Gate => (GATE_QUESTION.into(), Some("Delete"), "Cancel"),
        DeleteStage::Countdown { ends_at } => (
            countdown_line(countdown_seconds(
                ends_at,
                time.map_or(0.0, |time| time.elapsed_secs_f64()),
            )),
            Some("Delete"),
            "Cancel",
        ),
    };
    // The cursor sits on Delete once the countdown runs, and on the
    // non-destructive answer before.
    let cursor_on_confirm = matches!(*stage, DeleteStage::Countdown { .. });
    commands
        .spawn((
            DeleteConfirmRoot,
            // The same area and frame as the login confirm, over the roster.
            Node {
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..lobby_screen_root()
            },
            GlobalZIndex(10),
            Pickable::IGNORE,
        ))
        .with_children(|screen| {
            screen
                .spawn((question_box::frame(), TabGroup::default()))
                .with_children(|panel| {
                    if cursor_on_confirm {
                        warning_mark::spawn_prompt_line(
                            panel,
                            (dialog_text(message), DeleteCountdownText),
                        );
                    } else {
                        warning_mark::spawn_prompt_line(panel, dialog_text(message));
                    }
                    panel.spawn(cursor_row::answers()).with_children(|answers| {
                        if let Some(confirm) = confirm {
                            let mut answer = spawn_answer(answers, confirm, 0, cursor_on_confirm);
                            answer.insert(DeleteAnswer(0)).observe(
                                |_ev: On<Activate>,
                                 mut stage: ResMut<DeleteStage>,
                                 keys: Res<ButtonInput<KeyCode>>,
                                 pads: Query<&Gamepad>,
                                 time: Res<Time<Real>>| {
                                    *stage = stage.after_delete_press(
                                        delete_hold_down(&keys, &pads),
                                        time.elapsed_secs_f64(),
                                    );
                                },
                            );
                            if cursor_on_confirm {
                                answer.insert(DefaultFocusTarget);
                            }
                        }
                        let mut answer = spawn_answer(answers, cancel, 1, !cursor_on_confirm);
                        answer.insert(DeleteAnswer(1)).observe(
                            |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                                next.set(LauncherState::CharList);
                            },
                        );
                        if !cursor_on_confirm {
                            answer.insert(DefaultFocusTarget);
                        }
                    });
                });
        });
}

/// Updates the countdown line and starts the deletion when it reaches zero.
pub(super) fn delete_countdown_system(
    stage: Option<Res<DeleteStage>>,
    time: Res<Time<Real>>,
    mut texts: Query<&mut Text, With<DeleteCountdownText>>,
    mut next: ResMut<NextState<LauncherState>>,
) {
    let Some(DeleteStage::Countdown { ends_at }) = stage.as_deref().copied() else {
        return;
    };
    let now = time.elapsed_secs_f64();
    if now >= ends_at {
        next.set(LauncherState::CharDeleteInFlight);
        return;
    }
    let line = countdown_line(countdown_seconds(ends_at, now));
    for mut text in &mut texts {
        if text.0 != line {
            text.0 = line.clone();
        }
    }
}

pub(super) fn despawn_delete_confirm_ui(
    mut commands: Commands,
    q: Query<Entity, With<DeleteConfirmRoot>>,
) {
    commands.remove_resource::<DeleteStage>();
    for e in q.iter() {
        commands.entity(e).despawn();
    }
}

pub(super) fn delete_confirm_keyboard_system(
    mut events: MessageReader<KeyboardInput>,
    answers: Query<(Entity, &DeleteAnswer)>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        // The reference ignores Escape at every delete step; Cancel is the way out.
        let mut ordered: Vec<(usize, Entity)> = answers.iter().map(|(e, a)| (a.0, e)).collect();
        ordered.sort_by_key(|(index, _)| *index);
        let current = focus
            .get()
            .and_then(|f| ordered.iter().position(|(_, e)| *e == f))
            .unwrap_or(0);
        if let Some(next) = answer_after_arrow(current, ordered.len(), &ev.logical_key) {
            focus.set(ordered[next].1, FocusCause::Navigated);
            visible.0 = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::lobby_dialog::light_focused_answer;
    use super::*;

    #[test]
    fn arrows_move_focus_between_the_two_answers() {
        assert_eq!(answer_after_arrow(0, 2, &Key::ArrowRight), Some(1));
        assert_eq!(answer_after_arrow(1, 2, &Key::ArrowRight), Some(0));
        assert_eq!(answer_after_arrow(0, 2, &Key::ArrowLeft), Some(1));
        assert_eq!(answer_after_arrow(1, 2, &Key::ArrowUp), Some(0));
        assert_eq!(answer_after_arrow(0, 2, &Key::Enter), None);
        assert_eq!(answer_after_arrow(0, 0, &Key::ArrowLeft), None);
    }

    /// The reference left the deleted character's slot empty; a list the
    /// server compacted moves back onto the old slots.
    #[test]
    fn a_deletion_keeps_the_other_characters_on_their_slots() {
        let slot = |char_id: u32, roster_index: usize| CharSlot {
            char_id,
            roster_index,
            ..Default::default()
        };
        let back = DeleteReturn::of(&[slot(1, 0), slot(2, 1), slot(3, 5)]);
        let mut fetched = [slot(1, 0), slot(3, 1)];
        back.restore_slots(&mut fetched);
        assert_eq!(fetched.map(|c| c.roster_index), [0, 5]);
        let mut other = [slot(3, 0), slot(9, 1)];
        back.restore_slots(&mut other);
        assert_eq!(other.map(|c| c.roster_index), [0, 1]);
    }

    #[test]
    fn the_countdown_starts_near_thirty_seconds() {
        assert_eq!(countdown_seconds(DELETE_COUNTDOWN_SECS, 0.0), 30);
        assert_eq!(countdown_seconds(DELETE_COUNTDOWN_SECS, 4.2), 26);
    }

    /// Every delete box has the login confirm's warning mark, and the lit
    /// answer is the focused one alone.
    #[test]
    fn the_delete_box_highlight_follows_the_focus() {
        use super::super::lobby::cursor_row::{AnswerPointer, AnswerRow};
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        app.init_resource::<SelectedChar>()
            .init_resource::<InputFocus>()
            .insert_resource(DeleteStage::Ask);
        app.world_mut()
            .run_system_once(delete_stage_ui_system)
            .unwrap();
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<(), With<warning_mark::WarningMark>>()
                .iter(world)
                .count(),
            1
        );
        let mut answers: Vec<(usize, Entity)> = world
            .query_filtered::<(&DeleteAnswer, Entity), With<AnswerRow>>()
            .iter(world)
            .map(|(answer, entity)| (answer.0, entity))
            .collect();
        answers.sort_by_key(|(index, _)| *index);
        let lit = |world: &mut World, row: Entity| {
            let children: Vec<Entity> = world.get::<Children>(row).unwrap().iter().collect();
            children.iter().any(|child| {
                world.get::<AnswerPointer>(*child).is_some()
                    && world.get::<Visibility>(*child) == Some(&Visibility::Inherited)
            })
        };
        let (yes, no) = (answers[0].1, answers[1].1);
        assert!(
            !lit(world, yes) && lit(world, no),
            "the cursor starts on No"
        );

        world
            .resource_mut::<InputFocus>()
            .set(yes, FocusCause::Navigated);
        world.run_system_once(light_focused_answer).unwrap();
        assert!(lit(world, yes) && !lit(world, no));
    }

    /// The Enter that closed the previous screen is still buffered when the
    /// list opens. It must not select a character; a later Enter does.
    #[test]
    fn an_enter_from_the_previous_screen_does_not_select_a_character() {
        let mut app = App::new();
        app.add_message::<KeyboardInput>()
            .insert_resource(CharListData(vec![kuluu_session::lobby_client::CharSlot {
                char_id: 28,
                name: "Lobbykone".into(),
                ..Default::default()
            }]))
            .insert_resource(CharCursor(0))
            .init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .init_resource::<SelectedChar>()
            .insert_resource(State::new(LauncherState::CharList))
            .init_resource::<NextState<LauncherState>>()
            .insert_resource(LauncherWorkflows::every())
            .add_systems(Update, keyboard_nav_system);
        let enter = |app: &mut App| {
            let window = Entity::PLACEHOLDER;
            app.world_mut().write_message(KeyboardInput {
                key_code: KeyCode::Enter,
                logical_key: Key::Enter,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window,
            });
        };
        let pending = |app: &App| {
            matches!(
                app.world().resource::<NextState<LauncherState>>(),
                NextState::Pending(_)
            )
        };
        enter(&mut app);
        app.update();
        assert!(!pending(&app), "the buffered Enter selected a character");
        enter(&mut app);
        app.update();
        assert!(pending(&app));
    }

    /// With no characters the cursor rests on the new-character row, which a
    /// composition without creation does not have.
    #[test]
    fn enter_on_an_empty_list_opens_creation_only_when_it_is_offered() {
        for (workflows, opens) in [
            (LauncherWorkflows::every(), true),
            (LauncherWorkflows::default(), false),
        ] {
            let mut app = App::new();
            app.add_message::<KeyboardInput>()
                .init_resource::<CharListData>()
                .insert_resource(CharCursor(0))
                .init_resource::<InputFocus>()
                .init_resource::<InputFocusVisible>()
                .init_resource::<SelectedChar>()
                .insert_resource(State::new(LauncherState::CharList))
                .init_resource::<NextState<LauncherState>>()
                .insert_resource(workflows)
                .add_systems(Update, keyboard_nav_system);
            app.update();
            for logical_key in [Key::ArrowUp, Key::ArrowDown, Key::Enter] {
                app.world_mut().write_message(KeyboardInput {
                    key_code: KeyCode::Enter,
                    logical_key,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window: Entity::PLACEHOLDER,
                });
            }
            app.update();
            assert_eq!(
                matches!(
                    app.world().resource::<NextState<LauncherState>>(),
                    NextState::Pending(LauncherState::CharCreate)
                ),
                opens
            );
        }
    }

    #[test]
    fn an_extra_delete_press_with_the_hold_key_takes_a_second_off() {
        let running = DeleteStage::Countdown { ends_at: 130.0 };
        assert_eq!(
            running.after_delete_press(true, 102.0),
            DeleteStage::Countdown { ends_at: 129.0 }
        );
        assert_eq!(running.after_delete_press(false, 102.0), running);
        let DeleteStage::Countdown { ends_at } = running.after_delete_press(true, 102.0) else {
            panic!("still counting");
        };
        assert_eq!(countdown_seconds(ends_at, 102.0), 27);
    }

    #[test]
    fn the_gate_starts_the_countdown_only_with_the_hold_key() {
        assert_eq!(
            DeleteStage::Ask.after_delete_press(false, 5.0),
            DeleteStage::Gate
        );
        assert_eq!(
            DeleteStage::Gate.after_delete_press(false, 5.0),
            DeleteStage::Gate
        );
        assert_eq!(
            DeleteStage::Gate.after_delete_press(true, 5.0),
            DeleteStage::Countdown { ends_at: 35.0 }
        );
    }

    #[test]
    fn the_countdown_shows_whole_seconds_left() {
        assert_eq!(countdown_seconds(127.0, 100.0), 27);
        assert_eq!(countdown_seconds(127.0, 103.2), 24);
        assert_eq!(countdown_seconds(127.0, 130.0), 0);
        assert!(countdown_line(24).starts_with("Your character will be deleted in 24 seconds."));
    }
    use bevy::input_focus::FocusCause;

    /// A mouse hover that moved the cursor must not be undone by an
    /// unchanged focus.
    #[test]
    fn focused_char_row_moves_the_cursor() {
        let mut app = App::new();
        app.init_resource::<InputFocus>();
        app.insert_resource(CharCursor(0));
        app.add_systems(Update, sync_cursor_to_focus_system);
        let row0 = app.world_mut().spawn(CharRowButton(0)).id();
        let row1 = app.world_mut().spawn(CharRowButton(1)).id();
        let other = app.world_mut().spawn_empty().id();

        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(row1, FocusCause::Navigated);
        app.update();
        assert_eq!(app.world().resource::<CharCursor>().0, 1);

        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(other, FocusCause::Navigated);
        app.update();
        assert_eq!(app.world().resource::<CharCursor>().0, 1);

        app.world_mut().resource_mut::<CharCursor>().0 = 0;
        app.update();
        assert_eq!(app.world().resource::<CharCursor>().0, 0);
        assert!(app.world().get::<CharRowButton>(row0).is_some());
    }

    /// Focus on a row's Delete button leaves no row filled, so the ring is
    /// the only active mark; focus back on a row fills it again.
    #[test]
    fn focus_off_the_rows_clears_the_row_fill() {
        let mut app = App::new();
        app.init_resource::<InputFocus>();
        app.insert_resource(CharCursor(0));
        app.add_systems(Update, redraw_char_list_system);
        let row0 = app.world_mut().spawn(CharRowButton(0)).id();
        let delete = app.world_mut().spawn_empty().id();
        let variant = |app: &App| app.world().get::<ButtonVariant>(row0).cloned();

        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(row0, FocusCause::Navigated);
        app.update();
        assert_eq!(variant(&app), Some(ButtonVariant::Primary));

        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(delete, FocusCause::Navigated);
        app.update();
        assert_eq!(variant(&app), Some(ButtonVariant::Normal));

        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(row0, FocusCause::Navigated);
        app.update();
        assert_eq!(variant(&app), Some(ButtonVariant::Primary));
    }

    #[test]
    fn expansions_line_titles_names_and_hides_the_base_game_bit() {
        assert_eq!(
            expansions_line(&["BASE_GAME", "RISE_OF_ZILART", "CHAINS_OF_PROMATHIA"]).as_deref(),
            Some("Server expansions: Rise of the Zilart, Chains of Promathia")
        );
        assert_eq!(
            expansions_line(&["A_MOOGLE_KUPOD_ETAT", "VISIONS_OF_ABYSSEA"]).as_deref(),
            Some("Server expansions: A Moogle Kupo d'Etat, Vision of Abyssea")
        );
        assert_eq!(expansions_line(&["BASE_GAME"]), None);
        assert_eq!(expansions_line(&[]), None);
    }
}
