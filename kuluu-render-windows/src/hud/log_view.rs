//! Log view modes of the chat log: the plain log, the F-selected Log Window,
//! and the full-screen log with its channel tab strip.
//!
//! [`LogViewPlugin`] owns the mode resource and the tab strip. The window
//! heights, rows and filters stay with [`ChatPanelPlugin`](super::chat_panel::ChatPanelPlugin).
//! Input keys that move between modes live in the passive cursor handler.

use bevy::prelude::*;
use kuluu_snapshot::ChatChannel;

use crate::hud::pixel_shape;
use crate::hud::style::{self, theme};
use crate::hud::typography::MenuLabelFace;
use kuluu_render_ui::input_mode::{InputMode, PassiveCursorFocus};

/// Title of the bar while the Log Window mode is active.
pub const LOG_WINDOW_TITLE: &str = "Log Window";
/// Help line of the Log Window mode, pointing at the full-screen log.
pub const LOG_WINDOW_HELP: &str = "Press the confirm button to display full-screen log window.";

/// Channel tabs of the full-screen log, in the order the reference shows them.
/// The first entry is Window 1; the key that advances the tab wraps after the
/// last. Say is the only tab whose filtering the reference showed (kuluu-next-0v2r.1).
pub const FULL_LOG_TABS: [&str; 10] = [
    "Window 1",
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
pub fn next_full_log_tab(tab: usize) -> usize {
    (tab + 1) % FULL_LOG_TABS.len()
}

/// Whether the full-screen log tab `tab` lists a line of `channel`.
///
/// The reference showed only Say lines under Say and the Yell lines under
/// Shout (docs/chat-yell-shout-tab-retrial-20261205.json). The other tabs map
/// by name: each Linkshell tab takes its own linkshell channel, and the
/// Assist tabs take the Assist E and Assist J channels. Window 1 lists all.
pub fn full_log_tab_shows(tab: usize, channel: ChatChannel) -> bool {
    match FULL_LOG_TABS.get(tab).copied() {
        Some("Say") => channel == ChatChannel::Say,
        Some("Tell") => channel == ChatChannel::Tell,
        Some("Party") => channel == ChatChannel::Party,
        Some("Linkshell") => channel == ChatChannel::Linkshell,
        Some("Linkshell 2") => channel == ChatChannel::Linkshell2,
        Some("Assist J") => channel == ChatChannel::AssistJ,
        Some("Assist E") => channel == ChatChannel::AssistE,
        Some("Unity") => channel == ChatChannel::Unity,
        Some("Shout") => matches!(channel, ChatChannel::Shout | ChatChannel::Yell),
        _ => true,
    }
}

/// The tab strip of the full-screen log.
#[derive(Component)]
pub struct FullLogTabStrip;

#[derive(Component)]
struct FullLogTabCell(usize);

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

/// Visible width of tab `i` while tab `selected` is open. The selected tab and
/// the last tab show their full width; the next tab overlaps each other one.
fn tab_width(i: usize, selected: usize) -> style::Length {
    if i == selected || i + 1 == FULL_LOG_TABS.len() {
        style::space::LOG_TAB_WIDTH
    } else {
        style::space::LOG_TAB_STEP
    }
}

fn tab_radius(i: usize, selected: usize) -> BorderRadius {
    let top_right = if tab_width(i, selected) == style::space::LOG_TAB_WIDTH {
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

/// Height that the strip takes from a full-screen log.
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
/// panel's top rule, as the reference tabs do
/// (artifacts/implement-084c-w136/fulllog_ref.png).
pub fn spawn_tab_strip(p: &mut ChildSpawnerCommands) {
    p.spawn((
        FullLogTabStrip,
        Node {
            align_self: AlignSelf::FlexStart,
            flex_shrink: 0.0,
            height: style::Length::points(STRIP_HEIGHT_PX).val(),
            // Cancels the group's gap between its windows.
            margin: UiRect::bottom(style::pt(-super::chat_panel::CHAT_WINDOW_GAP_PX)),
            flex_direction: FlexDirection::Row,
            display: Display::None,
            ..default()
        },
    ))
    .with_children(|strip| {
        for (i, label) in FULL_LOG_TABS.iter().enumerate() {
            strip
                .spawn((
                    FullLogTabCell(i),
                    Node {
                        flex_shrink: 0.0,
                        width: tab_width(i, 0).val(),
                        align_items: AlignItems::Center,
                        padding: UiRect::left(style::space::LOG_TAB_INSET.val()),
                        border_radius: tab_radius(i, 0),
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
                let width = tab_width(*i, selected).val();
                if cell_node.width != width {
                    cell_node.width = width;
                    cell_node.border_radius = tab_radius(*i, selected);
                }
                let (fill, label) = tab_colors(*i == selected);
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
            tab = next_full_log_tab(tab);
            assert_eq!(tab, expected);
        }
        let mut tab = 0;
        for _ in 0..FULL_LOG_TABS.len() {
            tab = next_full_log_tab(tab);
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
        assert_eq!(cells.len(), FULL_LOG_TABS.len());
        for (i, node, children) in cells {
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
            UiRect::bottom(style::pt(-super::super::chat_panel::CHAT_WINDOW_GAP_PX))
        );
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
            .map(|(c, _)| c.0)
            .collect();
        assert_eq!(marked, [2]);
        let mut cells = world.query::<(&FullLogTabCell, &BackgroundColor, &Children)>();
        let cells: Vec<(usize, Color, Entity)> = cells
            .iter(world)
            .map(|(c, bg, children)| (c.0, bg.0, children[0]))
            .collect();
        assert_eq!(cells.len(), FULL_LOG_TABS.len());
        for (i, fill, label) in cells {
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
