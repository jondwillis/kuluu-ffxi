//! Lobby prompts and notices worded from the installed lobby text table
//! (`ffxi_dat::xistring::LOBBY_TEXT_FILE_ID`): the final creation prompt and
//! the OK notices after a registration or a deletion. Left and Right move
//! between a dialog's buttons.

use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::ThemedText;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
use bevy::input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::{Activate, Button};
use ffxi_dat::xistring::{
    fill_text_fields, lobby_text as entry, XiStringTable, LOBBY_TEXT_FILE_ID,
};

use super::common::{row, screen_root, spawn_panel, DefaultFocusTarget};
use super::lobby::cursor_row::{self, AnswerPointer, AnswerRow};
use super::lobby::{question_box, warning_mark};
use super::{CharCreateForm, CharListData, LauncherState, SelectedChar};
use crate::view_native::DatRootRes;

/// The lobby text entry `index`, or `fallback` when no install is set up or
/// the entry is missing. The fallbacks repeat the game 30261102_0 text.
pub(super) fn lobby_text(dat: Option<&DatRootRes>, index: usize, fallback: &str) -> String {
    dat.and_then(DatRootRes::get)
        .and_then(|root| XiStringTable::open(root, LOBBY_TEXT_FILE_ID))
        .and_then(|table| table.text(index))
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}

/// A notice to show with OK once the roster is fetched again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct LobbyNotice {
    pub text: String,
    /// The character OK enters the world with, after a registration.
    pub enter: Option<String>,
    /// OK returns to the creation form with its choices kept, after a
    /// refused name.
    pub retry_name: bool,
}

#[derive(Resource, Default, Debug)]
pub(crate) struct PendingLobbyNotice(pub Option<LobbyNotice>);

impl PendingLobbyNotice {
    /// "Player data registered.", then world entry as `name`.
    pub(crate) fn registered(dat: Option<&DatRootRes>, name: String) -> LobbyNotice {
        LobbyNotice {
            text: lobby_text(
                dat,
                entry::PLAYER_DATA_REGISTERED,
                "Player data registered.",
            ),
            enter: Some(name),
            retry_name: false,
        }
    }

    /// The refusal of a creation name: the code line and its sentence, then
    /// OK back to the form (the reference returns to the name stage).
    pub(crate) fn name_refused(dat: Option<&DatRootRes>, code: u16) -> LobbyNotice {
        let table = dat.and_then(DatRootRes::get).map(|root| {
            ffxi_dat::MenuTextTable::open_from_root(
                root,
                ffxi_dat::menu_text::ERROR_MESSAGE_FILE_ID,
            )
        });
        let notice = super::refusal::RefusalNotice {
            path: super::refusal::RefusalPath::Select,
            code: Some(code),
        };
        let (line, sentence) = notice.box_text(table.as_ref());
        LobbyNotice {
            text: match sentence {
                Some(sentence) => format!("{line}\n{sentence}"),
                None => line,
            },
            enter: None,
            retry_name: true,
        }
    }

    /// The unused content ID notice after a deletion.
    pub(crate) fn unused_content_ids(dat: Option<&DatRootRes>) -> LobbyNotice {
        LobbyNotice {
            text: lobby_text(
                dat,
                entry::UNUSED_CONTENT_IDS,
                "There are currently unused options on this ID.",
            ),
            enter: None,
            retry_name: false,
        }
    }
}

/// The screen a completed sign-in leads to: a pending notice first.
pub(crate) fn after_sign_in(
    accepted: super::agreement::AgreementAccepted,
    notice: &PendingLobbyNotice,
    landing: LauncherState,
) -> LauncherState {
    if notice.0.is_some() {
        LauncherState::LobbyNotice
    } else {
        super::agreement::after_sign_in(accepted, landing)
    }
}

/// The screen OK on `notice` leads to, and the character it selects.
fn after_notice(
    notice: Option<&LobbyNotice>,
    chars: &CharListData,
) -> (LauncherState, Option<kuluu_session::lobby_client::CharSlot>) {
    let enter = notice
        .and_then(|n| n.enter.as_deref())
        .and_then(|name| chars.0.iter().find(|slot| slot.name == name));
    match enter {
        Some(slot) => (LauncherState::ConnectInFlight, Some(slot.clone())),
        None if notice.is_some_and(|n| n.retry_name) => (LauncherState::CharCreate, None),
        None => (LauncherState::CharList, None),
    }
}

/// The two lines of the final creation prompt for `name`.
fn register_prompt(dat: Option<&DatRootRes>, name: &str) -> String {
    let first = lobby_text(dat, entry::REGISTER_NAME, "Register \"%s\"");
    let second = lobby_text(dat, entry::AND_BEGIN_PLAY, "and begin play?");
    format!("{}\n{second}", fill_text_fields(&first, &[name]))
}

