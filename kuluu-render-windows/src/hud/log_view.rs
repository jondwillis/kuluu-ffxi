//! Log view modes of the chat log: the plain log, the F-selected Log Window,
//! and the full-screen log with its channel tab strip.
//!
//! [`LogViewPlugin`] owns the mode resource and the tab strip. The window
//! heights, rows and filters stay with [`ChatPanelPlugin`](super::chat_panel::ChatPanelPlugin).
//! Input keys that move between modes live in the passive cursor handler.

use bevy::prelude::*;
use kuluu_snapshot::ChatChannel;

use crate::hud::chat_log_settings::{is_multi_window, ChatLogSettings};
use crate::hud::chat_panel::ChatKind;
use crate::hud::pixel_shape;
use crate::hud::style::{self, theme};
use crate::hud::typography::MenuLabelFace;
use kuluu_render_core::hud_settings::{ChatLayout, HudSettings};
use kuluu_render_ui::input_mode::{InputMode, PassiveCursorFocus};

/// Title of the bar while the Log Window mode is active.
pub const LOG_WINDOW_TITLE: &str = "Log Window";
/// Help line of the Log Window mode, pointing at the full-screen log.
pub const LOG_WINDOW_HELP: &str = "Press the confirm button to display full-screen log window.";

const WINDOW_ONE_TAB: &str = "Window 1";
const WINDOW_TWO_TAB: &str = "Window 2";

/// Tabs of the full-screen log with one log window, in the order the reference
/// shows them. The first entry is Window 1; the key that advances the tab wraps
/// after the last. Say is the only tab whose filtering the reference showed
/// (kuluu-next-0v2r.1).
pub const FULL_LOG_TABS: [&str; 10] = [
    WINDOW_ONE_TAB,
    "Say",
    "Tell",
    "Party",
    "Linkshell",
    "Linkshell 2",
    "Assist E",
    "Assist J",
    "Unity",
    "Shout",
];

/// Tabs with Multi-window on: the reference adds Window 2 after Window 1.
pub const FULL_LOG_TABS_TWO_WINDOWS: [&str; 11] = [
    WINDOW_ONE_TAB,
    WINDOW_TWO_TAB,
    "Say",
    "Tell",
    "Party",
    "Linkshell",
    "Linkshell 2",
    "Assist E",
    "Assist J",
    "Unity",
    "Shout",
];

/// The tabs of the full-screen log in `layout`. A tab index counts in this list.
pub fn full_log_tabs(layout: ChatLayout) -> &'static [&'static str] {
    if is_multi_window(layout) {
        &FULL_LOG_TABS_TWO_WINDOWS
    } else {
        &FULL_LOG_TABS
    }
}

/// The one panel that the full-screen log draws under `tab`. With two windows
/// the Window 2 tab takes its panel and every other tab takes Window 1's. The
/// Debug log keeps its own panel while it is active.
pub fn full_log_kind(tab: usize, layout: ChatLayout, active: ChatKind) -> ChatKind {
    match layout {
        ChatLayout::Unified => ChatKind::Social,
        ChatLayout::Tabbed => active,
        _ if active == ChatKind::Debug => active,
        _ if full_log_tabs(layout).get(tab) == Some(&WINDOW_TWO_TAB) => ChatKind::Social,
        _ => ChatKind::Battle,
    }
}

/// Which view of the chat log is active.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum LogViewMode {
    /// The log draws as the world HUD shows it.
    #[default]
    Normal,
    /// The F key selected the log window: ten rows, the Log Window title.
    Expanded,
    /// Confirm opened the full-screen log with its tab strip.
    FullScreen,
}

impl LogViewMode {
    /// The mode that an input mode implies.
    pub fn of(mode: &InputMode) -> Self {
        match mode.passive_cursor() {
            Some(s) if s.focus == PassiveCursorFocus::Chat => {
                if s.chat_expanded {
                    Self::FullScreen
                } else {
                    Self::Expanded
                }
            }
            _ => Self::Normal,
        }
    }
}

/// The tab after `tab` in the full-screen log, wrapping after the last.
pub fn next_full_log_tab(tab: usize, layout: ChatLayout) -> usize {
    (tab + 1) % full_log_tabs(layout).len()
}

