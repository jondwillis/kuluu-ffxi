//! Other player characters while the local player is in an event.
//!
//! The reference draws no other player character, and no name over one, while
//! its own player is in zone 53 Halshaob event 300. A client whose player is
//! not in the event still draws the player who is
//! (docs/event-other-pc-visibility-survey-8d0c-w123-20261209.json).
//!
//! The rule comes from the event's mode word ([`CutsceneCue::LocalMode`]). The
//! event sets it with opcode 0x38, and bit 0x02 withholds every player
//! character that does not take part in the event. Kuluu has no participant set
//! for player characters, so it withholds all of them except the local player.
//! Event 300 sets 0x2013. The reference clears the word on the frame the event
//! ends. The characters then return as their models reload, which took about
//! one second in the survey. That delay is load latency, not a timer, so the
//! hide here ends with the event ("reference_rule" in the same document).
//!
//! When the session keeps one span open across chained events, a word set by
//! one event holds until the span ends, while the reference clears it at each
//! event start. The server's own mode word does not reach the render yet.
//!
//! Bit 0x10 of the same word withholds NPCs, mobs and pets that do not take part
//! in the event. No trial has observed that, so this module leaves them drawn.

use bevy::prelude::*;
use kuluu_snapshot::{CutsceneCue, EntityKind, ViewerEvent};

use crate::components::WorldEntity;
use crate::cutscene::CutsceneSet;
use crate::entity_table::EntityTable;
use crate::snapshot::EventLog;

/// The mode-word bit that withholds other player characters.
pub const MODE_HIDES_OTHER_PCS: u16 = 0x02;

/// The local player's event mode word, for the other-player hide.
///
/// [`EventOtherPcPlugin`] writes it. The actor-root visibility pass
/// (`scene::apply_invis_flag_system`) and the nameplate pass read it. Without
/// the resource every player character draws as usual.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EventOtherPcHide {
    /// Whether an event span is open, so a mode cue applies.
    in_event: bool,
    /// The latest 0x38 mode word of the running event. Zero outside an event
    /// and at the start of each event.
    mode: u16,
}

impl EventOtherPcHide {
    /// The state inside an event that set `mode`, for tests of the readers.
    #[cfg(test)]
    pub(crate) fn with_mode(mode: u16) -> Self {
        Self {
            in_event: true,
            mode,
        }
    }

    /// True while the running event's mode word withholds other players.
    pub fn active(&self) -> bool {
        self.mode & MODE_HIDES_OTHER_PCS != 0
    }

    /// Ends the hide. Event end, zone change, disconnect and the session
    /// boundary all use this.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether this hide withholds the wire entity `id` of `kind`. Only
    /// another player character is withheld, and a mount goes with its
    /// rider. The local player and its mount stay drawn.
    pub fn withholds(&self, table: &EntityTable, id: u32, kind: EntityKind) -> bool {
        if !self.active() || kind != EntityKind::Pc {
            return false;
        }
        let rider = crate::scene::mount_actor_rider(id).unwrap_or(id);
        table.self_id().is_some_and(|self_id| self_id != rider)
    }
}

/// [`EventOtherPcHide::withholds`] for an optional resource and a spawned
/// world entity.
pub fn event_withholds(
    hide: Option<&EventOtherPcHide>,
    table: &EntityTable,
    entity: &WorldEntity,
) -> bool {
    hide.is_some_and(|hide| hide.withholds(table, entity.id, entity.kind))
}

/// Follows the local player's event mode word into [`EventOtherPcHide`].
/// Event control stays with [`crate::cutscene::CutsceneEventPlugin`]; this
/// plugin only decides which characters draw.
pub struct EventOtherPcPlugin;

impl Plugin for EventOtherPcPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EventOtherPcHide>().add_systems(
            Update,
            track_event_other_pcs.in_set(CutsceneSet::Presentation),
        );
    }
}

