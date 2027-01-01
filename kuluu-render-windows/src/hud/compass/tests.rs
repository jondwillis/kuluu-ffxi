use super::*;
use bevy::ecs::system::RunSystemOnce;
use kuluu_render_core::components::InGameEntity;

const SELF_ID: u32 = 1;
const NPC_ID: u32 = 2;
const MOB_ID: u32 = 3;
const PC_ID: u32 = 4;
const PARTY_ID: u32 = 5;
const PET_ID: u32 = 6;
const EPSILON: f32 = 1e-5;

fn member(id: u32) -> PartyMember {
    PartyMember {
        id,
        act_index: 1,
        name: None,
        hp: 1,
        mp: 0,
        tp: 0,
        hp_pct: 100,
        mp_pct: 0,
        zone_no: 1,
        main_job: job_id("WAR"),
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

fn job_id(code: &str) -> u8 {
    ffxi_vocab::job_names::JOB_ABBREVS
        .iter()
        .find(|(_, name)| *name == code)
        .unwrap()
        .0 as u8
}

fn wire_entity(id: u32, kind: EntityKind) -> kuluu_snapshot::Entity {
    kuluu_snapshot::Entity {
        id,
        act_index: 1,
        kind,
        name: Some("Radar fixture".into()),
        pos: kuluu_snapshot::Vec3::default(),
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
        char_flags: default(),
        monstrosity: false,
        monster_name: None,
        costume: None,
        name_vis: None,
    }
}

fn camera_transform(forward: Vec3) -> GlobalTransform {
    GlobalTransform::from(Transform::IDENTITY.looking_to(forward, Vec3::Y))
}

fn fixture() -> (World, Entity) {
    let mut world = World::new();
    world.init_resource::<Assets<Image>>();
    world.init_resource::<SceneState>();
    world.init_resource::<CompassMobLatch>();
    let mut snapshot = world.resource::<SceneState>().snapshot.clone();
    snapshot.self_char_id = Some(SELF_ID);
    snapshot.party = vec![member(SELF_ID), member(PARTY_ID)];
    let mut table = EntityTable::default();
    table.apply_snapshot(&snapshot);
    table.set_self_id(Some(SELF_ID));
    world.resource_mut::<SceneState>().snapshot = snapshot;
    world.insert_resource(table);
    world.spawn((IsSelf, Transform::IDENTITY));
    let camera = world
        .spawn((OperatorCamera, camera_transform(Vec3::NEG_Z)))
        .id();
    spawn_stack(&mut world);
    (world, camera)
}

/// The bottom-left stack with the compass that NavigationHudPlugin puts in it.
fn spawn_stack(world: &mut World) {
    world
        .run_system_once(crate::hud::spawn_bottom_left_stack)
        .unwrap();
    world
        .run_system_once(crate::hud::navigation_hud::fill_compass_clock_cluster)
        .unwrap();
}

fn add_actor(world: &mut World, id: u32, kind: EntityKind, position: Vec3) -> Entity {
    world
        .resource_mut::<EntityTable>()
        .upsert(&wire_entity(id, kind));
    world
        .spawn((
            WorldEntity {
                id,
                act_index: 1,
                kind,
            },
            Transform::from_translation(position),
        ))
        .id()
}

fn dot(world: &mut World, id: u32) -> Option<(Entity, Node, Color)> {
    world
        .query::<(Entity, &CompassDot, &Node, &BackgroundColor)>()
        .iter(world)
        .find(|(_, dot, _, _)| dot.entity_id == id)
        .map(|(entity, _, node, color)| (entity, node.clone(), color.0))
}

fn dot_offset(node: &Node) -> Vec2 {
    let (Some(left), Some(top)) = (
        crate::hud::style::points_of(node.left),
        crate::hud::style::points_of(node.top),
    ) else {
        panic!("pixel position")
    };
    Vec2::new(
        left + DOT_DIAMETER_PX * 0.5 - CENTER_X_PX,
        top + DOT_DIAMETER_PX * 0.5 - CENTER_Y_PX,
    )
}

#[test]
fn camera_rotation_moves_cardinals_and_dots_together_without_turning_glyphs() {
    let (mut world, camera) = fixture();
    add_actor(&mut world, NPC_ID, EntityKind::Npc, Vec3::NEG_Z * 10.0);
    for (facing, north_screen) in [
        (Vec3::NEG_Z, Vec2::new(0.0, -RADAR_FLATTENING)),
        (Vec3::X, Vec2::NEG_X),
        (Vec3::Z, Vec2::new(0.0, RADAR_FLATTENING)),
        (Vec3::NEG_X, Vec2::X),
    ] {
        *world.get_mut::<GlobalTransform>(camera).unwrap() = camera_transform(facing);
        world.run_system_once(update_compass).unwrap();
        world.run_system_once(update_compass_dots).unwrap();
        let (_, node, _) = dot(&mut world, NPC_ID).unwrap();
        assert!((dot_offset(&node) - north_screen * RADAR_PX_PER_YALM * 10.0).length() < EPSILON);
        let mut labels = world.query::<(&CompassLabel, &Node, Option<&UiTransform>)>();
        for (label, node, rotation) in labels.iter(&world) {
            assert_eq!(
                rotation.unwrap().rotation,
                Rot2::IDENTITY,
                "cardinal glyph stays upright"
            );
            if label.direction == Vec2::NEG_Y {
                let position = centered_node(
                    north_screen * CARDINAL_RADIUS_PX,
                    Vec2::splat(CARDINAL_SIZE_PX),
                );
                let (Some(actual), Some(expected)) = (
                    crate::hud::style::points_of(node.left),
                    crate::hud::style::points_of(position.left),
                ) else {
                    panic!()
                };
                assert!((actual - expected).abs() < EPSILON);
                let (Some(actual), Some(expected)) = (
                    crate::hud::style::points_of(node.top),
                    crate::hud::style::points_of(position.top),
                ) else {
                    panic!()
                };
                assert!((actual - expected).abs() < EPSILON);
            }
        }
    }
}

#[test]
fn vanilla_colors_and_enemy_job_gate_are_independent_of_terrain_minimap() {
    let (mut world, _) = fixture();
    world.init_resource::<kuluu_render_core::graphics_settings::GraphicsSettings>();
    world.init_resource::<crate::minimap::overlay::MarkerFilters>();
    world.init_resource::<crate::minimap::MinimapVisible>();
    for (id, kind) in [
        (NPC_ID, EntityKind::Npc),
        (MOB_ID, EntityKind::Mob),
        (PC_ID, EntityKind::Pc),
        (PARTY_ID, EntityKind::Pc),
        (PET_ID, EntityKind::Pet),
    ] {
        add_actor(&mut world, id, kind, Vec3::X);
    }
    world.run_system_once(update_compass_dots).unwrap();
    assert!(!world.resource::<crate::minimap::MinimapVisible>().0);
    assert!(
        dot(&mut world, MOB_ID).is_none(),
        "WAR cannot see enemy dots"
    );
    for (id, color) in [
        (NPC_ID, NPC_DOT_COLOR),
        (PC_ID, PC_DOT_COLOR),
        (PARTY_ID, PARTY_DOT_COLOR),
        (PET_ID, PET_DOT_COLOR),
    ] {
        assert_eq!(dot(&mut world, id).unwrap().2, unlit(color));
    }
    for code in ["THF", "BST", "RNG", "NIN", "SMN", "BLU"] {
        for support in [false, true] {
            set_jobs(&mut world, code, support);
            relatch(&mut world);
            assert_eq!(dot(&mut world, MOB_ID).unwrap().2, unlit(MOB_DOT_COLOR));
        }
    }
    set_jobs_raw(&mut world, "WAR", 0, 0);
    relatch(&mut world);
    assert!(dot(&mut world, MOB_ID).is_none(), "no support job");
}

/// An alliance member of another party takes the PC name colour, but its
/// Compass dot stays the party tint
/// (docs/alliance-three-client-paired-observations-20261202.json, `compass-ally-dots`).
#[test]
fn an_alliance_member_of_another_party_keeps_the_party_dot() {
    let mut allied = member(PARTY_ID);
    allied.party_no = 1;
    let party = [member(SELF_ID), allied];
    assert_eq!(
        radar_color(EntityKind::Pc, PARTY_ID, &party, None, false),
        Some(PARTY_DOT_COLOR)
    );
    assert_eq!(
        radar_color(EntityKind::Pc, PC_ID, &party, None, false),
        Some(PC_DOT_COLOR)
    );
}

fn set_jobs_raw(world: &mut World, main: &str, sub: u8, sub_lv: u8) {
    let mut scene = world.resource_mut::<SceneState>();
    let member = &mut scene.snapshot.party[0];
    member.main_job = job_id(main);
    member.sub_job = sub;
    member.sub_job_lv = sub_lv;
    scene.snapshot.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
        main_job: job_id(main),
        main_level: 99,
        sub_job: sub,
        sub_level: sub_lv,
    });
}

