//! The chat mode label: the reference names the current chat mode ("Say") on
//! the top border of the chat log window
//! (artifacts/nameplate-size-20261110/reference-v34-chatzone/61-z008.png).
//! With two log windows the lower or left one reads "Window1:Say" and the
//! other "Window2" (docs/config-page-observations.md, "Chat log consumers").

use crate::hud::style::pt;
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use kuluu_snapshot::ChatChannel;

use crate::hud::chat_log_settings::{is_multi_window, LogWindow};
use crate::hud::chat_panel::{ChatKind, ChatPanel};
use crate::hud::chrome::{panel_frame, PanelChrome, TopRuleGap};
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::menu_navigation::MenuRoute;
use crate::hud::style;
use crate::hud::typography::CatalogueItalic;
use crate::hud::world_commands::{WorldChatMode, CHAT_MODES};
use kuluu_render_core::graphics_settings::{ChatLayout, GraphicsSettings};
use kuluu_render_ui::input_mode::{DefaultChatMode, InputMode, MenuKind};

/// From the log window's right edge to the label's centre.
const CENTRE_INSET_PX: f32 = 56.5;
/// The reference label sits this far below a panel title's usual row.
const DROP_PX: f32 = 2.0;
/// Holder width; the label is centred in it.
const HOLDER_WIDTH_PX: f32 = 80.0;
/// Room between the label and the faded end of the border rule on each side
/// (docs/chat-world-selbina-paired-implement-084c-w544-20261225.json).
const RULE_CLEARANCE: style::Length = style::Length::points(2.5);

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
        app.add_systems(
            self.spawn_schedule,
            (spawn_chat_mode_label, spawn_chat_range_panel),
        )
        .add_systems(Update, (update_chat_mode_label, update_chat_range_panel));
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
            kuluu_render_core::components::InGameEntity,
            ChatModeLabelHolder(window),
            Node {
                position_type: PositionType::Absolute,
                width: pt(HOLDER_WIDTH_PX),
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

/// The Chat Range panel: a title row, then the range of the highlighted
/// Chat selector row. The reference shows it above the Target panel while the Commands
/// Chat selector is open (docs/chat-selector-fullscreen-tabs-retrial-20261205.json).
#[derive(Component)]
struct ChatRangePanel;

#[derive(Component)]
struct ChatRangeValue;

/// The range line sits further right than the title, as in the reference.
const VALUE_INDENT: style::Length = style::Length::points(10.0);

const CHAT_RANGE_TITLE: &str = "Chat Range";

/// Sorts above the Target panel, whose order is 0.
const CHAT_RANGE_ORDER: i8 = -1;

/// The range line the reference shows for the highlighted selector row.
/// Tell reaches only the chosen target.
fn chat_range(mode: WorldChatMode) -> Option<&'static str> {
    match mode {
        WorldChatMode::Say => Some("Vicinity"),
        WorldChatMode::Tell => Some("Target only"),
        WorldChatMode::Linkshell1 => Some("Linkshell"),
        WorldChatMode::Shout => Some("Wide area"),
        WorldChatMode::Party => Some("Party members"),
        WorldChatMode::Linkshell2 => Some("Linkshell 2"),
        WorldChatMode::Unity => Some("Unity"),
    }
}

/// The selector row under the cursor while the Chat selector is the current
/// Commands page. The reference panel follows this row, not the default mode.
fn highlighted_chat_mode(mode: &InputMode) -> Option<WorldChatMode> {
    let InputMode::Menu(stack) = mode.menu_presentation() else {
        return None;
    };
    let level = stack.current()?;
    (level.kind
        == MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page: CHAT_MODES,
        })
    .then(|| WorldChatMode::ALL.get(level.cursor).copied())
    .flatten()
}

fn spawn_chat_range_panel(mut commands: Commands) {
    let line = |panel: &mut ChildSpawnerCommands,
                marker: Option<ChatRangeValue>,
                text: &str,
                colour: Color,
                indent: Val| {
        let container = Node {
            margin: UiRect::left(indent),
            ..default()
        };
        // The italic face comes from `CatalogueItalic`; both lines are outlined.
        match marker {
            Some(value) => style::spawn_outlined(
                panel,
                container,
                (value, CatalogueItalic),
                text,
                style::text_size::VALUE,
                colour,
            ),
            None => style::spawn_outlined(
                panel,
                container,
                CatalogueItalic,
                text,
                style::text_size::VALUE,
                colour,
            ),
        }
    };
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ChatRangePanel,
            HudPlace::at(HudRegion::RightColumn).order(CHAT_RANGE_ORDER),
            Pickable::IGNORE,
            // The reference panel has the shared HUD chrome: gradient fill and
            // top and bottom rules, with the title inside the box.
            panel_frame(PanelChrome::PLAIN),
            Node {
                width: style::space::PANEL_WIDTH.val(),
                padding: UiRect::all(style::space::GUTTER.val()),
                flex_direction: FlexDirection::Column,
                row_gap: style::space::GUTTER.val(),
                display: Display::None,
                ..default()
            },
        ))
        .with_children(|panel| {
            line(panel, None, CHAT_RANGE_TITLE, style::theme::TEXT, Val::ZERO);
            line(
                panel,
                Some(ChatRangeValue),
                "",
                style::theme::TEXT,
                VALUE_INDENT.val(),
            );
        });
}

