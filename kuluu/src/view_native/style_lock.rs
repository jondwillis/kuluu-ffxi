//! The style lock state and the wait the client keeps between style lock
//! requests (docs/slash-command-november-retrial-observations.json).
//!
//! The reference refused `/lockstyle on`, `/lockstyle off` and bare
//! `/lockstyleset` for about ten seconds after it sent any of them. A refused
//! line sent nothing, printed "You must wait longer before repeating that
//! action." and left the wait where it was. The query `/lockstyle` was never
//! refused and did not start a wait (`style_lock_wait`).
//!
//! The reference kept its own record of whether the lock was on and changed it
//! when it sent a request, not when the server answered. With that record on,
//! `/lockstyle on` sent mode 1, which the server takes without a status line.
//! At each zone entry it sent the record again: mode 1 for on, mode 0 for off.
//! No inbound packet told it the state; it kept the record per character in
//! its user files (`state_owner`, `mode_choice`, `zone_in`).

use std::time::Duration;

use bevy::prelude::*;
use kuluu_render::snapshot::EventLog;
use kuluu_render::SceneState;
use kuluu_session::state::{AgentCommand, StyleLockMode};
use kuluu_snapshot::{Stage, ViewerEvent};

use super::input::CommandTx;

/// The time since the last style lock change request, kept by the action
/// shorthand plugin that owns the style lock words. Without this resource no
/// request is refused.
#[derive(Resource, Debug, Default)]
pub struct StyleLockWait {
    /// Real time of the last admitted request that was not a query.
    last_change: Option<Duration>,
}

impl StyleLockWait {
    /// The reference admitted a change 9.80 s after the previous request left
    /// it and refused one between about 9.72 and 9.84 s after. The exact wait
    /// is unobserved.
    pub const WAIT: Duration = Duration::from_millis(9_750);

    /// True when a request of `mode` may be sent at real time `now`. An
    /// admitted change restarts the wait; a refusal leaves it unchanged.
    pub fn admit(&mut self, mode: StyleLockMode, now: Duration) -> bool {
        if mode == StyleLockMode::Query {
            return true;
        }
        if self
            .last_change
            .is_some_and(|last| now.saturating_sub(last) < Self::WAIT)
        {
            return false;
        }
        self.last_change = Some(now);
        true
    }
}

/// Whether the client has the style lock on, for the character the session
/// identified. Owned by the action shorthand plugin with the style lock words.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct StyleLockState {
    char_id: Option<u32>,
    /// `None` until a request is sent or a saved state is restored. The zone
    /// entry request needs a known state.
    on: Option<bool>,
}

impl StyleLockState {
    pub fn char_id(&self) -> Option<u32> {
        self.char_id
    }

    pub fn on(&self) -> Option<bool> {
        self.on
    }

    /// Restores a saved state for the current character.
    pub fn restore(&mut self, on: Option<bool>) {
        self.on = on;
    }

    /// The mode to send for a typed request: `/lockstyle on` while the lock
    /// is on is sent silently.
    pub fn resolve(&self, mode: StyleLockMode) -> StyleLockMode {
        match mode {
            StyleLockMode::On if self.on == Some(true) => StyleLockMode::OnSilent,
            mode => mode,
        }
    }

    /// Records a request that left the client.
    pub fn note_sent(&mut self, mode: StyleLockMode) {
        match mode {
            StyleLockMode::Off => self.on = Some(false),
            StyleLockMode::On | StyleLockMode::OnSilent | StyleLockMode::Set => {
                self.on = Some(true)
            }
            StyleLockMode::Query => {}
        }
    }

    /// Records the mode an s2c 0x11B set. The server's packet is not a
    /// request, so nothing is sent back.
    pub fn note_server_set(&mut self, on: bool) {
        self.on = Some(on);
    }

    /// The request a zone entry sends, if the state is known.
    pub fn zone_entry_mode(&self) -> Option<StyleLockMode> {
        self.on.map(|on| {
            if on {
                StyleLockMode::OnSilent
            } else {
                StyleLockMode::Off
            }
        })
    }
}

