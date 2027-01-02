//! Model-slot props that an actor's routines show or hide.
//!
//! An NPC model can carry a prop mesh named `wep<slot>` (Gumbah's coupon sheet is `wep4`). The
//! model's `init` routine calls its `wof4` routine, a one-frame 0x75 SetModelVisibility stage,
//! to hide slot 4; an event routine shows the prop with `won4`. The reference draws no prop
//! until then (docs/event-mines-opening-live-observations.json, shot_pairs adv-19 to adv-21).
//! The toggle is a state: it outlives the routine that set it. It ends with the model: the
//! reference keeps it on the model object, so a new NPC model shows every slot
//! (docs/event36-actor-draw-causes-implement-084c-w297-20261225.json).
//! A stage writes its slot once, when it starts or its timed hide ends. A routine that leaves the
//! actor writes nothing, so an older routine's earlier stage does not come back.

use std::collections::HashSet;

use bevy::prelude::*;

use crate::ffxi_actor_render::{
    poll_load_actor_tasks, ActorLookPublished, FfxiRenderActor, FfxiRenderRoot,
};
use crate::routine_timeline::{ActiveSchedulers, CALL_BIRTH_TICKS, VISIBILITY_SLOTS};
use kuluu_render_core::components::WorldEntity;
use kuluu_render_core::snapshot::SceneState;
use kuluu_snapshot::{EntityKind, EntityLook};

/// The model's load routine.
const LOAD_ROUTINE: [u8; 4] = *b"init";

/// The s2c 0x00E status byte bit that the reference keeps as entity +0x120 bit 13.
const STATUS_SHOWS_WEAPONS_BIT: u8 = 0x01;

/// The slot a skeletal mesh named `wep<digit>` belongs to. Slot 2 is excluded: its default
/// hidden state is not observed for models with weapon meshes.
pub(crate) fn prop_slot_of_mesh_name(name: &str) -> Option<u8> {
    let digit = name.trim_end_matches(['\0', ' ']).strip_prefix("wep")?;
    match digit.parse::<u8>().ok()? {
        slot @ (0 | 1 | 3..=9) => Some(slot),
        _ => None,
    }
}

/// Marks a mesh child that draws the prop of one model slot.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ActorModelSlot(pub u8);

/// Marks a tracked actor whose routine keeps the hand weapons shown at rest: each idle, walk or
/// run motion that starts shows them, although the actor is not engaged (routine stage 0xB6).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestingWeapons;

type SlotFold = [Option<bool>; VISIBILITY_SLOTS];

/// What the stages of one running routine set so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RoutineFold {
    instance: u64,
    visibility: SlotFold,
    slot_hides: SlotFold,
}

/// Writes the slots of `fold` that differ from `last`.
fn take_changed(slots: &mut SlotFold, fold: SlotFold, last: SlotFold) {
    for (slot, (new, old)) in slots.iter_mut().zip(fold.into_iter().zip(last)) {
        if new.is_some() && new != old {
            *slot = new;
        }
    }
}

/// The slot states the actor's routines last set; `None` leaves the prop drawn.
#[derive(Component, Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ModelSlotToggles {
    pub slots: [Option<bool>; VISIBILITY_SLOTS],
    /// The 0xA3 slot-hide flag, separate from `slots`: a 0x75 show leaves it in place.
    pub slot_hides: [Option<bool>; VISIBILITY_SLOTS],
    /// The locomotion start count the restore last ran for.
    seen_locomotion_starts: u32,
    /// The model root whose load routine the restore already followed.
    load_followed: Option<Entity>,
    /// What each live routine folded to last frame. A slot takes a routine's fold only when it
    /// changes, so a stage of a running routine does not undo a later restore or routine.
    last_folds: Vec<RoutineFold>,
}

impl ModelSlotToggles {
    /// Takes the slots each live routine changed since its last fold, in routine order.
    fn take_folds(&mut self, folds: Vec<RoutineFold>) {
        for fold in &folds {
            let last = self
                .last_folds
                .iter()
                .find(|last| last.instance == fold.instance);
            let none = [None; VISIBILITY_SLOTS];
            take_changed(
                &mut self.slots,
                fold.visibility,
                last.map_or(none, |last| last.visibility),
            );
            take_changed(
                &mut self.slot_hides,
                fold.slot_hides,
                last.map_or(none, |last| last.slot_hides),
            );
        }
        self.last_folds = folds;
    }

