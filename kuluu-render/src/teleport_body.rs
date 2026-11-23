//! Baseline body visibility of the local player during a Home Point teleport.
//!
//! Observed reference rule (pinned reference 4cb22de, game 30261102_0, baseline profile;
//! docs/home-point-teleport-observations-20261120.json, Beads issue kuluu-next-zdd.68):
//!
//! * At departure the local body fades inside the blue-white effect and is absent by about
//!   2.5 s after the answer. The crystal and the ground stay drawn.
//! * After the scene fade, the effect at the destination surrounds a body that returns
//!   translucent and then solid.
//!
//! The teleport script is event number [`TELEPORT_EVENT`]. It plays one self scheduler
//! routine before the server relocates the player and one after. [`BaselineTeleportBodyPlugin`] hides and
//! restores the body through [`WholeActorFade`], which
//! [`crate::actor_arrival::BaselineActorFadePlugin`] draws. The effect itself is the
//! scheduler routine the session already plays. The plugin owns only the body.
//!
//! The delay before the departure fade is not observed to the frame. Unresolved: the exact
//! start of the reference fade and the length of its arrival ramp.
//!
//! The cutscene end, a zone change and a disconnect remove the departure fade, so the body
//! never stays hidden. Other events leave the body alone.

use bevy::prelude::*;
use kuluu_snapshot::{CutsceneActor, CutsceneCue, ViewerEvent};

use crate::actor_arrival::{ActorArrivalSystems, WholeActorFade, WholeActorFadeKind};
use crate::components::IsSelf;
use crate::ffxi_actor_render::FfxiRenderRoot;
use crate::snapshot::EventLog;

/// Event number of the Home Point teleport script. The session joins it to the triggering
/// entity in the low 16 bits of the cutscene event id.
pub const TELEPORT_EVENT: u16 = 8701;

/// Seconds from the departure motion to the start of the body fade.
const DEPARTURE_DELAY_SECS: f32 = 0.8;

/// The self motion key of the teleport script.
const MOTION_KEY: [u8; 4] = *b"main";

/// Baseline presentation of the local body during a Home Point teleport.
pub struct BaselineTeleportBodyPlugin;

impl Plugin for BaselineTeleportBodyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TeleportBody>()
            .add_systems(Update, drive_teleport_body.after(ActorArrivalSystems));
    }
}

/// What the body does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyStep {
    /// The departure motion started. The fade follows after its delay.
    Depart,
    /// The arrival motion started. The body returns.
    Arrive,
    /// The event or the zone ended. Nothing stays hidden.
    Clear,
}

/// Progress through one teleport script.
#[derive(Resource, Debug, Default)]
pub struct TeleportBody {
    in_teleport: bool,
    motions: u8,
    /// Seconds until the departure fade starts.
    departure_in: Option<f32>,
    /// Seconds since the departure fade started. The body stays hidden until arrival or the
    /// end of the event, so a look publication that replaces the fade is answered by a new
    /// one at the same point of the ramp.
    hidden_for: Option<f32>,
}

impl TeleportBody {
    /// Advances the script state by one viewer event.
    pub fn on_event(&mut self, event: &ViewerEvent) -> Option<BodyStep> {
        match event {
            ViewerEvent::CutsceneStarted { event_id } => {
                self.in_teleport = (*event_id & 0xFFFF) as u16 == TELEPORT_EVENT;
                self.motions = 0;
                None
            }
            ViewerEvent::Cutscene { cue } if self.in_teleport && is_self_motion(cue) => {
                tracing::debug!(target: "teleport_body", ?cue, "teleport self motion");
                self.motions = self.motions.saturating_add(1);
                Some(if self.motions == 1 {
                    BodyStep::Depart
                } else {
                    BodyStep::Arrive
                })
            }
            ViewerEvent::Cutscene { cue } if self.in_teleport => {
                tracing::debug!(target: "teleport_body", ?cue, "teleport script cue");
                None
            }
            ViewerEvent::CutsceneEnded
            | ViewerEvent::ZoneChanged { .. }
            | ViewerEvent::Disconnected { .. } => {
                let was = self.in_teleport || self.hidden_for.is_some();
                *self = Self::default();
                was.then_some(BodyStep::Clear)
            }
            _ => None,
        }
    }
}

/// Whether `cue` plays the teleport motion on the local player. The script loads the
/// routine `main` out of a scheduler DAT for it, once at departure and once at arrival.
fn is_self_motion(cue: &CutsceneCue) -> bool {
    matches!(
        cue,
        CutsceneCue::Scheduler {
            actor: CutsceneActor::LocalPlayer,
            tag: MOTION_KEY,
            ..
        }
    )
}