fn set_jobs(world: &mut World, code: &str, support: bool) {
    if support {
        set_jobs_raw(world, "WAR", job_id(code), 1);
    } else {
        set_jobs_raw(world, code, 0, 0);
    }
}

/// A zone-in: the Compass appears again and evaluates the jobs.
fn relatch(world: &mut World) {
    world.resource_mut::<SceneState>().snapshot.zone_generation += 1;
    world.run_system_once(update_compass_dots).unwrap();
}

#[test]
fn support_job_counts_only_with_a_support_level() {
    let (mut world, _) = fixture();
    add_actor(&mut world, MOB_ID, EntityKind::Mob, Vec3::X);
    set_jobs_raw(&mut world, "WAR", job_id("THF"), 0);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, MOB_ID).is_none());
    set_jobs_raw(&mut world, "WAR", job_id("THF"), 49);
    relatch(&mut world);
    assert!(dot(&mut world, MOB_ID).is_some());
}

#[test]
fn gate_waits_for_the_support_job_before_latching() {
    let (mut world, _) = fixture();
    add_actor(&mut world, MOB_ID, EntityKind::Mob, Vec3::X);
    // Party row and job levels name only the main job: no latch yet.
    world.run_system_once(update_compass_dots).unwrap();
    world
        .resource_mut::<SceneState>()
        .snapshot
        .received_clistatus_jobs = None;
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, MOB_ID).is_none());
    set_jobs_raw(&mut world, "WHM", job_id("THF"), 49);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, MOB_ID).is_some(), "CLISTATUS then latches");
}