    /// Restores for a new locomotion start of an engaged actor, or of one that
    /// [`shows_weapons_unengaged`] admits. On the first record of an unengaged actor the count
    /// only is taken: the start can be older than the hide that this pass folds.
    fn restore_on_motion_start(
        &mut self,
        starts: u32,
        engaged: bool,
        unengaged_show: bool,
        first_record: bool,
    ) {
        if starts == self.seen_locomotion_starts {
            return;
        }
        self.seen_locomotion_starts = starts;
        if engaged || (unengaged_show && !first_record) {
            restore_drawn_stance(&mut self.slots);
        }
    }

    /// Restores once after the first update of the load routine of model root `root`. The
    /// reference starts the idle motion on the frame after that update, so the start shows the
    /// hand weapons that the update hid (read live on model 2477).
    /// Kuluu's first idle start can precede the routine, so the order is applied here.
    fn restore_after_load(&mut self, root: Entity, unengaged_show: bool) {
        self.load_followed = Some(root);
        if unengaged_show {
            restore_drawn_stance(&mut self.slots);
        }
    }

    /// Whether the prop of `slot` is hidden by either flag.
    fn slot_hidden(&self, slot: u8) -> bool {
        let get = |flags: &[Option<bool>; VISIBILITY_SLOTS]| {
            flags.get(slot as usize).copied().flatten().unwrap_or(false)
        };
        get(&self.slots) || get(&self.slot_hides)
    }
}

/// A locomotion motion start of a drawn actor, or of one [`shows_weapons_unengaged`] admits,
/// shows the two hand weapons and hides the ranged one, over any 0x75 toggle (reference
/// 0x100C83C0). This is what returns the swords after a weapon skill: its duration 0 hides never
/// revert by themselves.
fn restore_drawn_stance(slots: &mut [Option<bool>; VISIBILITY_SLOTS]) {
    slots[0] = Some(false);
    slots[1] = Some(false);
    slots[2] = Some(true);
}

/// Whether a locomotion start shows the hand weapons of an actor that is not engaged
/// (reference 0x100C874C to 0x100C87E3). The reference reads the actor type byte +0xEE, which
/// the 0x00E look kind sets (`LookData::retail_type_of_look_size`): type 6 passes with no other
/// test, types 2 and 7 need the status bit. Type 0 also passes there, but Kuluu cannot tell an
/// equipped NPC's type 0 from type 1, so equipped looks and PCs are not admitted.
fn shows_weapons_unengaged(kind: EntityKind, look: Option<&EntityLook>, status: u8) -> bool {
    if kind == EntityKind::Pc {
        return false;
    }
    match look {
        Some(EntityLook::Appearance { .. }) => true,
        Some(EntityLook::Standard { .. } | EntityLook::InitializedAppearance { .. }) => {
            status & STATUS_SHOWS_WEAPONS_BIT != 0
        }
        _ => false,
    }
}

pub struct ModelSlotVisibilityPlugin;

impl Plugin for ModelSlotVisibilityPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ActorLookPublished>().add_systems(
            Update,
            (record_slot_toggles, apply_slot_toggles)
                .chain()
                .after(poll_load_actor_tasks),
        );
    }
}

