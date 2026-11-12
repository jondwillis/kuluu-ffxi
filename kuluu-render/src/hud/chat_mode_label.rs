//! The chat mode label: the reference names the current chat mode ("Say") on
//! the top border of the chat log window
//! (artifacts/nameplate-size-20261110/reference-v34-chatzone/61-z008.png).

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use kuluu_snapshot::ChatChannel;

use crate::graphics_settings::GraphicsSettings;
use crate::hud::chat_panel::ChatPanel;
use crate::hud::style;
use crate::input_mode::DefaultChatMode;

/// From the log window's right edge to the label's centre.
const CENTRE_INSET_PX: f32 = 56.5;
/// The reference label sits this far below a panel title's usual row.
const DROP_PX: f32 = 2.0;
/// Holder width; the label is centred in it.
const HOLDER_WIDTH_PX: f32 = 80.0;

/// Shows the chat mode label on the log window's top border.
pub struct ChatModeLabelPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl ChatModeLabelPlugin {
    /// `schedule` spawns the label; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ChatModeLabelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(self.spawn_schedule, spawn_chat_mode_label)
            .add_systems(Update, update_chat_mode_label);
    }
}

#[derive(Component)]
struct ChatModeLabelHolder;

#[derive(Component)]
struct ChatModeLabelText;

fn spawn_chat_mode_label(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            ChatModeLabelHolder,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Px(HOLDER_WIDTH_PX),
                justify_content: JustifyContent::Center,
                ..default()
            },
            Visibility::Hidden,
            // One layer above the log window group, so the label covers its border.
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|holder| {
            style::spawn_title(holder, ChatModeLabelText, DefaultChatMode::default().0.label());
        });
}

/// The holder's left and top for a log window whose top-right corner is at
/// (`right`, `top`).
fn holder_origin(right: f32, top: f32) -> (f32, f32) {
    (
        (right - CENTRE_INSET_PX - HOLDER_WIDTH_PX / 2.0).round(),
        (top - style::space::TITLE_RULE_OFFSET.pt() + DROP_PX).round(),
    )
}

fn update_chat_mode_label(
    mode: Option<Res<DefaultChatMode>>,
    graphics: Option<Res<GraphicsSettings>>,
    panels: Query<(
        &ChatPanel,
        &Node,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
    mut holders: Query<
        (&mut Node, &mut Visibility),
        (With<ChatModeLabelHolder>, Without<ChatPanel>),
    >,
    mut texts: Query<&mut Text, With<ChatModeLabelText>>,
) {
    let layout = graphics.map(|graphics| graphics.chat_layout).unwrap_or_default();
    let window = panels
        .iter()
        .find(|(panel, node, _, _, visible)| {
            panel.kind.accepts_in_layout(ChatChannel::Say, layout)
                && node.display != Display::None
                && visible.get()
        })
        .map(|(_, _, computed, transform, _)| {
            let half = computed.size() / 2.0;
            let scale = computed.inverse_scale_factor();
            holder_origin(
                (transform.translation.x + half.x) * scale,
                (transform.translation.y - half.y) * scale,
            )
        });
    for (mut node, mut visibility) in &mut holders {
        let Some((left, top)) = window else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        if node.left != Val::Px(left) {
            node.left = Val::Px(left);
        }
        if node.top != Val::Px(top) {
            node.top = Val::Px(top);
        }
    }
    let label = mode.map(|mode| mode.0).unwrap_or_default().label();
    for mut text in &mut texts {
        if text.0 != label {
            text.0 = label.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_label_centre_sits_at_the_reference_inset_on_the_top_border() {
        let (left, top) = holder_origin(1150.0, 539.0);
        assert_eq!(left + HOLDER_WIDTH_PX / 2.0, 1094.0);
        assert_eq!(top, 539.0 - style::space::TITLE_RULE_OFFSET.pt() + DROP_PX);
    }

    #[test]
    fn the_label_names_the_default_chat_mode() {
        #[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
        struct Spawn;
        let mut app = App::new();
        app.init_schedule(Spawn)
            .insert_resource(DefaultChatMode(
                crate::input_mode::ChatComposeChannel::Party,
            ))
            .add_plugins(ChatModeLabelPlugin::new(Spawn));
        app.world_mut().run_schedule(Spawn);
        app.update();
        let world = app.world_mut();
        let text = world
            .query_filtered::<&Text, With<ChatModeLabelText>>()
            .single(world)
            .expect("one label");
        assert_eq!(text.0, "Party");
        let visibility = world
            .query_filtered::<&Visibility, With<ChatModeLabelHolder>>()
            .single(world)
            .expect("one holder");
        assert_eq!(*visibility, Visibility::Hidden, "no log window, no label");
    }
}