#[test]
fn job_change_while_shown_keeps_the_latched_gate_until_zone_or_map_close() {
    let (mut world, _) = fixture();
    world.insert_resource(kuluu_render_ui::input_mode::InputMode::default());
    add_actor(&mut world, MOB_ID, EntityKind::Mob, Vec3::X);
    set_jobs(&mut world, "THF", false);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, MOB_ID).is_some());
    set_jobs(&mut world, "WHM", false);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, MOB_ID).is_some(), "stale after job change");
    relatch(&mut world);
    assert!(dot(&mut world, MOB_ID).is_none(), "zone-in re-evaluates");
    set_jobs(&mut world, "THF", false);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, MOB_ID).is_none(), "stale the other way");
    // Map open hides the Compass; closing it latches again.
    world.insert_resource(map_mode());
    world.run_system_once(update_compass_dots).unwrap();
    world.insert_resource(kuluu_render_ui::input_mode::InputMode::default());
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, MOB_ID).is_some(), "map close re-evaluates");
}

fn map_mode() -> kuluu_render_ui::input_mode::InputMode {
    let mut stack = kuluu_render_ui::input_mode::MenuStack::default();
    stack.push(kuluu_render_ui::input_mode::MenuKind::Map);
    kuluu_render_ui::input_mode::InputMode::Menu(stack)
}

#[test]
fn ninja_widens_the_monster_range_and_fades_out_at_its_edge() {
    let (mut world, _) = fixture();
    add_actor(&mut world, MOB_ID, EntityKind::Mob, Vec3::X * 30.0);
    add_actor(&mut world, NPC_ID, EntityKind::Npc, Vec3::X * 30.0);
    set_jobs(&mut world, "THF", false);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, MOB_ID).is_none(), "30 yalm is past 28.8");
    assert!(
        dot(&mut world, NPC_ID).is_none(),
        "one range for every kind"
    );
    set_jobs_raw(&mut world, "THF", job_id("NIN"), 0);
    relatch(&mut world);
    assert!(
        dot(&mut world, MOB_ID).is_some(),
        "NIN support, level 0: range 36"
    );
    assert!(dot(&mut world, NPC_ID).is_some());
    let gate = MobGate::for_jobs(kuluu_render_core::snapshot::SelfJobs {
        main: job_id("WAR"),
        main_level: 99,
        sub: job_id("NIN"),
        sub_level: 0,
    });
    assert_eq!((gate.range, gate.scale, gate.enabled), (36.0, 1.0, false));
    assert_eq!(dot_strength(18.0, 36.0, 1.0), Some(1.0));
    assert_eq!(dot_strength(36.0, 36.0, 1.0), Some(0.0));
    assert_eq!(dot_strength(36.5, 36.0, 1.0), None);
}

/// The reference's monster dot as NIN, from its peak colour at each distance in yalms:
/// about 0.7 at 26, 0.45 at 30 and 0.15 at 34.
#[test]
fn ninja_monster_dot_opacity_follows_the_reference_readings() {
    const TOLERANCE: f32 = 0.1;
    let (mut world, _) = fixture();
    let mob = add_actor(&mut world, MOB_ID, EntityKind::Mob, Vec3::X);
    set_jobs(&mut world, "NIN", false);
    for (distance, expected) in [
        (20.0, 1.0),
        (26.0, 0.7),
        (30.0, 0.45),
        (34.0, 0.15),
        (35.5, 0.0),
    ] {
        world.get_mut::<Transform>(mob).unwrap().translation = Vec3::X * distance;
        world.run_system_once(update_compass_dots).unwrap();
        let alpha = dot(&mut world, MOB_ID).expect("a dot in range").2.alpha();
        assert!(
            (alpha - expected * MOB_DOT_COLOR.alpha()).abs() <= TOLERANCE,
            "{distance} yalm: {alpha}"
        );
    }
}

#[test]
fn every_kind_shares_the_job_range() {
    let (mut world, _) = fixture();
    let npc = add_actor(&mut world, NPC_ID, EntityKind::Npc, Vec3::X * 23.4);
    world.run_system_once(update_compass_dots).unwrap();
    let alpha = dot(&mut world, NPC_ID)
        .expect("drawn past 22 yalm")
        .2
        .alpha();
    assert!((alpha - 108.0 / 255.0).abs() < EPSILON, "{alpha}");
    world.get_mut::<Transform>(npc).unwrap().translation = Vec3::X * 29.0;
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, NPC_ID).is_none());
}

