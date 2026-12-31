//! What the player sees when the session does not send a request, because one of the same packet
//! id left under a second ago or a `/vote` named a blacklisted player
//! (docs/charts/packet-request-bytes.md, Send interval).
//!
//! The session owns the test and reports the packet id. It also reports a job that the Change Jobs
//! grid refuses. A typed line answers with the command error, and a menu request with the error
//! sound. A line that the Emote List ran answers with the error alone. A refusal that the
//! reference shows nowhere is not reported.

use std::time::Duration;

use bevy::prelude::*;
use ffxi_proto::map::c2s;
use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::EventLog;
use kuluu_session::state::{AgentCommand, StyleLockMode};
use kuluu_snapshot::ViewerEvent;

use super::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use super::command_surface::CommandFeedback;
use super::slash_commands::SlashOutcome;
use super::style_lock::{StyleLockState, StyleLockWait};

/// How long a typed line waits for its refusal. The session answers within a few frames, and a
/// later refusal of the same id belongs to a menu.
const ANSWER_WAIT: Duration = Duration::from_millis(500);

struct TypedLine {
    packet_id: u16,
    /// The line the error repeats; `None` for a line that a menu ran.
    echo: Option<String>,
    at: Duration,
    /// The style lock state before the line, which its refusal restores.
    lock_before: Option<bool>,
    /// The bare `/lockstyleset`. Its wait starts only when the request leaves; the other lock
    /// lines start it before the send interval refuses them.
    bare_set: bool,
}

/// The last typed line of each request whose refusal is a command error.
#[derive(Resource, Default)]
pub struct TypedRequests(Vec<TypedLine>);

impl TypedRequests {
    /// Keeps the line when `outcome` sends a request that can answer with a command error.
    pub(crate) fn note(
        &mut self,
        outcome: &SlashOutcome,
        echo: Option<&str>,
        lock_before: Option<bool>,
        now: Duration,
    ) {
        let packet_id = match outcome {
            SlashOutcome::Command(AgentCommand::Emote { .. }) => c2s::MOTION,
            SlashOutcome::Command(AgentCommand::PartyPollVote { .. }) => c2s::POLL_VOTE,
            SlashOutcome::Command(AgentCommand::StyleLock { .. })
            | SlashOutcome::LockStyleSet { .. } => c2s::LOCK_STYLE,
            _ => return,
        };
        self.0.retain(|typed| typed.packet_id != packet_id);
        self.0.push(TypedLine {
            packet_id,
            echo: echo.map(str::to_owned),
            at: now,
            lock_before,
            bare_set: matches!(
                outcome,
                SlashOutcome::Command(AgentCommand::StyleLock {
                    mode: StyleLockMode::Set
                })
            ),
        });
    }

    fn take(&mut self, packet_id: u16, now: Duration) -> Option<TypedLine> {
        let at = self.0.iter().position(|t| t.packet_id == packet_id)?;
        let typed = self.0.remove(at);
        (now.saturating_sub(typed.at) <= ANSWER_WAIT).then_some(typed)
    }
}

fn answer_refused_requests(
    events: Option<Res<EventLog>>,
    time: Res<Time<Real>>,
    sounds: Option<Res<SystemSfxTable>>,
    mut typed: ResMut<TypedRequests>,
    mut style_lock: Option<ResMut<StyleLockState>>,
    mut lock_wait: Option<ResMut<StyleLockWait>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
    mut sfx: MessageWriter<SfxEvent>,
    mut last_seen: Local<u64>,
) {
    let Some(events) = events else {
        return;
    };
    let new_count = events
        .pushed_total
        .saturating_sub(*last_seen)
        .min(events.recent.len() as u64) as usize;
    *last_seen = events.pushed_total;
    for event in events.recent.iter().skip(events.recent.len() - new_count) {
        let ViewerEvent::RequestRefused { packet_id } = event else {
            continue;
        };
        match *packet_id {
            c2s::TRACKING_START | c2s::LINKSHELL_ITEM | c2s::MYROOM_JOB => {
                if let Some(se_id) = sounds.as_deref().and_then(|table| table.ui_menu_error) {
                    sfx.write(SfxEvent::new(se_id));
                }
            }
            id => {
                let Some(refused) = typed.take(id, time.elapsed()) else {
                    // The Config window and the set menu lose the request without a sign.
                    continue;
                };
                if id == c2s::LOCK_STYLE {
                    if let Some(state) = style_lock.as_deref_mut() {
                        state.restore(refused.lock_before);
                    }
                    if let Some(wait) = lock_wait.as_deref_mut().filter(|_| refused.bare_set) {
                        wait.take_back();
                    }
                }
                feedback.write(CommandFeedbackEmitted(match refused.echo {
                    Some(echo) => CommandFeedback::CommandError { echo },
                    None => CommandFeedback::KeyCommandError,
                }));
            }
        }
    }
}

/// Shows refused requests. Without it the session still refuses them, and the player sees nothing.
pub struct RefusedRequestsPlugin;

