//! The notice for an account with an expansion this install lacks, shown once
//! after a sign-in, before the title menu takes input: one box, one OK
//! (docs/lobby-expansion-notices-research-20261202.md;
//! docs/lobby-masks-paired-observations-survey-131d-w49-20261205.json).

use bevy::input::keyboard::KeyboardInput;
use bevy::picking::events::PointerClick;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use ffxi_dat::xistring::lobby_text as entry;
use kuluu_render::hud::style::theme;

use super::title_art::{spawn_title_art, TitleLogo};
use super::{cursor_row, question_box};
use super::{input, LobbyInputSet, LobbyPromptOpen};
use crate::view_native::gamepad_input::LauncherNav;
use crate::view_native::launcher_ui::lobby_dialog::{dialog_text, lobby_text};
use crate::view_native::launcher_ui::{LauncherState, OpenedLobby};
use crate::view_native::DatRootRes;

const FALLBACK_TEXT: &str = "Expansion pack data has not been installed.\nYou cannot enter areas that require the expansion pack data.";

/// Over the title menu and its help bar.
const NOTICE_Z: i32 = 400;

#[derive(Component)]
pub(super) struct ExpansionNoticeRoot;

/// Set once this sign-in has been through the notice, shown or not.
#[derive(Resource, Default)]
pub(super) struct NoticeChecked(bool);

pub(crate) struct ExpansionNoticePlugin;

impl Plugin for ExpansionNoticePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NoticeChecked>()
            .init_resource::<TitleLogo>()
            .add_systems(OnEnter(LauncherState::AuthInFlight), rearm)
            .add_systems(OnEnter(LauncherState::TitleMenu), open_when_due)
            .add_systems(OnExit(LauncherState::TitleMenu), close)
            .add_systems(
                Update,
                dismiss_on_key
                    .in_set(LobbyInputSet::Prompt)
                    .run_if(in_state(LauncherState::TitleMenu)),
            );
    }
}

fn rearm(mut checked: ResMut<NoticeChecked>) {
    checked.0 = false;
}

fn open_when_due(
    mut commands: Commands,
    mut checked: ResMut<NoticeChecked>,
    mut prompt: ResMut<LobbyPromptOpen>,
    mut logo: ResMut<TitleLogo>,
    mut images: ResMut<Assets<Image>>,
    opened: Res<OpenedLobby>,
    dat: Option<Res<DatRootRes>>,
) {
    if checked.0 {
        return;
    }
    let due = opened.0.lock().ok().and_then(|slot| {
        slot.handle
            .as_ref()
            .map(|handle| handle.login_masks().expansion_notice_due())
    });
    let Some(due) = due else { return };
    checked.0 = true;
    if !due {
        return;
    }
    prompt.0 = true;
    let text = lobby_text(
        dat.as_deref(),
        entry::EXPANSION_NOT_INSTALLED,
        FALLBACK_TEXT,
    );
    let logo = logo.load(dat.as_deref(), &mut images);
    spawn_box(&mut commands, &text, logo);
}

fn spawn_box(commands: &mut Commands, text: &str, logo: Option<Handle<Image>>) {
    commands
        .spawn((
            ExpansionNoticeRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            // Opaque: the reference shows only the logo behind the box.
            BackgroundColor(theme::FRAME_BG.with_alpha(1.0)),
            GlobalZIndex(NOTICE_Z),
        ))
        .with_children(|root| {
            spawn_title_art(root, logo);
            root.spawn(question_box::notice_frame())
                .with_children(|frame| {
                    frame.spawn((
                        question_box::notice_body(dialog_text(text.to_owned())),
                        Pickable::IGNORE,
                    ));
                    frame
                        .spawn(question_box::notice_answers())
                        .with_children(|answers| {
                            cursor_row::spawn_ok(answers, "OK", true)
                                .insert(Hovered::default())
                                .observe(
                                    |_: On<PointerClick>,
                                     mut commands: Commands,
                                     mut prompt: ResMut<LobbyPromptOpen>,
                                     roots: Query<Entity, With<ExpansionNoticeRoot>>| {
                                        prompt.0 = false;
                                        for root in &roots {
                                            commands.entity(root).despawn();
                                        }
                                    },
                                );
                        });
                });
        });
}

