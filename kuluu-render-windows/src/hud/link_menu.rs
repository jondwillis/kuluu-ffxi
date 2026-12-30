//! The Link character menu (reference `charlnk`) that Enter opens on a
//! player's line in the full-screen log. It lists the nine observed rows
//! under the speaker name and shows the help line of the row under the
//! cursor. The keys live in the passive cursor handler; this module owns the
//! row data, the speaker lookup, the window and the Target action. The Warn,
//! Thumbs Up and Mute rows belong to the Assist moderation owner.
//! The observation is in docs/two-client-social-paired-observations-20261201-w8.json.

use bevy::prelude::*;
use ffxi_proto::assist_channel::{has_rank_icon, speaker_name, AssistModeration};
use kuluu_snapshot::{ChatChannel, ChatLine};

use crate::hud::chat_log_settings::ChatLogSettings;
use crate::hud::chat_panel::{ActiveChatTab, ChatKind};
use crate::hud::log_view;
use crate::hud::menu_list::{self, MenuList, MenuListRow};
use crate::hud::style::{self, space, text_size, theme};
use crate::hud::yes_no_prompt::YesNoPrompt;
use kuluu_render_core::hud_settings::{ChatLayout, HudSettings};
use kuluu_render_core::snapshot::{rendered_chat, SceneState};
use kuluu_render_core::target_request::{TargetAssign, TargetAssignSet, TargetAssigner};
use kuluu_render_ui::input_mode::{InputMode, LinkAction, LinkLine, PassiveCursorState};

/// Title bar text of the menu.
pub const LINK_TITLE: &str = "Link";

/// One row of the Link menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkRow {
    pub label: &'static str,
    /// The row's entry of the menu help table
    /// (`ffxi_dat::menu_text::MENU_HELP_FILE_ID`).
    pub help_id: u16,
    /// The line for an install without that table.
    pub help: &'static str,
    /// Drawn dimmed on a character without mentor rank. The cursor still
    /// reaches the row.
    pub dimmed: bool,
}

/// The rows in reference order.
pub const LINK_ROWS: [LinkRow; 9] = [
    LinkRow {
        label: "Tell",
        help_id: 18,
        help: "Chat with selected character privately using \"Tell.\"",
        dimmed: false,
    },
    LinkRow {
        label: "Request",
        help_id: 954,
        help: "Express desire to join another's party.",
        dimmed: false,
    },
    LinkRow {
        label: "Cancel Request",
        help_id: 955,
        help: "Cancel request to join another's party.",
        dimmed: false,
    },
    LinkRow {
        label: "Copy to Clipboard",
        help_id: 1091,
        help: "Copy selected line to the clipboard.",
        dimmed: false,
    },
    LinkRow {
        label: "Search",
        help_id: 908,
        help: "Search for a designated player.",
        dimmed: false,
    },
    LinkRow {
        label: "Target",
        help_id: 909,
        help: "Target a designated player. The command will fail if they are out of range.",
        dimmed: false,
    },
    LinkRow {
        label: "Warn Player",
        help_id: 1043,
        help: "Issue a warning to target player.",
        dimmed: true,
    },
    LinkRow {
        label: "Thumbs Up",
        help_id: 1051,
        help: "Give a thumbs up to target player.",
        dimmed: true,
    },
    LinkRow {
        label: "Mute Player",
        help_id: 1044,
        help: "Prohibit target player from chatting on Assist channels.",
        dimmed: true,
    },
];

/// Row index of Tell.
pub const ROW_TELL: usize = 0;
/// Row index of Request.
pub const ROW_REQUEST: usize = 1;
/// Row index of Cancel Request.
pub const ROW_CANCEL_REQUEST: usize = 2;
/// Row index of Search.
pub const ROW_SEARCH: usize = 4;
/// Row index of Target.
pub const ROW_TARGET: usize = 5;
/// Row index of Warn Player.
pub const ROW_WARN: usize = 6;
/// Row index of Thumbs Up.
pub const ROW_THUMBS_UP: usize = 7;
/// Row index of Mute Player.
pub const ROW_MUTE: usize = 8;

/// Which of the moderation rows are enabled, from [`ROW_WARN`]. Their owner
/// writes it; without one they stay dimmed.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LinkRowGates(pub [bool; 3]);