#[test]
fn dead_monster_dot_is_dimmed() {
    let (mut world, _) = fixture();
    add_actor(&mut world, MOB_ID, EntityKind::Mob, Vec3::X);
    set_jobs(&mut world, "THF", false);
    world.run_system_once(update_compass_dots).unwrap();
    assert_eq!(dot(&mut world, MOB_ID).unwrap().2, unlit(MOB_DOT_COLOR));
    let mut dead = wire_entity(MOB_ID, EntityKind::Mob);
    dead.hp_pct = Some(0);
    world.resource_mut::<EntityTable>().upsert(&dead);
    world.run_system_once(update_compass_dots).unwrap();
    assert_eq!(
        dot(&mut world, MOB_ID).unwrap().2,
        unlit(DEAD_MOB_DOT_COLOR)
    );
}

#[test]
fn dot_keeps_full_strength_then_fades_out_and_cuts_at_the_range() {
    let at = |distance| dot_strength(distance, RADAR_RANGE_YALMS, 1.0);
    assert_eq!(at(3.0), Some(1.0));
    assert_eq!(at(RADAR_RANGE_YALMS * RADAR_FADE_START_SHARE), Some(1.0));
    let mid = at(22.0).unwrap();
    assert!(mid < 1.0 && mid > 0.0);
    assert_eq!(at(RADAR_RANGE_YALMS), Some(0.0));
    assert_eq!(at(RADAR_RANGE_YALMS + 0.5), None);
    assert_eq!(at(f32::NAN), None);
}

#[test]
fn dot_alpha_follows_distance_and_the_rim_ratio_is_flattened() {
    let (mut world, _) = fixture();
    add_actor(&mut world, NPC_ID, EntityKind::Npc, Vec3::X * 20.0);
    world.run_system_once(update_compass_dots).unwrap();
    let (_, node, color) = dot(&mut world, NPC_ID).unwrap();
    let alpha = color.alpha();
    assert!(alpha < 1.0 && alpha > 0.5);
    let offset = dot_offset(&node);
    assert!((offset.x - 20.0 * RADAR_PX_PER_YALM).abs() < EPSILON);
    assert!(
        (RADAR_FLATTENING - 0.89 / 2.0).abs() < 0.01,
        "short axis is 0.89 px per yalm"
    );
}

#[test]
fn radar_removes_stale_out_of_range_hidden_and_missing_self_dots() {
    let (mut world, _) = fixture();
    let actor = add_actor(&mut world, NPC_ID, EntityKind::Npc, Vec3::X);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, NPC_ID).is_some());
    world.get_mut::<Transform>(actor).unwrap().translation = Vec3::X * RADAR_RANGE_YALMS * 2.0;
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, NPC_ID).is_none());
    world.get_mut::<Transform>(actor).unwrap().translation = Vec3::X;
    let mut hidden = wire_entity(NPC_ID, EntityKind::Npc);
    hidden.status = kuluu_snapshot::status_type::INVISIBLE;
    world.resource_mut::<EntityTable>().upsert(&hidden);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, NPC_ID).is_none());
    world
        .resource_mut::<EntityTable>()
        .upsert(&wire_entity(NPC_ID, EntityKind::Npc));
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, NPC_ID).is_some());
    world.resource_mut::<EntityTable>().remove(NPC_ID);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, NPC_ID).is_none());
    world
        .resource_mut::<EntityTable>()
        .upsert(&wire_entity(NPC_ID, EntityKind::Npc));
    world.run_system_once(update_compass_dots).unwrap();
    let self_entity = world
        .query_filtered::<Entity, With<IsSelf>>()
        .single(&world)
        .unwrap();
    world.despawn(self_entity);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, NPC_ID).is_none());
}

fn standard_look(id: u32, kind: EntityKind, modelid: u16) -> kuluu_snapshot::Entity {
    let mut entity = wire_entity(id, kind);
    entity.look = Some(kuluu_snapshot::EntityLook::Standard { modelid });
    entity
}

#[test]
fn a_marker_class_model_has_no_dot() {
    let (mut world, _) = fixture();
    add_actor(&mut world, NPC_ID, EntityKind::Npc, Vec3::X);
    add_actor(&mut world, MOB_ID, EntityKind::Mob, Vec3::X);
    add_actor(&mut world, PC_ID, EntityKind::Pc, Vec3::X);
    set_jobs(&mut world, "THF", false);
    // Auction counter, Home Point, house door, Odyssean Passage, then a moogle.
    for (modelid, drawn) in [
        (50, false),
        (51, false),
        (52, false),
        (2421, false),
        (82, true),
    ] {
        for (id, kind) in [(NPC_ID, EntityKind::Npc), (MOB_ID, EntityKind::Mob)] {
            world
                .resource_mut::<EntityTable>()
                .upsert(&standard_look(id, kind, modelid));
        }
        world
            .resource_mut::<EntityTable>()
            .upsert(&standard_look(PC_ID, EntityKind::Pc, modelid));
        world.run_system_once(update_compass_dots).unwrap();
        assert_eq!(dot(&mut world, NPC_ID).is_some(), drawn, "model {modelid}");
        assert_eq!(dot(&mut world, MOB_ID).is_some(), drawn, "model {modelid}");
        assert!(dot(&mut world, PC_ID).is_some(), "a player keeps its dot");
    }
}