/// Ordering of the style lock systems in `Update`. A store restores the
/// character's saved state in [`StyleLockSet::Restore`], after the owner
/// change and before the zone entry request.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StyleLockSet {
    Owner,
    Restore,
    ServerSet,
    ZoneEntry,
}

/// Registers the style lock state, the wait and the zone entry request. The
/// action shorthand plugin calls it because it owns the style lock words.
pub fn add_style_lock_state(app: &mut App) {
    app.init_resource::<StyleLockWait>()
        .init_resource::<StyleLockState>()
        .init_resource::<ZoneEntrySent>()
        .configure_sets(
            Update,
            (
                StyleLockSet::Owner,
                StyleLockSet::Restore,
                StyleLockSet::ServerSet,
                StyleLockSet::ZoneEntry,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                adopt_character.in_set(StyleLockSet::Owner),
                apply_server_set.in_set(StyleLockSet::ServerSet),
                send_at_zone_entry.in_set(StyleLockSet::ZoneEntry),
            ),
        );
}

/// A new character starts with an unknown state, not the previous one's.
fn adopt_character(scene: Option<Res<SceneState>>, mut state: ResMut<StyleLockState>) {
    let Some(id) = scene.and_then(|scene| scene.snapshot.self_char_id) else {
        return;
    };
    if state.char_id != Some(id) {
        *state = StyleLockState {
            char_id: Some(id),
            on: None,
        };
    }
}

/// Applies each s2c 0x11B the session reported. The reference took the mode
/// into Config Misc. 3 and did not answer or change any look. It runs after
/// the saved state is restored so the server's mode wins.
fn apply_server_set(
    events: Option<Res<EventLog>>,
    mut cursor: Local<u64>,
    mut state: ResMut<StyleLockState>,
) {
    let Some(events) = events else {
        return;
    };
    if state.char_id.is_none() {
        return;
    }
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    for g in (*cursor).max(first)..total {
        if let ViewerEvent::StyleLockSet { on } = events.recent[(g - first) as usize] {
            state.note_server_set(on);
        }
    }
    *cursor = total;
}

/// The character and zone generation whose zone entry request was handled.
#[derive(Resource, Debug, Default)]
struct ZoneEntrySent(Option<(u32, u64)>);

