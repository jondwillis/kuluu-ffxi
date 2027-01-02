//! The stages that set a value of the routine's actor
//! (docs/charts/effects-stages-and-commands-ignored.md, "Body stages").

use std::collections::HashMap;

use bevy::prelude::*;
use ffxi_dat::scheduler::{BodyStage, StageKind};
use kuluu_render_actors::body_scene_shift::BodySceneShift;
use kuluu_render_actors::ffxi_actor_render::FfxiRenderRoot;
use kuluu_render_actors::lock_target_anchor::{CameraPoint, LockPoint};
pub use kuluu_render_actors::look_resolver::AutoRunStartsOff;
use kuluu_render_actors::look_resolver::PC_LOOK_RACES;
use kuluu_render_actors::model_slot_visibility::RestingWeapons;
use kuluu_render_core::frame_clock::ROUTINE_FPS;
use kuluu_render_core::nameplate_locator::{AnchorLift, MarkerPoint};
use kuluu_snapshot::EntityLook;

use super::{skeleton_race_byte, ActiveSchedulers, SchedulerStageEvent};

/// Marks a tracked actor whose next death runs `1ead` in place of `dead`.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecondDeathRoutine;

/// Marks a tracked actor whose landing feet all make a step, also in a pose without travel.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ForcedSteps {
    frames_left: f32,
    /// The routine that ran the stage.
    routine: u64,
}

/// Ends each [`ForcedSteps`] with its stage, or earlier with its routine.
pub fn end_forced_steps(
    time: Res<Time>,
    mut steps: Query<(Entity, &mut ForcedSteps, Option<&ActiveSchedulers>)>,
    mut commands: Commands,
) {
    for (entity, mut forced, routines) in &mut steps {
        forced.frames_left -= time.delta_secs() * ROUTINE_FPS;
        let runs = routines.is_some_and(|routines| routines.runs_instance(forced.routine));
        if forced.frames_left <= 0.0 || !runs {
            commands.entity(entity).try_remove::<ForcedSteps>();
        }
    }
}

/// The race that a routine gave to a tracked actor whose look is a model id.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyRace(pub u8);

/// The race byte that keys the action files of an actor. The race of a routine replaces the one
/// of a model look, and server updates do not reset it. An equipped look keeps its own race.
pub(super) fn action_race(look: &EntityLook, race: Option<&BodyRace>) -> Option<u8> {
    match (look, race) {
        (EntityLook::Standard { .. }, Some(race)) => Some(race.0),
        _ => skeleton_race_byte(look),
    }
}

/// The race whose emote files an actor plays, or `None` for no race file. An equipped look keeps
/// its race, and a byte past the last playable race counts as the first. A model look needs the
/// alter ego flag and a playable race from its routine
/// (docs/charts/trust-emote-race-files.md).
pub(super) fn emote_race(
    look: &EntityLook,
    body_race: Option<&BodyRace>,
    trust: bool,
) -> Option<u8> {
    match look {
        EntityLook::Equipped { race, .. } if *race > *PC_LOOK_RACES.end() => {
            Some(*PC_LOOK_RACES.start())
        }
        EntityLook::Equipped { race, .. } => Some(*race),
        EntityLook::Standard { .. } => {
            action_race(look, body_race).filter(|race| trust && PC_LOOK_RACES.contains(race))
        }
        _ => None,
    }
}

/// The base of the emote files that an actor without a race shares with its kind, or `None`
/// for an actor whose emotes have no motion: NPC model 24, and the automaton models
/// (docs/charts/trust-emote-race-files.md).
pub(super) fn shared_emote_base(look: &EntityLook) -> Option<u32> {
    const SHARED_NPC_MODEL: u16 = 24;
    const SHARED_NPC_BASE: u32 = 57_305;
    const AUTOMATON_BASE: u32 = 57_241;
    match look {
        EntityLook::Standard {
            modelid: SHARED_NPC_MODEL,
        } => Some(SHARED_NPC_BASE),
        EntityLook::InitializedAppearance {
            modelid: 1976..=1995 | 2003..=2010,
        } => Some(AUTOMATON_BASE),
        _ => None,
    }
}