/// Whether the tab labelled `label` lists a line of `channel`.
///
/// The reference showed only Say lines under Say and the Yell lines under
/// Shout (docs/chat-yell-shout-tab-retrial-20261205.json). The other tabs map
/// by name: each Linkshell tab takes its own linkshell channel, and the
/// Assist tabs take the Assist E and Assist J channels. A window tab lists all.
fn tab_lists(label: &str, channel: ChatChannel) -> bool {
    match label {
        "Say" => channel == ChatChannel::Say,
        "Tell" => channel == ChatChannel::Tell,
        "Party" => channel == ChatChannel::Party,
        "Linkshell" => channel == ChatChannel::Linkshell,
        "Linkshell 2" => channel == ChatChannel::Linkshell2,
        "Assist J" => channel == ChatChannel::AssistJ,
        "Assist E" => channel == ChatChannel::AssistE,
        "Unity" => channel == ChatChannel::Unity,
        "Shout" => matches!(channel, ChatChannel::Shout | ChatChannel::Yell),
        _ => true,
    }
}

fn tab_label(tab: usize, layout: ChatLayout) -> &'static str {
    full_log_tabs(layout)
        .get(tab)
        .copied()
        .unwrap_or(WINDOW_ONE_TAB)
}

fn is_channel_tab(tab: usize, layout: ChatLayout) -> bool {
    ![WINDOW_ONE_TAB, WINDOW_TWO_TAB].contains(&tab_label(tab, layout))
}

/// Lines that a channel tab loads when it opens, and the most that it holds as lines
/// arrive while it is open.
const CHANNEL_TAB_OPENING_LINES: usize = 50;
const CHANNEL_TAB_MAX_LINES: usize = 100;

/// How many of its newest lines `tab` lists, of `total` matching lines of which `arrived`
/// came after the tab opened. A window tab lists them all.
pub fn tab_reach(tab: usize, layout: ChatLayout, total: usize, arrived: usize) -> usize {
    if !is_channel_tab(tab, layout) {
        return total;
    }
    let arrived = arrived.min(total);
    let loaded = (total - arrived).min(CHANNEL_TAB_OPENING_LINES);
    (loaded + arrived).min(CHANNEL_TAB_MAX_LINES)
}

/// Whether the full-screen log lists a line of `channel` under `tab`. A window
/// tab lists what that window's Log Settings route shows. With two windows a
/// channel tab lists its channel from either window.
pub fn full_log_accepts(
    log: &ChatLogSettings,
    active: ChatKind,
    tab: usize,
    layout: ChatLayout,
    channel: ChatChannel,
) -> bool {
    let label = tab_label(tab, layout);
    let kind = full_log_kind(tab, layout, active);
    let channel_tab = is_channel_tab(tab, layout);
    let routed = if channel_tab && is_multi_window(layout) && kind != ChatKind::Debug {
        [ChatKind::Battle, ChatKind::Social]
            .into_iter()
            .any(|window| log.panel_accepts(window, channel, layout))
    } else {
        log.panel_accepts(kind, channel, layout)
    };
    routed && tab_lists(label, channel)
}

/// The tab strip of the full-screen log.
#[derive(Component)]
pub struct FullLogTabStrip;

/// A tab of the strip, by its index in [`FULL_LOG_TABS_TWO_WINDOWS`].
#[derive(Component)]
struct FullLogTabCell(usize);

/// The index of strip cell `cell` among the tabs of `layout`, or `None` for a
/// tab that the layout does not have.
fn cell_tab(cell: usize, layout: ChatLayout) -> Option<usize> {
    let label = FULL_LOG_TABS_TWO_WINDOWS.get(cell)?;
    full_log_tabs(layout).iter().position(|tab| tab == label)
}

/// The fill and label colour of a channel tab.
fn tab_colors(selected: bool) -> (Color, Color) {
    if selected {
        (theme::LOG_TAB_SELECTED_FILL, theme::LOG_TAB_SELECTED_TEXT)
    } else {
        (theme::LOG_TAB_FILL, theme::LOG_TAB_TEXT)
    }
}

/// Points that a tab's angled edge cuts from its top left corner, each way.
const TAB_NOTCH_PT: u8 = 3;

/// Visible width of tab `i` of `count` while tab `selected` is open. The
/// selected tab and the last tab show their full width; the next tab overlaps
/// each other one.
fn tab_width(i: usize, selected: usize, count: usize) -> style::Length {
    if i == selected || i + 1 == count {
        style::space::LOG_TAB_WIDTH
    } else {
        style::space::LOG_TAB_STEP
    }
}

