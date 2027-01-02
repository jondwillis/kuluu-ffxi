//! Roster input: keys and pad move the grid cursor, Enter chooses the slot
//! and Escape returns to the title menu. The window key goes to the Options
//! box and back, and a first pointer press on the box acts as that key
//! (docs/charts/ui-menus-window-key-panes.md#character-selection).

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;

use super::super::cues::{Cue, LobbyCues};
use super::super::input::{self, ListKey, LobbyKey};
use super::super::{LobbyPromptOpen, LoginRequested, RenameRequested, RosterMode};
use super::model::{character_at, RosterAction, RosterCursor};
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::char_preview::over_roster;
use crate::view_native::launcher_ui::settings_mgmt::OptionsRows;
use crate::view_native::launcher_ui::{CharListData, LauncherState, SelectedChar};

pub(super) fn roster_keys_system(
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    prompt: Res<LobbyPromptOpen>,
    mut transitions: MessageReader<StateTransitionEvent<LauncherState>>,
    mut options: OptionsRows,
    mut cursor: ResMut<RosterCursor>,
    mut chosen: ChosenSlot,
    entered: Query<(), Added<super::view::RosterRoot>>,
    mut cues: LobbyCues,
) {
    let pressed = input::read_list(&mut keys, &mut pad);
    // A message lives until its buffer swaps, which can be frames later. On
    // the roster's first frame the reader still holds the title menu's Enter.
    // The key that closed a screen over the kept roster arrives in the frame
    // the roster returns; it belongs to that screen, not to the roster.
    let from_prompt = transitions.read().any(|event| {
        event
            .exited
            .as_ref()
            .is_some_and(|state| over_roster(state) || *state == LauncherState::LobbyNotice)
            && event.entered == Some(LauncherState::CharList)
    });
    if prompt.0 || !entered.is_empty() || from_prompt {
        return;
    }
    let pointed = options.take_press().then_some(ListKey::Window);
    if pointed.is_some() {
        options.give_keys_back();
    }
    for key in pointed.into_iter().chain(pressed) {
        if options.have_keys() {
            match key {
                ListKey::Window | ListKey::Menu(LobbyKey::Cancel) => {
                    options.give_keys_back();
                    cues.play(Cue::Switch);
                }
                ListKey::Menu(LobbyKey::Up | LobbyKey::Down) => {
                    options.step();
                    cues.play(Cue::Move);
                }
                // The focused row takes Enter itself, and the box has one column.
                ListKey::Menu(LobbyKey::Confirm | LobbyKey::Left | LobbyKey::Right) => {}
            }
            continue;
        }
        let key = match key {
            ListKey::Menu(key) => key,
            ListKey::Window => {
                if !options.exist() {
                    continue;
                }
                if chosen.occupied(cursor.0) {
                    options.take_keys();
                    cues.play(Cue::Switch);
                } else {
                    cues.play(Cue::Refuse);
                }
                continue;
            }
        };
        match cursor.apply(key) {
            Some(RosterAction::Choose) => {
                let taken = chosen.choose(cursor.0);
                cues.play(if taken { Cue::Confirm } else { Cue::Refuse });
                return;
            }
            Some(RosterAction::Back) => {
                cues.play(Cue::Cancel);
                chosen.next.set(LauncherState::TitleMenu);
                return;
            }
            None => cues.play(Cue::Move),
        }
    }
}

/// What choosing a slot does, shared by Enter and a pointer click.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct ChosenSlot<'w> {
    chars: Res<'w, CharListData>,
    mode: Res<'w, RosterMode>,
    login: MessageWriter<'w, LoginRequested>,
    rename: MessageWriter<'w, RenameRequested>,
    selected: ResMut<'w, SelectedChar>,
    next: ResMut<'w, NextState<LauncherState>>,
}

