use super::*;

fn npc(file_id: u32) -> ActorPrepKey {
    ActorPrepKey::Npc {
        file_id,
        graph_size: 0,
        scale_percent: None,
        mipmaps: true,
        anisotropy: 1,
    }
}

#[test]
fn only_a_different_npc_model_file_is_a_model_change() {
    assert!(npc(2).is_npc_model_change(&npc(1)));
    assert!(!npc(1).is_npc_model_change(&npc(1)));
    let mount = ActorPrepKey::Mount {
        race: 1,
        models: super::RIDDEN_CHOCOBO_MODELS,
        mipmaps: true,
        anisotropy: 1,
    };
    assert!(!mount.is_npc_model_change(&npc(1)));
}

#[test]
fn tick_despawns_old_root_and_marks_absent() {
    let mut app = App::new();
    app.init_resource::<Time>();
    app.add_systems(Update, tick_look_change_gap);
    let root = app.world_mut().spawn_empty().id();
    let wire = app
        .world_mut()
        .spawn((FfxiRenderRoot(root), LookChangeGap::default()))
        .id();
    app.update();
    assert!(app.world().get_entity(root).is_err(), "old root despawned");
    assert!(app.world().get::<FfxiRenderRoot>(wire).is_none());
    assert!(app.world().get::<LookChangeAbsent>(wire).is_some());
}

#[test]
fn despawned_wire_entity_leaves_no_gap_or_root() {
    let mut app = App::new();
    app.init_resource::<Time>();
    app.add_systems(Update, tick_look_change_gap);
    let root = app.world_mut().spawn_empty().id();
    let wire = app
        .world_mut()
        .spawn((FfxiRenderRoot(root), LookChangeGap::default()))
        .id();
    app.world_mut().despawn(wire);
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs(2));
    app.update();
    assert!(app.world().get_entity(wire).is_err());
}

#[test]
fn gap_without_a_published_look_clears_after_the_timeout() {
    let mut app = App::new();
    app.init_resource::<Time>();
    app.add_systems(Update, tick_look_change_gap);
    let wire = app
        .world_mut()
        .spawn((LookChangeGap::default(), LookChangeAbsent))
        .id();
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f32(1.0));
    app.update();
    assert!(app.world().get::<LookChangeAbsent>(wire).is_some());
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f32(
            LOOK_CHANGE_PUBLISH_TIMEOUT_SECS,
        ));
    app.update();
    assert!(app.world().get::<LookChangeAbsent>(wire).is_none());
    assert!(app.world().get::<LookChangeGap>(wire).is_none());
}

#[test]
fn travel_before_the_body_fills_the_slot_only_for_a_model_with_a_gait() {
    let clip = |id: &[u8; 4]| super::pose_resolution_tests::keyed_test_anim(id, 0, 10);
    for (clips, filled) in [
        (vec![clip(b"idl0")], false),
        (vec![clip(b"idl0"), clip(b"wlk0")], true),
        (vec![clip(b"run0")], true),
    ] {
        let mut actor = render_actor_stub(1);
        actor.animations = clips.into();
        actor.motion_slot = MotionSlot::Empty;
        actor.fill_slot_from_travel();
        assert_eq!(actor.pose_evaluated(), filled);
    }
}