fn tab_radius(i: usize, selected: usize, count: usize) -> BorderRadius {
    let top_right = if tab_width(i, selected, count) == style::space::LOG_TAB_WIDTH {
        style::space::LOG_TAB_RADIUS.val()
    } else {
        Val::ZERO
    };
    BorderRadius {
        top_right: top_right.into(),
        ..BorderRadius::ZERO
    }
}

const STRIP_HEIGHT_PX: f32 = 12.0;

/// Height of the strip above the full-screen panel's top rule.
pub const FULL_LOG_STRIP_PX: f32 = STRIP_HEIGHT_PX;

/// Publishes [`LogViewMode`] for the frame. Readers order after it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LogViewSet;

/// Owns [`LogViewMode`] and the full-screen log's tab strip.
pub struct LogViewPlugin;

impl Plugin for LogViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LogViewMode>().add_systems(
            Update,
            (sync_log_view_mode.in_set(LogViewSet), update_tab_strip).chain(),
        );
    }
}

fn sync_log_view_mode(mode: Res<InputMode>, mut view: ResMut<LogViewMode>) {
    view.set_if_neq(LogViewMode::of(&mode));
}

/// Spawns the tab strip as the first child of the log window group, so it sits
/// above the full-screen panel at the left instead of inside it. It rests on the
/// panel's top rule, as the reference tabs do. The panel clips at its padding box, so the rule
/// shows from inside its border. It draws over the help bar, whose lower end it covers in the
/// reference.
pub fn spawn_tab_strip(p: &mut ChildSpawnerCommands) {
    p.spawn((
        FullLogTabStrip,
        // The target panel never reaches the strip, so the two share a layer.
        style::target_panel_layer(),
        Node {
            align_self: AlignSelf::FlexStart,
            flex_shrink: 0.0,
            height: style::Length::points(STRIP_HEIGHT_PX).val(),
            // Cancels the group's gap between its windows and the panel's border.
            margin: UiRect::bottom(style::pt(
                -(super::chat_panel::CHAT_WINDOW_GAP_PX + super::chat_panel::PANEL_BORDER.pt()),
            )),
            flex_direction: FlexDirection::Row,
            display: Display::None,
            ..default()
        },
    ))
    .with_children(|strip| {
        for (i, label) in FULL_LOG_TABS_TWO_WINDOWS.iter().enumerate() {
            let tab = cell_tab(i, ChatLayout::Unified);
            let (width, radius) = tab.map_or((Val::Auto, BorderRadius::ZERO), |tab| {
                (
                    tab_width(tab, 0, FULL_LOG_TABS.len()).val(),
                    tab_radius(tab, 0, FULL_LOG_TABS.len()),
                )
            });
            strip
                .spawn((
                    FullLogTabCell(i),
                    Node {
                        flex_shrink: 0.0,
                        width,
                        display: if tab.is_some() {
                            Display::Flex
                        } else {
                            Display::None
                        },
                        align_items: AlignItems::Center,
                        padding: UiRect::left(style::space::LOG_TAB_INSET.val()),
                        border_radius: radius,
                        overflow: Overflow::clip_x(),
                        ..default()
                    },
                    BackgroundColor(tab_colors(false).0),
                ))
                .with_children(|cell| {
                    cell.spawn((
                        Text::new(*label),
                        TextLayout {
                            linebreak: bevy::text::LineBreak::NoWrap,
                            ..default()
                        },
                        style::text_font(style::text_size::SMALL),
                        TextColor(tab_colors(false).1),
                        MenuLabelFace,
                        Node {
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ));
                    spawn_tab_edge(cell);
                });
        }
    });
}

/// The tab's angled left edge: the notched corner and the seam below it.
fn spawn_tab_edge(cell: &mut ChildSpawnerCommands) {
    let size = f32::from(TAB_NOTCH_PT);
    cell.spawn(Node {
        position_type: PositionType::Absolute,
        left: Val::ZERO,
        top: Val::ZERO,
        ..default()
    })
    .with_children(|corner| {
        pixel_shape::spawn_shape(
            corner,
            size,
            size,
            &pixel_shape::corner_notch(TAB_NOTCH_PT),
            theme::LOG_TAB_NOTCH,
        );
    });
    cell.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::ZERO,
            top: style::Length::points(size).val(),
            bottom: Val::ZERO,
            width: style::Length::points(1.0).val(),
            ..default()
        },
        BackgroundColor(theme::LOG_TAB_SEAM),
    ));
}