/// A dialog button's place from the left, for Left and Right.
#[derive(Component, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct DialogChoice(pub u8);

#[derive(Component)]
struct LobbyDialogRoot;

pub(crate) struct LobbyDialogPlugin;

impl Plugin for LobbyDialogPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PendingLobbyNotice>()
            .add_systems(
                OnEnter(LauncherState::CharCreateConfirm),
                spawn_register_prompt,
            )
            .add_systems(OnExit(LauncherState::CharCreateConfirm), despawn_dialog)
            .add_systems(OnEnter(LauncherState::LobbyNotice), spawn_notice)
            .add_systems(OnExit(LauncherState::LobbyNotice), despawn_dialog)
            .add_systems(
                Update,
                (dialog_choice_keys_system, light_focused_answer)
                    .chain()
                    .run_if(|state: Option<Res<State<LauncherState>>>| {
                        state.is_some_and(|state| {
                            matches!(
                                state.get(),
                                LauncherState::CharCreateConfirm
                                    | LauncherState::LobbyNotice
                                    | LauncherState::Agreement
                            )
                        })
                    }),
            );
    }
}

fn dialog_text(text: String) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: 15.0.into(),
            ..default()
        },
        ThemedText,
    )
}

/// `Register "<name>"` / `and begin play?` under the warning mark, with Yes
/// and No; the cursor starts on No. No returns to the form with every choice
/// kept.
pub(super) fn spawn_register_prompt(
    mut commands: Commands,
    form: Res<CharCreateForm>,
    dat: Option<Res<DatRootRes>>,
) {
    let prompt = register_prompt(dat.as_deref(), &form.name);
    commands
        .spawn((LobbyDialogRoot, screen_root()))
        .with_children(|root| {
            let frame = (question_box::frame(), TabGroup::default());
            root.spawn(frame).with_children(|panel| {
                warning_mark::spawn_prompt_line(panel, dialog_text(prompt));
                panel.spawn(cursor_row::answers()).with_children(|answers| {
                    spawn_answer(answers, "Yes", 0).observe(
                        |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                            next.set(LauncherState::CharCreateInFlight);
                        },
                    );
                    spawn_answer(answers, "No", 1)
                        .insert(DefaultFocusTarget)
                        .observe(
                            |_ev: On<Activate>, mut next: ResMut<NextState<LauncherState>>| {
                                next.set(LauncherState::CharCreate);
                            },
                        );
                });
            });
        });
}

/// A register prompt answer: a cursor row that the keyboard, pad and pointer
/// activate. The row of the starting choice, No, is lit from the first frame.
fn spawn_answer<'a>(
    answers: &'a mut ChildSpawnerCommands,
    text: &str,
    place: u8,
) -> EntityCommands<'a> {
    let mut answer = cursor_row::spawn(answers, text, place == 1);
    answer.insert((DialogChoice(place), Button, TabIndex(0), Hovered::default()));
    answer
}

/// The cursor bar follows focus between the register prompt's answers. Focus
/// elsewhere leaves it where it was.
fn light_focused_answer(
    focus: Res<InputFocus>,
    mut rows: Query<(Entity, &mut BackgroundColor, &Children), With<AnswerRow>>,
    mut pointers: Query<&mut Visibility, With<AnswerPointer>>,
) {
    let Some(on) = focus.get().filter(|on| rows.contains(*on)) else {
        return;
    };
    cursor_row::light(on, &mut rows, &mut pointers);
}

pub(super) fn spawn_notice(mut commands: Commands, notice: Res<PendingLobbyNotice>) {
    let text = notice
        .0
        .as_ref()
        .map(|n| n.text.clone())
        .unwrap_or_default();
    commands
        .spawn((LobbyDialogRoot, screen_root()))
        .with_children(|root| {
            spawn_panel(root, 540.0, |panel| {
                panel.spawn(dialog_text(text));
                panel.spawn(row()).with_children(|r| {
                    r.spawn_empty()
                        .apply_scene(bsn! {
                            @FeathersButton {
                                @variant: ButtonVariant::Primary,
                                @caption: bsn! {
                                    Text::new("OK")
                                    ThemedText
                                },
                            }
                            Node { flex_grow: 1.0 }
                            InheritableFont { font: {Handle::<Font>::default()} }
                        })
                        .insert((DialogChoice(0), DefaultFocusTarget))
                        .observe(
                            |_ev: On<Activate>,
                             mut notice: ResMut<PendingLobbyNotice>,
                             chars: Res<CharListData>,
                             mut sel: ResMut<SelectedChar>,
                             mut next: ResMut<NextState<LauncherState>>| {
                                let (state, slot) = after_notice(notice.0.take().as_ref(), &chars);
                                if slot.is_some() {
                                    sel.0 = slot;
                                }
                                next.set(state);
                            },
                        );
                });
            });
        });
}