fn record_slot_toggles(
    mut commands: Commands,
    actors: Query<
        (
            Entity,
            Option<&ActiveSchedulers>,
            Option<&ModelSlotToggles>,
            Option<&FfxiRenderRoot>,
            Has<RestingWeapons>,
        ),
        With<WorldEntity>,
    >,
    render_actors: Query<&FfxiRenderActor>,
    world_entities: Query<&WorldEntity>,
    scene: Option<Res<SceneState>>,
    published: Option<MessageReader<ActorLookPublished>>,
) {
    let replaced: HashSet<Entity> = published.map_or_else(HashSet::new, |mut published| {
        published
            .read()
            .filter(|look| look.npc_model_changed)
            .map(|look| look.wire_entity)
            .collect()
    });
    for (entity, scheds, current, root, resting_weapons) in &actors {
        let model_replaced = replaced.contains(&entity);
        // A finished routine stays listed for a time, and an actor with none can still hold
        // toggles that a model change or a locomotion start ends.
        if scheds.is_none() && current.is_none() {
            continue;
        }
        let mut next = if model_replaced {
            ModelSlotToggles::default()
        } else {
            current.cloned().unwrap_or_default()
        };
        let current_root = root.map(|root| root.0);
        let render = current_root.and_then(|root| render_actors.get(root).ok());
        let engaged = render.is_some_and(FfxiRenderActor::weapons_drawn);
        let mut folds = Vec::new();
        let mut load_ran = false;
        // The routines of a replaced model, its `init` among them, set nothing on the new one.
        let routines = scheds
            .into_iter()
            .flat_map(|scheds| &scheds.routines)
            .filter(|routine| routine.model_root.is_none_or(|of| Some(of) == current_root));
        for routine in routines {
            let frame = routine.current_frame();
            load_ran |= routine.name == LOAD_ROUTINE && frame >= CALL_BIRTH_TICKS;
            let mut fold = RoutineFold {
                instance: routine.instance,
                visibility: [None; VISIBILITY_SLOTS],
                slot_hides: [None; VISIBILITY_SLOTS],
            };
            routine.fold_visibility_state_at(frame, engaged, 1.0, &mut fold.visibility);
            routine.fold_slot_hide_state_at(frame, &mut fold.slot_hides);
            folds.push(fold);
        }
        next.take_folds(folds);
        if let (Some(render), Some(root)) = (render, current_root) {
            let starts = render.locomotion_starts;
            let new_start = starts != next.seen_locomotion_starts;
            let follows_load = load_ran && starts != 0 && next.load_followed != Some(root);
            if new_start || follows_load {
                let admitted = world_entities.get(entity).is_ok_and(|world| {
                    scene.as_deref().is_some_and(|scene| {
                        scene.snapshot.entities.iter().any(|e| {
                            e.id == world.id
                                && shows_weapons_unengaged(e.kind, e.look.as_ref(), e.status)
                        })
                    })
                });
                let unengaged_show = resting_weapons || admitted;
                next.restore_on_motion_start(starts, engaged, unengaged_show, current.is_none());
                if follows_load {
                    next.restore_after_load(root, unengaged_show);
                }
            }
        }
        if current != Some(&next) {
            commands.entity(entity).insert(next);
        }
    }
}

