//! Player characters, and non-participants, while the local player is in an event.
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
//! The server sends a second mode word with the event
//! ([`CutsceneCue::ServerMode`]), and the two combine. When the session keeps one
//! span open across chained events, an opcode 0x38 word set by one event holds
//! until the span ends, while the reference clears it at each event start.
//!
//! The own character is withheld by the server's own hide flag, not by bit 0x02
//! (docs/event-own-character-hide-reference-implement-084c-w384-20261225.json).
//! The flag counts once the own character joins the event: the reference updates
//! no actor while a zone-in event waits for its King NPCs. A script that shows
//! the own character (opcode 0x4E) ends it
//! (docs/windurst-opening-367-own-hide-rule-implement-084c-w731-20261226.json).
//! This module alone decides that hide. The zone arrival reads it for the
//! fade-in that follows the event.
//! That record also shows the reference removing it for a moment on bit 0x02, and
//! leaving it out of the first camera shot with neither input set. Kuluu does
//! neither.
//!
//! Bit 0x10 of the same word withholds every NPC, mob and pet that does not take
//! part in the event. Zone 53 event 300 hides a stock NPC and both pets, and
//! zone 230 event 821 hides the stable NPCs while Hantileon stays drawn
//! (docs/event-visibility-survey-131d-w542-20261209.json,
//! docs/event-821-participant-visibility-w-f18-20261213.json). An actor takes part
//! when an actor block of the event DAT lists the event
//! ([`CutsceneCue::EventParticipant`]). Doors and other objects stay drawn:
//! no trial has observed them.

use std::collections::BTreeSet;

use bevy::prelude::*;
use kuluu_snapshot::{CutsceneActor, CutsceneCue, EntityKind, ViewerEvent};

use kuluu_render_core::components::{DistanceCullExempt, WorldEntity};
use kuluu_render_core::entity_table::EntityTable;
use kuluu_render_core::schedule_sets::CutsceneSet;
use kuluu_render_core::snapshot::{EventLog, SceneState};

/// The mode-word bit that withholds other player characters.
pub const MODE_HIDES_OTHER_PCS: u16 = 0x02;

/// The mode-word bit that withholds NPCs, mobs and pets that do not take part.
pub const MODE_HIDES_NON_PARTICIPANTS: u16 = 0x10;

/// The local player's event mode word, for the other-player hide.
///
/// [`EventOtherPcPlugin`] writes it. The actor-root visibility pass
/// (`scene::apply_invis_flag_system`) and the nameplate pass read it. Without
/// the resource every player character draws as usual.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct EventOtherPcHide {
    /// Whether an event span is open, so a mode cue applies.
    in_event: bool,
    /// The latest 0x38 mode word of the running event. Zero outside an event
    /// and at the start of each event.
    mode: u16,
    /// The server's mode word for the running event.
    server_mode: u16,
    /// Whether the server's hide flag is on the own character during the event.
    own_hidden: bool,
    /// Whether the running event's script has shown the own character.
    own_shown: bool,
    /// Whether the running event has named all its participants, which it does as its script
    /// starts.
    script_started: bool,
    /// Server ids of the actors that take part in the running event.
    participants: BTreeSet<u32>,
}

