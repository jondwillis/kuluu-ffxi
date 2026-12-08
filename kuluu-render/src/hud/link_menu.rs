//! The Link character menu (reference `charlnk`) that Enter opens on a
//! player's line in the full-screen log. It lists the nine observed rows
//! under the speaker name and shows the help line of the row under the
//! cursor. The keys live in the passive cursor handler; this module owns the
//! row data, the speaker lookup, the window and the Target action.
//! The observation is in docs/two-client-social-paired-observations-20261201-w8.json.

use bevy::prelude::*;
use kuluu_snapshot::{ChatChannel, ChatLine};

use crate::graphics_settings::{ChatLayout, GraphicsSettings};
use crate::hud::chat_log_settings::ChatLogSettings;
use crate::hud::chat_panel::{ActiveChatTab, ChatKind};
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::style::{self, space, text_size, theme};
use crate::input_mode::{InputMode, LinkAction, PassiveCursorState};
use crate::scene::Target;
use crate::snapshot::{rendered_chat, SceneState};

/// Title bar text of the menu.
pub const LINK_TITLE: &str = "Link";

/// One row of the Link menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkRow {
    pub label: &'static str,
    pub help: &'static str,
    /// Drawn dimmed on a character without mentor rank. The cursor still
    /// reaches the row.
    pub dimmed: bool,
}

/// The rows in reference order.
pub const LINK_ROWS: [LinkRow; 9] = [
    LinkRow {
        label: "Tell",
        help: "Chat with selected character privately using \"Tell.\"",
        dimmed: false,
    },
    LinkRow {
        label: "Request",
        help: "Express desire to join another's party.",
        dimmed: false,
    },
    LinkRow {
        label: "Cancel Request",
        help: "Cancel request to join another's party.",
        dimmed: false,
    },
    LinkRow {
        label: "Copy to Clipboard",
        help: "Copy selected line to the clipboard.",
        dimmed: false,
    },
    LinkRow {
        label: "Search",
        help: "Search for a designated player.",
        dimmed: false,
    },
    LinkRow {
        label: "Target",
        help: "Target a designated player. The command will fail if they are out of range.",
        dimmed: false,
    },
    LinkRow {
        label: "Warn Player",
        help: "Issue a warning to target player.",
        dimmed: true,
    },
    LinkRow {
        label: "Thumbs Up",
        help: "Give a thumbs up to target player.",
        dimmed: true,
    },
    LinkRow {
        label: "Mute Player",
        help: "Prohibit target player from chatting on Assist channels.",
        dimmed: true,
    },
];

/// Row index of Tell.
pub const ROW_TELL: usize = 0;
/// Row index of Target.
pub const ROW_TARGET: usize = 5;

/// The row under the cursor while the Link menu is open.
pub fn open_row(mode: &InputMode) -> Option<usize> {
    match mode {
        InputMode::PassiveCursor(s) if s.chat_expanded => {
            s.link_menu.map(|cursor| cursor.min(LINK_ROWS.len() - 1))
        }
        _ => None,
    }
}

/// Whether a line comes from a player who can be the subject of the menu.
fn is_player_line(line: &ChatLine) -> bool {
    !line.sender.is_empty()
        && matches!(
            line.channel,
            ChatChannel::Say
                | ChatChannel::Shout
                | ChatChannel::Yell
                | ChatChannel::Tell
                | ChatChannel::Party
                | ChatChannel::Linkshell
                | ChatChannel::Linkshell2
                | ChatChannel::Unity
        )
}

/// The speaker of the line under the full-screen log's line cursor.
/// `lines` run oldest first and hold the lines the log tab lists; `cursor`
/// counts back from the newest.
pub fn speaker_at<'a>(lines: &[&'a ChatLine], cursor: usize) -> Option<&'a str> {
    let line = lines.iter().rev().nth(cursor)?;
    is_player_line(line).then_some(line.sender.as_str())
}

/// The lines the full-screen log lists under tab `tab`, oldest first. The log
/// view and the cursor count the same lines.
pub fn full_log_lines<'a>(
    state: &'a SceneState,
    log: &ChatLogSettings,
    kind: ChatKind,
    layout: ChatLayout,
    debug_chat: bool,
    tab: usize,
) -> Vec<&'a ChatLine> {
    rendered_chat(state)
        .into_iter()
        .filter(|l| {
            log.panel_accepts(kind, l.channel, layout)
                && super::log_view::full_log_tab_shows(tab, l.channel)
                && crate::snapshot::chat_line_visible(l.channel, debug_chat)
        })
        .collect()
}

/// The speaker for the menu state `s`, if its cursor line has one.
pub fn speaker_for(
    s: &PassiveCursorState,
    state: &SceneState,
    log: &ChatLogSettings,
    kind: ChatKind,
    layout: ChatLayout,
    debug_chat: bool,
) -> Option<String> {
    let lines = full_log_lines(state, log, kind, layout, debug_chat, s.full_log_tab);
    speaker_at(&lines, s.full_log_cursor).map(str::to_owned)
}

#[derive(Component)]
struct LinkPanel;
#[derive(Component)]
struct LinkSpeaker;
#[derive(Component)]
struct LinkList;

/// Draws the Link menu and carries out the Target row. Omitting it leaves
/// the menu invisible and the Target row without effect.
pub struct LinkMenuPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl LinkMenuPlugin {
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for LinkMenuPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<menu_list::MenuListPlugin>() {
            app.add_plugins(menu_list::MenuListPlugin);
        }
        app.add_systems(self.spawn_schedule, spawn_link_panel)
            .add_systems(
                Update,
                (
                    update_link_panel.before(menu_list::MenuListSet),
                    run_link_action,
                ),
            );
    }
}

