use super::*;
use kuluu_render_actors::ffxi_actor_render::test_support::render_actor_with_routines_for_test;

const FROG: u16 = 1812;
const HARE: u16 = 268;

struct Scene {
    app: App,
    player: Entity,
}

impl Scene {
    fn new() -> Self {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .add_plugins(CostumeEntryPlugin);
        let wire = npc_turn::tests::npc();
        let player = app
            .world_mut()
            .spawn(WorldEntity {
                id: wire.id,
                act_index: wire.act_index,
                kind: kuluu_snapshot::EntityKind::Pc,
            })
            .id();
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.dirty = true;
        state.snapshot.entities.push(wire);
        Self { app, player }
    }

    /// Publishes a new model for the player, who wears `costume`, and counts the entry routines.
    fn publish(&mut self, costume: Option<u16>) -> usize {
        let entry = Scheduler {
            name: COSTUME_ENTRY_ROUTINE,
            stages: Vec::new(),
        };
        let id = ffxi_dat::datid::DatId::from_name(&COSTUME_ENTRY_ROUTINE);
        let world = self.app.world_mut();
        let mut state = world.resource_mut::<SceneState>();
        state.snapshot.entities[0].costume = costume;
        let wire_id = state.snapshot.entities[0].id;
        let actor =
            render_actor_with_routines_for_test(wire_id, [(id, entry)].into_iter().collect());
        let actor_root = world.spawn((actor, ChildOf(self.player))).id();
        world.write_message(ActorLookPublished {
            wire_entity: self.player,
            actor_root,
            seat_change_only: false,
            npc_model_changed: false,
        });
        self.app.update();
        self.app
            .world_mut()
            .entity_mut(self.player)
            .take::<ActiveSchedulers>()
            .map_or(0, |scheds| scheds.routines.len())
    }
}

#[test]
fn each_new_costume_enters_once() {
    let mut scene = Scene::new();
    assert_eq!(scene.publish(None), 0, "the own body");
    assert_eq!(scene.publish(Some(FROG)), 1);
    assert_eq!(
        scene.publish(Some(FROG)),
        0,
        "a rebuild of the same costume"
    );
    assert_eq!(scene.publish(Some(HARE)), 1, "another costume");
    assert_eq!(scene.publish(None), 0, "taken off");
    assert_eq!(scene.publish(Some(HARE)), 1, "taken again");
}

/// The entry of the frog costume holds the bubbles of docs/paired-effect-readings-implement-d433-w295-20261227.json.
#[test]
fn the_frog_model_ships_an_entry_routine() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let file = kuluu_render_actors::look_resolver::npc_dat_id(FROG);
    let parsed = load_action_dat(Some(Arc::new(root)), file);
    let entry = parsed
        .schedulers
        .iter()
        .find(|routine| routine.name == COSTUME_ENTRY_ROUTINE)
        .expect("hen0");
    for generator in [*b"tm00", *b"cf03", *b"smk0", *b"pu00"] {
        assert!(
            entry.stages.iter().any(|s| s.stage.id == generator),
            "{}",
            String::from_utf8_lossy(&generator)
        );
    }
}