impl EventOtherPcHide {
    /// The state inside an event that set `mode`, for tests of the readers.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_mode(mode: u16) -> Self {
        Self {
            in_event: true,
            mode,
            participants: BTreeSet::new(),
            ..Self::default()
        }
    }

    /// Adds a participant, for tests of the readers.
    #[cfg(any(test, feature = "test-support"))]
    pub fn with_participant(mut self, id: u32) -> Self {
        self.participants.insert(id);
        self
    }

    /// True while the running event withholds any actor.
    pub fn active(&self) -> bool {
        self.own_hidden || self.word() & (MODE_HIDES_OTHER_PCS | MODE_HIDES_NON_PARTICIPANTS) != 0
    }

    fn word(&self) -> u16 {
        self.mode | self.server_mode
    }

    /// Whether the running event lists the server id as a participant. A mount
    /// takes part with its rider.
    pub fn participates(&self, id: u32) -> bool {
        self.in_event && self.participants.contains(&rider_or_self(id))
    }

    /// Whether the own player takes part in the running event. The session reports the own
    /// id as a participant in the step the own actor is admitted, which the reference marks
    /// by setting the own-actor participant flag.
    pub fn self_participates(&self, table: &EntityTable) -> bool {
        self.in_event
            && table
                .self_id()
                .is_some_and(|id| self.participants.contains(&id))
    }

    /// Whether the running event withholds the own character.
    pub fn withholds_own(&self) -> bool {
        self.own_hidden
    }

    /// Whether the running event's script has started. An event that still waits for the
    /// arrival, its King NPCs or its participants has not.
    pub fn script_started(&self) -> bool {
        self.script_started
    }

    /// Ends the hide. Event end, zone change, disconnect and the session
    /// boundary all use this.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Whether this hide withholds the wire entity `id` of `kind`. Bit 0x02
    /// withholds another player character, and a mount goes with its rider.
    /// The server's hide flag withholds the local player and its mount. Bit 0x10 withholds an NPC,
    /// mob or pet that does not take part in the event.
    pub fn withholds(&self, table: &EntityTable, id: u32, kind: EntityKind) -> bool {
        match kind {
            EntityKind::Pc => {
                let rider = rider_or_self(id);
                table.self_id().is_some_and(|self_id| {
                    if self_id == rider {
                        self.own_hidden
                    } else {
                        self.word() & MODE_HIDES_OTHER_PCS != 0
                    }
                })
            }
            EntityKind::Npc | EntityKind::Mob | EntityKind::Pet => {
                self.word() & MODE_HIDES_NON_PARTICIPANTS != 0
                    && !self.participants.contains(&rider_or_self(id))
            }
            EntityKind::Other => false,
        }
    }
}

/// The rider of a mount actor, or the id itself for any other actor.
fn rider_or_self(id: u32) -> u32 {
    crate::scene::mount_actor_rider(id).unwrap_or(id)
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
/// Event control stays with [`kuluu_render_world::cutscene::CutsceneEventPlugin`]; this
/// plugin only decides which characters draw.
pub struct EventOtherPcPlugin;

impl Plugin for EventOtherPcPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<EventOtherPcHide>()
            .init_resource::<DistanceCullExempt>()
            .add_systems(
                Update,
                track_event_other_pcs.in_set(CutsceneSet::Presentation),
            );
    }
}

/// Whether a cue's actor is the local player.
fn is_own(actor: CutsceneActor, table: &EntityTable) -> bool {
    match actor {
        CutsceneActor::LocalPlayer => true,
        CutsceneActor::Entity { server_id } => table.self_id() == Some(server_id),
    }
}