/// The speaker name stands above a column of pill buttons at the right of the
/// frame, as in the reference frame r3-linemenu.
fn spawn_link_panel(mut commands: Commands) {
    let (list, mut body, fill, border) = menu_list::frame();
    body.width = Val::Percent(100.0);
    commands
        .spawn((
            crate::components::InGameEntity,
            LinkPanel,
            Node {
                position_type: PositionType::Absolute,
                top: space::BELOW_TOP_ROW.val(),
                right: space::MARGIN.val(),
                width: space::PANEL_WIDTH.val(),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..default()
            },
            GlobalZIndex(style::WINDOW_Z + 1),
        ))
        .with_children(|p| {
            p.spawn((
                LinkSpeaker,
                Text::new(""),
                style::text_font(text_size::BODY.pt()),
                style::text_outline(),
                TextColor(theme::TEXT),
            ));
            p.spawn((LinkList, list, body, fill, border))
                .with_children(|list| {
                    menu_list::spawn_slots(list, LINK_ROWS.len(), |_, _| {});
                });
        });
}

fn update_link_panel(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    (log, active, graphics): (
        Res<ChatLogSettings>,
        Res<ActiveChatTab>,
        Res<GraphicsSettings>,
    ),
    mut panel: Query<&mut Node, (With<LinkPanel>, Without<LinkList>)>,
    mut speaker: Query<&mut Text, With<LinkSpeaker>>,
    mut lists: Query<(&mut MenuList, &mut Node), (With<LinkList>, Without<LinkPanel>)>,
) {
    let open = match &*mode {
        InputMode::PassiveCursor(s) if s.chat_expanded => s
            .link_menu
            .map(|cursor| (cursor.min(LINK_ROWS.len() - 1), *s)),
        _ => None,
    };
    if let Ok(mut node) = panel.single_mut() {
        let want = if open.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }
    let want = open.map(|(cursor, _)| MenuList {
        question: None,
        rows: LINK_ROWS
            .iter()
            .map(|row| MenuListRow {
                enabled: !row.dimmed,
                ..MenuListRow::pill(row.label)
            })
            .collect(),
        cursor: Some(cursor),
        focused: true,
    });
    for (mut list, mut node) in &mut lists {
        menu_list::present(&mut node, &mut list, want.clone());
    }
    let Some((_, s)) = open else {
        return;
    };
    let name = speaker_for(
        &s,
        &state,
        &log,
        active.0,
        graphics.chat_layout,
        graphics.debug_chat,
    )
    .unwrap_or_default();
    if let Ok(mut text) = speaker.single_mut() {
        if text.0 != name {
            text.0 = name;
        }
    }
}

/// Carries out the Target row: targets the nearest player of the speaker's
/// name. The menu stays open, as in the reference.
fn run_link_action(
    mut mode: ResMut<InputMode>,
    state: Res<SceneState>,
    log: Res<ChatLogSettings>,
    active: Res<ActiveChatTab>,
    graphics: Res<GraphicsSettings>,
    mut target: ResMut<Target>,
) {
    let InputMode::PassiveCursor(s) = &*mode else {
        return;
    };
    if s.link_action != Some(LinkAction::Target) {
        return;
    }
    let name = speaker_for(
        s,
        &state,
        &log,
        active.0,
        graphics.chat_layout,
        graphics.debug_chat,
    );
    if let InputMode::PassiveCursor(s) = &mut *mode {
        s.link_action = None;
    }
    let Some(name) = name else {
        return;
    };
    let me = state.snapshot.self_pos.pos;
    let dist = |p: kuluu_snapshot::Vec3| {
        let (dx, dy, dz) = (p.x - me.x, p.y - me.y, p.z - me.z);
        dx * dx + dy * dy + dz * dz
    };
    let found = state
        .snapshot
        .entities
        .iter()
        .filter(|e| {
            e.kind == kuluu_snapshot::EntityKind::Pc
                && e.name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(&name))
        })
        .min_by(|a, b| dist(a.pos).total_cmp(&dist(b.pos)));
    if let Some(e) = found {
        target.id = Some(e.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(channel: ChatChannel, sender: &str) -> ChatLine {
        ChatLine {
            channel,
            sender: sender.into(),
            text: "hi".into(),
            ..Default::default()
        }
    }

    #[test]
    fn rows_follow_the_reference_order_with_the_last_three_dimmed() {
        let labels: Vec<_> = LINK_ROWS.iter().map(|r| r.label).collect();
        assert_eq!(
            labels,
            [
                "Tell",
                "Request",
                "Cancel Request",
                "Copy to Clipboard",
                "Search",
                "Target",
                "Warn Player",
                "Thumbs Up",
                "Mute Player"
            ]
        );
        let dimmed: Vec<_> = LINK_ROWS.iter().map(|r| r.dimmed).collect();
        assert_eq!(
            dimmed,
            [false, false, false, false, false, false, true, true, true]
        );
        assert_eq!(LINK_ROWS[ROW_TARGET].label, "Target");
    }

    #[test]
    fn the_cursor_line_names_the_speaker_only_for_player_lines() {
        let a = line(ChatChannel::Say, "Alpha");
        let sys = line(ChatChannel::System, "");
        let b = line(ChatChannel::Tell, "Beta");
        let lines = [&a, &sys, &b];
        assert_eq!(speaker_at(&lines, 0), Some("Beta"));
        assert_eq!(speaker_at(&lines, 1), None);
        assert_eq!(speaker_at(&lines, 2), Some("Alpha"));
        assert_eq!(speaker_at(&lines, 3), None);
    }
}