impl ChosenSlot<'_> {
    fn occupied(&self, slot: usize) -> bool {
        character_at(&self.chars.0, slot).is_some()
    }

    /// Play mode asks to log in with the slot's character, or for a new name
    /// when the lobby requires one; Delete mode opens the delete confirmation.
    /// An empty slot does nothing and returns false.
    pub(super) fn choose(&mut self, slot: usize) -> bool {
        let Some(character) = character_at(&self.chars.0, slot).map(|i| self.chars.0[i].clone())
        else {
            return false;
        };
        match *self.mode {
            RosterMode::Play if character.rename_required => {
                self.rename.write(RenameRequested(character));
            }
            RosterMode::Play => {
                self.login.write(LoginRequested(character));
            }
            RosterMode::Delete => {
                self.selected.0 = Some(character);
                self.next.set(LauncherState::CharDeleteConfirm);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::cues;
    use super::super::super::input::pad_press;
    use super::super::model::SLOT_COUNT;
    use super::super::view::RosterRoot;
    use super::*;
    use crate::view_native::gamepad_input::NavDir;
    use crate::view_native::launcher_ui::settings_mgmt::{BoxPress, ListButton, SettingsMode};
    use bevy::input::keyboard::{Key, KeyboardInput};
    use bevy::input::ButtonState;
    use bevy::input_focus::tab_navigation::TabIndex;
    use bevy::input_focus::InputFocus;
    use bevy::ui::{ComputedNode, UiGlobalTransform};
    use kuluu_session::lobby_client::CharSlot;

    fn enter(app: &mut App) {
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key: Key::Enter,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
    }

    fn roster_app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<LauncherState>()
            .add_message::<KeyboardInput>()
            .add_message::<LauncherNav>()
            .add_message::<LoginRequested>()
            .add_message::<RenameRequested>()
            .insert_resource(CharListData(vec![CharSlot {
                char_id: 1,
                name: "Probe".into(),
                race: 1,
                ..Default::default()
            }]))
            .insert_resource(RosterMode::Delete)
            .insert_resource(RosterCursor(0))
            .init_resource::<LobbyPromptOpen>()
            .init_resource::<InputFocus>()
            .init_resource::<SelectedChar>()
            .add_systems(Update, roster_keys_system);
        app
    }

    #[test]
    fn the_roster_cues_cursor_confirm_and_cancel() {
        let mut app = roster_app();
        cues::capture(&mut app);
        goto(&mut app, LauncherState::CharList);
        app.update();
        for (key_code, se_id) in [
            (KeyCode::ArrowDown, 1),
            (KeyCode::Enter, 4),
            (KeyCode::ArrowUp, 1),
            (KeyCode::Enter, 2),
            (KeyCode::Escape, 3),
        ] {
            press(&mut app, key_code);
            assert_eq!(cues::played(&mut app), [se_id], "{key_code:?}");
        }
    }

    fn goto(app: &mut App, state: LauncherState) {
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(state);
    }

    /// Cancel's Enter arrives in the frame the roster returns, and must not
    /// choose the slot again; the next Enter does.
    #[test]
    fn the_enter_that_cancelled_the_prompt_does_not_choose_a_slot() {
        let mut app = roster_app();
        goto(&mut app, LauncherState::CharDeleteConfirm);
        app.update();
        goto(&mut app, LauncherState::CharList);
        enter(&mut app);
        app.update();
        assert_eq!(
            *app.world().resource::<State<LauncherState>>().get(),
            LauncherState::CharList
        );
        assert!(matches!(
            *app.world().resource::<NextState<LauncherState>>(),
            NextState::Unchanged
        ));
        app.update();
        enter(&mut app);
        app.update();
        assert!(matches!(
            *app.world().resource::<NextState<LauncherState>>(),
            NextState::Pending(LauncherState::CharDeleteConfirm)
        ));
    }

    /// Escape from the File Slot picker returns to the kept roster; the same
    /// key must not leave the roster for the title menu.
    #[test]
    fn the_escape_that_left_the_picker_does_not_leave_the_roster() {
        let mut app = roster_app();
        goto(&mut app, LauncherState::SettingsSlots);
        app.update();
        goto(&mut app, LauncherState::CharList);
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Escape,
            logical_key: Key::Escape,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        assert!(matches!(
            *app.world().resource::<NextState<LauncherState>>(),
            NextState::Unchanged
        ));
    }

    fn press(app: &mut App, key_code: KeyCode) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified),
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    fn spawn_options(app: &mut App) -> [Entity; 2] {
        [SettingsMode::Load, SettingsMode::Save]
            .map(|mode| app.world_mut().spawn(ListButton(mode)).id())
    }

    fn focused(app: &App) -> Option<Entity> {
        app.world().resource::<InputFocus>().get()
    }

    /// The press has focused its pill by the time the roster runs, as pointer focus does.
    #[test]
    fn a_first_press_on_the_box_acts_as_the_window_key() {
        for (slot, on_box, sound) in [(0, true, 13), (1, false, 4)] {
            let mut app = roster_app();
            app.init_resource::<BoxPress>();
            cues::capture(&mut app);
            goto(&mut app, LauncherState::CharList);
            app.update();
            let [load, save] = spawn_options(&mut app);
            app.world_mut().resource_mut::<RosterCursor>().0 = slot;
            app.world_mut()
                .resource_mut::<InputFocus>()
                .set(save, bevy::input_focus::FocusCause::Navigated);
            app.world_mut().resource_mut::<BoxPress>().press_first();
            app.update();
            assert_eq!(focused(&app), on_box.then_some(load), "slot {slot}");
            assert_eq!(cues::played(&mut app), [sound], "slot {slot}");
        }
    }

    #[test]
    fn the_window_key_goes_to_the_options_box_and_back() {
        let mut app = roster_app();
        cues::capture(&mut app);
        goto(&mut app, LauncherState::CharList);
        app.update();
        let [load, save] = spawn_options(&mut app);
        for (step, key_code, on, sounds) in [
            (0, KeyCode::NumpadAdd, Some(load), &[13][..]),
            (1, KeyCode::ArrowLeft, Some(load), &[][..]),
            (2, KeyCode::ArrowRight, Some(load), &[][..]),
            (3, KeyCode::ArrowUp, Some(save), &[1][..]),
            (4, KeyCode::ArrowDown, Some(load), &[1][..]),
            (5, KeyCode::ArrowDown, Some(save), &[1][..]),
            (6, KeyCode::Enter, Some(save), &[][..]),
            (7, KeyCode::NumpadAdd, None, &[13][..]),
            (8, KeyCode::NumpadAdd, Some(save), &[13][..]),
            (9, KeyCode::Escape, None, &[13][..]),
        ] {
            press(&mut app, key_code);
            assert_eq!(focused(&app), on, "step {step}");
            assert_eq!(cues::played(&mut app), sounds, "step {step}");
            assert_eq!(app.world().resource::<RosterCursor>().0, 0, "step {step}");
        }
        assert!(matches!(
            *app.world().resource::<NextState<LauncherState>>(),
            NextState::Unchanged
        ));
    }

    #[test]
    fn the_window_key_is_refused_on_an_empty_place_and_silent_without_the_box() {
        let mut app = roster_app();
        cues::capture(&mut app);
        goto(&mut app, LauncherState::CharList);
        app.update();
        press(&mut app, KeyCode::NumpadAdd);
        assert!(cues::played(&mut app).is_empty(), "the delete list");
        spawn_options(&mut app);
        app.world_mut().resource_mut::<RosterCursor>().0 = 1;
        press(&mut app, KeyCode::NumpadAdd);
        assert_eq!(cues::played(&mut app), [4]);
        assert_eq!(focused(&app), None);
    }

    #[test]
    fn the_pad_reaches_the_options_box_as_the_keyboard_does() {
        let mut app = roster_app();
        pad_press::add_focus_nav(&mut app);
        goto(&mut app, LauncherState::CharList);
        app.update();
        app.world_mut().spawn(RosterRoot);
        app.update();
        let [load, save] = spawn_options(&mut app);
        for (nav, on) in [
            (LauncherNav::Secondary, Some(load)),
            (LauncherNav::Move(NavDir::Down), Some(save)),
            (LauncherNav::Secondary, None),
        ] {
            pad_press::press(&mut app, nav);
            assert_eq!(focused(&app), on);
        }
    }

    /// The pad's Left and Right move the grid cursor from every slot as the
    /// arrow keys do, with a pill in reach of spatial focus navigation.
    #[test]
    fn pad_left_and_right_move_the_grid_cursor_as_the_arrows_do() {
        let mut app = roster_app();
        pad_press::add_focus_nav(&mut app);
        goto(&mut app, LauncherState::CharList);
        app.update();
        app.world_mut().spawn(RosterRoot);
        app.world_mut().spawn((
            TabIndex(0),
            ComputedNode {
                size: Vec2::new(100.0, 30.0),
                ..default()
            },
            UiGlobalTransform::default(),
            InheritedVisibility::VISIBLE,
        ));
        app.update();
        for slot in 0..SLOT_COUNT {
            for (dir, key_code, logical_key) in [
                (NavDir::Left, KeyCode::ArrowLeft, Key::ArrowLeft),
                (NavDir::Right, KeyCode::ArrowRight, Key::ArrowRight),
            ] {
                app.world_mut().resource_mut::<RosterCursor>().0 = slot;
                app.world_mut().write_message(KeyboardInput {
                    key_code,
                    logical_key,
                    state: ButtonState::Pressed,
                    text: None,
                    repeat: false,
                    window: Entity::PLACEHOLDER,
                });
                app.update();
                let by_key = *app.world().resource::<RosterCursor>();

                app.world_mut().resource_mut::<RosterCursor>().0 = slot;
                pad_press::press(&mut app, LauncherNav::Move(dir));
                assert_eq!(
                    *app.world().resource::<RosterCursor>(),
                    by_key,
                    "slot {slot} {dir:?}"
                );
                assert_ne!(by_key.0, slot);
                assert!(app.world().resource::<InputFocus>().get().is_none());
            }
        }
    }

    /// With the keys on the Options box, one pad Cancel only hands the keys
    /// back to the grid; the next one leaves the roster.
    #[test]
    fn one_pad_press_is_one_action_on_the_roster() {
        let mut app = roster_app();
        pad_press::add_focus_nav(&mut app);
        cues::capture(&mut app);
        goto(&mut app, LauncherState::CharList);
        app.update();
        let [load, _] = spawn_options(&mut app);
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(load, bevy::input_focus::FocusCause::Navigated);

        pad_press::press(&mut app, LauncherNav::Cancel);
        assert!(app.world().resource::<InputFocus>().get().is_none());
        assert!(matches!(
            *app.world().resource::<NextState<LauncherState>>(),
            NextState::Unchanged
        ));
        assert_eq!(cues::played(&mut app), [13]);

        pad_press::press(&mut app, LauncherNav::Confirm);
        assert_eq!(cues::played(&mut app), [2]);
        assert!(matches!(
            *app.world().resource::<NextState<LauncherState>>(),
            NextState::Pending(LauncherState::CharDeleteConfirm)
        ));
    }
}
