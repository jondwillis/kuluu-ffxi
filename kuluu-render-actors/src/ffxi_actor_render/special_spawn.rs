//! When an entity with the special spawn flag runs its arrival routine. The reference asks for
//! `spop` in each model build of an actor whose record carries the flag, so an actor that an
//! option took away arrives again when it returns
//! (docs/charts/trust-hidden-alter-ego-effects.md#return-after-hidetrust-off).

use ffxi_actor::actor_state::SPECIAL_SPAWN_ROUTINE;
use std::collections::HashSet;

/// The entities that own an actor.
#[derive(Default)]
pub(super) struct ActorsBuilt(HashSet<u32>);

impl ActorsBuilt {
    /// Takes whether the entity owns an actor now. Returns the arrival routine if it gets one
    /// with this call and its record carries the flag.
    pub(super) fn observe(
        &mut self,
        world_id: u32,
        has_actor: bool,
        special_spawn: bool,
    ) -> Option<[u8; 4]> {
        if !has_actor {
            self.0.remove(&world_id);
            return None;
        }
        (self.0.insert(world_id) && special_spawn).then_some(SPECIAL_SPAWN_ROUTINE)
    }

    /// Forgets the entities that are gone.
    pub(super) fn keep_only(&mut self, live: &HashSet<u32>) {
        self.0.retain(|id| live.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::prelude::*;
    use kuluu_render_core::entity_table::EntityTable;
    use kuluu_render_core::snapshot::SceneState;

    const TRUST: u32 = 0x0106_4007;

    #[test]
    fn a_flagged_actor_arrives_once_for_each_build() {
        let mut built = ActorsBuilt::default();
        assert_eq!(built.observe(7, true, true), Some(SPECIAL_SPAWN_ROUTINE));
        assert_eq!(built.observe(7, true, true), None, "the same actor");
        assert_eq!(built.observe(7, false, true), None);
        assert_eq!(built.observe(7, true, true), Some(SPECIAL_SPAWN_ROUTINE));
        built.keep_only(&HashSet::new());
        assert_eq!(built.observe(7, true, true), Some(SPECIAL_SPAWN_ROUTINE));
    }

    #[test]
    fn a_build_without_the_flag_starts_nothing() {
        let mut built = ActorsBuilt::default();
        assert_eq!(built.observe(7, true, false), None);
        assert_eq!(built.observe(7, true, true), None, "a later flag");
        built.observe(7, false, true);
        assert_eq!(built.observe(7, true, false), None, "cleared while hidden");
    }

    /// The live pose pass over one alter ego whose model has no `spop`, so the global one runs.
    /// A started arrival leaves its transparent body colour on the wire entity.
    struct Scene {
        app: App,
        wire: Entity,
    }

    impl Scene {
        fn new() -> Self {
            let mut app = App::new();
            app.init_resource::<Time>()
                .init_resource::<SceneState>()
                .init_resource::<EntityTable>()
                .init_resource::<crate::combat_stance::EntityMotion>()
                .init_resource::<crate::combat_stance::RestStance>()
                .init_resource::<crate::combat_stance::WalkMode>()
                .init_resource::<crate::combat_stance::SelfMoveIntent>()
                .init_resource::<kuluu_render_gfx::skinned_ffxi_material::FfxiSkinRegistry>()
                .init_resource::<crate::scene::Target>()
                .init_resource::<crate::scene::TrackedEntities>()
                .insert_resource(kuluu_render_gfx::action_assets::GlobalEffectDir {
                    schedulers: vec![ffxi_dat::scheduler::Scheduler {
                        name: SPECIAL_SPAWN_ROUTINE,
                        stages: Vec::new(),
                    }],
                    ..Default::default()
                })
                .add_systems(Update, super::super::tick_live_ffxi_actors);
            let entity = alter_ego();
            app.world_mut()
                .resource_mut::<EntityTable>()
                .upsert(&entity);
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .entities
                .push(entity);
            let wire = app.world_mut().spawn_empty().id();
            app.world_mut()
                .resource_mut::<crate::scene::TrackedEntities>()
                .by_id
                .insert(TRUST, wire);
            Self { app, wire }
        }

        fn build_model(&mut self) -> Entity {
            self.app
                .world_mut()
                .spawn((
                    super::super::render_actor_stub(TRUST),
                    GlobalTransform::default(),
                    Visibility::Inherited,
                ))
                .id()
        }

        fn withhold(&mut self, withheld: bool) {
            let ids = withheld.then_some(TRUST).into_iter().collect();
            let world = self.app.world_mut();
            world.resource_mut::<EntityTable>().set_withheld(&ids);
            world.resource_mut::<SceneState>().dirty = true;
        }

        /// Runs a frame with a new snapshot. Returns whether it started the arrival routine.
        fn arrives(&mut self) -> bool {
            self.app.world_mut().resource_mut::<SceneState>().dirty = true;
            self.app.update();
            self.app
                .world_mut()
                .entity_mut(self.wire)
                .take::<crate::routine_colour::RoutineActorColour>()
                .is_some()
        }
    }

    fn alter_ego() -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: TRUST,
            act_index: 0x700,
            kind: kuluu_snapshot::EntityKind::Pet,
            name: None,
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
            char_flags: kuluu_snapshot::CharFlags {
                trust: true,
                special_spawn: true,
                ..Default::default()
            },
            monstrosity: false,
            monster_name: None,
            costume: None,
            name_vis: None,
        }
    }