/// Applies each [`BodyStage`] to the actor of its routine, or to the target of a routine whose
/// stage names it.
///
/// The auto-run starts of a model come before its `init` routine, so this runs after them: the
/// first model of an actor always starts its effects, whatever its `init` sets.
pub fn apply_body_stages(
    mut events: MessageReader<SchedulerStageEvent>,
    q_root: Query<&FfxiRenderRoot>,
    q_shift: Query<&BodySceneShift>,
    mut commands: Commands,
) {
    let mut shifts: HashMap<Entity, BodySceneShift> = HashMap::new();
    for ev in events.read() {
        let StageKind::Body(stage) = ev.stage.stage.kind else {
            continue;
        };
        let mut actor = commands.entity(ev.actor);
        match stage {
            BodyStage::SceneShift { target, end } => {
                let owner = if target { ev.target } else { Some(ev.actor) };
                if let Some(owner) = owner {
                    shifts
                        .entry(owner)
                        .or_insert_with(|| q_shift.get(owner).copied().unwrap_or_default())
                        .start(end.get(), ev.stage.stage.duration_u32());
                }
            }
            BodyStage::AutoRunStarts { off: true } => {
                actor.try_insert(AutoRunStartsOff);
            }
            BodyStage::AutoRunStarts { off: false } => {
                actor.try_remove::<AutoRunStartsOff>();
            }
            BodyStage::MarkerReference(reference) => {
                if let Ok(root) = q_root.get(ev.actor) {
                    actor.try_insert(MarkerPoint {
                        reference,
                        root: root.0,
                        offset: None,
                    });
                }
            }
            BodyStage::LockPoint(reference) => {
                if let Ok(root) = q_root.get(ev.actor) {
                    actor.try_insert(LockPoint {
                        reference,
                        root: root.0,
                    });
                }
            }
            BodyStage::CameraPoint(reference) => {
                if let Ok(root) = q_root.get(ev.actor) {
                    actor.try_insert(CameraPoint {
                        reference,
                        root: root.0,
                    });
                }
            }
            BodyStage::AnchorLift(value) => {
                actor.try_insert(AnchorLift {
                    rise: -value.get(),
                    frames_left: ev.stage.stage.duration_u32() as f32,
                    routine: ev.identity.routine_instance,
                });
            }
            BodyStage::DeathRoutine { second: true } => {
                actor.try_insert(SecondDeathRoutine);
            }
            BodyStage::DeathRoutine { second: false } => {
                actor.try_remove::<SecondDeathRoutine>();
            }
            BodyStage::ForcedSteps => {
                actor.try_insert(ForcedSteps {
                    frames_left: ev.stage.stage.duration_u32() as f32,
                    routine: ev.identity.routine_instance,
                });
            }
            BodyStage::RestingWeapons { shown: true } => {
                actor.try_insert(RestingWeapons);
            }
            BodyStage::RestingWeapons { shown: false } => {
                actor.try_remove::<RestingWeapons>();
            }
            BodyStage::Race(0) => {
                actor.try_remove::<BodyRace>();
            }
            BodyStage::Race(race) => {
                actor.try_insert(BodyRace(race));
            }
            // The model dispatch reads the size from `init`, the only routine that sets it.
            BodyStage::Size(_) => {}
        }
    }
    for (owner, shift) in shifts {
        if let Ok(mut owner) = commands.get_entity(owner) {
            owner.try_insert(shift);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::scheduler::{Scheduler, SCHEDULER_HEADER_LEN};

    fn app() -> (App, Entity) {
        let mut app = App::new();
        app.add_message::<SchedulerStageEvent>()
            .add_systems(Update, apply_body_stages);
        let actor = app.world_mut().spawn_empty().id();
        (app, actor)
    }

    fn fire(app: &mut App, actor: Entity, opcode: u8, duration: i16, value: u32) {
        let mut body = vec![0u8; SCHEDULER_HEADER_LEN];
        body.extend_from_slice(&[opcode, 3, 0, 0, 0, 0]);
        body.extend_from_slice(&duration.to_le_bytes());
        body.extend_from_slice(&value.to_le_bytes());
        let stage = Scheduler::parse(*b"init", &body).unwrap().stages[0];
        app.world_mut().write_message(SchedulerStageEvent {
            identity: Default::default(),
            actor,
            target: None,
            stage,
            scheduler: *b"init",
        });
        app.update();
    }

    #[test]
    fn the_auto_run_flag_lasts_until_a_stage_clears_it() {
        const AUTO_RUN_STARTS: u8 = 0x9A;
        let (mut app, actor) = app();
        let off = |app: &App| app.world().get::<AutoRunStartsOff>(actor).is_some();
        fire(&mut app, actor, AUTO_RUN_STARTS, 0, 1);
        assert!(off(&app));
        app.update();
        assert!(off(&app));
        fire(&mut app, actor, AUTO_RUN_STARTS, 0, 0);
        assert!(!off(&app));
    }

    #[test]
    fn the_marker_and_lift_stages_set_the_anchors_of_their_actor() {
        const MARKER_REFERENCE: u8 = 0x9E;
        const ANCHOR_LIFT: u8 = 0xB4;
        let (mut app, actor) = app();
        fire(&mut app, actor, MARKER_REFERENCE, 0, 30);
        assert!(app.world().get::<MarkerPoint>(actor).is_none(), "no model");
        let root = app.world_mut().spawn_empty().id();
        app.world_mut()
            .entity_mut(actor)
            .insert(FfxiRenderRoot(root));
        fire(&mut app, actor, MARKER_REFERENCE, 0, 30);
        let point = app.world().get::<MarkerPoint>(actor).unwrap();
        assert_eq!((point.reference, point.root), (30, root));
        const LOCK_POINT: u8 = 0xAD;
        const CAMERA_POINT: u8 = 0xBD;
        fire(&mut app, actor, LOCK_POINT, 0, 2);
        fire(&mut app, actor, CAMERA_POINT, 0, 31);
        assert_eq!(
            app.world().get::<LockPoint>(actor),
            Some(&LockPoint { reference: 2, root })
        );
        assert_eq!(
            app.world().get::<CameraPoint>(actor),
            Some(&CameraPoint {
                reference: 31,
                root
            })
        );
        fire(&mut app, actor, ANCHOR_LIFT, 600, (-1.5f32).to_bits());
        let lift = app.world().get::<AnchorLift>(actor).unwrap();
        assert_eq!((lift.rise, lift.frames_left), (1.5, 600.0));
    }

    #[test]
    fn the_scene_shift_stages_bend_the_picture_of_the_caster_or_of_the_target() {
        const ON_CASTER: u8 = 0x48;
        const ON_TARGET: u8 = 0x49;
        let (mut app, actor) = app();
        let shift = |app: &App, entity| {
            let bend = app.world().get::<BodySceneShift>(entity)?;
            bend.shift()
        };
        fire(&mut app, actor, ON_TARGET, 0, 0.5f32.to_bits());
        assert_eq!(shift(&app, actor), None, "the routine has no target");
        fire(&mut app, actor, ON_CASTER, 0, 0.5f32.to_bits());
        assert_eq!(shift(&app, actor), Some(0.5));
        fire(&mut app, actor, ON_CASTER, 60, 0.0f32.to_bits());
        assert_eq!(
            shift(&app, actor),
            Some(0.5),
            "it starts from the value now"
        );
        fire(&mut app, actor, ON_CASTER, 0, 0.0f32.to_bits());
        assert_eq!(shift(&app, actor), None);
    }

    #[test]
    fn the_resting_weapons_stay_until_a_stage_ends_them() {
        const RESTING_WEAPONS: u8 = 0xB6;
        let (mut app, actor) = app();
        fire(&mut app, actor, RESTING_WEAPONS, 0, 1);
        assert!(app.world().get::<RestingWeapons>(actor).is_some());
        app.update();
        assert!(app.world().get::<RestingWeapons>(actor).is_some());
        fire(&mut app, actor, RESTING_WEAPONS, 0, 0);
        assert!(app.world().get::<RestingWeapons>(actor).is_none());
    }

    #[test]
    fn the_death_choice_stays_and_forced_steps_end_with_their_routine() {
        const DEATH_ROUTINE: u8 = 0xAC;
        const FORCED_STEPS: u8 = 0xBC;
        let (mut app, actor) = app();
        app.init_resource::<Time>();
        fire(&mut app, actor, DEATH_ROUTINE, 0, 1);
        fire(&mut app, actor, FORCED_STEPS, 436, 0);
        assert!(app.world().get::<SecondDeathRoutine>(actor).is_some());
        assert!(app.world().get::<ForcedSteps>(actor).is_some());
        app.add_systems(Update, end_forced_steps);
        app.update();
        assert!(app.world().get::<ForcedSteps>(actor).is_none());
        fire(&mut app, actor, DEATH_ROUTINE, 0, 0);
        assert!(app.world().get::<SecondDeathRoutine>(actor).is_none());
    }

    #[test]
    fn the_emote_race_of_a_model_look_needs_the_alter_ego_flag_and_a_race() {
        let model = EntityLook::Standard { modelid: 3028 };
        let galka = BodyRace(8);
        assert_eq!(emote_race(&model, Some(&galka), true), Some(8));
        assert_eq!(emote_race(&model, Some(&galka), false), None);
        assert_eq!(emote_race(&model, None, true), None);
        assert_eq!(emote_race(&model, Some(&BodyRace(9)), true), None);
        let equipped = |race| EntityLook::Equipped {
            face: 0,
            race,
            head: 0,
            body: 0,
            hands: 0,
            legs: 0,
            feet: 0,
            main: 0,
            sub: 0,
            ranged: 0,
        };
        assert_eq!(emote_race(&equipped(6), None, false), Some(6));
        assert_eq!(emote_race(&equipped(9), None, false), Some(1));
        let variant = EntityLook::Appearance { modelid: 1 };
        assert_eq!(emote_race(&variant, Some(&galka), true), None);
    }

    #[test]
    fn a_trusts_own_race_keys_its_actions_and_an_equipped_look_keeps_its_race() {
        const BODY_RACE: u8 = 0xB7;
        let (mut app, actor) = app();
        fire(&mut app, actor, BODY_RACE, 0, 7);
        let race = app.world().get::<BodyRace>(actor).copied();
        assert_eq!(race, Some(BodyRace(7)));
        let trust = EntityLook::Standard { modelid: 3007 };
        assert_eq!(action_race(&trust, race.as_ref()), Some(7));
        assert_eq!(action_race(&trust, None), Some(0));
        let variant = EntityLook::Appearance { modelid: 1 };
        assert_eq!(action_race(&variant, race.as_ref()), None);
        fire(&mut app, actor, BODY_RACE, 0, 0);
        assert!(app.world().get::<BodyRace>(actor).is_none());
    }
}