/// Reads the event stream in order. A mode cue counts only inside an event
/// span, and each span starts from a zero word.
fn track_event_other_pcs(
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    mut hide: ResMut<EventOtherPcHide>,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let mut next = *hide;
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::CutsceneStarted { .. } => {
                next = EventOtherPcHide {
                    in_event: true,
                    mode: 0,
                };
            }
            ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode { mode },
            } if next.in_event => next.mode = *mode,
            ViewerEvent::CutsceneEnded
            | ViewerEvent::ZoneChanged { .. }
            | ViewerEvent::Disconnected { .. } => next.clear(),
            _ => {}
        }
    }
    *cursor = total;
    hide.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SELF_ID: u32 = 7;
    const OTHER_ID: u32 = 8;
    /// Zone 53 Halshaob event 300's mode word.
    const EVENT_300_MODE: u16 = 0x2013;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .init_resource::<EntityTable>()
            .add_plugins((crate::cutscene::CutsceneEventPlugin, EventOtherPcPlugin));
        app.world_mut()
            .resource_mut::<EntityTable>()
            .set_self_id(Some(SELF_ID));
        app.update();
        app
    }

    fn push(app: &mut App, event: ViewerEvent) {
        app.world_mut().resource_mut::<EventLog>().push(event);
    }

    fn hides(app: &App, id: u32, kind: EntityKind) -> bool {
        let table = app.world().resource::<EntityTable>();
        app.world()
            .resource::<EventOtherPcHide>()
            .withholds(table, id, kind)
    }

    fn start(app: &mut App, mode: u16) {
        push(app, ViewerEvent::CutsceneStarted { event_id: 300 });
        push(
            app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode { mode },
            },
        );
        app.update();
    }

    #[test]
    fn the_event_mode_hides_other_pcs_but_not_self_npcs_or_pets() {
        let mut app = app();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc), "no event");
        start(&mut app, EVENT_300_MODE);
        assert!(hides(&app, OTHER_ID, EntityKind::Pc));
        assert!(
            hides(&app, crate::scene::mount_actor_id(OTHER_ID), EntityKind::Pc),
            "a mount goes with its rider"
        );
        assert!(!hides(&app, SELF_ID, EntityKind::Pc));
        assert!(!hides(
            &app,
            crate::scene::mount_actor_id(SELF_ID),
            EntityKind::Pc
        ));
        for kind in [
            EntityKind::Npc,
            EntityKind::Pet,
            EntityKind::Mob,
            EntityKind::Other,
        ] {
            assert!(!hides(&app, OTHER_ID, kind), "{kind:?} is unobserved");
        }
    }

    #[test]
    fn an_event_without_the_bit_keeps_other_pcs() {
        let mut app = app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 300 });
        app.update();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc), "no mode cue yet");
        start(&mut app, 0x2011);
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc), "bit 0x02 clear");
    }

    #[test]
    fn a_later_mode_cue_replaces_the_word() {
        let mut app = app();
        start(&mut app, EVENT_300_MODE);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode { mode: 0x2000 },
            },
        );
        app.update();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc));
    }

    #[test]
    fn other_pcs_return_on_the_frame_the_event_ends() {
        let mut app = app();
        start(&mut app, EVENT_300_MODE);
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc));
        assert_eq!(
            *app.world().resource::<EventOtherPcHide>(),
            EventOtherPcHide::default()
        );
    }

    #[test]
    fn a_new_event_starts_from_a_zero_word() {
        let mut app = app();
        start(&mut app, EVENT_300_MODE);
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 301 });
        app.update();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc));
    }

    #[test]
    fn a_mode_cue_outside_an_event_is_ignored() {
        let mut app = app();
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode {
                    mode: EVENT_300_MODE,
                },
            },
        );
        app.update();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc));
    }

    #[test]
    fn zone_change_and_disconnect_clear_the_hide() {
        for exit in [
            ViewerEvent::ZoneChanged {
                from: Some(53),
                to: 50,
            },
            ViewerEvent::Disconnected {
                reason: "test".into(),
            },
        ] {
            let mut app = app();
            start(&mut app, EVENT_300_MODE);
            push(&mut app, exit.clone());
            app.update();
            assert!(!hides(&app, OTHER_ID, EntityKind::Pc), "{exit:?}");
            push(
                &mut app,
                ViewerEvent::Cutscene {
                    cue: CutsceneCue::LocalMode {
                        mode: EVENT_300_MODE,
                    },
                },
            );
            app.update();
            assert!(
                !hides(&app, OTHER_ID, EntityKind::Pc),
                "{exit:?} closed the span"
            );
        }
    }

    #[test]
    fn the_session_release_clears_the_hide() {
        let mut app = app();
        start(&mut app, EVENT_300_MODE);
        app.world_mut()
            .run_system_cached(crate::cutscene::release_cutscene_control)
            .unwrap();
        assert!(!app.world().resource::<EventOtherPcHide>().active());
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode {
                    mode: EVENT_300_MODE,
                },
            },
        );
        app.update();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc), "the span closed");
    }
}