/// Reads the event stream in order. A mode cue counts only inside an event
/// span, and each span starts from a zero word.
fn track_event_other_pcs(
    events: Res<EventLog>,
    table: Res<EntityTable>,
    scene: Option<Res<SceneState>>,
    mut cursor: Local<u64>,
    mut hide: ResMut<EventOtherPcHide>,
    mut exempt: ResMut<DistanceCullExempt>,
) {
    let total = events.pushed_total;
    let first_global = total.saturating_sub(events.recent.len() as u64);
    let mut next = hide.clone();
    for g in (*cursor).max(first_global)..total {
        match &events.recent[(g - first_global) as usize] {
            ViewerEvent::CutsceneStarted { .. } => {
                next = EventOtherPcHide {
                    in_event: true,
                    ..EventOtherPcHide::default()
                };
            }
            ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode { mode },
            } if next.in_event => next.mode = *mode,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ServerMode { mode },
            } if next.in_event => next.server_mode = *mode,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::EventParticipant { server_id },
            } if next.in_event => {
                // The own admission comes alone, before the participant walk. The start then
                // names every participant, the own character again for a zone-in event.
                let newly_named = next.participants.insert(*server_id);
                let own_admission = newly_named && table.self_id() == Some(*server_id);
                next.script_started |= !own_admission;
            }
            ViewerEvent::Cutscene {
                cue:
                    CutsceneCue::ActorHide {
                        target,
                        hide: false,
                    },
            } if next.in_event && is_own(*target, &table) => next.own_shown = true,
            ViewerEvent::CutsceneEnded
            | ViewerEvent::ZoneChanged { .. }
            | ViewerEvent::Disconnected { .. } => next.clear(),
            _ => {}
        }
    }
    *cursor = total;
    next.own_hidden = !next.own_shown
        && next.self_participates(&table)
        && scene.is_some_and(|scene| scene.snapshot.self_hide_flag);
    if *hide != next {
        // The distance cull reads actor ids, so each mount has its own entry.
        exempt.0 = next
            .participants
            .iter()
            .flat_map(|&id| [id, crate::scene::mount_actor_id(id)])
            .collect();
    }
    hide.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_core::snapshot::SceneState;

    const SELF_ID: u32 = 7;
    const OTHER_ID: u32 = 8;
    /// Hantileon, a participant of zone 230 event 821.
    const PARTICIPANT_ID: u32 = 0x010E_6112;
    /// Zone 53 Halshaob event 300's mode word.
    const EVENT_300_MODE: u16 = 0x2013;

    fn app() -> App {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<SceneState>()
            .init_resource::<EventLog>()
            .init_resource::<EntityTable>()
            .configure_sets(
                Update,
                (CutsceneSet::Control, CutsceneSet::Presentation).chain(),
            )
            .add_plugins(EventOtherPcPlugin);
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
    fn the_distance_cull_exempts_the_participants_until_the_event_ends() {
        let mut app = app();
        start(&mut app, 0);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::EventParticipant {
                    server_id: PARTICIPANT_ID,
                },
            },
        );
        app.update();
        let exempt = |app: &App| app.world().resource::<DistanceCullExempt>().0.clone();
        let mount = crate::scene::mount_actor_id(PARTICIPANT_ID);
        assert_eq!(exempt(&app), [PARTICIPANT_ID, mount].into());
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert!(exempt(&app).is_empty(), "event end");
    }

    #[test]
    fn the_own_player_participates_from_its_admission_cue_until_the_span_clears() {
        let mut app = app();
        let part = |app: &App| {
            let table = app.world().resource::<EntityTable>();
            app.world()
                .resource::<EventOtherPcHide>()
                .self_participates(table)
        };
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 300 });
        app.update();
        assert!(!part(&app), "event started, own actor not admitted");
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::EventParticipant { server_id: SELF_ID },
            },
        );
        app.update();
        assert!(part(&app), "own admission");
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert!(!part(&app), "event end");
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 300 });
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::EventParticipant { server_id: SELF_ID },
            },
        );
        push(
            &mut app,
            ViewerEvent::ZoneChanged {
                from: Some(230),
                to: 31,
            },
        );
        app.update();
        assert!(!part(&app), "zone change");
    }

    #[test]
    fn the_script_starts_with_the_participants_and_not_with_the_own_admission() {
        let mut app = app();
        let started = |app: &App| app.world().resource::<EventOtherPcHide>().script_started();
        let name = |app: &mut App, server_id: u32| {
            push(
                app,
                ViewerEvent::Cutscene {
                    cue: CutsceneCue::EventParticipant { server_id },
                },
            );
            app.update();
        };
        for named_at_start in [SELF_ID, PARTICIPANT_ID] {
            push(&mut app, ViewerEvent::CutsceneStarted { event_id: 367 });
            app.update();
            assert!(!started(&app), "queued");
            name(&mut app, SELF_ID);
            assert!(!started(&app), "own admission");
            name(&mut app, named_at_start);
            assert!(started(&app), "{named_at_start:#x}");
        }
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert!(!started(&app), "event end");
    }

    #[test]
    fn the_event_mode_hides_other_pcs_and_non_participants() {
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
        for kind in [EntityKind::Npc, EntityKind::Pet, EntityKind::Mob] {
            assert!(hides(&app, OTHER_ID, kind), "{kind:?} takes no part");
        }
        assert!(!hides(&app, OTHER_ID, EntityKind::Other), "objects stay");
    }

    #[test]
    fn a_participant_stays_drawn() {
        let mut app = app();
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 821 });
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::EventParticipant {
                    server_id: PARTICIPANT_ID,
                },
            },
        );
        start(&mut app, EVENT_300_MODE);
        assert!(hides(&app, PARTICIPANT_ID, EntityKind::Npc), "a new event");
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::EventParticipant {
                    server_id: PARTICIPANT_ID,
                },
            },
        );
        app.update();
        assert!(!hides(&app, PARTICIPANT_ID, EntityKind::Npc));
        assert!(hides(&app, OTHER_ID, EntityKind::Npc));
    }

    #[test]
    fn bit_0x02_alone_keeps_npcs_and_pets() {
        let mut app = app();
        start(&mut app, 0x2003);
        assert!(hides(&app, OTHER_ID, EntityKind::Pc));
        for kind in [EntityKind::Npc, EntityKind::Pet, EntityKind::Mob] {
            assert!(!hides(&app, OTHER_ID, kind), "{kind:?}");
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
            app.world().resource::<EventOtherPcHide>(),
            &EventOtherPcHide::default()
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

    /// Zone 4 event 14, the Manaclipper departure: the server's mode word.
    const DEPARTURE_MODE: u16 = 0x010B;

    fn server_mode(app: &mut App, mode: u16) {
        push(app, ViewerEvent::CutsceneStarted { event_id: 14 });
        push(
            app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ServerMode { mode },
            },
        );
        app.update();
    }

    fn set_hide_flag(app: &mut App, hide: bool) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_hide_flag = hide;
        app.update();
    }

    #[test]
    fn the_server_mode_word_withholds_other_pcs_without_a_mode_cue() {
        let mut app = app();
        server_mode(&mut app, DEPARTURE_MODE);
        assert!(hides(&app, OTHER_ID, EntityKind::Pc));
        assert!(!hides(&app, OTHER_ID, EntityKind::Npc), "bit 0x10 clear");
        assert!(!hides(&app, SELF_ID, EntityKind::Pc), "no own hide flag");
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::LocalMode { mode: 0x2010 },
            },
        );
        app.update();
        assert!(hides(&app, OTHER_ID, EntityKind::Pc), "the words combine");
        assert!(hides(&app, OTHER_ID, EntityKind::Npc));
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc), "event end");
        push(&mut app, ViewerEvent::CutsceneStarted { event_id: 15 });
        app.update();
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc), "a new event");
    }

    #[test]
    fn the_own_hide_flag_withholds_the_own_player_during_an_event() {
        let mut app = app();
        set_hide_flag(&mut app, true);
        assert!(!hides(&app, SELF_ID, EntityKind::Pc), "no event");
        server_mode(&mut app, 0x0109);
        assert!(!hides(&app, SELF_ID, EntityKind::Pc), "not admitted");
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::EventParticipant { server_id: SELF_ID },
            },
        );
        app.update();
        assert!(hides(&app, SELF_ID, EntityKind::Pc), "admitted");
        assert!(hides(
            &app,
            crate::scene::mount_actor_id(SELF_ID),
            EntityKind::Pc
        ));
        assert!(!hides(&app, OTHER_ID, EntityKind::Pc), "bit 0x02 clear");
        set_hide_flag(&mut app, false);
        assert!(!hides(&app, SELF_ID, EntityKind::Pc), "flag cleared");
        set_hide_flag(&mut app, true);
        push(
            &mut app,
            ViewerEvent::Cutscene {
                cue: CutsceneCue::ActorHide {
                    target: CutsceneActor::LocalPlayer,
                    hide: false,
                },
            },
        );
        app.update();
        assert!(!hides(&app, SELF_ID, EntityKind::Pc), "the script shows it");
        push(&mut app, ViewerEvent::CutsceneEnded);
        app.update();
        assert!(!hides(&app, SELF_ID, EntityKind::Pc), "event end");
    }
}
