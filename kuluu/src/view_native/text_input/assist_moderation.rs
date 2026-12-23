//! The Assist channel moderation of the Link character menu and the Mute
//! List: which of Warn Player, Thumbs Up, Mute Player and the list's Delete
//! are enabled, their questions, and the c2s 0x0B7 request. The rules are in
//! docs/assist-channel-research-20261202.md, Finding 7. The server sends the
//! replies and they print as other system messages do.

use super::*;

use super::MuteRemovalRequest;
use ffxi_proto::assist_channel::AssistModeration;
use kuluu_render::hud::link_menu::LinkRowGates;
use kuluu_render::hud::player_search::MuteRemoveGate;
use kuluu_render::input_mode::{LinkAction, LinkConfirm, LinkLine, PassiveCursorState};
use kuluu_snapshot::SceneSnapshot;

/// The mastery rank and GM level that open Mute to a non-mentor.
const MUTE_MASTERY_RANK: u8 = 6;
const MUTE_GM_LEVEL: u8 = 3;
/// The `can_thumbs_up_mentor` values that let a non-mentor rate a line.
const CAN_THUMBS_UP: std::ops::RangeInclusive<u8> = 1..=3;

/// Enables and carries out the Link menu's moderation rows. Without it the
/// rows stay dimmed, and Assist send and receive are unchanged.
pub struct AssistModerationPlugin;

