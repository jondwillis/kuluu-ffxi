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
use bevy::ui_widgets::{Activate, Button};
use kuluu_render::hud::chrome::PanelChrome;
use kuluu_render::hud::style::{self, theme};

use super::logout_flow::{ResumeSignIn, SessionEndHold};
use super::AppPhase;

/// Lines of the notice, top to bottom.
pub const NOTICE_LINES: [&str; 3] = [
    "Error code: FFXI-4001",
    "No response from the FINAL FANTASY XI server.\nConnection timed out.",
    "Press OK to shut down.",
];

/// Present while the notice owns the screen.
#[derive(Resource, Debug, Default)]
pub struct ConnectionLost {
    acknowledged: bool,
}

#[derive(Component)]
struct ConnectionLostRoot;

fn spawn_notice(
    mut commands: Commands,
    lost: Option<Res<ConnectionLost>>,
    q: Query<(), With<ConnectionLostRoot>>,
) {
    if lost.is_none() || !q.is_empty() {
        return;
    }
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
            root.spawn((
                Node {
                    width: Val::Vw(30.0),
                    padding: UiRect::axes(Val::Vw(0.8), Val::Vh(1.4)),
                    border: UiRect::all(Val::Vw(0.07)),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    row_gap: Val::Vh(1.2),
                    ..default()
                },
                BackgroundColor(theme::FRAME_BG),
                BorderColor::all(theme::FRAME_EDGE),
                PanelChrome::MENU,
            ))
            .with_children(|panel| {
                for line in NOTICE_LINES {
                    panel.spawn((
                        Text::new(line),
                        style::text_font(13.0),
                        TextColor(theme::TEXT),
                    ));
                }
                panel
                    .spawn((
                        Button,
                        Node {
                            padding: UiRect::axes(Val::Vw(1.2), Val::Vh(0.3)),
                            ..default()
                        },
                        BackgroundColor(theme::FRAME_BG),
                        children![(
                            Text::new("OK"),
                            style::text_font(13.0),
                            TextColor(theme::TITLE),
                        )],
                    ))
                    .observe(|_: On<Activate>, mut lost: ResMut<ConnectionLost>| {
                        lost.acknowledged = true;
                    });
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
}
