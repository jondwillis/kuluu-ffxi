//! Log view modes of the chat log: the plain log, the F-selected Log Window,
//! and the full-screen log with its channel tab strip.
//!
//! [`LogViewPlugin`] owns the mode resource and the tab strip. The window
//! heights, rows and filters stay with [`ChatPanelPlugin`](super::chat_panel::ChatPanelPlugin).
//! Input keys that move between modes live in the passive cursor handler.

use bevy::prelude::*;
use kuluu_snapshot::ChatChannel;

use crate::hud::style::{self, theme};
use crate::input_mode::{InputMode, PassiveCursorFocus};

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
/// The reference showed only Say lines under Say. The other tabs map by name:
/// each Linkshell tab takes its own linkshell channel, and the Assist tabs
/// take the Assist E and Assist J channels. Window 1 lists all.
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
        Some("Shout") => channel == ChatChannel::Shout,
        _ => true,
    }
}

/// The tab strip of the full-screen log.
#[derive(Component)]
pub struct FullLogTabStrip;

#[derive(Component)]
struct FullLogTabCell(usize);

const STRIP_HEIGHT_PX: f32 = 12.0;

/// Height that the strip takes from a full-screen log.
pub const FULL_LOG_STRIP_PX: f32 = STRIP_HEIGHT_PX;

/// Owns [`LogViewMode`] and the full-screen log's tab strip.
pub struct LogViewPlugin;

impl Plugin for LogViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LogViewMode>().add_systems(
            Update,
            (sync_log_view_mode, update_tab_strip, hide_compass_and_clock).chain(),
        );
    }
}

fn sync_log_view_mode(mode: Res<InputMode>, mut view: ResMut<LogViewMode>) {
    view.set_if_neq(LogViewMode::of(&mode));
}

/// Spawns the tab strip as the first child of the log window group, so it sits
/// above the full-screen panel at the left instead of inside it.
pub fn spawn_tab_strip(p: &mut ChildSpawnerCommands) {
    p.spawn((
        FullLogTabStrip,
        Node {
            align_self: AlignSelf::FlexStart,
            flex_shrink: 0.0,
            height: style::Length::points(STRIP_HEIGHT_PX).val(),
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
                        align_items: AlignItems::Center,
                        padding: UiRect::horizontal(style::Length::points(2.0).val()),
                        ..default()
                    },
                    BackgroundColor(theme::FRAME_BG),
                ))
                .with_child((
                    Text::new(*label),
                    TextLayout {
                        linebreak: bevy::text::LineBreak::NoWrap,
                        ..default()
                    },
                    style::text_font(style::text_size::SMALL),
                    TextColor(theme::TEXT),
                ));
        }
    });
}

/// The reference draws neither the compass nor the clock over the full-screen
/// log, so both hide while it is open.
fn hide_compass_and_clock(
    view: Res<LogViewMode>,
    arrival: Option<Res<crate::zone_arrival::ZoneArrivalState>>,
    mut panels: Query<
        (&mut Visibility, Has<crate::hud::compass::CompassPanel>),
        Or<(
            With<crate::hud::compass::CompassPanel>,
            With<crate::hud::vana_clock::VanaClockPanel>,
        )>,
    >,
) {
    // The compass also stays hidden under the zone streaming banner; the clock line stays.
    let streaming = arrival.is_some_and(|state| state.is_streaming());
    let full = *view == LogViewMode::FullScreen;
    for (mut visibility, is_compass) in &mut panels {
        let want = if full || (streaming && is_compass) {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        visibility.set_if_neq(want);
    }
}

/// Shows the strip while the full-screen log is open and highlights the
/// selected tab.
fn update_tab_strip(
    mode: Res<InputMode>,
    view: Res<LogViewMode>,
    mut strips: Query<(&mut Node, &Children), With<FullLogTabStrip>>,
    mut cells: Query<(&FullLogTabCell, &mut BackgroundColor)>,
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
            if let Ok((FullLogTabCell(i), mut bg)) = cells.get_mut(cell) {
                let want = if *i == selected {
                    theme::CURSOR.with_alpha(0.35)
                } else {
                    theme::FRAME_BG
                };
                if bg.0 != want {
                    bg.0 = want;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_mode::PassiveCursorState;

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
        let compass = app
            .world_mut()
            .spawn((crate::hud::compass::CompassPanel, Visibility::Inherited))
            .id();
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
            .filter(|(_, bg)| bg.0 != theme::FRAME_BG)
            .map(|(c, _)| c.0)
            .collect();
        assert_eq!(marked, [2]);
        assert_eq!(world.get::<Visibility>(compass), Some(&Visibility::Hidden));
        *world.resource_mut::<InputMode>() = InputMode::World;
        app.update();
        let world = app.world_mut();
        let display = world
            .query_filtered::<&Node, With<FullLogTabStrip>>()
            .single(world)
            .unwrap()
            .display;
        assert_eq!(display, Display::None);
        assert_eq!(
            world.get::<Visibility>(compass),
            Some(&Visibility::Inherited)
        );
    }
}