#[test]
fn a_hidden_server_status_has_no_dot() {
    use kuluu_snapshot::status_type::{NORMAL, STATUS_4, STATUS_5, STATUS_7};
    let (mut world, _) = fixture();
    add_actor(&mut world, NPC_ID, EntityKind::Npc, Vec3::X);
    for (status, drawn) in [
        (NORMAL, true),
        (STATUS_4, false),
        (STATUS_5, false),
        (STATUS_7, false),
    ] {
        let mut npc = standard_look(NPC_ID, EntityKind::Npc, 82);
        npc.status = status;
        world.resource_mut::<EntityTable>().upsert(&npc);
        world.run_system_once(update_compass_dots).unwrap();
        assert_eq!(dot(&mut world, NPC_ID).is_some(), drawn, "status {status}");
    }
}

#[test]
fn keeping_the_server_height_does_not_decide_the_dot() {
    let (mut world, _) = fixture();
    add_actor(&mut world, NPC_ID, EntityKind::Npc, Vec3::X);
    let mut npc = standard_look(NPC_ID, EntityKind::Npc, 82);
    npc.position_update = Some(kuluu_snapshot::PositionUpdate {
        counter: 0,
        previous_counter: None,
        revision: 0,
        keeps_server_height: true,
    });
    world.resource_mut::<EntityTable>().upsert(&npc);
    world.run_system_once(update_compass_dots).unwrap();
    assert!(dot(&mut world, NPC_ID).is_some());
}

#[test]
fn every_dot_fades_with_height_and_is_gone_four_yalms_above_or_below() {
    let (mut world, _) = fixture();
    let actors = [
        (NPC_ID, EntityKind::Npc),
        (MOB_ID, EntityKind::Mob),
        (PC_ID, EntityKind::Pc),
        (PARTY_ID, EntityKind::Pc),
        (PET_ID, EntityKind::Pet),
    ]
    .map(|(id, kind)| (add_actor(&mut world, id, kind, Vec3::X), id));
    set_jobs(&mut world, "THF", false);
    for (height, opacity) in [
        (0.0, Some(1.0)),
        (-2.0, Some(1.0)),
        (2.5, Some(216.0 / 255.0)),
        (-3.5, Some(72.0 / 255.0)),
        (3.5, Some(72.0 / 255.0)),
        (4.0, None),
        (-8.0, None),
        (1.0, Some(1.0)),
    ] {
        for (actor, id) in actors {
            world.get_mut::<Transform>(actor).unwrap().translation = Vec3::new(1.0, height, 0.0);
            world.run_system_once(update_compass_dots).unwrap();
            let alpha = dot(&mut world, id).map(|(_, _, color)| color.alpha());
            match opacity {
                Some(expected) => {
                    let alpha = alpha.expect("a dot near the player's height");
                    assert!((alpha - expected).abs() < EPSILON, "{height}: {alpha}");
                }
                None => assert_eq!(alpha, None, "{height} yalm"),
            }
        }
    }
}

#[test]
fn logout_despawns_radar_children_and_next_login_recreates_them() {
    let (mut world, _) = fixture();
    add_actor(&mut world, NPC_ID, EntityKind::Npc, Vec3::X);
    world.run_system_once(update_compass_dots).unwrap();
    let first_dot = dot(&mut world, NPC_ID).unwrap().0;
    let roots: Vec<_> = world
        .query_filtered::<Entity, With<InGameEntity>>()
        .iter(&world)
        .collect();
    for root in roots {
        world.despawn(root);
    }
    assert_eq!(world.query::<&CompassPanel>().iter(&world).count(), 0);
    assert_eq!(world.query::<&CompassDot>().iter(&world).count(), 0);
    spawn_stack(&mut world);
    world.run_system_once(update_compass_dots).unwrap();
    assert_ne!(dot(&mut world, NPC_ID).unwrap().0, first_dot);
}

