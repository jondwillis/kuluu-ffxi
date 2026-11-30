//! The user agreement screen the reference shows after sign-in, before the
//! character list, on the November baseline. Accept continues; Decline exits
//! the client at once. Escape keeps the screen open. Accepting holds for the
//! rest of the launch.

use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::ThemedText;
use bevy::input::keyboard::{Key, KeyboardInput};
use bevy::input::ButtonState;
use bevy::input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use super::common::{panel_node, row, screen_root, DefaultFocusTarget};
use super::LauncherState;

/// Accepts the agreement without showing it, as the reference launcher's
/// `--accept-agreement` does for automated trials.
pub(crate) const ACCEPT_AGREEMENT_ENV: &str = "KULUU_ACCEPT_AGREEMENT";

const AGREEMENT_TEXT: &str = "FINAL FANTASY XI is a massively multi-player online role-playing game that is accessed through PlayOnline. Before playing, please read the FINAL FANTASY XI User Agreement found in the \"Rules & Policies\" section of the PlayOnline FINAL FANTASY XI top page. You cannot play this game unless you accept the \"Rules of Conduct.\"";

/// Whether this launch has accepted the agreement.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AgreementAccepted(pub bool);

impl AgreementAccepted {
    fn from_env() -> Self {
        Self(std::env::var(ACCEPT_AGREEMENT_ENV).is_ok_and(|v| v == "1"))
    }
}

/// The screen a completed sign-in leads to.
pub(crate) fn after_sign_in(accepted: AgreementAccepted) -> LauncherState {
    if accepted.0 {
        LauncherState::CharList
    } else {
        LauncherState::Agreement
    }
}

#[derive(Component)]
struct AgreementRoot;

/// The two choices, Accept first, for Left and Right.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum AgreementChoice {
    Accept,
    Decline,
}

pub(crate) struct AgreementPlugin;

impl Plugin for AgreementPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(AgreementAccepted::from_env())
            .add_systems(OnEnter(LauncherState::Agreement), spawn_ui)
            .add_systems(OnExit(LauncherState::Agreement), despawn_ui)
            .add_systems(
                Update,
                choice_keys_system.run_if(in_state(LauncherState::Agreement)),
            );
    }
}

pub(super) fn spawn_ui(mut commands: Commands) {
    commands
        .spawn((AgreementRoot, screen_root()))
        .with_children(|root| {
            root.spawn(panel_node(560.0)).with_children(|panel| {
                panel.spawn((
                    Text::new(AGREEMENT_TEXT),
                    TextFont {
                        font_size: 15.0.into(),
                        ..default()
                    },
                    ThemedText,
                ));
                panel.spawn(row()).with_children(|r| {
                    r.spawn_empty()
                        .apply_scene(bsn! {
                            @FeathersButton {
                                @variant: ButtonVariant::Primary,
                                @caption: bsn! {
                                    Text::new("Accept")
                                    ThemedText
                                },
                            }
                            Node { flex_grow: 1.0 }
                            InheritableFont { font: {Handle::<Font>::default()} }
                        })
                        .insert((DefaultFocusTarget, AgreementChoice::Accept))
                        .observe(
                            |_ev: On<Activate>,
                             mut accepted: ResMut<AgreementAccepted>,
                             mut next: ResMut<NextState<LauncherState>>| {
                                accepted.0 = true;
                                next.set(LauncherState::CharList);
                            },
                        );
                    r.spawn_empty()
                        .apply_scene(bsn! {
                            @FeathersButton {
                                @caption: bsn! {
                                    Text::new("Decline")
                                    ThemedText
                                },
                            }
                            Node { flex_grow: 1.0 }
                            InheritableFont { font: {Handle::<Font>::default()} }
                        })
                        .insert(AgreementChoice::Decline)
                        .observe(|_ev: On<Activate>, mut exit: MessageWriter<AppExit>| {
                            exit.write_default();
                        });
                });
            });
        });
}

/// Left selects Accept and Right selects Decline. Escape leaves the choice
/// unchanged, as in the reference.
fn choice_keys_system(
    mut events: MessageReader<KeyboardInput>,
    choices: Query<(Entity, &AgreementChoice)>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
) {
    for ev in events.read() {
        if ev.state != ButtonState::Pressed {
            continue;
        }
        let want = match ev.logical_key {
            Key::ArrowLeft => AgreementChoice::Accept,
            Key::ArrowRight => AgreementChoice::Decline,
            _ => continue,
        };
        if let Some((entity, _)) = choices.iter().find(|(_, choice)| **choice == want) {
            focus.set(entity, FocusCause::Navigated);
            visible.0 = true;
        }
    }
}

fn despawn_ui(mut commands: Commands, q: Query<Entity, With<AgreementRoot>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_shows_the_agreement_until_it_is_accepted() {
        assert_eq!(
            after_sign_in(AgreementAccepted(false)),
            LauncherState::Agreement
        );
        assert_eq!(
            after_sign_in(AgreementAccepted(true)),
            LauncherState::CharList
        );
    }
}