fn update_chat_range_panel(
    input: Option<Res<InputMode>>,
    mut panels: Query<&mut Node, With<ChatRangePanel>>,
    mut values: Query<&mut Text, With<ChatRangeValue>>,
) {
    let highlighted = input.and_then(|input| highlighted_chat_mode(&input));
    let display = if highlighted.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut panels {
        node.set_if_neq(Node {
            display,
            ..node.clone()
        });
    }
    if let Some(mode) = highlighted {
        let range = chat_range(mode).unwrap_or_default();
        for mut text in &mut values {
            if text.0 != range {
                text.0 = range.to_string();
            }
        }
    }
}

/// The holder's left and top for a log window whose top-right corner is at
/// (`right`, `top`).
fn holder_origin(right: f32, top: f32) -> (f32, f32) {
    (
        (right - CENTRE_INSET_PX - HOLDER_WIDTH_PX / 2.0).round(),
        (top - style::space::TITLE_RULE_OFFSET.pt() + DROP_PX).round(),
    )
}

/// The break in the log window's top rule for a label `width` wide, as
/// [`TopRuleGap`] measures it.
fn rule_gap(width: f32) -> [f32; 2] {
    let reach = width / 2.0 + RULE_CLEARANCE.pt();
    [CENTRE_INSET_PX - reach, CENTRE_INSET_PX + reach]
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
    view: Option<Res<crate::hud::log_view::LogViewMode>>,
    panels: Query<(
        Entity,
        &ChatPanel,
        &Node,
        &ComputedNode,
        &UiGlobalTransform,
        &InheritedVisibility,
    )>,
    mut holders: Query<(&ChatModeLabelHolder, &mut Node, &mut Visibility), Without<ChatPanel>>,
    mut texts: Query<(&ChatModeLabelText, &mut Text, &ComputedNode)>,
    mut gaps: Query<(Entity, &mut TopRuleGap)>,
) {
    let layout = graphics
        .map(|graphics| graphics.chat_layout)
        .unwrap_or_default();
    let mode = mode.map(|mode| mode.0).unwrap_or_default().label();
    let origin = |kind: Option<ChatKind>| {
        panels
            .iter()
            .find(|(_, panel, node, _, _, visible)| {
                kind.map_or_else(
                    || panel.kind.accepts_in_layout(ChatChannel::Say, layout),
                    |kind| panel.kind == kind,
                ) && node.display != Display::None
                    && visible.get()
            })
            .map(|(entity, _, _, computed, transform, _)| {
                let half = computed.size() / 2.0;
                let scale = computed.inverse_scale_factor();
                let origin = holder_origin(
                    (transform.translation.x + half.x) * scale,
                    (transform.translation.y - half.y) * scale,
                );
                (entity, origin)
            })
    };
    // The panels that carry a label this frame, with the break each one needs.
    let mut broken: Vec<(Entity, [f32; 2])> = Vec::new();
    // The reference full-screen log carries no mode label (r2-fulllog).
    let full_screen =
        view.is_some_and(|view| *view == crate::hud::log_view::LogViewMode::FullScreen);
    for (holder, mut node, mut visibility) in &mut holders {
        let Some((panel, (left, top))) = label_target(holder.0, layout, mode)
            .and_then(|(kind, _)| origin(kind))
            .filter(|_| !full_screen)
        else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        // The label has no width before its first layout; the rule stays whole until then.
        if let Some(width) = texts
            .iter()
            .find(|(label, ..)| label.0 == holder.0)
            .map(|(_, _, computed)| computed.size().x * computed.inverse_scale_factor())
            .filter(|width| *width > 0.0)
        {
            broken.push((panel, rule_gap(width)));
        }
        if node.left != pt(left) {
            node.left = pt(left);
        }
        if node.top != pt(top) {
            node.top = pt(top);
        }
    }
    for (panel, mut gap) in &mut gaps {
        let want = broken
            .iter()
            .find(|(entity, _)| *entity == panel)
            .map(|(_, gap)| *gap);
        gap.set_if_neq(TopRuleGap(want));
    }
    for (label, mut text, _) in &mut texts {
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
    use crate::hud::menu_navigation::MenuPageId;
    use kuluu_render_ui::input_mode::ChatComposeChannel;

    #[test]
    fn the_label_centre_sits_at_the_reference_inset_on_the_top_border() {
        let (left, top) = holder_origin(1150.0, 539.0);
        assert_eq!(left + HOLDER_WIDTH_PX / 2.0, 1094.0);
        assert_eq!(
            top,
            (539.0 - style::space::TITLE_RULE_OFFSET.pt() + DROP_PX).round()
        );
    }

    #[test]
    fn the_label_names_the_default_chat_mode() {
        #[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
        struct Spawn;
        let mut app = App::new();
        app.init_schedule(Spawn)
            .insert_resource(DefaultChatMode(
                kuluu_render_ui::input_mode::ChatComposeChannel::Party,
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
    fn the_range_follows_the_highlighted_row() {
        assert_eq!(chat_range(WorldChatMode::Say), Some("Vicinity"));
        assert_eq!(chat_range(WorldChatMode::Linkshell1), Some("Linkshell"));
        assert_eq!(chat_range(WorldChatMode::Shout), Some("Wide area"));
        assert_eq!(chat_range(WorldChatMode::Party), Some("Party members"));
        assert_eq!(chat_range(WorldChatMode::Linkshell2), Some("Linkshell 2"));
        assert_eq!(chat_range(WorldChatMode::Unity), Some("Unity"));
        assert_eq!(chat_range(WorldChatMode::Tell), Some("Target only"));
    }

    fn range_app(input: InputMode) -> (App, Display, String) {
        #[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
        struct Spawn;
        let mut app = App::new();
        app.init_schedule(Spawn)
            .insert_resource(input)
            .insert_resource(DefaultChatMode(ChatComposeChannel::Unity))
            .add_plugins(ChatModeLabelPlugin::new(Spawn));
        app.world_mut().run_schedule(Spawn);
        app.update();
        let world = app.world_mut();
        let display = world
            .query_filtered::<&Node, With<ChatRangePanel>>()
            .single(world)
            .unwrap()
            .display;
        let value = world
            .query_filtered::<&Text, With<ChatRangeValue>>()
            .single(world)
            .unwrap()
            .0
            .clone();
        (app, display, value)
    }

    fn menu_at(page: Option<MenuPageId>, cursor: usize) -> InputMode {
        let kind = |page| MenuKind::Provided {
            route: MenuRoute::WorldCommands,
            page,
        };
        let mut stack = kuluu_render_ui::input_mode::MenuStack::direct(kind(MenuPageId::ROOT));
        if let Some(page) = page {
            stack.push(kind(page));
            stack.current_mut().unwrap().cursor = cursor;
        }
        InputMode::Menu(stack)
    }

    #[test]
    fn the_range_panel_follows_the_cursor_while_the_chat_selector_is_open() {
        // Default mode is Unity; the value tracks the cursor row instead.
        for (cursor, expected) in [
            (0, "Vicinity"),
            (1, "Target only"),
            (2, "Party members"),
            (6, "Wide area"),
        ] {
            let (_, display, value) = range_app(menu_at(Some(CHAT_MODES), cursor));
            assert_eq!((display, value.as_str()), (Display::Flex, expected));
        }
        for hidden in [
            menu_at(None, 0),
            InputMode::World,
            InputMode::Chat(Default::default()),
        ] {
            let (_, display, _) = range_app(hidden);
            assert_eq!(display, Display::None);
        }
    }

    #[test]
    fn the_range_panel_has_shared_chrome_and_italic_indented_value() {
        let (mut app, _, _) = range_app(InputMode::World);
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<(), (With<ChatRangePanel>, With<PanelChrome>)>()
                .iter(world)
                .count(),
            1
        );
        // The chrome layers draw the fill and frame.
        let fill = world
            .query_filtered::<&BackgroundColor, With<ChatRangePanel>>()
            .single(world)
            .unwrap();
        assert_eq!(fill.0, Color::NONE);
        let italic = world
            .query_filtered::<(), (With<ChatRangeValue>, With<CatalogueItalic>)>()
            .iter(world)
            .count();
        assert_eq!(italic, 1);
        let value_parent = world
            .query_filtered::<&ChildOf, With<ChatRangeValue>>()
            .single(world)
            .unwrap()
            .parent();
        let margin = world.get::<Node>(value_parent).unwrap().margin.left;
        assert_eq!(margin, VALUE_INDENT.val());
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

    #[test]
    fn the_rule_breaks_around_the_label_and_only_on_its_panel() {
        #[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
        struct Spawn;
        let mut app = App::new();
        app.init_schedule(Spawn)
            .add_plugins(ChatModeLabelPlugin::new(Spawn));
        app.world_mut().run_schedule(Spawn);
        let panel = |app: &mut App, kind| {
            app.world_mut()
                .spawn((
                    ChatPanel { kind },
                    Node::default(),
                    ComputedNode::default(),
                    UiGlobalTransform::default(),
                    InheritedVisibility::VISIBLE,
                    TopRuleGap::default(),
                ))
                .id()
        };
        let say = panel(&mut app, ChatKind::Social);
        let other = panel(&mut app, ChatKind::Battle);
        let world = app.world_mut();
        for mut computed in world
            .query_filtered::<&mut ComputedNode, With<ChatModeLabelText>>()
            .iter_mut(world)
        {
            computed.size = Vec2::new(19.0, 12.0);
        }
        app.update();
        assert_eq!(
            app.world().get::<TopRuleGap>(say),
            Some(&TopRuleGap(Some([44.5, 68.5])))
        );
        assert_eq!(
            app.world().get::<TopRuleGap>(other),
            Some(&TopRuleGap(None))
        );
    }
}
