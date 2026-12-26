use ffxi_dat::scheduler::Scheduler;

use super::super::test_support::{
    render_actor_with_routines_for_test, set_weapon_effects_for_test,
};
use super::*;
use crate::routine_timeline::ActiveSchedulers;
use crate::weapon_routines::WeaponEffects;

fn dat(names: &[&[u8; 4]]) -> HandRoutines {
    HandRoutines::for_test(
        names
            .iter()
            .map(|name| Scheduler {
                name: **name,
                stages: Vec::new(),
            })
            .collect(),
    )
}

struct Rig {
    app: App,
    owner: Entity,
    root: Entity,
    idle: Vec<HandRoutines>,
}

impl Rig {
    fn new(kind: EntityKind, idle: Vec<HandRoutines>) -> Self {
        let mut app = App::new();
        app.add_plugins(EquipmentIdlePlugin);
        let owner = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id: 1,
                    act_index: 1,
                    kind,
                },
                ActorVisibility::Shown,
                BodyInView,
            ))
            .id();
        let mut rig = Self {
            app,
            owner,
            root: Entity::PLACEHOLDER,
            idle,
        };
        rig.build_model();
        rig
    }

    /// Gives the owner a new model, as a load, an equipment change or a zone change does.
    fn build_model(&mut self) {
        if self.root != Entity::PLACEHOLDER {
            self.app.world_mut().despawn(self.root);
        }
        let mut actor = render_actor_with_routines_for_test(1, Default::default());
        self.arm(&mut actor, false);
        self.root = self
            .app
            .world_mut()
            .spawn((actor, ChildOf(self.owner)))
            .id();
    }

    fn arm(&self, actor: &mut FfxiRenderActor, drawn: bool) {
        let effects = WeaponEffects {
            idle: self.idle.clone(),
            ..Default::default()
        };
        set_weapon_effects_for_test(actor, effects, drawn);
    }

    fn set_visibility(&mut self, visibility: ActorVisibility) {
        self.app
            .world_mut()
            .entity_mut(self.owner)
            .insert(visibility);
    }

    fn set_in_view(&mut self, in_view: bool) {
        let mut owner = self.app.world_mut().entity_mut(self.owner);
        if in_view {
            owner.insert(BodyInView);
        } else {
            owner.remove::<BodyInView>();
        }
    }

    /// Runs one frame and returns the routines it started.
    fn step(&mut self) -> Vec<[u8; 4]> {
        self.app.update();
        let root = self.root;
        let Some(mut active) = self.app.world_mut().get_mut::<ActiveSchedulers>(self.owner) else {
            return Vec::new();
        };
        assert!(active.routines.iter().all(|r| r.model_root == Some(root)));
        let started = active.routine_names().collect();
        active.stop_all();
        started
    }
}

fn relic_main() -> Vec<HandRoutines> {
    vec![dat(&[b"!in1", b"!kl1"])]
}

#[test]
fn a_drawn_player_starts_the_routine_once() {
    let mut rig = Rig::new(EntityKind::Pc, relic_main());
    assert_eq!(rig.step(), [*b"!in1"]);
    assert!(rig.step().is_empty());
}

#[test]
fn an_invisible_or_withheld_player_stops_and_starts_again() {
    for hidden in [
        ActorVisibility::Hidden,
        ActorVisibility::SelfTranslucent,
        ActorVisibility::SelfTranslucentNamed,
    ] {
        let mut rig = Rig::new(EntityKind::Pc, relic_main());
        rig.step();
        rig.set_visibility(hidden);
        assert_eq!(rig.step(), [*b"!kl1"], "{hidden:?}");
        assert!(rig.step().is_empty());
        rig.set_visibility(ActorVisibility::Shown);
        assert_eq!(rig.step(), [*b"!in1"], "{hidden:?}");
    }
}

#[test]
fn a_player_out_of_view_waits_for_the_view() {
    let mut rig = Rig::new(EntityKind::Pc, relic_main());
    rig.set_in_view(false);
    assert!(rig.step().is_empty());
    rig.set_in_view(true);
    assert_eq!(rig.step(), [*b"!in1"]);
    rig.set_in_view(false);
    assert_eq!(rig.step(), [*b"!kl1"]);
}

#[test]
fn drawing_and_sheathing_change_nothing() {
    let mut rig = Rig::new(EntityKind::Pc, relic_main());
    rig.step();
    for drawn in [true, false] {
        let mut actor = render_actor_with_routines_for_test(1, Default::default());
        rig.arm(&mut actor, drawn);
        rig.app.world_mut().entity_mut(rig.root).insert(actor);
        assert!(rig.step().is_empty());
    }
}

#[test]
fn a_rebuilt_model_starts_its_own_routine() {
    let mut rig = Rig::new(EntityKind::Pc, relic_main());
    rig.step();
    rig.build_model();
    assert_eq!(rig.step(), [*b"!in1"]);
}

#[test]
fn one_start_routine_runs_and_every_stop_routine_runs() {
    let idle = vec![dat(&[b"!in3", b"!kl3"]), dat(&[b"!in2", b"!kl2"])];
    let mut rig = Rig::new(EntityKind::Pc, idle);
    assert_eq!(rig.step(), [*b"!in2"]);
    rig.set_visibility(ActorVisibility::Hidden);
    assert_eq!(rig.step(), [*b"!kl2", *b"!kl3"]);
}

#[test]
fn another_actor_starts_once_and_never_stops() {
    let mut rig = Rig::new(EntityKind::Npc, relic_main());
    assert_eq!(rig.step(), [*b"!in1"]);
    rig.set_visibility(ActorVisibility::Hidden);
    assert!(rig.step().is_empty());
    rig.set_visibility(ActorVisibility::Shown);
    assert!(rig.step().is_empty());
    rig.build_model();
    assert_eq!(rig.step(), [*b"!in1"]);
}

#[test]
fn another_actor_built_hidden_or_in_a_status_motion_starts_nothing() {
    let mut rig = Rig::new(EntityKind::Npc, relic_main());
    rig.set_visibility(ActorVisibility::Hidden);
    assert!(rig.step().is_empty());
    rig.set_visibility(ActorVisibility::Shown);
    assert!(rig.step().is_empty());

    let mut state = EquipmentIdle::default();
    assert_eq!(state.step_other(false), IdleAction::None);
    assert_eq!(state.step_other(true), IdleAction::None);
}

#[test]
fn a_model_without_idle_routines_starts_nothing() {
    let mut rig = Rig::new(EntityKind::Pc, Vec::new());
    assert!(rig.step().is_empty());
    assert!(rig.app.world().get::<EquipmentIdle>(rig.root).is_none());
}