fn apply_slot_toggles(
    toggles: Query<&ModelSlotToggles>,
    parents: Query<&ChildOf>,
    mut props: Query<(Entity, &ActorModelSlot, &mut Visibility)>,
) {
    for (entity, slot, mut visibility) in &mut props {
        let owner = parents
            .iter_ancestors(entity)
            .find_map(|ancestor| toggles.get(ancestor).ok());
        let hidden = owner.is_some_and(|t| t.slot_hidden(slot.0));
        let want = if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        if *visibility != want {
            *visibility = want;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The equipment list drops slot identity: two identical swords are two entries of one file,
    // claimed main then sub, and the ranged file is the third weapon.
    #[test]
    fn weapon_meshes_are_named_by_equipment_order() {
        use crate::ffxi_actor_render::WeaponMeshSlots;
        let mut slots = WeaponMeshSlots::default();
        slots.files = vec![(10, 0..2), (500, 2..3), (500, 3..4), (900, 4..5)];
        slots.assign([Some(500), Some(500), Some(900)]);
        let named: Vec<_> = (0..5).map(|i| slots.slot_of(i)).collect();
        assert_eq!(named, [None, None, Some(0), Some(1), Some(2)]);
    }

    // The consumer hides a PC's weapon part while its slot state is hidden, and the ranged gun
    // (slot 2) is drawn again once the timed stage restores it.
    #[test]
    fn weapon_parts_follow_the_slot_state() {
        let mut app = App::new();
        app.add_systems(Update, apply_slot_toggles);
        let mut state = [None; VISIBILITY_SLOTS];
        state[0] = Some(true);
        state[2] = Some(true);
        let actor = app
            .world_mut()
            .spawn(ModelSlotToggles {
                slots: state,
                ..Default::default()
            })
            .id();
        let part = |app: &mut App, slot: u8| {
            app.world_mut()
                .spawn((ActorModelSlot(slot), Visibility::Inherited, ChildOf(actor)))
                .id()
        };
        let main = part(&mut app, 0);
        let sub = part(&mut app, 1);
        let gun = part(&mut app, 2);
        app.update();
        let vis = |app: &App, e| *app.world().get::<Visibility>(e).unwrap();
        assert_eq!(vis(&app, main), Visibility::Hidden);
        assert_eq!(vis(&app, sub), Visibility::Inherited);
        assert_eq!(vis(&app, gun), Visibility::Hidden);

        let mut restored = state;
        restored[2] = Some(false);
        app.world_mut().entity_mut(actor).insert(ModelSlotToggles {
            slots: restored,
            ..Default::default()
        });
        app.update();
        assert_eq!(vis(&app, gun), Visibility::Inherited);
        assert_eq!(vis(&app, main), Visibility::Hidden);
    }

    // The 0xA3 flag is separate from 0x75: a 0x75 show leaves an 0xA3 hide in place, and a 0xA3
    // show leaves a 0x75 hide.
    #[test]
    fn a_0x75_show_leaves_a_0xa3_hide() {
        let mut t = ModelSlotToggles::default();
        t.take_folds(vec![hide_fold(1, 3, true)]);
        assert!(t.slot_hidden(3));
        t.take_folds(vec![fold(2, 3, false)]);
        assert_eq!(t.slots[3], Some(false));
        assert!(t.slot_hidden(3));
        t.take_folds(vec![hide_fold(3, 3, false)]);
        assert!(!t.slot_hidden(3));
        t.take_folds(vec![fold(4, 4, true)]);
        assert!(t.slot_hidden(4));
    }

    /// Zone 261 event 36, actor 17846787: `sjof` hides `wep3` and `sjon` shows it 8 s later. Both
    /// have one 0xA3 stage and no length. The state outlives each routine.
    #[test]
    fn a_zero_length_routine_sets_its_slot() {
        use crate::routine_timeline::{
            tick_active_schedulers, ActiveScheduler, CutsceneMotionDone, SchedulerStageEvent,
        };
        use ffxi_dat::scheduler::{ModelVisibility, Scheduler, StageKind};
        const SET_SLOT_HIDE: u8 = 0xA3;
        const PLANT_SLOT: u8 = 3;
        const FRAME_SECS: f32 = 1.0 / 30.0;
        const BETWEEN_ROUTINES_SECS: f32 = 8.0;
        let slot_routine = |name: [u8; 4], hidden: bool| {
            let mut stage = crate::self_battle_status::tests::stage(
                0,
                StageKind::SetModelSlotHide,
                SET_SLOT_HIDE,
                0,
            );
            stage.stage.model_visibility = Some(ModelVisibility {
                hidden,
                slot: PLANT_SLOT.into(),
                if_engaged: false,
            });
            ActiveSchedulers::one(ActiveScheduler::from_scheduler(&Scheduler {
                name,
                stages: vec![stage],
            }))
        };
        let step = |app: &mut App, secs: f32| {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(secs));
            app.update();
        };
        let mut app = App::new();
        app.init_resource::<Time>()
            .add_message::<SchedulerStageEvent>()
            .add_message::<CutsceneMotionDone>()
            .add_systems(
                Update,
                (
                    tick_active_schedulers,
                    record_slot_toggles,
                    apply_slot_toggles,
                )
                    .chain(),
            );
        let actor = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 17_846_787,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Npc,
                },
                slot_routine(*b"sjof", true),
            ))
            .id();
        let plant = app
            .world_mut()
            .spawn((
                ActorModelSlot(PLANT_SLOT),
                Visibility::Inherited,
                ChildOf(actor),
            ))
            .id();
        let drawn = |app: &App| *app.world().get::<Visibility>(plant).unwrap();
        step(&mut app, FRAME_SECS);
        assert_eq!(drawn(&app), Visibility::Hidden);
        step(&mut app, BETWEEN_ROUTINES_SECS);
        assert!(app.world().get::<ActiveSchedulers>(actor).is_none());
        assert_eq!(drawn(&app), Visibility::Hidden);

        app.world_mut()
            .entity_mut(actor)
            .insert(slot_routine(*b"sjon", false));
        step(&mut app, FRAME_SECS);
        assert_eq!(drawn(&app), Visibility::Inherited);
        step(&mut app, BETWEEN_ROUTINES_SECS);
        assert_eq!(drawn(&app), Visibility::Inherited);
    }

    const FRAME_SECS: f32 = 1.0 / 30.0;
    /// Longer than a finished routine stays listed.
    const AFTER_ROUTINE_SECS: f32 = 8.0;
    const PLANT_SLOT: u8 = 3;
    const SET_VISIBILITY: u8 = 0x75;
    const SET_SLOT_HIDE: u8 = 0xA3;

    /// A routine of one slot stage on the plant slot, with no length.
    fn plant_routine(
        name: [u8; 4],
        raw_type: u8,
        hidden: bool,
    ) -> crate::routine_timeline::ActiveScheduler {
        use ffxi_dat::scheduler::{ModelVisibility, Scheduler, StageKind};
        let kind = if raw_type == SET_VISIBILITY {
            StageKind::SetModelVisibility
        } else {
            StageKind::SetModelSlotHide
        };
        let mut stage = crate::self_battle_status::tests::stage(0, kind, raw_type, 0);
        stage.stage.model_visibility = Some(ModelVisibility {
            hidden,
            slot: PLANT_SLOT.into(),
            if_engaged: false,
        });
        crate::routine_timeline::ActiveScheduler::from_scheduler(&Scheduler {
            name,
            stages: vec![stage],
        })
    }

    /// One wire actor whose model has a plant mesh, with a model root that a look can replace.
    struct LookRig {
        app: App,
        wire: Entity,
        root: Entity,
        plant: Entity,
    }

    impl LookRig {
        fn new() -> Self {
            let mut app = App::new();
            app.init_resource::<Time>()
                .add_message::<ActorLookPublished>()
                .add_message::<crate::routine_timeline::SchedulerStageEvent>()
                .add_message::<crate::routine_timeline::CutsceneMotionDone>()
                .add_systems(
                    Update,
                    (
                        crate::routine_timeline::tick_active_schedulers,
                        record_slot_toggles,
                        apply_slot_toggles,
                    )
                        .chain(),
                );
            let wire = app
                .world_mut()
                .spawn(WorldEntity {
                    id: 17_846_787,
                    act_index: 0,
                    kind: kuluu_snapshot::EntityKind::Npc,
                })
                .id();
            let (root, plant) = Self::spawn_model(&mut app, wire);
            Self {
                app,
                wire,
                root,
                plant,
            }
        }

        fn spawn_model(app: &mut App, wire: Entity) -> (Entity, Entity) {
            let world = app.world_mut();
            let root = world.spawn(ChildOf(wire)).id();
            let plant = world
                .spawn((
                    ActorModelSlot(PLANT_SLOT),
                    Visibility::Inherited,
                    ChildOf(root),
                ))
                .id();
            world.entity_mut(wire).insert(FfxiRenderRoot(root));
            (root, plant)
        }

        /// Runs the `init` of the current model, which hides the plant slot.
        fn run_init(&mut self) {
            let init = plant_routine(*b"init", SET_VISIBILITY, true).with_model_root(self.root);
            let mut wire = self.app.world_mut().entity_mut(self.wire);
            if let Some(mut scheds) = wire.get_mut::<ActiveSchedulers>() {
                scheds.push(init);
            } else {
                wire.insert(ActiveSchedulers::one(init));
            }
        }

        fn run_event(&mut self, name: [u8; 4], hidden: bool) {
            self.app
                .world_mut()
                .entity_mut(self.wire)
                .insert(ActiveSchedulers::one(plant_routine(
                    name,
                    SET_SLOT_HIDE,
                    hidden,
                )));
        }

        /// Replaces the model root and announces the new look.
        fn publish_new_look(&mut self, npc_model_changed: bool) {
            self.app.world_mut().despawn(self.root);
            (self.root, self.plant) = Self::spawn_model(&mut self.app, self.wire);
            self.app.world_mut().write_message(ActorLookPublished {
                wire_entity: self.wire,
                actor_root: self.root,
                seat_change_only: false,
                npc_model_changed,
            });
        }

        fn step(&mut self, secs: f32) {
            self.app
                .world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(secs));
            self.app.update();
        }

        fn drawn(&self) -> Visibility {
            *self.app.world().get::<Visibility>(self.plant).unwrap()
        }
    }

    /// Zone 261 event 36, actor 17846787: the `init` of the first model hides `wep3`, and the
    /// event then changes the model. The new model shows the slot until a routine hides it,
    /// also while the old `init` is still listed.
    #[test]
    fn an_npc_model_change_shows_every_slot_again() {
        for old_init_retired in [false, true] {
            let mut rig = LookRig::new();
            rig.run_init();
            rig.step(FRAME_SECS);
            assert_eq!(rig.drawn(), Visibility::Hidden);
            if old_init_retired {
                rig.step(AFTER_ROUTINE_SECS);
                assert!(rig.app.world().get::<ActiveSchedulers>(rig.wire).is_none());
            }
            rig.publish_new_look(true);
            rig.step(FRAME_SECS);
            assert_eq!(rig.drawn(), Visibility::Inherited, "{old_init_retired}");
            rig.step(AFTER_ROUTINE_SECS);
            assert_eq!(rig.drawn(), Visibility::Inherited, "{old_init_retired}");

            rig.run_event(*b"sjof", true);
            rig.step(FRAME_SECS);
            assert_eq!(rig.drawn(), Visibility::Hidden);
            rig.step(AFTER_ROUTINE_SECS);
            rig.run_event(*b"sjon", false);
            rig.step(FRAME_SECS);
            assert_eq!(rig.drawn(), Visibility::Inherited, "{old_init_retired}");
        }
    }

    #[test]
    fn the_init_of_the_new_model_sets_its_slots() {
        let mut rig = LookRig::new();
        rig.run_init();
        rig.step(FRAME_SECS);
        rig.publish_new_look(true);
        rig.run_init();
        rig.step(FRAME_SECS);
        assert_eq!(rig.drawn(), Visibility::Hidden);
        rig.step(AFTER_ROUTINE_SECS);
        assert_eq!(rig.drawn(), Visibility::Hidden);
    }

    #[test]
    fn a_look_change_that_keeps_the_npc_model_keeps_the_slot_state() {
        let mut rig = LookRig::new();
        rig.run_init();
        rig.step(FRAME_SECS);
        rig.step(AFTER_ROUTINE_SECS);
        rig.publish_new_look(false);
        rig.step(FRAME_SECS);
        assert_eq!(rig.drawn(), Visibility::Hidden);
    }

    #[test]
    fn wep_meshes_name_their_prop_slot() {
        assert_eq!(prop_slot_of_mesh_name("wep4"), Some(4));
        assert_eq!(prop_slot_of_mesh_name("wep4\0\0"), Some(4));
        assert_eq!(prop_slot_of_mesh_name("wep9"), Some(9));
        assert_eq!(prop_slot_of_mesh_name("wep2"), None);
        assert_eq!(prop_slot_of_mesh_name("hh_b"), None);
        assert_eq!(prop_slot_of_mesh_name("wepx"), None);
    }

    fn fold(instance: u64, slot: usize, hidden: bool) -> RoutineFold {
        let mut visibility = [None; VISIBILITY_SLOTS];
        visibility[slot] = Some(hidden);
        RoutineFold {
            instance,
            visibility,
            slot_hides: [None; VISIBILITY_SLOTS],
        }
    }

    fn hide_fold(instance: u64, slot: usize, hidden: bool) -> RoutineFold {
        let folded = fold(instance, slot, hidden);
        RoutineFold {
            visibility: folded.slot_hides,
            slot_hides: folded.visibility,
            ..folded
        }
    }

    fn hidden_hands() -> ModelSlotToggles {
        let mut t = ModelSlotToggles::default();
        t.take_folds(vec![fold(1, 0, true)]);
        t
    }

    // Model 2477: a standard look with the status bit, idle. `spof` hides wep0 in the load
    // routine and the reference shows it on the next frame.
    #[test]
    fn a_load_hide_of_an_unengaged_admitted_actor_is_shown() {
        let root = Entity::PLACEHOLDER;
        let mut t = hidden_hands();
        t.restore_on_motion_start(1, false, true, true);
        assert!(t.slot_hidden(0), "the older start precedes the hide");
        t.restore_after_load(root, true);
        assert!(!t.slot_hidden(0));
        assert_eq!(t.load_followed, Some(root));
    }

    #[test]
    fn a_later_motion_start_shows_the_hands_only_when_admitted_or_engaged() {
        for (engaged, admitted, hidden) in [
            (false, false, true),
            (false, true, false),
            (true, false, false),
        ] {
            let mut t = hidden_hands();
            t.restore_on_motion_start(2, engaged, admitted, false);
            assert_eq!(t.slot_hidden(0), hidden, "{engaged} {admitted}");
        }
        let mut t = hidden_hands();
        t.restore_after_load(Entity::PLACEHOLDER, false);
        assert!(t.slot_hidden(0));
    }

    #[test]
    fn an_unengaged_show_needs_the_read_type_and_status() {
        let standard = EntityLook::Standard { modelid: 2477 };
        let initialized = EntityLook::InitializedAppearance { modelid: 1 };
        let appearance = EntityLook::Appearance { modelid: 1 };
        for look in [&standard, &initialized] {
            assert!(shows_weapons_unengaged(EntityKind::Mob, Some(look), 1));
            assert!(!shows_weapons_unengaged(EntityKind::Mob, Some(look), 0));
            assert!(!shows_weapons_unengaged(EntityKind::Mob, Some(look), 2));
            assert!(!shows_weapons_unengaged(EntityKind::Pc, Some(look), 1));
        }
        assert!(shows_weapons_unengaged(
            EntityKind::Npc,
            Some(&appearance),
            0
        ));
        assert!(!shows_weapons_unengaged(EntityKind::Npc, None, 1));
    }

    // Duration 0 hides persist until a locomotion start of a drawn actor shows the hand weapons.
    #[test]
    fn weapon_restore_on_a_drawn_locomotion_start() {
        let mut slots = [None; VISIBILITY_SLOTS];
        slots[0] = Some(true);
        slots[1] = Some(true);
        slots[2] = Some(false);
        slots[4] = Some(true);
        restore_drawn_stance(&mut slots);
        assert_eq!(slots[0], Some(false));
        assert_eq!(slots[1], Some(false));
        assert_eq!(slots[2], Some(true));
        assert_eq!(slots[4], Some(true));
    }

    #[test]
    fn weapon_fold_does_not_undo_a_restore_while_the_routine_lives() {
        let mut t = hidden_hands();
        assert_eq!(t.slots[0], Some(true));
        restore_drawn_stance(&mut t.slots);
        t.take_folds(vec![fold(1, 0, true)]);
        assert_eq!(t.slots[0], Some(false));
        t.take_folds(Vec::new());
        assert_eq!(t.slots[0], Some(false));
        t.take_folds(vec![fold(2, 0, true)]);
        assert_eq!(t.slots[0], Some(true));
    }

    // A swing inside Light Shot: the shot's hide is still listed when the swing routine shows the
    // blade, and after the swing retires.
    #[test]
    fn a_swing_show_stays_while_the_older_hide_runs() {
        let mut t = hidden_hands();
        t.take_folds(vec![fold(1, 0, true), fold(2, 0, false)]);
        assert!(!t.slot_hidden(0));
        t.take_folds(vec![fold(1, 0, true)]);
        assert!(!t.slot_hidden(0));
    }

    #[test]
    fn a_timed_hide_end_shows_over_a_later_routine() {
        let mut t = ModelSlotToggles::default();
        t.take_folds(vec![fold(1, 2, true), fold(2, 2, true)]);
        assert!(t.slot_hidden(2));
        t.take_folds(vec![fold(1, 2, false), fold(2, 2, true)]);
        assert!(!t.slot_hidden(2));
    }
}
