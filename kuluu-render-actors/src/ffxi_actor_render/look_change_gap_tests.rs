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

#[test]
fn a_rebuilt_body_keeps_drawing_when_its_model_lacks_the_engaged_clip() {
    let mut app = App::new();
    let mut engaged_without_clip = render_actor_stub(1);
    engaged_without_clip.motion_slot = MotionSlot::Empty;
    assert!(engaged_without_clip.body_without_motion());
    let root = app.world_mut().spawn(engaged_without_clip).id();
    let mut commands = app.world_mut().commands();
    keep_body_drawn_after_rebuild(&mut commands, root);
    app.world_mut().flush();
    let actor = app.world().get::<FfxiRenderActor>(root).unwrap();
    assert!(!actor.body_without_motion());
    assert!(actor.pose_evaluated());
}
