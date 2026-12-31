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
//!
//! The session sends the zone entry request inside its zone-in burst. This
//! module publishes the record it sends through [`StyleLockRecordHandle`].

use std::time::Duration;

use bevy::prelude::*;
use kuluu_render::snapshot::EventLog;
use kuluu_render::SceneState;
use kuluu_session::state::StyleLockMode;
use kuluu_session::style_lock_record::StyleLockRecord;
use kuluu_snapshot::ViewerEvent;

/// The time since the last style lock change request, kept by the action
/// shorthand plugin that owns the style lock words. Without this resource no
/// request is refused.
#[derive(Resource, Debug, Default)]
pub struct StyleLockWait {
    /// Real time of the last admitted request that was not a query.
    last_change: Option<Duration>,
    /// `last_change` before that request.
    earlier_change: Option<Duration>,
}

impl StyleLockWait {
    /// The reference admitted a change 9.80 s after the previous request left
    /// it and refused one between about 9.72 and 9.84 s after. The exact wait
    /// is unobserved. The client's own number is 9000 ms; why the measured wait is longer is
    /// unknown (docs/charts/packet-request-bytes.md, Style lock wait).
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
        self.earlier_change = self.last_change.replace(now);
        true
    }

    /// Takes back the wait of the last admitted change, whose request did not leave.
    pub fn take_back(&mut self) {
        self.last_change = self.earlier_change;
    }
}

/// Asks to change the lock by a typed line or the set menu. Gives the mode to send and records
/// it, or `None` while the wait of an earlier change holds it.
pub fn admit_change(
    state: Option<&mut StyleLockState>,
    wait: Option<&mut StyleLockWait>,
    now: Option<Duration>,
    mode: StyleLockMode,
) -> Option<StyleLockMode> {
    let mode = state.as_deref().map_or(mode, |state| state.resolve(mode));
    if let (Some(wait), Some(now)) = (wait, now) {
        if !wait.admit(mode, now) {
            return None;
        }
    }
    if let Some(state) = state {
        state.note_sent(mode);
    }
    Some(mode)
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

    /// Records the mode an s2c 0x11B set, or the lock that the session took off with a job
    /// change. Nothing is sent back.
    pub fn note_server_set(&mut self, on: bool) {
        self.on = Some(on);
    }
}

/// Ordering of the style lock systems in `Update`. A store restores the
/// character's saved state in [`StyleLockSet::Restore`], after the owner
/// change and before the record is published.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StyleLockSet {
    Owner,
    Restore,
    ServerSet,
    Publish,
}

/// The record the session's zone-in burst sends. A store seeds it with the
/// saved states before login; the session holds a clone of it.
#[derive(Resource, Debug, Default, Clone)]
pub struct StyleLockRecordHandle(pub StyleLockRecord);

/// Registers the style lock state, the wait and the record for the zone entry
/// request. The action shorthand plugin calls it because it owns the style
/// lock words.
pub fn add_style_lock_state(app: &mut App) {
    app.init_resource::<StyleLockWait>()
        .init_resource::<StyleLockState>()
        .init_resource::<StyleLockRecordHandle>()
        .configure_sets(
            Update,
            (
                StyleLockSet::Owner,
                StyleLockSet::Restore,
                StyleLockSet::ServerSet,
                StyleLockSet::Publish,
            )
                .chain(),
        )
        .add_systems(
            Update,
            (
                adopt_character.in_set(StyleLockSet::Owner),
                apply_server_set.in_set(StyleLockSet::ServerSet),
                publish_record.in_set(StyleLockSet::Publish),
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

/// Writes the current character's known state to the record.
fn publish_record(state: Res<StyleLockState>, record: Res<StyleLockRecordHandle>) {
    if !state.is_changed() {
        return;
    }
    if let (Some(char_id), Some(on)) = (state.char_id, state.on) {
        record.0.set(char_id, on);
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
    fn a_typed_change_holds_the_set_menu_and_a_refusal_keeps_the_state() {
        let (mut state, mut wait) = (StyleLockState::default(), StyleLockWait::default());
        let mut ask = |mode, at| admit_change(Some(&mut state), Some(&mut wait), Some(at), mode);
        assert_eq!(ask(StyleLockMode::Off, secs(0.0)), Some(StyleLockMode::Off));
        assert_eq!(ask(StyleLockMode::Set, secs(5.0)), None);
        assert_eq!(state.on(), Some(false));
        let set = admit_change(
            Some(&mut state),
            Some(&mut wait),
            Some(secs(10.0)),
            StyleLockMode::Set,
        );
        assert_eq!(set, Some(StyleLockMode::Set));
        assert_eq!(state.on(), Some(true));
    }

    #[test]
    fn a_change_that_did_not_leave_gives_its_wait_back() {
        let mut wait = StyleLockWait::default();
        assert!(wait.admit(StyleLockMode::Set, secs(0.0)));
        wait.take_back();
        assert!(wait.admit(StyleLockMode::Set, secs(1.1)));
        assert!(!wait.admit(StyleLockMode::Off, secs(2.0)));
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
        state.note_sent(StyleLockMode::Query);
        assert_eq!(state.on(), None);
        state.note_sent(StyleLockMode::Set);
        state.note_sent(StyleLockMode::Query);
        assert_eq!(state.on(), Some(true));
        state.note_sent(StyleLockMode::Off);
        assert_eq!(state.on(), Some(false));
    }

    fn zone_app(char_id: u32) -> (App, StyleLockRecord) {
        let mut app = App::new();
        let mut scene = SceneState::default();
        scene.snapshot.self_char_id = Some(char_id);
        app.insert_resource(scene);
        add_style_lock_state(&mut app);
        let record = app.world().resource::<StyleLockRecordHandle>().0.clone();
        (app, record)
    }

    #[test]
    fn each_change_reaches_the_zone_entry_record() {
        let (mut app, record) = zone_app(13);
        app.update();
        assert_eq!(record.get(13), None, "an unknown state is not recorded");
        app.world_mut()
            .resource_mut::<StyleLockState>()
            .note_sent(StyleLockMode::On);
        app.update();
        assert_eq!(record.get(13), Some(true));
        app.world_mut()
            .resource_mut::<StyleLockState>()
            .note_sent(StyleLockMode::Off);
        app.update();
        assert_eq!(record.get(13), Some(false));
    }

    #[test]
    fn another_character_starts_unknown() {
        let (mut app, record) = zone_app(13);
        app.update();
        app.world_mut()
            .resource_mut::<StyleLockState>()
            .note_sent(StyleLockMode::On);
        app.update();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_char_id = Some(14);
        app.update();
        let state = *app.world().resource::<StyleLockState>();
        assert_eq!((state.char_id(), state.on()), (Some(14), None));
        assert_eq!((record.get(13), record.get(14)), (Some(true), None));
    }

    #[test]
    fn a_server_set_changes_the_state_and_sends_nothing() {
        let (mut app, record) = zone_app(13);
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
        assert_eq!(record.get(13), Some(true));
    }
}