/// The system line of the Request row. The reference prints it for a solo
/// target and sends no packet. A party leader as target is unobserved.
pub const REQUEST_REFUSED: &str = "You were unable to make a request to join.";
/// Chat-log mode of [`REQUEST_REFUSED`].
pub const REQUEST_REFUSED_LOG_MODE: u8 = 123;

/// Cancel Request on the speaker `target_id`. The map session owner sends
/// c2s 0x11C for it; the menu stays open.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkCancelRequest {
    pub target_id: u32,
}

/// Search on the speaker's name. The player search owner runs the query.
/// The Link menu and the full log are already closed.
#[derive(Message, Debug, Clone, PartialEq, Eq)]
pub struct LinkSearchRequest {
    pub name: String,
}

/// The row under the cursor while the Link menu is open.
pub fn open_row(mode: &InputMode) -> Option<usize> {
    match mode.passive_cursor() {
        Some(s) if s.chat_expanded => s.link_menu.map(|cursor| cursor.min(LINK_ROWS.len() - 1)),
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
                | ChatChannel::AssistJ
                | ChatChannel::AssistE
        )
}

/// The speaker of the line under the full-screen log's line cursor.
/// `lines` run oldest first and hold the lines the log tab lists; `cursor`
/// counts back from the newest.
pub fn speaker_at<'a>(lines: &[&'a ChatLine], cursor: usize) -> Option<&'a str> {
    let line = lines.iter().rev().nth(cursor)?;
    is_player_line(line).then(|| speaker_name(&line.sender))
}

/// The facts of that line for the moderation rows. `own_name` tells the
/// player's own echo from a received line.
pub fn line_facts_at(lines: &[&ChatLine], cursor: usize, own_name: Option<&str>) -> LinkLine {
    let Some(line) = lines.iter().rev().nth(cursor) else {
        return LinkLine::default();
    };
    LinkLine {
        assist_received: matches!(line.channel, ChatChannel::AssistJ | ChatChannel::AssistE)
            && own_name != Some(speaker_name(&line.sender)),
        ranked: has_rank_icon(&line.sender),
    }
}

/// The lines the full-screen log lists under the open tab of `s`, oldest first. The log
/// view, its scroll bar, the wheel and the cursor count the same lines.
pub fn full_log_lines<'a>(
    state: &'a SceneState,
    log: &ChatLogSettings,
    kind: ChatKind,
    layout: ChatLayout,
    debug_chat: bool,
    s: &PassiveCursorState,
) -> Vec<&'a ChatLine> {
    let tab = s.full_log_tab;
    let lists = |l: &&ChatLine| {
        log_view::full_log_accepts(log, kind, tab, layout, l.channel)
            && kuluu_render_core::snapshot::chat_line_visible(l.channel, debug_chat)
    };
    let mut lines = rendered_chat(state);
    lines.retain(lists);
    let arrived = state
        .lines_since(s.full_log_tab_opened)
        .filter(lists)
        .count();
    let reach = log_view::tab_reach(tab, layout, lines.len(), arrived);
    lines.drain(..lines.len() - reach);
    lines
}

/// The speaker for the menu state `s`: the one the open menu took from its
/// line, else the speaker of the line under the cursor. The reference keeps
/// the menu's speaker when lines arrive and move the line cursor.
pub fn speaker_for(
    s: &PassiveCursorState,
    state: &SceneState,
    log: &ChatLogSettings,
    kind: ChatKind,
    layout: ChatLayout,
    debug_chat: bool,
) -> Option<String> {
    if let Some(name) = s.link_speaker.filter(|_| s.link_menu.is_some()) {
        return Some(name.as_str().to_owned());
    }
    let lines = full_log_lines(state, log, kind, layout, debug_chat, s);
    speaker_at(&lines, s.full_log_cursor).map(str::to_owned)
}

/// [`line_facts_at`] for the line under the full-screen log's cursor.
pub fn line_facts_for(
    s: &PassiveCursorState,
    state: &SceneState,
    log: &ChatLogSettings,
    kind: ChatKind,
    layout: ChatLayout,
    debug_chat: bool,
) -> LinkLine {
    let lines = full_log_lines(state, log, kind, layout, debug_chat, s);
    line_facts_at(
        &lines,
        s.full_log_cursor,
        state.snapshot.char_name.as_deref(),
    )
}