#[test]
fn compass_art_uses_all_dat_quadrants_and_north_tint_when_available() {
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let (mut world, _) = fixture();
    world.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
    world.init_resource::<UiElementAtlas>();
    world.run_system_once(update_compass_art).unwrap();
    let (_, children) = world
        .query_filtered::<(Entity, &Children), With<CompassRose>>()
        .single(&world)
        .unwrap();
    assert_eq!(
        children.len(),
        4,
        "dial contains all four mirrored quadrants"
    );
    let mut positions = Vec::new();
    for child in children {
        let node = world.get::<Node>(*child).unwrap();
        assert_eq!(node.width, Val::Percent(50.0));
        assert_eq!(node.height, Val::Percent(50.0));
        positions.push((node.left, node.top));
    }
    for x in [0.0, 50.0] {
        for y in [0.0, 50.0] {
            assert!(positions.contains(&(Val::Percent(x), Val::Percent(y))));
        }
    }
    let mut labels = world.query::<(&CompassLabel, &Children)>();
    for (label, children) in labels.iter(&world) {
        let image = world.get::<ImageNode>(children[0]).unwrap();
        let color = image.color.to_srgba();
        assert_eq!(color.alpha, 1.0, "DAT opacity is baked into the DXT3 image");
        if label.direction == Vec2::NEG_Y {
            assert!(color.red > color.green && color.red > color.blue);
        } else {
            assert_eq!(color.red, color.green);
            assert_eq!(color.red, color.blue);
        }
    }
    let letters: Vec<Entity> = world
        .query_filtered::<Entity, With<CompassLabel>>()
        .iter(&world)
        .collect();
    for letter in letters {
        let mut layers = world.get::<Children>(letter).unwrap().iter();
        assert!(
            layers.all(|layer| world.get::<ImageNode>(layer).is_some()),
            "art replaces the whole outlined fallback"
        );
    }
    world.run_system_once(update_compass_art).unwrap();
    assert_eq!(
        world
            .query_filtered::<&Children, With<CompassRose>>()
            .single(&world)
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn track_pointer_and_cardinals_share_camera_relative_bearings() {
    for facing in [Vec2::NEG_Y, Vec2::X, Vec2::Y, Vec2::NEG_X] {
        let right = Vec2::new(-facing.y, facing.x);
        assert!(track_pointer_theta(facing, facing).abs() < EPSILON);
        assert!((track_pointer_theta(facing, right) - std::f32::consts::FRAC_PI_2).abs() < EPSILON);
        assert!(
            (track_pointer_theta(facing, -facing).abs() - std::f32::consts::PI).abs() < EPSILON
        );
    }
}

#[test]
fn track_arrow_sits_on_the_flattened_rim_toward_the_target() {
    let facing = Vec2::NEG_Y;
    let reach = RADAR_RADIUS_PX + TRACK_POINTER_GAP_PX;
    let ahead = track_pointer_offset(facing, facing * 90.0).unwrap();
    assert!(ahead.x.abs() < EPSILON && (ahead.y + reach * RADAR_FLATTENING).abs() < EPSILON);
    let behind = track_pointer_offset(facing, -facing).unwrap();
    assert!((behind.y - reach * RADAR_FLATTENING).abs() < EPSILON);
    let right = track_pointer_offset(facing, Vec2::new(-facing.y, facing.x)).unwrap();
    assert!((right.x - reach).abs() < EPSILON && right.y.abs() < EPSILON);
    assert_eq!(track_pointer_offset(facing, Vec2::ZERO), None);
}

#[test]
fn track_arrow_turns_with_the_camera() {
    let to_target = Vec2::X * 60.0;
    let east = track_pointer_offset(Vec2::X, to_target).unwrap();
    let north = track_pointer_offset(Vec2::NEG_Y, to_target).unwrap();
    assert!(east.y < 0.0, "a target ahead is drawn above the center");
    assert!(
        north.x > 0.0,
        "a target to the right is drawn right of the center"
    );
}

fn update_systems(app: &App) -> usize {
    app.world()
        .resource::<Schedules>()
        .get(Update)
        .map_or(0, |schedule| schedule.systems_len())
}

fn respawn_stack(world: &mut World) {
    let roots: Vec<_> = world
        .query_filtered::<Entity, With<InGameEntity>>()
        .iter(world)
        .collect();
    for root in roots {
        world.despawn(root);
    }
    spawn_stack(world);
}

/// The letter of one fallback cardinal, checked to carry the shared outline
/// under its foreground.
fn outlined_cardinal(world: &World, wrapper: Entity) -> String {
    let layers: Vec<Entity> = world
        .get::<Children>(wrapper)
        .expect("outlined cardinal")
        .iter()
        .collect();
    let strokes = layers
        .iter()
        .filter(|layer| world.get::<style::OutlineStroke>(**layer).is_some())
        .count();
    assert_eq!(strokes, style::OUTLINE_OFFSETS.len());
    assert_eq!(layers.len(), strokes + 1);
    let text = |layer: &Entity| world.get::<Text>(*layer).expect("text cardinal").0.clone();
    let letter = text(layers.last().unwrap());
    for layer in &layers {
        assert_eq!(text(layer), letter);
    }
    letter
}

#[test]
fn baseline_draws_owned_rose_and_text_cardinals_without_loading_an_image() {
    use crate::hud::art::OwnedVectorArtPlugin;
    let mut app = App::new();
    app.add_plugins(OwnedVectorArtPlugin)
        .init_resource::<Assets<Image>>();
    respawn_stack(app.world_mut());
    app.update();
    let world = app.world_mut();
    let children: Vec<Entity> = world
        .query_filtered::<&Children, With<CompassRose>>()
        .single(world)
        .unwrap()
        .iter()
        .collect();
    assert_eq!(children.len(), 1, "the hub; the face is one mask");
    for id in &children {
        assert!(world.get::<ImageNode>(*id).is_none());
    }
    assert!(world
        .query_filtered::<&ImageNode, With<CompassRose>>()
        .iter(world)
        .next()
        .is_none());
    assert_eq!(world.query::<&CompassArtLoaded>().iter(world).count(), 0);
    let mut labels = world.query::<(&CompassLabel, &Children)>();
    let wrappers: Vec<Entity> = labels
        .iter(world)
        .map(|(_, children)| {
            assert_eq!(children.len(), 1);
            children[0]
        })
        .collect();
    let mut letters: Vec<String> = wrappers
        .into_iter()
        .map(|wrapper| outlined_cardinal(world, wrapper))
        .collect();
    letters.sort();
    assert_eq!(letters, ["E", "N", "S", "W"]);
}

#[test]
fn compass_art_loader_belongs_to_the_comparison_provider_alone() {
    use crate::hud::art::{ClientDatArtPlugin, OwnedVectorArtPlugin};
    let mut baseline = App::new();
    baseline.add_plugins(OwnedVectorArtPlugin);
    let mut comparison = App::new();
    comparison.add_plugins(ClientDatArtPlugin);
    assert!(update_systems(&comparison) > update_systems(&baseline));
}

#[test]
fn reentry_recreates_one_compass_without_duplicate_rose_or_labels() {
    let (mut world, _) = fixture();
    for _ in 0..3 {
        respawn_stack(&mut world);
        assert_eq!(world.query::<&CompassPanel>().iter(&world).count(), 1);
        assert_eq!(world.query::<&CompassRose>().iter(&world).count(), 1);
        assert_eq!(world.query::<&CompassLabel>().iter(&world).count(), 4);
        let hubs = world
            .query_filtered::<&Children, With<CompassRose>>()
            .single(&world)
            .unwrap()
            .len();
        assert_eq!(hubs, 1);
    }
}

/// The mean sRGB bytes of the disc inside nine tenths of its radius over a flat `ground`.
fn disc_mean(palette: &face::FacePalette, ground: [f32; 3], linear: bool) -> [f32; 3] {
    let texels = face::face_texels(palette);
    let side = face::FACE_SIDE;
    let to_linear = |byte: f32| Color::srgb(byte / 255.0, 0.0, 0.0).to_linear().red;
    let to_byte = |value: f32| Color::linear_rgb(value, 0.0, 0.0).to_srgba().red * 255.0;
    let mut sum = [0.0; 3];
    let mut count = 0.0;
    for y in 0..side {
        for x in 0..side {
            let at = (UVec2::new(x, y).as_vec2() + Vec2::splat(0.5)) / (side as f32 * 0.5);
            if (at - Vec2::ONE).length() >= 0.9 {
                continue;
            }
            let texel = &texels[((y * side + x) * 4) as usize..][..4];
            let alpha = f32::from(texel[3]) / 255.0;
            for channel in 0..3 {
                let (under, over) = (ground[channel], f32::from(texel[channel]));
                sum[channel] += if linear {
                    to_byte(to_linear(under) * (1.0 - alpha) + to_linear(over) * alpha)
                } else {
                    under * (1.0 - alpha) + over * alpha
                };
            }
            count += 1.0;
        }
    }
    sum.map(|total| total / count)
}

/// The ground under the reference disc and its measured mean: snow at zone 112, then two
/// views of the dark ground at zone 101.
const REFERENCE_DISC: [([f32; 3], [f32; 3]); 3] = [
    ([255.0, 255.0, 255.0], [209.5, 210.6, 215.8]),
    ([128.7, 128.6, 114.6], [128.2, 128.2, 123.1]),
    ([114.2, 113.3, 105.3], [119.3, 121.2, 113.0]),
];

#[test]
fn rose_face_tint_and_alpha_match_the_reference_disc_in_both_blends() {
    assert_eq!(face::BYTE_FACE.alpha, 0.35);
    assert_eq!(face::BYTE_FACE.face, [133, 136, 148]);
    assert_eq!(face::LINEAR_FACE.alpha, 0.435);
    assert_eq!(face::LINEAR_FACE.face, [130, 132, 139]);
    for (palette, linear) in [(&face::BYTE_FACE, false), (&face::LINEAR_FACE, true)] {
        for (ground, reference) in REFERENCE_DISC {
            let mean = disc_mean(palette, ground, linear);
            for (got, want) in mean.into_iter().zip(reference) {
                assert!(
                    (got - want).abs() <= want * 0.05,
                    "{mean:?} vs {reference:?}"
                );
            }
        }
    }
}

#[test]
fn rose_spokes_are_darker_than_the_face() {
    let texels = face::face_texels(&face::BYTE_FACE);
    let side = face::FACE_SIDE;
    let red = |x: u32, y: u32| texels[((y * side + x) * 4) as usize];
    let quarter = side / 4;
    assert!(red(side / 2, quarter) < face::BYTE_FACE.face[0]);
    assert!(red(side / 2, side - quarter) < face::BYTE_FACE.face[0]);
    assert_eq!(red(quarter + 6, quarter - 2), face::BYTE_FACE.face[0]);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn track_arrow_mask_is_a_downward_triangle() {
    let side = 32u32;
    let mask = down_triangle_mask(side);
    let alpha = |x: u32, y: u32| mask[((y * side + x) * 4 + 3) as usize];
    assert_eq!(alpha(side / 2, side / 2), 255);
    assert_eq!(alpha(1, side / 2), 0);
    assert_eq!(alpha(side - 2, side / 2), 0);
    assert!(alpha(3, 1) > 0);
    assert_eq!(alpha(3, side - 2), 0);
}

/// What the UI draws for a dot when the byte-space pass is absent.
fn unlit(color: Color) -> Color {
    dot_paint(color, None).0
}

/// The bytes a dot of `color` and `strength` adds through the byte-space stage.
fn added(color: Color, strength: f32) -> [f32; 3] {
    let (fill, quad) = dot_paint(
        color.with_alpha(strength),
        Some(&Handle::<Image>::default()),
    );
    assert_eq!(fill, Color::NONE);
    let quad = quad.expect("the byte-space pass draws the dot");
    assert_eq!(quad.blend, ByteSpaceUiBlend::SourceAlphaAdditive);
    assert_eq!(quad.tint_argb, DOT_NEUTRAL_TINT);
    let [red, green, blue, alpha] =
        quad.prepared.loaded_colors[0].map(|byte| (f32::from(byte) * 2.0 / 255.0).min(1.0));
    [red, green, blue].map(|channel| channel * alpha * 255.0)
}

/// Dot peaks read on the reference screen with the background beside each, within the 0.1
/// tolerance (docs/stage44-check-implement-d433-w263-20261227.json,
/// docs/compass-charges-party-paired-observations-survey-b64a-w88-20261227.json,
/// docs/paired-questions-implement-d433-w259-20261227.json). The monster readings are as
/// NIN, by distance in yalms.
#[test]
fn dots_add_to_the_background_as_on_the_reference() {
    const TOLERANCE: f32 = 25.5;
    let nin = NIN_RADAR_RANGE_YALMS;
    let base = RADAR_RANGE_YALMS;
    let mob = MOB_DOT_COLOR;
    let npc = NPC_DOT_COLOR;
    type Dot = (Color, f32, f32);
    let readings: [(&[Dot], [u8; 3], [u8; 3]); 12] = [
        (&[(mob, 23.0, nin)], [56, 44, 52], [255, 104, 100]),
        (&[(mob, 26.0, nin)], [56, 44, 52], [203, 70, 72]),
        (&[(mob, 30.0, nin)], [68, 56, 66], [165, 85, 87]),
        (&[(mob, 34.0, nin)], [68, 54, 66], [86, 51, 58]),
        (&[(mob, 35.5, nin)], [68, 55, 69], [68, 55, 69]),
        (&[(npc, 10.0, base)], [78, 67, 57], [81, 156, 93]),
        (&[(npc, 3.0, base)], [147, 153, 143], [152, 237, 173]),
        (&[(npc, 23.4, base)], [114, 84, 58], [120, 129, 75]),
        (
            &[(PC_DOT_COLOR, 0.0, base)],
            [150, 161, 164],
            [139, 179, 251],
        ),
        (
            &[(PARTY_DOT_COLOR, 3.0, base)],
            [152, 162, 157],
            [231, 195, 251],
        ),
        (
            &[(PET_DOT_COLOR, 3.0, base)],
            [149, 151, 134],
            [244, 249, 135],
        ),
        (
            &[(PARTY_DOT_COLOR, 3.0, base), (PET_DOT_COLOR, 3.0, base)],
            [156, 157, 135],
            [255, 255, 243],
        ),
    ];
    for (dots, background, reference) in readings {
        let mut screen = background.map(f32::from);
        for &(color, distance, range) in dots {
            let strength = dot_strength(distance, range, 1.0).expect("in range");
            for (channel, add) in screen.iter_mut().zip(added(color, strength)) {
                *channel = (*channel + add).min(255.0);
            }
        }
        for (drawn, read) in screen.into_iter().zip(reference) {
            assert!(
                (drawn - f32::from(read)).abs() <= TOLERANCE,
                "{reference:?}: {screen:?}"
            );
        }
    }
}

#[test]
fn a_dot_without_the_byte_space_pass_is_drawn_over_a_middle_grey() {
    let (fill, quad) = dot_paint(NPC_DOT_COLOR.with_alpha(0.5), None);
    assert!(quad.is_none());
    let fill = fill.to_srgba();
    for (channel, expected) in [(fill.red, 110), (fill.green, 187), (fill.blue, 134)] {
        assert!((channel * 255.0 - expected as f32).abs() < 1.0);
    }
    assert_eq!(fill.alpha, 0.5);
}

/// The reference party dot reads (92, 16, 0) above the PC dot of the same frame.
#[test]
fn the_party_dot_sits_above_the_pc_dot_as_on_the_reference() {
    let (party, pc) = (added(PARTY_DOT_COLOR, 1.0), added(PC_DOT_COLOR, 1.0));
    for (channel, reference) in [92.0, 16.0, 0.0].into_iter().enumerate() {
        let difference = party[channel] - pc[channel];
        assert!(
            (difference - reference).abs() <= 25.5,
            "{channel}: {difference}"
        );
    }
}
