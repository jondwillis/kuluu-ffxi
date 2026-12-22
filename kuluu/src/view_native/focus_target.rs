//! Focus targeting: `/focustarget` keeps one party member as a second target.
//!
//! The reference prints `Focus targeting is enabled. (<name>)` in chat mode 121
//! when a party member is focused, `Focus targeting is disabled.` in mode 121
//! when `/focustarget` clears it, and `Focus targeting can only be applied to
//! other party members.` in mode 123 for the player or a target outside the
//! party. While enabled it draws `<name>` in angle brackets at the lower left
//! beside the clock, without a window; `<focust>` expands to the name in text,
//! and `<ft>` resolves as a command target token. With focus on, a named
//! command disables it and a bare command without a current target is a
//! command error that keeps focus. The lower-left slot is the selected party
//! member panel (`SelectedPartyIconsPlugin`), which this module hands the
//! focused member
//! (docs/focustarget-label-paired-observations-20261201.json and
//! docs/focustarget-search-paired-observations-20261201.json).
//! Unobserved: focus across zoning, a focus outside range, a non-party player
//! as the target, `<focust>` as an action target, and `/focustarget <name>`
//! naming someone other than the focused member while focus is on.

use bevy::prelude::*;
use kuluu_render::hud::selected_party_icons::{PanelFocus, SelectedPartyIconsSet};
use kuluu_render::SceneState;

use super::command_surface::CommandFeedback;
use super::AppPhase;

pub const ENABLED_MODE: u8 = 121;
pub const REFUSED_MODE: u8 = 123;
pub const REFUSED_TEXT: &str = "Focus targeting can only be applied to other party members.";
pub const DISABLED_TEXT: &str = "Focus targeting is disabled.";

pub fn enabled_text(name: &str) -> String {
    format!("Focus targeting is enabled. ({name})")
}

pub fn enabled_feedback(name: &str) -> CommandFeedback {
    CommandFeedback::ModeLine {
        log_mode: ENABLED_MODE,
        text: enabled_text(name),
    }
}

pub fn disabled_feedback() -> CommandFeedback {
    CommandFeedback::ModeLine {
        log_mode: ENABLED_MODE,
        text: DISABLED_TEXT.into(),
    }
}

pub fn refused_feedback() -> CommandFeedback {
    CommandFeedback::ModeLine {
        log_mode: REFUSED_MODE,
        text: REFUSED_TEXT.into(),
    }
}

/// What `/focustarget` does to the focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusChange {
    Set { id: u32, name: String },
    Clear,
}

/// The focused party member, if focus targeting is enabled.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct FocusTarget(pub Option<(u32, String)>);

impl FocusTarget {
    pub fn id(&self) -> Option<u32> {
        self.0.as_ref().map(|(id, _)| *id)
    }

    pub fn name(&self) -> Option<&str> {
        self.0.as_ref().map(|(_, name)| name.as_str())
    }

    pub fn apply(&mut self, change: FocusChange) {
        self.0 = match change {
            FocusChange::Set { id, name } => Some((id, name)),
            FocusChange::Clear => None,
        };
    }
}

/// Hands the focused member to the lower-left party panel, which draws it.
fn publish_panel_focus(focus: Res<FocusTarget>, panel: Option<ResMut<PanelFocus>>) {
    if let Some(mut panel) = panel {
        panel.set_if_neq(PanelFocus(focus.id()));
    }
}

/// Drops the focus when the member leaves the party or the game ends.
fn clear_departed_focus(scene: Res<SceneState>, mut focus: ResMut<FocusTarget>) {
    let Some(id) = focus.id() else { return };
    let party = &scene.snapshot.party;
    if !party.iter().any(|m| m.id == id) {
        focus.0 = None;
    }
}

/// Owns the focus target and its cleanup. Without it `/focustarget` still
/// prints the refusal but cannot enable.
pub struct FocusTargetPlugin;

impl Plugin for FocusTargetPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FocusTarget>()
            .add_systems(
                OnExit(AppPhase::InGame),
                |mut focus: ResMut<FocusTarget>| focus.0 = None,
            )
            .add_systems(
                Update,
                (clear_departed_focus, publish_panel_focus)
                    .chain()
                    .after(super::text_input::text_input_system)
                    .before(SelectedPartyIconsSet)
                    .run_if(resource_exists::<SceneState>),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_match_the_reference_text() {
        assert_eq!(
            enabled_text("Surveyfoun"),
            "Focus targeting is enabled. (Surveyfoun)"
        );
        assert_eq!(
            refused_feedback(),
            CommandFeedback::ModeLine {
                log_mode: 123,
                text: "Focus targeting can only be applied to other party members.".into()
            }
        );
    }

    #[test]
    fn apply_sets_and_clears() {
        let mut focus = FocusTarget::default();
        focus.apply(FocusChange::Set {
            id: 5,
            name: "Ann".into(),
        });
        assert_eq!((focus.id(), focus.name()), (Some(5), Some("Ann")));
        focus.apply(FocusChange::Clear);
        assert_eq!(focus.id(), None);
    }

    #[test]
    fn the_focused_member_is_handed_to_the_party_panel() {
        let mut app = App::new();
        app.init_resource::<FocusTarget>()
            .init_resource::<PanelFocus>()
            .add_systems(Update, publish_panel_focus);
        app.world_mut()
            .resource_mut::<FocusTarget>()
            .apply(FocusChange::Set {
                id: 5,
                name: "Ann".into(),
            });
        app.update();
        assert_eq!(*app.world().resource::<PanelFocus>(), PanelFocus(Some(5)));
        app.world_mut()
            .resource_mut::<FocusTarget>()
            .apply(FocusChange::Clear);
        app.update();
        assert_eq!(*app.world().resource::<PanelFocus>(), PanelFocus(None));
    }
}
