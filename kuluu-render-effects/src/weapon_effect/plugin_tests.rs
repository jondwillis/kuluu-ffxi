use ffxi_dat::scheduler::Scheduler;

use super::*;
use kuluu_render_actors::ffxi_actor_render::{
    render_actor_with_routines_for_test, set_weapon_effects_for_test, FfxiRenderRoot,
};

fn effects(main: bool, sub: bool) -> WeaponEffects {
    let hand = |names: [[u8; 4]; 2]| {
        HandRoutines::for_test(
            names
                .map(|name| Scheduler {
                    name,
                    stages: Vec::new(),
                })
                .to_vec(),
        )
    };
    let routines = |hand_: WeaponHand| hand([hand_.draw_routine(), hand_.sheathe_routine()]);
    WeaponEffects {
        main: main.then(|| routines(WeaponHand::Main)),
        sub: sub.then(|| routines(WeaponHand::Sub)),
        idle: Vec::new(),
    }
}

struct Rig {
    app: App,
    wire: Entity,
    root: Entity,
    effects: WeaponEffects,
}

impl Rig {
    fn new(effects: WeaponEffects) -> Self {
        Self::composed(effects, true)
    }

    fn composed(effects: WeaponEffects, with_plugin: bool) -> Self {
        let mut app = App::new();
        app.init_resource::<ConfigFieldValues>();
        if with_plugin {
            app.add_plugins(WeaponEffectPlugin);
        }
        let wire = app.world_mut().spawn_empty().id();
        let mut rig = Self {
            app,
            wire,
            root: Entity::PLACEHOLDER,
            effects,
        };
        rig.root = rig.spawn_root(false);
        rig.app.update();
        rig.app.update();
        rig
    }

    fn spawn_root(&mut self, drawn: bool) -> Entity {
        let mut actor = render_actor_with_routines_for_test(1, Default::default());
        set_weapon_effects_for_test(&mut actor, self.effects.clone(), drawn);
        let root = self.app.world_mut().spawn((actor, ChildOf(self.wire))).id();
        self.app
            .world_mut()
            .entity_mut(self.wire)
            .insert(FfxiRenderRoot(root));
        root
    }

    fn set_drawn(&mut self, drawn: bool) {
        let effects = self.effects.clone();
        let mut actor = self.app.world_mut().get_mut::<FfxiRenderActor>(self.root);
        set_weapon_effects_for_test(actor.as_mut().unwrap(), effects, drawn);
        self.app.update();
    }

    fn set_option(&mut self, on: bool) {
        self.app
            .world_mut()
            .resource_mut::<ConfigFieldValues>()
            .set(WEAPON_EFFECT, u16::from(on));
    }

    /// The queued routines and the model roots they carry, cleared for the next step.
    fn take_queued(&mut self) -> Vec<([u8; 4], Option<Entity>)> {
        let Some(mut active) = self.app.world_mut().get_mut::<ActiveSchedulers>(self.wire) else {
            return Vec::new();
        };
        let queued = active
            .routines
            .iter()
            .map(|r| (r.name, r.model_root))
            .collect();
        active.stop_all();
        queued
    }

    fn queued_names(&mut self) -> Vec<[u8; 4]> {
        self.take_queued().into_iter().map(|(n, _)| n).collect()
    }
}

#[test]
fn a_draw_with_on_starts_each_hands_routine_on_its_model() {
    let mut rig = Rig::new(effects(true, true));
    assert!(rig.queued_names().is_empty());
    rig.set_drawn(true);
    let root = Some(rig.root);
    assert_eq!(rig.take_queued(), [(*b"!w01", root), (*b"!w11", root)]);
    rig.set_drawn(false);
    assert_eq!(rig.queued_names(), [*b"!w02", *b"!w12"]);
}

#[test]
fn the_routine_waits_for_the_draw_motion_to_finish() {
    let mut rig = Rig::new(effects(true, false));
    rig.app
        .world_mut()
        .get_mut::<FfxiRenderActor>(rig.root)
        .unwrap()
        .set_engage_for_test(true);
    rig.app.update();
    assert!(rig.queued_names().is_empty());
    rig.set_drawn(true);
    assert_eq!(rig.queued_names(), [*b"!w01"]);
}

#[test]
fn a_draw_with_off_starts_nothing() {
    let mut rig = Rig::new(effects(true, false));
    rig.set_option(false);
    rig.set_drawn(true);
    assert!(rig.queued_names().is_empty());
}

#[test]
fn off_while_drawn_leaves_the_running_routine_until_the_sheathe() {
    let mut rig = Rig::new(effects(true, false));
    rig.set_drawn(true);
    rig.set_option(false);
    rig.app.update();
    assert_eq!(rig.queued_names(), [*b"!w01"]);
    rig.set_drawn(false);
    assert_eq!(rig.queued_names(), [*b"!w02"]);
    rig.set_drawn(true);
    assert!(rig.queued_names().is_empty());
}

#[test]
fn a_sub_hand_weapon_alone_starts_only_its_routine() {
    let mut rig = Rig::new(effects(false, true));
    rig.set_drawn(true);
    assert_eq!(rig.queued_names(), [*b"!w11"]);
}

#[test]
fn a_model_rebuilt_while_drawn_starts_the_routine_again_on_the_new_root() {
    let mut rig = Rig::new(effects(true, false));
    rig.set_drawn(true);
    rig.take_queued();
    rig.app.world_mut().despawn(rig.root);
    rig.root = rig.spawn_root(true);
    rig.app.update();
    rig.app.update();
    assert_eq!(rig.take_queued(), [(*b"!w01", Some(rig.root))]);
}

/// The engage state the draw motion and sounds read.
fn engage_state(rig: &Rig) -> (bool, bool, bool) {
    let actor = rig.app.world().get::<FfxiRenderActor>(rig.root).unwrap();
    (
        actor.weapons_fully_drawn(),
        actor.engage_transition_in_progress(),
        actor.has_due_engage_sounds(),
    )
}

#[test]
fn without_the_plugin_a_draw_queues_no_effect_and_leaves_the_engage_state_alone() {
    let mut with = Rig::new(effects(true, true));
    let mut without = Rig::composed(effects(true, true), false);
    for drawn in [true, false, true] {
        with.set_drawn(drawn);
        without.set_drawn(drawn);
        assert_eq!(engage_state(&without), engage_state(&with), "drawn {drawn}");
        assert!(without.queued_names().is_empty(), "drawn {drawn}");
        assert!(!with.queued_names().is_empty(), "drawn {drawn}");
    }
}