    fn party_member(id: u32) -> kuluu_snapshot::PartyMember {
        kuluu_snapshot::PartyMember {
            id,
            act_index: 0,
            name: None,
            hp: 1,
            mp: 0,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 0,
            main_job: 1,
            main_job_lv: 1,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            party_no: 0,
            is_level_sync: false,
            in_mog_house: false,
        }
    }

    #[test]
    fn an_alter_ego_shown_again_arrives_again_with_its_new_model() {
        let mut scene = Scene::new();
        let first = scene.build_model();
        assert!(scene.arrives());
        assert!(!scene.arrives(), "one arrival for one model");

        scene.withhold(true);
        scene.app.world_mut().despawn(first);
        assert!(!scene.arrives(), "hidden");
        scene.withhold(false);
        assert!(!scene.arrives(), "the model still loads");
        scene.build_model();
        assert!(scene.arrives());
        assert!(!scene.arrives());
    }

    #[test]
    fn an_alter_ego_called_while_hidden_arrives_once_when_shown() {
        let mut scene = Scene::new();
        scene.withhold(true);
        assert!(!scene.arrives());
        scene.withhold(false);
        assert!(!scene.arrives(), "the model still loads");
        scene.build_model();
        assert!(scene.arrives());
        assert!(!scene.arrives());
    }

    #[test]
    fn an_alter_ego_hidden_while_its_model_loads_arrives_once() {
        let mut scene = Scene::new();
        assert!(!scene.arrives(), "the model loads");
        scene.withhold(true);
        assert!(!scene.arrives());
        scene.withhold(false);
        assert!(!scene.arrives());
        scene.build_model();
        assert!(scene.arrives());
        assert!(!scene.arrives());
    }

    /// `/hidetrust` never withholds the own alter ego, so it keeps its actor.
    #[test]
    fn an_own_alter_ego_gets_no_second_arrival_from_the_option() {
        let mut scene = Scene::new();
        scene.build_model();
        assert!(scene.arrives());
        let world = scene.app.world_mut();
        world.resource_scope(|world, mut state: Mut<SceneState>| {
            state.snapshot.party.push(party_member(TRUST));
            for hidden in [true, false] {
                state.cursor_ignores.hidden_alter_egos = hidden;
                let ids = state.cursor_ignores.hidden_ids(&state.snapshot).collect();
                assert!(!world.resource_mut::<EntityTable>().set_withheld(&ids));
            }
        });
        assert!(!scene.arrives());
    }
}
