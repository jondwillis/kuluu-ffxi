//! The chat mode label: the reference names the current chat mode ("Say") on
//! the top border of the chat log window
//! (artifacts/nameplate-size-20261110/reference-v34-chatzone/61-z008.png).
//! With two log windows the lower or left one reads "Window1:Say" and the
//! other "Window2" (docs/config-page-observations.md, "Chat log consumers").

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use kuluu_snapshot::ChatChannel;

use crate::graphics_settings::{ChatLayout, GraphicsSettings};
use crate::hud::chat_log_settings::{is_multi_window, LogWindow};
use crate::hud::chat_panel::{ChatKind, ChatPanel};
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

/// The holder of one log window's label. Window 1's holder also labels the
/// single window.
#[derive(Component)]
struct ChatModeLabelHolder(LogWindow);

#[derive(Component)]
struct ChatModeLabelText(LogWindow);

fn spawn_chat_mode_label(mut commands: Commands) {
    for window in LogWindow::ALL {
        spawn_holder(&mut commands, window);
    }
}

fn spawn_holder(commands: &mut Commands, window: LogWindow) {
    commands
        .spawn((
            crate::components::InGameEntity,
            ChatModeLabelHolder(window),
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
            style::spawn_title(
                holder,
                ChatModeLabelText(window),
                DefaultChatMode::default().0.label(),
            );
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

/// The panel a window's label sits on in `layout`, and its text. `None`
/// for the panel means the single window: the panel that shows Say.
fn label_target(
    window: LogWindow,
    layout: ChatLayout,
    mode: &str,
) -> Option<(Option<ChatKind>, String)> {
    match (is_multi_window(layout), window) {
        (true, LogWindow::One) => Some((Some(ChatKind::Battle), format!("Window1:{mode}"))),
        (true, LogWindow::Two) => Some((Some(ChatKind::Social), "Window2".to_string())),
        (false, LogWindow::One) => Some((None, mode.to_string())),
        (false, LogWindow::Two) => None,
    }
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
    mut holders: Query<(&ChatModeLabelHolder, &mut Node, &mut Visibility), Without<ChatPanel>>,
    mut texts: Query<(&ChatModeLabelText, &mut Text)>,
) {
    let layout = graphics
        .map(|graphics| graphics.chat_layout)
        .unwrap_or_default();
    let mode = mode.map(|mode| mode.0).unwrap_or_default().label();
    let origin = |kind: Option<ChatKind>| {
        panels
            .iter()
            .find(|(panel, node, _, _, visible)| {
                kind.map_or_else(
                    || panel.kind.accepts_in_layout(ChatChannel::Say, layout),
                    |kind| panel.kind == kind,
                ) && node.display != Display::None
                    && visible.get()
            })
            .map(|(_, _, computed, transform, _)| {
                let half = computed.size() / 2.0;
                let scale = computed.inverse_scale_factor();
                holder_origin(
                    (transform.translation.x + half.x) * scale,
                    (transform.translation.y - half.y) * scale,
                )
            })
    };
    for (holder, mut node, mut visibility) in &mut holders {
        let Some((left, top)) =
            label_target(holder.0, layout, mode).and_then(|(kind, _)| origin(kind))
        else {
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
    for (label, mut text) in &mut texts {
        if let Some((_, want)) = label_target(label.0, layout, mode) {
            if text.0 != want {
                text.0 = want;
            }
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
        let texts: Vec<(LogWindow, String)> = world
            .query::<(&ChatModeLabelText, &Text)>()
            .iter(world)
            .map(|(label, text)| (label.0, text.0.clone()))
            .collect();
        assert!(texts.contains(&(LogWindow::One, "Party".to_string())));
        let visibility: Vec<Visibility> = world
            .query_filtered::<&Visibility, With<ChatModeLabelHolder>>()
            .iter(world)
            .copied()
            .collect();
        assert_eq!(
            visibility,
            [Visibility::Hidden; 2],
            "no log window, no label"
        );
    }

    #[test]
    fn two_windows_label_window_one_with_the_mode_and_window_two_plainly() {
        for layout in [ChatLayout::Vertical, ChatLayout::SideBySide] {
            assert_eq!(
                label_target(LogWindow::One, layout, "Say"),
                Some((Some(ChatKind::Battle), "Window1:Say".to_string()))
            );
            assert_eq!(
                label_target(LogWindow::Two, layout, "Say"),
                Some((Some(ChatKind::Social), "Window2".to_string()))
            );
        }
        for layout in [ChatLayout::Unified, ChatLayout::Tabbed] {
            assert_eq!(
                label_target(LogWindow::One, layout, "Say"),
                Some((None, "Say".to_string()))
            );
            assert_eq!(label_target(LogWindow::Two, layout, "Say"), None);
        }
    }
}