impl Plugin for AssistModerationPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.init_resource::<LinkRowGates>()
            .init_resource::<MuteRemoveGate>()
            .add_message::<MuteRemovalRequest>()
            .add_systems(
                Update,
                (
                    close_on_zone_change,
                    update_gates,
                    update_remove_gate,
                    run_moderation,
                    run_mute_removal,
                )
                    .chain()
                    .after(super::text_input_system)
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

/// What the gates read about the player.
#[derive(Debug, Clone, Copy, Default)]
struct Moderator {
    mentor: bool,
    gm_level: u8,
    mastery_rank: u8,
    can_thumbs_up_mentor: u8,
}

impl Moderator {
    fn of(snapshot: &SceneSnapshot) -> Self {
        let gm_level = snapshot
            .self_char_id
            .and_then(|id| snapshot.entities.iter().find(|e| e.id == id))
            .map_or(0, |e| e.char_flags.gm_level);
        Self {
            mentor: mentor_flag_on(snapshot),
            gm_level,
            mastery_rank: snapshot.mastery_rank.unwrap_or(0),
            can_thumbs_up_mentor: snapshot.can_thumbs_up_mentor,
        }
    }

    fn allows(self, action: AssistModeration, line: LinkLine) -> bool {
        if !line.assist_received {
            return false;
        }
        match action {
            AssistModeration::Warn => self.mentor && line.ranked,
            AssistModeration::ThumbsUp => {
                line.ranked && (self.mentor || CAN_THUMBS_UP.contains(&self.can_thumbs_up_mentor))
            }
            AssistModeration::Mute | AssistModeration::Unmute => self.may_mute(),
        }
    }

    /// Whether the player may add a name to the Mute List or remove one.
    fn may_mute(self) -> bool {
        self.mentor || self.mastery_rank >= MUTE_MASTERY_RANK || self.gm_level >= MUTE_GM_LEVEL
    }
}

fn update_remove_gate(state: Res<SceneState>, mut gate: ResMut<MuteRemoveGate>) {
    gate.set_if_neq(MuteRemoveGate(Moderator::of(&state.snapshot).may_mute()));
}

fn send_moderation(cmd_tx: Option<&CommandTx>, action: AssistModeration, name: String) {
    let command = AgentCommand::AssistModeration { action, name };
    if !cmd_tx.is_some_and(|tx| tx.0.try_send(command).is_ok()) {
        tracing::warn!(?action, "assist moderation: the session took no command");
    }
}

fn run_mute_removal(
    mut removals: MessageReader<MuteRemovalRequest>,
    cmd_tx: Option<Res<CommandTx>>,
) {
    for removal in removals.read() {
        send_moderation(
            cmd_tx.as_deref(),
            AssistModeration::Unmute,
            removal.name.clone(),
        );
    }
}

fn passive(mode: &InputMode) -> Option<&PassiveCursorState> {
    match mode {
        InputMode::PassiveCursor(s) if s.chat_expanded => Some(s),
        _ => None,
    }
}

fn update_gates(mode: Res<InputMode>, state: Res<SceneState>, mut gates: ResMut<LinkRowGates>) {
    let line = passive(&mode)
        .filter(|s| s.link_menu.is_some())
        .map_or_else(LinkLine::default, |s| s.link_line);
    let moderator = Moderator::of(&state.snapshot);
    gates.set_if_neq(LinkRowGates(
        [
            AssistModeration::Warn,
            AssistModeration::ThumbsUp,
            AssistModeration::Mute,
        ]
        .map(|action| moderator.allows(action, line)),
    ));
}

fn run_moderation(
    mut mode: ResMut<InputMode>,
    state: Res<SceneState>,
    cmd_tx: Option<Res<CommandTx>>,
) {
    let Some((action, line, speaker)) =
        passive(&mode).and_then(|s| Some((s.link_action?, s.link_line, s.link_speaker)))
    else {
        return;
    };
    let confirm = match action {
        LinkAction::Moderate(action) => Moderator::of(&state.snapshot)
            .allows(action, line)
            .then_some(LinkConfirm { action, yes: false }),
        LinkAction::SendModeration(action) => {
            if let Some(name) = speaker {
                send_moderation(cmd_tx.as_deref(), action, name.as_str().to_owned());
            }
            None
        }
        _ => return,
    };
    if let InputMode::PassiveCursor(s) = &mut *mode {
        s.link_action = None;
        s.link_confirm = confirm;
    }
}

/// The menu and its question belong to the zone they were opened in.
fn close_on_zone_change(
    mut mode: ResMut<InputMode>,
    state: Res<SceneState>,
    mut zone: Local<Option<u16>>,
) {
    let now = state.snapshot.zone_id;
    if std::mem::replace(&mut *zone, now) == now {
        return;
    }
    if passive(&mode).is_some_and(|s| s.link_menu.is_some()) {
        if let InputMode::PassiveCursor(s) = &mut *mode {
            s.link_menu = None;
            s.link_speaker = None;
            s.link_confirm = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANKED: LinkLine = LinkLine {
        assist_received: true,
        ranked: true,
    };
    const UNRANKED: LinkLine = LinkLine {
        assist_received: true,
        ranked: false,
    };

    fn enabled(moderator: Moderator, line: LinkLine) -> [bool; 3] {
        [
            AssistModeration::Warn,
            AssistModeration::ThumbsUp,
            AssistModeration::Mute,
        ]
        .map(|action| moderator.allows(action, line))
    }

    #[test]
    fn a_mentor_needs_a_ranked_line_to_warn_or_rate() {
        let mentor = Moderator {
            mentor: true,
            ..Default::default()
        };
        assert_eq!(enabled(mentor, RANKED), [true, true, true]);
        assert_eq!(enabled(mentor, UNRANKED), [false, false, true]);
        assert_eq!(enabled(mentor, LinkLine::default()), [false; 3]);
    }

    #[test]
    fn a_non_mentor_mutes_from_mastery_six_or_gm_three_and_rates_when_allowed() {
        let plain = Moderator {
            gm_level: 2,
            mastery_rank: 5,
            ..Default::default()
        };
        assert_eq!(enabled(plain, RANKED), [false; 3]);
        let rater = Moderator {
            can_thumbs_up_mentor: 1,
            ..plain
        };
        assert_eq!(enabled(rater, RANKED), [false, true, false]);
        assert_eq!(enabled(rater, UNRANKED), [false; 3]);
        let master = Moderator {
            mastery_rank: 6,
            ..plain
        };
        assert_eq!(enabled(master, UNRANKED), [false, false, true]);
        let gm = Moderator {
            gm_level: 3,
            ..plain
        };
        assert_eq!(enabled(gm, UNRANKED), [false, false, true]);
    }

    fn app(line: LinkLine, action: LinkAction) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(4);
        let mut scene = SceneState::default();
        scene.snapshot.config_word = Some(MENTOR_FLAG_BIT);
        let mut app = App::new();
        app.insert_resource(scene)
            .insert_resource(CommandTx(tx))
            .insert_resource(InputMode::PassiveCursor(PassiveCursorState {
                chat_expanded: true,
                link_menu: Some(0),
                link_speaker: kuluu_render::input_mode::SpeakerName::new("Mutetarget"),
                link_line: line,
                link_action: Some(action),
                ..PassiveCursorState::fresh_chat()
            }))
            .add_systems(Update, run_moderation);
        (app, rx)
    }

    fn confirm(app: &App) -> Option<LinkConfirm> {
        passive(app.world().resource::<InputMode>()).and_then(|s| s.link_confirm)
    }

    #[test]
    fn an_enabled_row_asks_first_with_the_cursor_on_no() {
        let (mut app, mut rx) = app(RANKED, LinkAction::Moderate(AssistModeration::Warn));
        app.update();
        assert_eq!(
            confirm(&app),
            Some(LinkConfirm {
                action: AssistModeration::Warn,
                yes: false
            })
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_dimmed_row_does_nothing() {
        let (mut app, _rx) = app(UNRANKED, LinkAction::Moderate(AssistModeration::Warn));
        app.update();
        assert_eq!(confirm(&app), None);
    }

    #[test]
    fn the_own_echo_has_the_icon_only_with_the_mentor_flag_and_both_ranks() {
        let mut snapshot = SceneSnapshot {
            config_word: Some(MENTOR_FLAG_BIT),
            mentor_rank: 1,
            mastery_rank: Some(2),
            ..Default::default()
        };
        assert_eq!(
            own_rank_icon(&snapshot),
            Some(ffxi_proto::assist_channel::RankIcon::new(1, 2))
        );
        snapshot.mentor_rank = 0;
        assert_eq!(own_rank_icon(&snapshot), None);
        snapshot.mentor_rank = 1;
        snapshot.config_word = Some(0);
        assert_eq!(own_rank_icon(&snapshot), None);
    }

    #[test]
    fn the_answer_yes_sends_the_request_about_the_speaker() {
        let (mut app, mut rx) = app(RANKED, LinkAction::SendModeration(AssistModeration::Mute));
        app.update();
        match rx.try_recv() {
            Ok(AgentCommand::AssistModeration { action, name }) => {
                assert_eq!(action, AssistModeration::Mute);
                assert_eq!(name, "Mutetarget");
            }
            other => panic!("expected the request, got {other:?}"),
        }
        assert_eq!(confirm(&app), None);
    }
}
