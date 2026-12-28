//! Connection-lost notice (kuluu-next-f6s0.32.2).
//!
//! The reference shows a box on a black screen when the server stops answering:
//! error code FFXI-4001, "No response from the FINAL FANTASY XI server.",
//! "Connection timed out." and an OK button. OK returns to the title menu
//! (docs/lobby-session-paired-observations-20261128.json, case reconnect).
//!
//! The disconnect watcher in [`super::logout_flow`] classifies a silence
//! timeout, inserts [`ConnectionLost`] and holds the scene. This plugin covers
//! the world with black, draws the notice, and on OK clears the hold and asks
//! the launcher to sign in again, which lands on the title menu.

use bevy::input::keyboard::KeyboardInput;
use bevy::input::ButtonState;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use kuluu_render::hud::chrome;

use super::logout_flow::{ResumeSignIn, SessionEndHold};
use super::AppPhase;

/// The error number the notice names. Both numbers carry the same sentences.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LostLink {
    /// A map server that had answered fell silent.
    #[default]
    ServerSilent,
    /// The map server never answered the login.
    LoginUnanswered,
}

impl LostLink {
    fn error_line(self) -> &'static str {
        match self {
            Self::ServerSilent => "Error code: FFXI-4001",
            Self::LoginUnanswered => "Error code: FFXI-3001",
        }
    }

    /// The notice text, one line break between its parts.
    fn message(self) -> String {
        format!("{}\n{NOTICE_BODY}", self.error_line())
    }
}

/// The sentences under the error number.
const NOTICE_BODY: &str = "No response from the FINAL FANTASY XI server.\n\
     Connection timed out.\nPress OK to shut down.";

/// Present while the notice owns the screen.
#[derive(Resource, Debug, Default)]
pub struct ConnectionLost {
    link: LostLink,
    acknowledged: bool,
}

impl ConnectionLost {
    pub(super) fn new(link: LostLink) -> Self {
        Self {
            link,
            acknowledged: false,
        }
    }

    #[cfg(test)]
    pub(super) fn link(&self) -> LostLink {
        self.link
    }
}

#[derive(Component)]
struct ConnectionLostRoot;

fn spawn_notice(
    mut commands: Commands,
    lost: Option<Res<ConnectionLost>>,
    q: Query<(), With<ConnectionLostRoot>>,
) {
    let Some(lost) = lost else { return };
    if !q.is_empty() {
        return;
    }
    let message = lost.link.message();
    commands
        .spawn((
            ConnectionLostRoot,
            GlobalZIndex(i32::MAX - 4),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(Color::BLACK),
        ))
        .with_children(|root| {
            let (_, fill, border) = chrome::menu_frame();
            root.spawn((chrome::message_box_node(), fill, border))
                .with_children(|panel| {
                    chrome::spawn_message_text(panel, message);
                    chrome::spawn_ok_button(
                        panel,
                        |_: On<Activate>, mut lost: ResMut<ConnectionLost>| {
                            lost.acknowledged = true;
                        },
                    );
                });
        });
}

/// OK (Enter, Space or a click) clears the hold, signs in again and
/// returns to the launcher.
fn dismiss(
    mut commands: Commands,
    mut keys: MessageReader<KeyboardInput>,
    lost: Option<ResMut<ConnectionLost>>,
    roots: Query<Entity, With<ConnectionLostRoot>>,
    mut next_phase: ResMut<NextState<AppPhase>>,
) {
    let pressed = keys.read().any(|k| {
        k.state == ButtonState::Pressed
            && matches!(
                k.key_code,
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space
            )
    });
    let Some(mut lost) = lost else {
        return;
    };
    if roots.is_empty() || !(pressed || lost.acknowledged) {
        return;
    }
    lost.acknowledged = false;
    for e in &roots {
        commands.entity(e).despawn();
    }
    commands.remove_resource::<ConnectionLost>();
    commands.remove_resource::<SessionEndHold>();
    commands.insert_resource(ResumeSignIn::AfterConnectionLost);
    next_phase.set(AppPhase::Launcher);
}

/// Owns the connection-lost notice.
pub struct ConnectionLostPlugin;

impl Plugin for ConnectionLostPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            (spawn_notice, dismiss)
                .chain()
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(bevy::state::app::StatesPlugin)
            .init_state::<AppPhase>()
            .add_message::<KeyboardInput>()
            .add_plugins(ConnectionLostPlugin);
        app.insert_state(AppPhase::InGame);
        app
    }

    #[test]
    fn notice_spawns_then_ok_returns_to_launcher() {
        let mut app = app();
        app.insert_resource(SessionEndHold);
        app.insert_resource(ConnectionLost::default());
        app.update();
        assert_eq!(
            app.world_mut()
                .query::<&ConnectionLostRoot>()
                .iter(app.world())
                .count(),
            1
        );
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<(), With<chrome::PanelChrome>>()
                .iter(world)
                .count(),
            1,
            "the notice box takes the shared chrome"
        );
        assert!(world
            .query::<(&Node, &chrome::PanelChrome)>()
            .iter(world)
            .all(|(node, _)| node.width == Val::Vw(chrome::MESSAGE_BOX_WIDTH_VW)));
        let message = "Error code: FFXI-4001\n\
             No response from the FINAL FANTASY XI server.\n\
             Connection timed out.\nPress OK to shut down.";
        assert!(
            world
                .query::<&Text>()
                .iter(world)
                .any(|text| text.0 == message),
            "one block, so the lines share a left edge"
        );
        app.world_mut()
            .resource_mut::<ConnectionLost>()
            .acknowledged = true;
        app.update();
        app.update();
        assert!(app.world().get_resource::<SessionEndHold>().is_none());
        assert!(app.world().get_resource::<ConnectionLost>().is_none());
        assert_eq!(
            app.world().get_resource::<ResumeSignIn>(),
            Some(&ResumeSignIn::AfterConnectionLost)
        );
        assert_eq!(
            *app.world().resource::<State<AppPhase>>().get(),
            AppPhase::Launcher
        );
    }

    #[test]
    fn an_unanswered_login_names_its_own_number() {
        let mut app = app();
        app.insert_resource(ConnectionLost::new(LostLink::LoginUnanswered));
        app.update();
        let world = app.world_mut();
        assert!(world.query::<&Text>().iter(world).any(|text| text
            .0
            .starts_with("Error code: FFXI-3001\nNo response from")));
    }
}