/// Shows the strip while the full-screen log is open and highlights the
/// selected tab.
fn update_tab_strip(
    mode: Res<InputMode>,
    view: Res<LogViewMode>,
    hud: Option<Res<HudSettings>>,
    mut strips: Query<(&mut Node, &Children), With<FullLogTabStrip>>,
    mut cells: Query<
        (&FullLogTabCell, &mut Node, &mut BackgroundColor, &Children),
        Without<FullLogTabStrip>,
    >,
    mut labels: Query<&mut TextColor>,
) {
    let selected = match &*mode {
        InputMode::PassiveCursor(s) => s.full_log_tab,
        _ => 0,
    };
    let layout = hud.map(|g| g.chat_layout).unwrap_or_default();
    let count = full_log_tabs(layout).len();
    let want = if *view == LogViewMode::FullScreen {
        Display::Flex
    } else {
        Display::None
    };
    for (mut node, cell_children) in &mut strips {
        if node.display != want {
            node.display = want;
        }
        for cell in cell_children.iter() {
            if let Ok((FullLogTabCell(i), mut cell_node, mut bg, children)) = cells.get_mut(cell) {
                let tab = cell_tab(*i, layout);
                let display = if tab.is_some() {
                    Display::Flex
                } else {
                    Display::None
                };
                if cell_node.display != display {
                    cell_node.display = display;
                }
                let Some(tab) = tab else {
                    continue;
                };
                let width = tab_width(tab, selected, count).val();
                let radius = tab_radius(tab, selected, count);
                if cell_node.width != width || cell_node.border_radius != radius {
                    cell_node.width = width;
                    cell_node.border_radius = radius;
                }
                let (fill, label) = tab_colors(tab == selected);
                if bg.0 != fill {
                    bg.0 = fill;
                }
                for child in children.iter() {
                    if let Ok(mut color) = labels.get_mut(child) {
                        if color.0 != label {
                            color.0 = label;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::PassiveCursorState;

    #[test]
    fn the_input_mode_selects_the_view() {
        assert_eq!(LogViewMode::of(&InputMode::World), LogViewMode::Normal);
        let f = InputMode::PassiveCursor(PassiveCursorState::fresh_chat());
        assert_eq!(LogViewMode::of(&f), LogViewMode::Expanded);
        let full = InputMode::PassiveCursor(PassiveCursorState {
            chat_expanded: true,
            ..PassiveCursorState::fresh_chat()
        });
        assert_eq!(LogViewMode::of(&full), LogViewMode::FullScreen);
        let status = InputMode::PassiveCursor(PassiveCursorState::fresh_status());
        assert_eq!(LogViewMode::of(&status), LogViewMode::Normal);
    }

    fn full_log_tab_shows(tab: usize, channel: ChatChannel) -> bool {
        tab_lists(FULL_LOG_TABS[tab], channel)
    }

    #[test]
    fn each_tab_lists_its_own_channel() {
        let say = ChatChannel::Say;
        assert!(full_log_tab_shows(0, say) && full_log_tab_shows(0, ChatChannel::Battle));
        assert!(full_log_tab_shows(1, say));
        assert!(!full_log_tab_shows(1, ChatChannel::Tell));
        assert!(!full_log_tab_shows(1, ChatChannel::Battle));
        assert!(full_log_tab_shows(2, ChatChannel::Tell));
        assert!(full_log_tab_shows(4, ChatChannel::Linkshell));
        assert!(!full_log_tab_shows(4, ChatChannel::Linkshell2));
        assert!(full_log_tab_shows(5, ChatChannel::Linkshell2));
        assert!(!full_log_tab_shows(5, ChatChannel::Linkshell));
        assert!(!full_log_tab_shows(6, say) && !full_log_tab_shows(7, say));
        assert!(full_log_tab_shows(6, ChatChannel::AssistE));
        assert!(!full_log_tab_shows(6, ChatChannel::AssistJ));
        assert!(full_log_tab_shows(7, ChatChannel::AssistJ));
        assert!(full_log_tab_shows(8, ChatChannel::Unity));
        assert!(full_log_tab_shows(9, ChatChannel::Shout));
        assert!(full_log_tab_shows(9, ChatChannel::Yell));
        assert!(full_log_tab_shows(0, ChatChannel::Yell));
        assert!(!full_log_tab_shows(1, ChatChannel::Yell));
    }

    #[test]
    fn the_tab_advance_wraps_after_ten_presses() {
        let mut tab = 0;
        for expected in [1, 2, 3] {
            tab = next_full_log_tab(tab, ChatLayout::Unified);
            assert_eq!(tab, expected);
        }
        let mut tab = 0;
        for _ in 0..FULL_LOG_TABS.len() {
            tab = next_full_log_tab(tab, ChatLayout::Unified);
        }
        assert_eq!(tab, 0);
    }

    #[test]
    fn the_tabs_follow_the_reference_order() {
        assert_eq!(&FULL_LOG_TABS[..4], ["Window 1", "Say", "Tell", "Party"]);
        assert_eq!(&FULL_LOG_TABS[6..8], ["Assist E", "Assist J"]);
        assert_eq!(FULL_LOG_TABS[9], "Shout");
    }

    #[test]
    fn each_tab_clips_an_italic_label_and_draws_its_angled_edge() {
        let mut app = App::new();
        app.insert_resource(InputMode::PassiveCursor(PassiveCursorState {
            chat_expanded: true,
            full_log_tab: 2,
            ..PassiveCursorState::fresh_chat()
        }))
        .add_plugins(LogViewPlugin);
        app.world_mut()
            .commands()
            .spawn(Node::default())
            .with_children(spawn_tab_strip);
        app.update();
        app.update();
        let world = app.world_mut();
        let mut cells = world.query::<(&FullLogTabCell, &Node, &Children)>();
        let cells: Vec<(usize, Node, Vec<Entity>)> = cells
            .iter(world)
            .map(|(c, node, children)| (c.0, node.clone(), children.to_vec()))
            .collect();
        assert_eq!(cells.len(), FULL_LOG_TABS_TWO_WINDOWS.len());
        for (cell, node, children) in cells {
            let Some(i) = cell_tab(cell, ChatLayout::Unified) else {
                assert_eq!(node.display, Display::None, "cell {cell}");
                continue;
            };
            assert_eq!(node.overflow, Overflow::clip_x(), "tab {i}");
            let full = i == 2 || i + 1 == FULL_LOG_TABS.len();
            let width = if full {
                style::space::LOG_TAB_WIDTH
            } else {
                style::space::LOG_TAB_STEP
            };
            assert_eq!(node.width, width.val(), "tab {i}");
            assert!(world.get::<MenuLabelFace>(children[0]).is_some());
            let corner = world.get::<Children>(children[1]).unwrap()[0];
            let rows = world.get::<Children>(corner).unwrap();
            assert_eq!(rows.len(), usize::from(TAB_NOTCH_PT), "tab {i}");
            assert_eq!(
                world.get::<BackgroundColor>(rows[0]).unwrap().0,
                theme::LOG_TAB_NOTCH
            );
        }
    }

    #[test]
    fn the_strip_leaves_no_gap_above_the_panel() {
        use super::super::chat_panel::{CHAT_WINDOW_GAP_PX, PANEL_BORDER};
        let mut app = App::new();
        app.world_mut()
            .commands()
            .spawn(Node::default())
            .with_children(spawn_tab_strip);
        app.update();
        let world = app.world_mut();
        let margin = world
            .query_filtered::<&Node, With<FullLogTabStrip>>()
            .single(world)
            .unwrap()
            .margin;
        assert_eq!(
            margin,
            UiRect::bottom(style::pt(-(CHAT_WINDOW_GAP_PX + PANEL_BORDER.pt())))
        );
    }

    #[test]
    fn multi_window_adds_the_window_two_tab_after_window_one() {
        for layout in [ChatLayout::Vertical, ChatLayout::SideBySide] {
            let tabs = full_log_tabs(layout);
            assert_eq!(&tabs[..3], ["Window 1", "Window 2", "Say"]);
            assert_eq!(&tabs[2..], &FULL_LOG_TABS[1..]);
            assert_eq!(next_full_log_tab(tabs.len() - 1, layout), 0);
            assert_eq!(full_log_kind(0, layout, ChatKind::Social), ChatKind::Battle);
            assert_eq!(full_log_kind(1, layout, ChatKind::Battle), ChatKind::Social);
            assert_eq!(full_log_kind(2, layout, ChatKind::Social), ChatKind::Battle);
        }
        assert_eq!(full_log_tabs(ChatLayout::Unified), FULL_LOG_TABS);

        let mut app = App::new();
        app.insert_resource(InputMode::PassiveCursor(PassiveCursorState {
            chat_expanded: true,
            full_log_tab: 1,
            ..PassiveCursorState::fresh_chat()
        }))
        .insert_resource(HudSettings {
            chat_layout: ChatLayout::SideBySide,
            ..Default::default()
        })
        .add_plugins(LogViewPlugin);
        app.world_mut()
            .commands()
            .spawn(Node::default())
            .with_children(spawn_tab_strip);
        app.update();
        app.update();
        let world = app.world_mut();
        for (cell, node, bg) in world
            .query::<(&FullLogTabCell, &Node, &BackgroundColor)>()
            .iter(world)
        {
            assert_eq!(node.display, Display::Flex, "cell {}", cell.0);
            assert_eq!(bg.0, tab_colors(cell.0 == 1).0, "cell {}", cell.0);
        }
    }

    #[test]
    fn a_window_tab_lists_its_route_and_a_channel_tab_both_windows() {
        use crate::hud::chat_log_settings::LogRoute;
        let layout = ChatLayout::SideBySide;
        let say = ChatChannel::Say;
        let tell = ChatChannel::Tell;
        let log = ChatLogSettings {
            routes: [
                LogRoute::new(|row| row.channels.contains(&ChatChannel::Say), false),
                LogRoute::new(|row| row.channels.contains(&ChatChannel::Tell), false),
            ],
            ..Default::default()
        };
        let lists = |tab, channel| full_log_accepts(&log, ChatKind::Social, tab, layout, channel);
        assert!(lists(0, say) && !lists(0, tell));
        assert!(lists(1, tell) && !lists(1, say));
        assert!(lists(2, say) && !lists(2, tell));
        assert!(lists(3, tell) && !lists(3, say));
    }

    #[test]
    fn a_channel_tab_opens_on_fifty_lines_and_grows_to_a_hundred() {
        let reach = |tab, total, arrived| tab_reach(tab, ChatLayout::Unified, total, arrived);
        assert_eq!(reach(1, 30, 0), 30);
        assert_eq!(reach(1, 260, 0), 50);
        assert_eq!(reach(1, 270, 10), 60);
        assert_eq!(reach(1, 400, 140), 100);
        assert_eq!(reach(0, 400, 140), 400, "Window 1 lists its whole history");
        assert_eq!(
            tab_reach(1, ChatLayout::SideBySide, 400, 0),
            400,
            "Window 2"
        );
        assert_eq!(tab_reach(2, ChatLayout::SideBySide, 400, 0), 50);
    }

    #[test]
    fn the_strip_shows_in_full_screen_with_the_selected_tab_marked() {
        let mut app = App::new();
        app.insert_resource(InputMode::PassiveCursor(PassiveCursorState {
            chat_expanded: true,
            full_log_tab: 2,
            ..PassiveCursorState::fresh_chat()
        }))
        .add_plugins(LogViewPlugin);
        app.world_mut()
            .commands()
            .spawn(Node::default())
            .with_children(spawn_tab_strip);
        app.update();
        app.update();
        let world = app.world_mut();
        let display = world
            .query_filtered::<&Node, With<FullLogTabStrip>>()
            .single(world)
            .unwrap()
            .display;
        assert_eq!(display, Display::Flex);
        let marked: Vec<usize> = world
            .query::<(&FullLogTabCell, &BackgroundColor)>()
            .iter(world)
            .filter(|(_, bg)| bg.0 == theme::LOG_TAB_SELECTED_FILL)
            .filter_map(|(c, _)| cell_tab(c.0, ChatLayout::Unified))
            .collect();
        assert_eq!(marked, [2]);
        let mut cells = world.query::<(&FullLogTabCell, &BackgroundColor, &Children)>();
        let cells: Vec<(usize, Color, Entity)> = cells
            .iter(world)
            .map(|(c, bg, children)| (c.0, bg.0, children[0]))
            .collect();
        assert_eq!(cells.len(), FULL_LOG_TABS_TWO_WINDOWS.len());
        for (cell, fill, label) in cells {
            let Some(i) = cell_tab(cell, ChatLayout::Unified) else {
                continue;
            };
            let text = world.get::<TextColor>(label).unwrap().0;
            assert_eq!((fill, text), tab_colors(i == 2), "tab {i}");
        }
        *world.resource_mut::<InputMode>() = InputMode::World;
        app.update();
        let world = app.world_mut();
        let display = world
            .query_filtered::<&Node, With<FullLogTabStrip>>()
            .single(world)
            .unwrap()
            .display;
        assert_eq!(display, Display::None);
    }
}