/// The Link menu row the cursor last stood on. The reference reopens the
/// menu on it, also after the full log closed.
#[derive(Resource, Debug, Default)]
pub struct LinkRowMemory(usize);

/// Keeps the last row. While the menu is open the row is noted; when it is
/// shut the passive state starts from the remembered row.
fn keep_link_row(mut mode: ResMut<InputMode>, mut memory: ResMut<LinkRowMemory>) {
    let InputMode::PassiveCursor(s) = &*mode else {
        return;
    };
    match s.link_menu.filter(|_| s.chat_expanded) {
        Some(row) => {
            if memory.0 != row {
                memory.0 = row;
            }
        }
        None => {
            if s.link_row != memory.0 {
                if let InputMode::PassiveCursor(s) = &mut *mode {
                    s.link_row = memory.0;
                }
            }
        }
    }
}

const WARN_QUESTION: &str = "Issue a warning?";
const THUMBS_UP_QUESTION: &str = "Give a thumbs up?";
const MUTE_QUESTION: &str = "Add to the Mute list?";
const UNMUTE_QUESTION: &str = "Remove from the Mute list?";

/// The question a moderation request asks before it is sent.
pub fn question(action: AssistModeration) -> &'static str {
    match action {
        AssistModeration::Warn => WARN_QUESTION,
        AssistModeration::ThumbsUp => THUMBS_UP_QUESTION,
        AssistModeration::Mute => MUTE_QUESTION,
        AssistModeration::Unmute => UNMUTE_QUESTION,
    }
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
        app.add_message::<LinkCancelRequest>()
            .add_message::<LinkSearchRequest>()
            .init_resource::<LinkRowMemory>()
            .init_resource::<LinkRowGates>()
            .add_systems(PreUpdate, keep_link_row)
            .add_systems(self.spawn_schedule, spawn_link_panel)
            .add_systems(
                Update,
                (
                    update_link_panel.before(menu_list::MenuListSet),
                    update_link_confirm.before(menu_list::MenuListSet),
                    run_link_action.before(TargetAssignSet),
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
            kuluu_render_core::components::InGameEntity,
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

/// Shows the moderation question in the shared prompt while the confirm is
/// open, and clears only a question of this menu.
fn update_link_confirm(mode: Res<InputMode>, prompt: Option<ResMut<YesNoPrompt>>) {
    let Some(mut prompt) = prompt else {
        return;
    };
    let want = mode
        .passive_cursor()
        .filter(|s| s.chat_expanded && s.link_menu.is_some())
        .and_then(|s| s.link_confirm)
        .map(|confirm| {
            (
                question(confirm.action).to_owned(),
                usize::from(!confirm.yes),
            )
        });
    let owned = prompt
        .0
        .as_ref()
        .is_some_and(|(text, _)| is_link_question(text));
    if (want.is_some() || owned) && prompt.0 != want {
        prompt.0 = want;
    }
}

fn is_link_question(text: &str) -> bool {
    [WARN_QUESTION, THUMBS_UP_QUESTION, MUTE_QUESTION].contains(&text)
}

fn update_link_panel(
    mode: Res<InputMode>,
    state: Res<SceneState>,
    (log, active, hud): (Res<ChatLogSettings>, Res<ActiveChatTab>, Res<HudSettings>),
    gates: Res<LinkRowGates>,
    mut panel: Query<&mut Node, (With<LinkPanel>, Without<LinkList>)>,
    mut speaker: Query<&mut Text, With<LinkSpeaker>>,
    mut lists: Query<(&mut MenuList, &mut Node), (With<LinkList>, Without<LinkPanel>)>,
) {
    let open = match mode.passive_cursor() {
        Some(s) if s.chat_expanded => s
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
            .enumerate()
            .map(|(index, row)| MenuListRow {
                enabled: !row.dimmed
                    || index
                        .checked_sub(ROW_WARN)
                        .and_then(|i| gates.0.get(i))
                        .copied()
                        .unwrap_or(false),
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
    let name = speaker_for(&s, &state, &log, active.0, hud.chat_layout, hud.debug_chat)
        .unwrap_or_default();
    if let Ok(mut text) = speaker.single_mut() {
        if text.0 != name {
            text.0 = name;
        }
    }
}

/// Carries out the rows that need resources the key handler lacks. Target
/// targets the nearest player of the speaker's name, Request prints the
/// refusal line, Cancel Request asks for the packet and Search closes the
/// menu and the log. Only Search closes the menu; the others leave it open,
/// as the reference does.
fn run_link_action(
    mut mode: ResMut<InputMode>,
    mut state: ResMut<SceneState>,
    log: Res<ChatLogSettings>,
    active: Res<ActiveChatTab>,
    hud: Res<HudSettings>,
    mut assigner: TargetAssigner,
    mut cancels: MessageWriter<LinkCancelRequest>,
    mut searches: MessageWriter<LinkSearchRequest>,
) {
    let InputMode::PassiveCursor(s) = &*mode else {
        return;
    };
    let Some(action) = s.link_action else {
        return;
    };
    // The moderation rows have their own owner.
    if matches!(
        action,
        LinkAction::Moderate(_) | LinkAction::SendModeration(_)
    ) {
        return;
    }
    let name = speaker_for(s, &state, &log, active.0, hud.chat_layout, hud.debug_chat);
    if let InputMode::PassiveCursor(s) = &mut *mode {
        s.link_action = None;
    }
    match action {
        LinkAction::Request => {
            state.push_local_toast(ChatLine {
                channel: ChatChannel::GameMessage {
                    log_mode: Some(REQUEST_REFUSED_LOG_MODE),
                },
                ..kuluu_render_core::snapshot::system_chat_line(REQUEST_REFUSED.into())
            });
        }
        LinkAction::Target => {
            if let Some(id) = name.and_then(|n| nearest_player(&state, &n)) {
                assigner.assign(TargetAssign::silent(Some(id)));
            }
        }
        LinkAction::CancelRequest => {
            if let Some(id) = name.and_then(|n| nearest_player(&state, &n)) {
                cancels.write(LinkCancelRequest { target_id: id });
            }
        }
        LinkAction::Search => {
            let Some(name) = name else {
                return;
            };
            *mode = InputMode::World;
            searches.write(LinkSearchRequest { name });
        }
        LinkAction::Moderate(_) | LinkAction::SendModeration(_) => {}
    }
}

/// The id of the loaded player called `name` nearest to the character.
fn nearest_player(state: &SceneState, name: &str) -> Option<u32> {
    let me = state.snapshot.self_pos.pos;
    let dist = |p: kuluu_snapshot::Vec3| {
        let (dx, dy, dz) = (p.x - me.x, p.y - me.y, p.z - me.z);
        dx * dx + dy * dy + dz * dz
    };
    state
        .snapshot
        .entities
        .iter()
        .filter(|e| {
            e.kind == kuluu_snapshot::EntityKind::Pc
                && e.name
                    .as_deref()
                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .min_by(|a, b| dist(a.pos).total_cmp(&dist(b.pos)))
        .map(|e| e.id)
}

#[cfg(test)]
mod tests {
    use kuluu_render_core::target_request::TargetAssignQueue;

    use super::*;

    fn line(channel: ChatChannel, sender: &str) -> ChatLine {
        ChatLine {
            channel,
            sender: sender.into(),
            text: "hi".into(),
            ..Default::default()
        }
    }

    /// The reference with 130 Say lines and more in its log: the Say tab opens on 50
    /// (docs/full-log-channel-tab-reach-implement-2d89-20261229.json).
    #[test]
    fn a_channel_tab_lists_the_newest_fifty_lines_and_those_that_arrive() {
        let mut state = SceneState::default();
        for _ in 0..130 {
            state.snapshot.chat.push(line(ChatChannel::Say, "Zed"));
            state.snapshot.chat.push(line(ChatChannel::Tell, "Zed"));
        }
        let mut open = PassiveCursorState {
            chat_expanded: true,
            full_log_tab: 1,
            full_log_tab_opened: state.chat_arrivals(),
            ..PassiveCursorState::fresh_chat()
        };
        let count = |state: &SceneState, open: &PassiveCursorState| {
            let log = ChatLogSettings::default();
            full_log_lines(
                state,
                &log,
                ChatKind::Social,
                ChatLayout::Unified,
                false,
                open,
            )
            .len()
        };
        assert_eq!(count(&state, &open), 50);
        for _ in 0..3 {
            state.snapshot.chat.push(line(ChatChannel::Say, "New"));
        }
        assert_eq!(count(&state, &open), 53);
        open.full_log_tab = 0;
        assert_eq!(
            count(&state, &open),
            263,
            "Window 1 lists its whole history"
        );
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

    /// An app holding one Say line from Surveynat, the menu open on its
    /// line, and Surveynat loaded as entity 10.
    fn menu_app(action: LinkAction) -> App {
        let mut scene = SceneState::default();
        scene.snapshot.chat = vec![ChatLine {
            sender: "Surveynat".into(),
            ..line(ChatChannel::Say, "Surveynat")
        }]
        .into();
        scene.snapshot.entities.push(kuluu_snapshot::Entity {
            id: 10,
            act_index: 0,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: Some("Surveynat".into()),
            pos: kuluu_snapshot::Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        });
        let mut app = App::new();
        app.add_message::<LinkCancelRequest>()
            .add_message::<LinkSearchRequest>()
            .insert_resource(scene)
            .init_resource::<ChatLogSettings>()
            .init_resource::<HudSettings>()
            .init_resource::<TargetAssignQueue>()
            .insert_resource(ActiveChatTab(ChatKind::Social))
            .insert_resource(InputMode::PassiveCursor(PassiveCursorState {
                chat_expanded: true,
                link_menu: Some(0),
                link_action: Some(action),
                ..PassiveCursorState::fresh_chat()
            }))
            .add_systems(Update, run_link_action);
        app
    }

    #[test]
    fn request_prints_the_refusal_line_and_keeps_the_menu() {
        let mut app = menu_app(LinkAction::Request);
        app.update();
        let scene = app.world().resource::<SceneState>();
        let line = scene.local_toasts.last().expect("a line");
        assert_eq!(line.text, "You were unable to make a request to join.");
        assert_eq!(
            line.channel,
            ChatChannel::GameMessage {
                log_mode: Some(123)
            }
        );
        let InputMode::PassiveCursor(s) = app.world().resource::<InputMode>() else {
            panic!("the menu closed");
        };
        assert_eq!(s.link_menu, Some(0));
        assert_eq!(s.link_action, None);
    }

    #[test]
    fn cancel_request_names_the_speaker_id_and_keeps_the_menu() {
        let mut app = menu_app(LinkAction::CancelRequest);
        app.update();
        let cancels = app.world().resource::<Messages<LinkCancelRequest>>();
        let sent: Vec<_> = cancels.iter_current_update_messages().collect();
        assert_eq!(sent, [&LinkCancelRequest { target_id: 10 }]);
        assert!(app.world().resource::<SceneState>().local_toasts.is_empty());
        assert!(open_row(app.world().resource::<InputMode>()).is_some());
    }

    #[test]
    fn cancel_request_for_an_unloaded_speaker_sends_nothing() {
        let mut app = menu_app(LinkAction::CancelRequest);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .clear();
        app.update();
        let cancels = app.world().resource::<Messages<LinkCancelRequest>>();
        assert_eq!(cancels.iter_current_update_messages().count(), 0);
    }

    #[test]
    fn search_closes_the_menu_and_the_log_and_asks_for_the_search() {
        let mut app = menu_app(LinkAction::Search);
        app.update();
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        let searches = app.world().resource::<Messages<LinkSearchRequest>>();
        let sent: Vec<_> = searches.iter_current_update_messages().collect();
        assert_eq!(sent[0].name, "Surveynat");
    }

    #[test]
    fn target_selects_the_loaded_speaker_and_nothing_when_unloaded() {
        let mut app = menu_app(LinkAction::Target);
        app.update();
        assert_eq!(
            app.world().resource::<TargetAssignQueue>().0,
            [TargetAssign::silent(Some(10))]
        );
        let mut app = menu_app(LinkAction::Target);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .clear();
        app.update();
        assert!(app.world().resource::<TargetAssignQueue>().0.is_empty());

        let mut app = menu_app(LinkAction::Target);
        app.world_mut().remove_resource::<TargetAssignQueue>();
        app.update();
        assert!(open_row(app.world().resource::<InputMode>()).is_some());
    }

    fn arrive(app: &mut App, sender: &str, text: &str) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .chat
            .push(ChatLine {
                text: text.into(),
                ..line(ChatChannel::Say, sender)
            });
    }

    fn anchor_app() -> App {
        let mut app = menu_app(LinkAction::Target);
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = Default::default();
        arrive(&mut app, "Surveynat", "first");
        arrive(&mut app, "Other", "second");
        arrive(&mut app, "Other", "third");
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::PassiveCursor(PassiveCursorState {
                chat_expanded: true,
                link_menu: Some(0),
                full_log_cursor: 2,
                link_speaker: kuluu_render_ui::input_mode::SpeakerName::new("Surveynat"),
                ..PassiveCursorState::fresh_chat()
            });
        app.init_resource::<LinkRowMemory>()
            .add_systems(PreUpdate, keep_link_row);
        app
    }

    fn speaker(app: &App) -> Option<String> {
        let InputMode::PassiveCursor(s) = app.world().resource::<InputMode>() else {
            panic!("not in the passive cursor");
        };
        speaker_for(
            s,
            app.world().resource::<SceneState>(),
            &ChatLogSettings::default(),
            ChatKind::Social,
            ChatLayout::Unified,
            false,
        )
    }

    #[test]
    fn the_open_menu_keeps_its_speaker_when_lines_arrive() {
        let mut app = anchor_app();
        arrive(&mut app, "Other", "fourth");
        arrive(&mut app, "Other", "fifth");
        app.update();
        assert_eq!(speaker(&app).as_deref(), Some("Surveynat"));
        // Shut, the speaker is the one under the cursor line again.
        if let InputMode::PassiveCursor(s) = &mut *app.world_mut().resource_mut::<InputMode>() {
            s.link_menu = None;
        }
        assert_eq!(speaker(&app).as_deref(), Some("Other"));
    }

    #[test]
    fn the_last_row_is_kept_after_the_log_closes() {
        let mut app = anchor_app();
        if let InputMode::PassiveCursor(s) = &mut *app.world_mut().resource_mut::<InputMode>() {
            s.link_menu = Some(5);
        }
        app.update();
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::PassiveCursor(PassiveCursorState::fresh_chat());
        app.update();
        let InputMode::PassiveCursor(s) = app.world().resource::<InputMode>() else {
            panic!();
        };
        assert_eq!(s.link_row, 5);
    }

    #[test]
    fn the_menu_stays_open_under_a_tell_line() {
        let state = PassiveCursorState {
            chat_expanded: true,
            link_menu: Some(0),
            ..PassiveCursorState::fresh_chat()
        };
        let mut buffer = kuluu_render_ui::input_mode::ChatBuffer::with_prefix("/tell Surveynat ");
        buffer.under_link_menu = Some(state);
        assert_eq!(open_row(&InputMode::Chat(buffer)), Some(0));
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

    #[test]
    fn an_assist_line_gives_its_facts_and_a_bare_name() {
        let marker = ffxi_proto::assist_channel::RankIcon::new(1, 1).marker();
        let ranked = line(ChatChannel::AssistJ, &format!("[GM]{marker}Daisy"));
        assert_eq!(speaker_at(&[&ranked], 0), Some("Daisy"));
        let facts = |own| line_facts_at(&[&ranked], 0, own);
        assert_eq!(
            facts(None),
            LinkLine {
                assist_received: true,
                ranked: true
            }
        );
        assert!(!facts(Some("Daisy")).assist_received, "the own echo");
        let say = line(ChatChannel::Say, "Daisy");
        assert_eq!(line_facts_at(&[&say], 0, None), LinkLine::default());
    }

    #[test]
    fn a_yell_line_names_the_speaker_without_the_area() {
        let yell = line(ChatChannel::Yell, "Daisy[SSandOria]");
        assert_eq!(speaker_at(&[&yell], 0), Some("Daisy"));
    }
}