fn dismiss_on_key(
    mut commands: Commands,
    mut keys: MessageReader<KeyboardInput>,
    mut pad: MessageReader<LauncherNav>,
    mut prompt: ResMut<LobbyPromptOpen>,
    roots: Query<Entity, With<ExpansionNoticeRoot>>,
    opened: Query<(), Added<ExpansionNoticeRoot>>,
) {
    let pressed = input::read(&mut keys, &mut pad);
    // The reader still holds the press that signed in on the box's first frame.
    if roots.is_empty() || !opened.is_empty() {
        return;
    }
    if !pressed.contains(&input::LobbyKey::Confirm) {
        return;
    }
    prompt.0 = false;
    for root in &roots {
        commands.entity(root).despawn();
    }
}

fn close(
    mut commands: Commands,
    mut prompt: ResMut<LobbyPromptOpen>,
    roots: Query<Entity, With<ExpansionNoticeRoot>>,
) {
    for root in &roots {
        prompt.0 = false;
        commands.entity(root).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::keyboard::Key;
    use bevy::input::ButtonState;
    use bevy::state::app::StatesPlugin;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .init_state::<LauncherState>()
            .init_resource::<LobbyPromptOpen>()
            .init_resource::<Assets<Image>>()
            .init_resource::<OpenedLobby>()
            .add_message::<KeyboardInput>()
            .add_message::<LauncherNav>()
            .add_plugins(ExpansionNoticePlugin);
        app
    }

    fn boxes(app: &mut App) -> usize {
        let world = app.world_mut();
        world
            .query_filtered::<(), With<ExpansionNoticeRoot>>()
            .iter(world)
            .count()
    }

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

    #[test]
    fn ok_closes_the_one_box_and_frees_the_title_menu() {
        let mut app = app();
        app.add_systems(Startup, |mut commands: Commands| {
            spawn_box(&mut commands, FALLBACK_TEXT, None);
        });
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::TitleMenu);
        app.world_mut().resource_mut::<LobbyPromptOpen>().0 = true;
        app.update();
        app.update();
        assert_eq!(boxes(&mut app), 1);
        enter(&mut app);
        app.update();
        assert_eq!(boxes(&mut app), 0);
        assert!(!app.world().resource::<LobbyPromptOpen>().0);
    }

    #[test]
    fn one_pad_press_closes_the_notice() {
        use super::super::input::pad_press;
        let mut app = app();
        pad_press::add_focus_nav(&mut app);
        app.add_systems(Startup, |mut commands: Commands| {
            spawn_box(&mut commands, FALLBACK_TEXT, None);
        });
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::TitleMenu);
        app.world_mut().resource_mut::<LobbyPromptOpen>().0 = true;
        app.update();
        app.update();
        pad_press::press(&mut app, LauncherNav::Confirm);
        assert_eq!(boxes(&mut app), 0);
        assert!(!app.world().resource::<LobbyPromptOpen>().0);
    }

    #[test]
    fn a_sign_in_without_a_lobby_shows_no_box() {
        let mut app = app();
        app.world_mut()
            .resource_mut::<NextState<LauncherState>>()
            .set(LauncherState::TitleMenu);
        app.update();
        assert_eq!(boxes(&mut app), 0);
        assert!(!app.world().resource::<NoticeChecked>().0);
    }

    #[test]
    fn the_notice_stands_in_the_shared_notice_box() {
        use super::super::question_box::{notice_sizes, reference_notice_size};
        let mut app = app();
        app.add_systems(Startup, |mut commands: Commands| {
            spawn_box(&mut commands, FALLBACK_TEXT, None);
        });
        app.update();
        assert_eq!(notice_sizes(app.world_mut()), [reference_notice_size()]);
    }

    #[test]
    fn the_notice_answers_with_the_lobby_ok_pill() {
        use super::super::cursor_row::pill_fills;
        let mut app = app();
        app.add_systems(Startup, |mut commands: Commands| {
            spawn_box(&mut commands, FALLBACK_TEXT, None);
        });
        app.update();
        assert_eq!(pill_fills(app.world_mut()), [theme::PILL_CURSOR_FILL]);
    }
}
