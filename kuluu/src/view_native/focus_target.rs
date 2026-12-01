//! Focus targeting: `/focustarget` keeps one party member as a second target.
//!
//! The reference prints `Focus targeting is enabled. (<name>)` in chat mode 121
//! when a party member is focused, `Focus targeting is disabled.` in mode 121
//! when a bare `/focustarget` clears it, and `Focus targeting can only be
//! applied to other party members.` in mode 123 for the player or a target
//! outside the party. While enabled it draws `<name>` in angle brackets at the
//! lower left beside the clock, without a window, and `<focust>` expands to the name in text
//! (kuluu-next-f6s0.57). Unobserved: focus across zoning, a focus outside
//! range, and `<focust>` as an action target.

use bevy::prelude::*;
use kuluu_render::components::InGameEntity;
use kuluu_render::hud::style::{self, space, theme};
use kuluu_render::hud::ChatTools;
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

#[derive(Component)]
struct FocusLabelText;

/// The label container: bottom-aligned in the tool row, level with the clock
/// and clear of the compass and clock column, like the party pick label. The
/// row stands on the chat log, so the label cannot overlap it.
fn label_container() -> Node {
    Node {
        align_self: AlignSelf::FlexEnd,
        margin: UiRect {
            left: space::MARGIN.times(4.0).val(),
            bottom: space::GUTTER.val(),
            ..default()
        },
        display: Display::None,
        ..default()
    }
}

/// Adds the hidden label to the lower-left tool row when the row appears.
fn spawn_focus_label(mut commands: Commands, tools: Query<Entity, Added<ChatTools>>) {
    for row in &tools {
        commands.entity(row).with_children(|row| {
            style::spawn_outlined(
                row,
                label_container(),
                FocusLabelText,
                "",
                14.0,
                theme::TEXT,
            );
        });
    }
}

/// Draws `<name>` while focus is enabled.
fn update_focus_label(
    focus: Res<FocusTarget>,
    mut texts: Query<(&mut Text, &ChildOf), With<FocusLabelText>>,
    mut nodes: Query<&mut Node>,
    added: Query<(), Added<FocusLabelText>>,
) {
    if !focus.is_changed() && added.is_empty() {
        return;
    }
    let shown = focus.name().map(|name| format!("<{name}>"));
    for (mut text, parent) in &mut texts {
        let want = shown.clone().unwrap_or_default();
        if text.0 != want {
            text.0 = want;
        }
        if let Ok(mut node) = nodes.get_mut(parent.parent()) {
            node.display = if shown.is_some() {
                Display::Flex
            } else {
                Display::None
            };
        }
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

/// Owns the focus target, its `<name>` label and its cleanup. Without it
/// `/focustarget` still prints the refusal but cannot enable.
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
                (clear_departed_focus, spawn_focus_label, update_focus_label)
                    .chain()
                    .after(super::text_input::text_input_system)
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

    fn app_with_tools() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<FocusTarget>();
        app.add_systems(Update, (spawn_focus_label, update_focus_label).chain());
        let row = app.world_mut().spawn(ChatTools).id();
        (app, row)
    }

    fn label(app: &mut App) -> (Entity, Entity) {
        let world = app.world_mut();
        let (text, parent) = world
            .query_filtered::<(Entity, &ChildOf), With<FocusLabelText>>()
            .single(world)
            .expect("one label");
        (text, parent.parent())
    }

    #[test]
    fn label_joins_the_chat_tool_row_beside_the_clock() {
        let (mut app, row) = app_with_tools();
        app.update();
        let (_, container) = label(&mut app);
        let world = app.world();
        assert_eq!(world.get::<ChildOf>(container).unwrap().parent(), row);
        let node = world.get::<Node>(container).unwrap();
        assert_eq!(node.position_type, PositionType::Relative);
        assert_eq!(node.align_self, AlignSelf::FlexEnd);
        assert_eq!(node.margin.left, space::MARGIN.times(4.0).val());
        assert_eq!(node.margin.bottom, space::GUTTER.val());
    }

    #[test]
    fn label_shows_only_while_focus_is_set() {
        let (mut app, _) = app_with_tools();
        app.update();
        let (text, container) = label(&mut app);
        assert_eq!(
            app.world().get::<Node>(container).unwrap().display,
            Display::None
        );
        app.world_mut()
            .resource_mut::<FocusTarget>()
            .apply(FocusChange::Set {
                id: 5,
                name: "Ann".into(),
            });
        app.update();
        assert_eq!(app.world().get::<Text>(text).unwrap().0, "<Ann>");
        assert_eq!(
            app.world().get::<Node>(container).unwrap().display,
            Display::Flex
        );
        app.world_mut()
            .resource_mut::<FocusTarget>()
            .apply(FocusChange::Clear);
        app.update();
        assert_eq!(
            app.world().get::<Node>(container).unwrap().display,
            Display::None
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
}