fn despawn_dialog(mut commands: Commands, q: Query<Entity, With<LobbyDialogRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Left and Right move focus to the neighbouring [`DialogChoice`].
fn dialog_choice_keys_system(
    mut events: MessageReader<KeyboardInput>,
    choices: Query<(Entity, &DialogChoice)>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let step: i16 = match ev.logical_key {
            Key::ArrowLeft => -1,
            Key::ArrowRight => 1,
            _ => continue,
        };
        let current = focus
            .get()
            .and_then(|e| choices.get(e).ok())
            .map(|(_, c)| i16::from(c.0));
        let want = current.map_or(0, |c| c + step);
        if let Some((entity, _)) = choices
            .iter()
            .find(|(_, choice)| i16::from(choice.0) == want)
        {
            focus.set(entity, FocusCause::Navigated);
            visible.0 = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::agreement::AgreementAccepted;
    use super::*;
    use kuluu_session::lobby_client::CharSlot;

    /// The in-game app has no launcher state; the plugin's systems must
    /// still run there without it.
    #[test]
    fn the_plugin_runs_after_the_launcher_state_is_gone() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<InputFocus>()
            .init_resource::<InputFocusVisible>()
            .add_message::<KeyboardInput>()
            .add_plugins(LobbyDialogPlugin);
        app.update();
        app.update();
    }

    #[test]
    fn the_register_prompt_names_the_character_on_two_lines() {
        assert_eq!(
            register_prompt(None, "Wseventeen"),
            "Register \"Wseventeen\"\nand begin play?"
        );
    }

    #[test]
    fn the_register_prompt_lights_the_cursor_row_on_no_and_follows_focus() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::scene::ScenePlugin,
        ))
        .insert_resource(CharCreateForm::default())
        .init_resource::<InputFocus>();
        let world = app.world_mut();
        world.run_system_once(spawn_register_prompt).unwrap();
        world.flush();

        let mut answers: Vec<(u8, Entity)> = world
            .query_filtered::<(Entity, &DialogChoice), With<AnswerRow>>()
            .iter(world)
            .map(|(entity, choice)| (choice.0, entity))
            .collect();
        answers.sort();
        let [(_, yes), (_, no)] = answers[..] else {
            panic!("Yes and No rows, got {answers:?}");
        };
        assert!(world.get::<DefaultFocusTarget>(no).is_some());

        let lit = |world: &World, row: Entity| {
            let bar = world.get::<BackgroundColor>(row).unwrap().0
                == kuluu_render::hud::style::theme::CURSOR_BG;
            let pointer = world.get::<Children>(row).unwrap().iter().any(|child| {
                world.get::<AnswerPointer>(child).is_some()
                    && world.get::<Visibility>(child) == Some(&Visibility::Inherited)
            });
            assert_eq!(bar, pointer);
            bar
        };
        assert_eq!((lit(world, yes), lit(world, no)), (false, true));

        world
            .resource_mut::<InputFocus>()
            .set(yes, FocusCause::Navigated);
        world.run_system_once(light_focused_answer).unwrap();
        assert_eq!((lit(world, yes), lit(world, no)), (true, false));
    }

    #[test]
    fn the_register_prompt_asks_for_the_warning_mark_left_of_its_text() {
        use bevy::ecs::system::RunSystemOnce;

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::scene::ScenePlugin,
        ))
        .insert_resource(CharCreateForm::default())
        .init_resource::<InputFocus>();
        let world = app.world_mut();
        world.run_system_once(spawn_register_prompt).unwrap();
        world.flush();

        let mark = world
            .query_filtered::<Entity, With<warning_mark::WarningMark>>()
            .single(world)
            .expect("one warning mark");
        let line = world.get::<ChildOf>(mark).expect("its line").parent();
        assert_eq!(world.get::<Children>(line).unwrap()[0], mark);
        assert_eq!(
            world.get::<Node>(line).unwrap().align_items,
            AlignItems::FlexStart,
            "the mark stays at the top"
        );
    }

    #[test]
    fn the_register_prompt_stands_in_the_framed_question_box() {
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render::hud::style::{space, theme};

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            bevy::scene::ScenePlugin,
        ))
        .insert_resource(CharCreateForm::default())
        .init_resource::<InputFocus>();
        let world = app.world_mut();
        world.run_system_once(spawn_register_prompt).unwrap();
        world.flush();

        let mark = world
            .query_filtered::<Entity, With<warning_mark::WarningMark>>()
            .single(world)
            .expect("one warning mark");
        let line = world.get::<ChildOf>(mark).expect("its line").parent();
        let frame = world.get::<ChildOf>(line).expect("its box").parent();
        assert_eq!(
            world.get::<BorderColor>(frame),
            Some(&BorderColor::all(theme::FRAME_EDGE))
        );
        let node = world.get::<Node>(frame).unwrap();
        assert_eq!(node.min_width, space::PANEL_WIDTH.times(4.5).val());
        assert_eq!(node.min_height, space::MARGIN.times(9.0).val());
        assert!(world
            .get::<bevy::input_focus::tab_navigation::TabGroup>(frame)
            .is_some());
    }

    #[test]
    fn a_registration_notice_is_a_framed_box_with_a_pill_ok_and_the_help_bar() {
        use super::super::lobby::help_bar::LobbyHelpText;
        use bevy::ecs::system::RunSystemOnce;
        use kuluu_render::hud::style::{space, theme};
        use kuluu_render::hud::typography::ProportionalFace;

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(PendingLobbyNotice(Some(PendingLobbyNotice::registered(
                None,
                "Kuluunew".into(),
            ))));
        let world = app.world_mut();
        world.run_system_once(spawn_notice).unwrap();
        world.flush();

        let ok = world
            .query_filtered::<Entity, (With<AnswerRow>, With<DefaultFocusTarget>)>()
            .single(world)
            .expect("one pill OK with the starting focus");
        assert_eq!(world.get::<DialogChoice>(ok).map(|c| c.0), Some(0));
        let answers = world.get::<ChildOf>(ok).unwrap().parent();
        let frame = world.get::<ChildOf>(answers).unwrap().parent();
        assert_eq!(
            world.get::<BorderColor>(frame),
            Some(&BorderColor::all(theme::FRAME_EDGE))
        );
        assert_eq!(
            world.get::<Node>(frame).unwrap().min_height,
            space::MARGIN.times(13.0).val()
        );

        let help: Vec<String> = world
            .query_filtered::<&Text, With<LobbyHelpText>>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect();
        assert_eq!(help, ["Select a country to start in."]);
        let body = world
            .query_filtered::<&Text, With<ProportionalFace>>()
            .iter(world)
            .any(|text| text.0 == "Player data registered.");
        assert!(body, "the notice text takes the proportional face");
    }

    #[test]
    fn a_pending_notice_comes_before_the_list() {
        let none = PendingLobbyNotice(None);
        let some = PendingLobbyNotice(Some(PendingLobbyNotice::unused_content_ids(None)));
        assert_eq!(
            after_sign_in(AgreementAccepted(true), &none, LauncherState::CharList),
            LauncherState::CharList
        );
        assert_eq!(
            after_sign_in(AgreementAccepted(true), &some, LauncherState::CharList),
            LauncherState::LobbyNotice
        );
        assert_eq!(
            after_sign_in(AgreementAccepted(false), &none, LauncherState::CharList),
            LauncherState::Agreement
        );
    }

    #[test]
    fn ok_after_registration_enters_the_world_as_the_new_character() {
        let chars = CharListData(vec![
            CharSlot {
                char_id: 28,
                name: "Lobbykone".into(),
                ..CharSlot::default()
            },
            CharSlot {
                char_id: 35,
                name: "Kuluunew".into(),
                ..CharSlot::default()
            },
        ]);
        let registered = PendingLobbyNotice::registered(None, "Kuluunew".into());
        let (state, slot) = after_notice(Some(&registered), &chars);
        assert_eq!(state, LauncherState::ConnectInFlight);
        assert_eq!(slot.map(|s| s.char_id), Some(35));

        let deleted = PendingLobbyNotice::unused_content_ids(None);
        assert_eq!(
            after_notice(Some(&deleted), &chars).0,
            LauncherState::CharList
        );
        let refused = PendingLobbyNotice::name_refused(None, 313);
        assert_eq!(
            refused.text,
            "Error code: FFXI-3313\nThat name is taken. Choose a different one."
        );
        let (state, slot) = after_notice(Some(&refused), &chars);
        assert_eq!(state, LauncherState::CharCreate);
        assert!(slot.is_none());
        let missing = PendingLobbyNotice::registered(None, "Gone".into());
        let (state, slot) = after_notice(Some(&missing), &chars);
        assert_eq!(state, LauncherState::CharList);
        assert!(slot.is_none());
    }
}
