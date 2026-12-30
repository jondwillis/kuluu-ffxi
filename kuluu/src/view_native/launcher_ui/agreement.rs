//! The user agreement screen the reference shows after sign-in, before the
//! character list, on the November baseline. Accept continues; Decline exits
//! the client at once. Escape keeps the screen open. Accepting holds for the
//! rest of the launch. Kuluu shows it only on request; by default the
//! launch counts as accepted.

use bevy::feathers::controls::{ButtonVariant, FeathersButton};
use bevy::feathers::font_styles::InheritableFont;
use bevy::feathers::theme::ThemedText;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use super::common::{row, screen_root, spawn_panel, DefaultFocusTarget};
use super::lobby_dialog::{lobby_text, DialogChoice};
use super::LauncherState;
use crate::view_native::DatRootRes;

/// Set to `1` to show the agreement after sign-in, as the reference does.
pub(crate) const SHOW_AGREEMENT_ENV: &str = "KULUU_SHOW_AGREEMENT";

/// The agreement on game 30261102_0, for when no install table is read.
const AGREEMENT_TEXT: &str = "FINAL FANTASY XI is a massively multi-player online role-playing game that is accessed through PlayOnline. Before playing, please read the FINAL FANTASY XI User Agreement found in the \"Rules & Policies\" section of the PlayOnline FINAL FANTASY XI top page. You cannot play this game unless you accept the \"Rules of Conduct.\"";

/// Whether this launch has accepted the agreement.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AgreementAccepted(pub bool);

impl AgreementAccepted {
    fn from_env() -> Self {
        Self(!std::env::var(SHOW_AGREEMENT_ENV).is_ok_and(|v| v == "1"))
    }
}

/// The screen a completed sign-in leads to: the agreement, then `landing`.
pub(crate) fn after_sign_in(accepted: AgreementAccepted, landing: LauncherState) -> LauncherState {
    if accepted.0 {
        landing
    } else {
        LauncherState::Agreement
    }
}

#[derive(Component)]
struct AgreementRoot;

pub(crate) struct AgreementPlugin;

impl Plugin for AgreementPlugin {
    fn build(&self, app: &mut App) {
        super::composition::provide_step(app, super::composition::LauncherStep::Agreement);
        app.insert_resource(AgreementAccepted::from_env())
            .add_systems(OnEnter(LauncherState::Agreement), spawn_ui)
            .add_systems(OnExit(LauncherState::Agreement), despawn_ui);
    }
}

pub(super) fn spawn_ui(mut commands: Commands, dat: Option<Res<DatRootRes>>) {
    let text = lobby_text(
        dat.as_deref(),
        ffxi_dat::xistring::lobby_text::AGREEMENT,
        AGREEMENT_TEXT,
    );
    commands
        .spawn((AgreementRoot, screen_root()))
        .with_children(|root| {
            spawn_panel(root, 560.0, |panel| {
                panel.spawn((
                    Text::new(text),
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
                        .insert((DefaultFocusTarget, DialogChoice(0)))
                        .observe(
                            |_ev: On<Activate>,
                             mut accepted: ResMut<AgreementAccepted>,
                             mut next: ResMut<NextState<LauncherState>>,
                             route: super::SignInRoute| {
                                accepted.0 = true;
                                next.set(route.landing());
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
                        .insert(DialogChoice(1))
                        .observe(|_ev: On<Activate>, mut exit: MessageWriter<AppExit>| {
                            exit.write_default();
                        });
                });
            });
        });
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
            after_sign_in(AgreementAccepted(false), LauncherState::TitleMenu),
            LauncherState::Agreement
        );
        assert_eq!(
            after_sign_in(AgreementAccepted(true), LauncherState::TitleMenu),
            LauncherState::TitleMenu
        );
    }
}
