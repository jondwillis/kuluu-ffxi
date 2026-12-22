use super::*;

fn npc(file_id: u32) -> ActorPrepKey {
    ActorPrepKey::Npc {
        file_id,
        graph_size: 0,
        mipmaps: true,
        anisotropy: 1,
    }
}

#[test]
fn phases_run_hold_then_absent_then_elapsed() {
    let mut gap = LookChangeGap::begin();
    assert!(!gap.advance(LOOK_CHANGE_HOLD_SECS - 0.1));
    assert_eq!(gap.phase, LookChangePhase::Hold);
    assert!(gap.advance(0.2), "the old model vanishes once");
    assert_eq!(gap.phase, LookChangePhase::Absent);
    assert!(!gap.advance(LOOK_CHANGE_ABSENT_SECS - 0.1));
    assert!(!gap.elapsed());
    assert!(!gap.advance(0.2));
    assert!(gap.elapsed());
    assert!(!gap.advance(5.0));
}

#[test]
fn only_a_different_npc_model_file_is_a_model_change() {
    assert!(npc(2).is_npc_model_change(&npc(1)));
    assert!(!npc(1).is_npc_model_change(&npc(1)));
    let mount = ActorPrepKey::Mount {
        race: 1,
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
        .spawn((FfxiRenderRoot(root), LookChangeGap::begin()))
        .id();
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f32(
            LOOK_CHANGE_HOLD_SECS + 0.05,
        ));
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
        .spawn((FfxiRenderRoot(root), LookChangeGap::begin()))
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
        .spawn((LookChangeGap::begin(), LookChangeAbsent))
        .id();
    for secs in [
        LOOK_CHANGE_HOLD_SECS + 0.05,
        LOOK_CHANGE_ABSENT_SECS + 0.05,
        1.0,
    ] {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(secs));
        app.update();
    }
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

/// Runs a model change on an actor with a body and returns the app, the wire entity and the old root.
fn model_change(withheld: bool) -> (App, Entity, Entity) {
    let mut app = App::new();
    let root = app.world_mut().spawn_empty().id();
    let wire = app
        .world_mut()
        .spawn((FfxiRenderRoot(root), PublishedLookKey(npc(1))))
        .id();
    let mut commands = app.world_mut().commands();
    begin_model_change(&mut commands, wire, Some(&FfxiRenderRoot(root)), withheld);
    app.world_mut().flush();
    (app, wire, root)
}

#[test]
fn a_shown_actor_runs_the_gap_on_a_model_change() {
    let (app, wire, root) = model_change(false);
    assert!(app.world().get::<LookChangeGap>(wire).is_some());
    assert!(app.world().get_entity(root).is_ok(), "the old body holds");
}

#[test]
fn a_model_change_before_the_real_spawn_is_a_first_appearance() {
    let (app, wire, root) = model_change(true);
    assert!(app.world().get::<LookChangeGap>(wire).is_none());
    assert!(app.world().get::<PublishedLookKey>(wire).is_none());
    assert!(app.world().get::<FfxiRenderRoot>(wire).is_none());
    assert!(app.world().get_entity(root).is_err());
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