fn drive_teleport_body(
    time: Res<Time>,
    events: Res<EventLog>,
    mut cursor: Local<u64>,
    mut state: ResMut<TeleportBody>,
    mut commands: Commands,
    selves: Query<(Entity, &FfxiRenderRoot, Option<&WholeActorFade>), With<IsSelf>>,
) {
    let total = events.pushed_total;
    let first = total.saturating_sub(events.recent.len() as u64);
    let mut steps = Vec::new();
    for g in (*cursor).max(first)..total {
        steps.extend(state.on_event(&events.recent[(g - first) as usize]));
    }
    *cursor = total;
    let Ok((wire, root, fade)) = selves.single() else {
        return;
    };
    for step in steps {
        tracing::debug!(target: "teleport_body", ?step, "teleport body step");
        match step {
            BodyStep::Depart => state.departure_in = Some(DEPARTURE_DELAY_SECS),
            BodyStep::Arrive => {
                state.departure_in = None;
                state.hidden_for = None;
                commands.entity(wire).insert(WholeActorFade {
                    elapsed: 0.0,
                    actor_root: root.0,
                    kind: WholeActorFadeKind::Arrival,
                });
            }
            BodyStep::Clear => {
                if fade.is_some_and(|fade| fade.kind == WholeActorFadeKind::Departure) {
                    commands.entity(wire).remove::<WholeActorFade>();
                }
            }
        }
    }
    let dt = time.delta_secs();
    if let Some(left) = state.departure_in.as_mut() {
        *left -= dt;
        if *left <= 0.0 {
            state.departure_in = None;
            state.hidden_for = Some(0.0);
        }
    } else if let Some(hidden) = state.hidden_for.as_mut() {
        *hidden += dt;
    }
    if let Some(hidden) = state.hidden_for {
        let present = fade.is_some_and(|fade| {
            fade.kind == WholeActorFadeKind::Departure && fade.actor_root == root.0
        });
        if !present {
            tracing::debug!(target: "teleport_body", hidden, ?root, fade = ?fade.map(|f| (f.kind, f.actor_root)), "departure fade (re)started");
            commands.entity(wire).insert(WholeActorFade {
                elapsed: hidden,
                actor_root: root.0,
                kind: WholeActorFadeKind::Departure,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn started(event: u16) -> ViewerEvent {
        ViewerEvent::CutsceneStarted {
            event_id: (0x0100_0000u32 << 16) | u32::from(event),
        }
    }

    fn motion(actor: CutsceneActor) -> ViewerEvent {
        ViewerEvent::Cutscene {
            cue: CutsceneCue::Scheduler {
                dat_id: 70611,
                actor,
                partner: actor,
                tag: MOTION_KEY,
                duration: 0,
            },
        }
    }

    #[test]
    fn the_teleport_script_departs_then_arrives_then_clears() {
        let mut body = TeleportBody::default();
        assert_eq!(body.on_event(&started(TELEPORT_EVENT)), None);
        assert_eq!(
            body.on_event(&motion(CutsceneActor::LocalPlayer)),
            Some(BodyStep::Depart)
        );
        assert_eq!(
            body.on_event(&motion(CutsceneActor::LocalPlayer)),
            Some(BodyStep::Arrive)
        );
        assert_eq!(
            body.on_event(&ViewerEvent::CutsceneEnded),
            Some(BodyStep::Clear)
        );
    }

    #[test]
    fn other_events_and_other_actors_leave_the_body_alone() {
        let mut body = TeleportBody::default();
        body.on_event(&started(8700));
        assert_eq!(body.on_event(&motion(CutsceneActor::LocalPlayer)), None);
        assert_eq!(body.on_event(&ViewerEvent::CutsceneEnded), None);
        body.on_event(&started(TELEPORT_EVENT));
        assert_eq!(
            body.on_event(&motion(CutsceneActor::Entity { server_id: 5 })),
            None
        );
    }

    fn app_with_self() -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<EventLog>()
            .add_plugins(BaselineTeleportBodyPlugin);
        let root = app.world_mut().spawn_empty().id();
        let wire = app.world_mut().spawn((IsSelf, FfxiRenderRoot(root))).id();
        (app, wire)
    }

    fn push(app: &mut App, event: ViewerEvent) {
        let mut log = app.world_mut().resource_mut::<EventLog>();
        log.recent.push_back(event);
        log.pushed_total += 1;
    }

    fn step(app: &mut App, secs: f32) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(secs));
        app.update();
    }

    fn kind(app: &App, wire: Entity) -> Option<WholeActorFadeKind> {
        app.world()
            .get::<WholeActorFade>(wire)
            .map(|fade| fade.kind)
    }

    #[test]
    fn the_body_fades_out_after_the_departure_delay_and_returns_on_arrival() {
        let (mut app, wire) = app_with_self();
        push(&mut app, started(TELEPORT_EVENT));
        push(&mut app, motion(CutsceneActor::LocalPlayer));
        step(&mut app, 0.1);
        assert_eq!(kind(&app, wire), None, "the fade waits for its delay");
        step(&mut app, DEPARTURE_DELAY_SECS);
        assert_eq!(kind(&app, wire), Some(WholeActorFadeKind::Departure));
        push(&mut app, motion(CutsceneActor::LocalPlayer));
        step(&mut app, 0.0);
        assert_eq!(kind(&app, wire), Some(WholeActorFadeKind::Arrival));
    }

    #[test]
    fn a_look_publication_during_the_departure_does_not_bring_the_body_back() {
        let (mut app, wire) = app_with_self();
        push(&mut app, started(TELEPORT_EVENT));
        push(&mut app, motion(CutsceneActor::LocalPlayer));
        step(&mut app, DEPARTURE_DELAY_SECS + 0.1);
        app.world_mut().entity_mut(wire).insert(WholeActorFade {
            elapsed: 0.0,
            actor_root: Entity::PLACEHOLDER,
            kind: WholeActorFadeKind::Arrival,
        });
        step(&mut app, 0.1);
        let fade = app.world().get::<WholeActorFade>(wire).unwrap();
        assert_eq!(fade.kind, WholeActorFadeKind::Departure);
        assert!(fade.elapsed >= 0.1, "the ramp resumes where it was");
    }

    #[test]
    fn ending_the_event_mid_departure_restores_the_body() {
        let (mut app, wire) = app_with_self();
        push(&mut app, started(TELEPORT_EVENT));
        push(&mut app, motion(CutsceneActor::LocalPlayer));
        step(&mut app, DEPARTURE_DELAY_SECS + 0.1);
        assert_eq!(kind(&app, wire), Some(WholeActorFadeKind::Departure));
        push(&mut app, ViewerEvent::CutsceneEnded);
        step(&mut app, 0.0);
        assert_eq!(kind(&app, wire), None);
    }
}
