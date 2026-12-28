use super::*;

#[test]
fn a_variant_two_actor_plays_both_idles_over_successive_timers() {
    const ID: u32 = 1;
    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<kuluu_render_core::snapshot::SceneState>()
        .init_resource::<combat_stance::EntityMotion>()
        .init_resource::<combat_stance::RestStance>()
        .init_resource::<combat_stance::WalkMode>()
        .init_resource::<combat_stance::SelfMoveIntent>()
        .init_resource::<FfxiSkinRegistry>()
        .init_resource::<crate::scene::Target>()
        .init_resource::<crate::scene::TrackedEntities>()
        .add_systems(Update, tick_live_ffxi_actors);
    let actor = app
        .world_mut()
        .spawn((
            render_actor_stub(ID),
            GlobalTransform::default(),
            Visibility::Inherited,
        ))
        .id();
    let snapshot = &mut app
        .world_mut()
        .resource_mut::<kuluu_render_core::snapshot::SceneState>()
        .snapshot;
    snapshot.zone_id = Some(243);
    snapshot.entities.push(kuluu_snapshot::Entity {
        id: ID,
        act_index: 1,
        kind: kuluu_snapshot::EntityKind::Npc,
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
            motion_variant_two: true,
            ..Default::default()
        },
        monstrosity: false,
        monster_name: None,
        costume: None,
        name_vis: None,
    });
    let mut idles = std::collections::HashSet::new();
    // 100 seconds: at least four picks of at most 20 seconds each.
    for _ in 0..1000 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_millis(100));
        app.update();
        let inputs = app.world().get::<FfxiRenderActor>(actor).unwrap().inputs;
        idles.insert(
            ffxi_actor::actor_state::idle_animation_id(&inputs)[0]
                .as_str()
                .to_owned(),
        );
    }
    assert!(
        idles.contains("dft?") && idles.contains("df1?"),
        "{idles:?}"
    );
}