impl Plugin for RefusedRequestsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TypedRequests>()
            .add_message::<CommandFeedbackEmitted>()
            .add_message::<SfxEvent>()
            .add_systems(
                Update,
                answer_refused_requests
                    .before(CommandFeedbackSet)
                    .after(super::text_input::text_input_system),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::message::Messages;

    const ERROR_SOUND: u32 = 4;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<EventLog>()
            .init_resource::<StyleLockState>()
            .init_resource::<StyleLockWait>()
            .insert_resource(SystemSfxTable {
                ui_menu_error: Some(ERROR_SOUND),
                ..Default::default()
            })
            .add_plugins(RefusedRequestsPlugin);
        app
    }

    fn refuse(app: &mut App, packet_id: u16) {
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::RequestRefused { packet_id });
        app.update();
    }

    fn type_line(app: &mut App, outcome: &SlashOutcome, line: &str) {
        app.world_mut().resource_mut::<TypedRequests>().note(
            outcome,
            Some(line),
            Some(false),
            Duration::ZERO,
        );
    }

    fn echoes(app: &mut App) -> Vec<String> {
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .filter_map(|emitted| match emitted.0 {
                CommandFeedback::CommandError { echo } => Some(echo),
                _ => None,
            })
            .collect()
    }

    fn sounds(app: &mut App) -> usize {
        app.world_mut()
            .resource_mut::<Messages<SfxEvent>>()
            .drain()
            .count()
    }

    fn vote() -> SlashOutcome {
        SlashOutcome::Command(AgentCommand::PartyPollVote {
            choice: 1,
            proposer: None,
        })
    }

    #[test]
    fn a_refused_typed_line_answers_once_with_the_command_error() {
        let mut app = app();
        type_line(&mut app, &vote(), "/vote 1");
        refuse(&mut app, c2s::POLL_VOTE);
        assert_eq!(echoes(&mut app), ["/vote 1"]);
        app.update();
        assert!(echoes(&mut app).is_empty());
        assert_eq!(sounds(&mut app), 0);
    }

    #[test]
    fn a_refused_style_lock_from_a_menu_shows_nothing() {
        let mut app = app();
        type_line(&mut app, &vote(), "/vote 1");
        refuse(&mut app, c2s::LOCK_STYLE);
        assert!(echoes(&mut app).is_empty());
        assert_eq!(sounds(&mut app), 0);
    }

    #[test]
    fn a_refused_style_lock_line_restores_the_state() {
        let mut app = app();
        let outcome = SlashOutcome::Command(AgentCommand::StyleLock {
            mode: StyleLockMode::On,
        });
        type_line(&mut app, &outcome, "/lockstyle on");
        app.world_mut()
            .resource_mut::<StyleLockState>()
            .note_sent(StyleLockMode::On);
        refuse(&mut app, c2s::LOCK_STYLE);
        assert_eq!(echoes(&mut app), ["/lockstyle on"]);
        assert_eq!(app.world().resource::<StyleLockState>().on(), Some(false));
    }

    #[test]
    fn a_refused_bare_set_line_gives_its_wait_back() {
        for (mode, waits) in [(StyleLockMode::Set, false), (StyleLockMode::On, true)] {
            let mut app = app();
            let outcome = SlashOutcome::Command(AgentCommand::StyleLock { mode });
            type_line(&mut app, &outcome, "/lockstyleset");
            let mut wait = app.world_mut().resource_mut::<StyleLockWait>();
            assert!(wait.admit(mode, Duration::ZERO));
            refuse(&mut app, c2s::LOCK_STYLE);
            let mut wait = app.world_mut().resource_mut::<StyleLockWait>();
            assert_eq!(!wait.admit(mode, Duration::from_secs(2)), waits, "{mode:?}");
        }
    }

    #[test]
    fn a_refused_emote_list_pick_shows_the_error_alone() {
        let mut app = app();
        let wave = SlashOutcome::Command(AgentCommand::Emote {
            emote_id: 8,
            mode: 0,
            param: 0,
            target_id: None,
            target_index: None,
        });
        app.world_mut()
            .resource_mut::<TypedRequests>()
            .note(&wave, None, None, Duration::ZERO);
        refuse(&mut app, c2s::MOTION);
        let shown: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .map(|emitted| emitted.0)
            .collect();
        assert_eq!(shown, [CommandFeedback::KeyCommandError]);
    }

    #[test]
    fn a_refused_track_linkshell_name_or_job_plays_the_error_sound() {
        let mut app = app();
        for id in [c2s::TRACKING_START, c2s::LINKSHELL_ITEM, c2s::MYROOM_JOB] {
            refuse(&mut app, id);
            assert_eq!(sounds(&mut app), 1, "{id:#05x}");
            assert!(echoes(&mut app).is_empty());
        }
    }

    #[test]
    fn an_old_typed_line_does_not_answer() {
        let mut typed = TypedRequests::default();
        typed.note(&vote(), Some("/vote 1"), None, Duration::ZERO);
        assert!(typed.take(c2s::POLL_VOTE, ANSWER_WAIT * 2).is_none());
        typed.note(&vote(), Some("/vote 2"), None, Duration::ZERO);
        typed.note(&vote(), Some("/vote 3"), None, ANSWER_WAIT);
        let taken = typed.take(c2s::POLL_VOTE, ANSWER_WAIT * 2);
        assert_eq!(taken.and_then(|t| t.echo).as_deref(), Some("/vote 3"));
    }
}