/// Sends the known state once per zone entry. The reference sent it inside
/// its zone entry burst; Kuluu sends it when the session reports the
/// character in the zone. Whether it starts the wait is unobserved, so it
/// does not.
fn send_at_zone_entry(
    scene: Option<Res<SceneState>>,
    cmd_tx: Option<Res<CommandTx>>,
    state: Res<StyleLockState>,
    mut sent: ResMut<ZoneEntrySent>,
) {
    let (Some(scene), Some(cmd_tx)) = (scene, cmd_tx) else {
        return;
    };
    let snapshot = &scene.snapshot;
    let Some(id) = snapshot.self_char_id.filter(|id| *id != 0) else {
        return;
    };
    if snapshot.stage != Stage::InZone || snapshot.zone_id.is_none() {
        return;
    }
    let entry = (id, snapshot.zone_generation);
    if sent.0 == Some(entry) || state.char_id != Some(id) {
        return;
    }
    sent.0 = Some(entry);
    if let Some(mode) = state.zone_entry_mode() {
        if let Err(e) = cmd_tx.0.try_send(AgentCommand::StyleLock { mode }) {
            tracing::warn!(error = %e, "style lock: zone entry request dropped");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: f64) -> Duration {
        Duration::from_secs_f64(s)
    }

    #[test]
    fn a_change_waits_for_the_previous_change() {
        let mut wait = StyleLockWait::default();
        assert!(wait.admit(StyleLockMode::On, secs(10.0)));
        assert!(!wait.admit(StyleLockMode::Off, secs(11.0)));
        assert!(!wait.admit(StyleLockMode::On, secs(19.7)));
        assert!(wait.admit(StyleLockMode::Off, secs(19.8)));
    }

    #[test]
    fn refusals_leave_the_wait_unchanged() {
        let mut wait = StyleLockWait::default();
        assert!(wait.admit(StyleLockMode::On, secs(0.0)));
        for t in 1..10 {
            assert!(!wait.admit(StyleLockMode::Off, secs(f64::from(t))));
        }
        assert!(wait.admit(StyleLockMode::Off, secs(10.0)));
    }

    #[test]
    fn a_query_is_never_refused_and_starts_no_wait() {
        let mut wait = StyleLockWait::default();
        assert!(wait.admit(StyleLockMode::Query, secs(0.0)));
        assert!(wait.admit(StyleLockMode::Off, secs(0.5)));
        assert!(wait.admit(StyleLockMode::Query, secs(1.0)));
        assert!(!wait.admit(StyleLockMode::On, secs(1.5)));
    }

    #[test]
    fn on_while_on_is_sent_silently_and_the_set_word_is_not() {
        let mut state = StyleLockState::default();
        assert_eq!(state.resolve(StyleLockMode::On), StyleLockMode::On);
        state.note_sent(StyleLockMode::On);
        assert_eq!(state.resolve(StyleLockMode::On), StyleLockMode::OnSilent);
        assert_eq!(state.resolve(StyleLockMode::Set), StyleLockMode::Set);
        assert_eq!(state.resolve(StyleLockMode::Off), StyleLockMode::Off);
        state.note_sent(StyleLockMode::Off);
        assert_eq!(state.resolve(StyleLockMode::On), StyleLockMode::On);
    }

    #[test]
    fn the_sent_request_sets_the_state_and_the_query_leaves_it() {
        let mut state = StyleLockState::default();
        assert_eq!(state.zone_entry_mode(), None);
        state.note_sent(StyleLockMode::Query);
        assert_eq!(state.on(), None);
        state.note_sent(StyleLockMode::Set);
        assert_eq!(state.zone_entry_mode(), Some(StyleLockMode::OnSilent));
        state.note_sent(StyleLockMode::Query);
        assert_eq!(state.on(), Some(true));
        state.note_sent(StyleLockMode::Off);
        assert_eq!(state.zone_entry_mode(), Some(StyleLockMode::Off));
    }

    fn zone_app(char_id: u32) -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let mut app = App::new();
        let mut scene = SceneState::default();
        scene.snapshot.self_char_id = Some(char_id);
        scene.snapshot.stage = Stage::InZone;
        scene.snapshot.zone_id = Some(100);
        app.insert_resource(scene);
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        app.insert_resource(CommandTx(tx));
        add_style_lock_state(&mut app);
        (app, rx)
    }

    fn sent(rx: &mut tokio::sync::mpsc::Receiver<AgentCommand>) -> Vec<StyleLockMode> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|cmd| match cmd {
                AgentCommand::StyleLock { mode } => Some(mode),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn each_zone_entry_sends_the_known_state_once() {
        let (mut app, mut rx) = zone_app(13);
        app.update();
        assert!(sent(&mut rx).is_empty(), "an unknown state sends nothing");
        app.world_mut()
            .resource_mut::<StyleLockState>()
            .note_sent(StyleLockMode::On);
        app.update();
        assert!(sent(&mut rx).is_empty(), "the entry was already handled");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_generation += 1;
        app.update();
        app.update();
        assert_eq!(sent(&mut rx), [StyleLockMode::OnSilent]);
    }

    #[test]
    fn another_character_starts_unknown() {
        let (mut app, mut rx) = zone_app(13);
        app.update();
        app.world_mut()
            .resource_mut::<StyleLockState>()
            .note_sent(StyleLockMode::On);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(14);
        app.update();
        let state = *app.world().resource::<StyleLockState>();
        assert_eq!((state.char_id(), state.on()), (Some(14), None));
        assert!(sent(&mut rx).is_empty());
    }

    #[test]
    fn a_server_set_changes_the_state_and_sends_nothing() {
        let (mut app, mut rx) = zone_app(13);
        app.init_resource::<EventLog>();
        app.update();
        app.world_mut()
            .resource_mut::<StyleLockState>()
            .note_sent(StyleLockMode::On);
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::StyleLockSet { on: false });
        app.update();
        assert_eq!(app.world().resource::<StyleLockState>().on(), Some(false));
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::StyleLockSet { on: true });
        app.update();
        assert_eq!(app.world().resource::<StyleLockState>().on(), Some(true));
        assert!(sent(&mut rx).is_empty(), "the packet gets no reply");
    }
}
