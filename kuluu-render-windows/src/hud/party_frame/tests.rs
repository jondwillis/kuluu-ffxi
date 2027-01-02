use super::*;
use crate::hud::gauge::{GaugeFill, GaugeTrack};
use crate::hud::style::pt;
use kuluu_render_ui::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

/// The reference Search Results name zone 156 'ThroneRm_S'; the table also
/// keeps the names of the zones that need no suffix. Skips without an install.
#[test]
fn install_zone_short_names_cover_the_past_zones() {
    use bevy::ecs::system::RunSystemOnce;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    if ffxi_dat::zone_short_names::read_area_short_names(&root).is_empty() {
        eprintln!("SKIP: short area-name table unavailable for this build");
        return;
    }
    let mut world = World::new();
    world.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
    world.init_resource::<ZoneShortNames>();
    world.run_system_once(load_zone_short_names_system).unwrap();
    let names = world.resource::<ZoneShortNames>();
    for (zone, name) in [
        (100, "WRonfaure"),
        (137, "Xarcabard_S"),
        (156, "ThroneRm_S"),
        (230, "SSandOria"),
        (243, "RuLudeGard"),
    ] {
        assert_eq!(names.get(zone), Some(name), "zone {zone}");
    }
}

/// Gated on an identified retail-2026 install (self-skips): the marker shows on the main
/// target's row only and hides with no target.
#[test]
fn real_dat_row_pointer_follows_the_target() {
    use bevy::ecs::system::RunSystemOnce;
    let Some(root) = ffxi_dat::archive::open_test_install() else {
        return;
    };
    let mut world = World::new();
    world.insert_resource(UiElementDatRoot(Some(std::sync::Arc::new(root))));
    world.insert_resource(HudCursorArt::ClientDat);
    world.init_resource::<UiElementAtlas>();
    world.init_resource::<Assets<Image>>();
    world.init_resource::<Time>();
    world.insert_resource(Target { id: Some(7) });
    let spawn = |world: &mut World, id| world.spawn((PartyRowPointer(id), Visibility::Hidden)).id();
    let (own, other) = (spawn(&mut world, 7), spawn(&mut world, 8));
    world
        .run_system_once(update_party_row_pointer_system)
        .unwrap();
    let shown = |world: &World, e| *world.get::<Visibility>(e).unwrap() == Visibility::Inherited;
    assert!(shown(&world, own) && !shown(&world, other));
    assert_ne!(
        world.get::<ImageNode>(own).unwrap().image,
        ImageNode::default().image,
        "the arrow cell loaded"
    );
    assert!(world.get::<ImageNode>(other).is_none());
    world.resource_mut::<Target>().id = None;
    world
        .run_system_once(update_party_row_pointer_system)
        .unwrap();
    assert!(!shown(&world, own) && !shown(&world, other));
}

fn invite_icon_app(selection: HudCursorArt) -> App {
    let mut app = App::new();
    app.insert_resource(selection)
        .init_resource::<SceneState>()
        .init_resource::<UiElementAtlas>()
        .init_resource::<UiElementDatRoot>()
        .init_resource::<Assets<Image>>()
        .add_systems(Update, update_party_invite_icon_system);
    app
}

fn icon_display(app: &mut App) -> Display {
    let mut q = app
        .world_mut()
        .query_filtered::<&Node, With<PartyInviteIcon>>();
    q.single(app.world()).unwrap().display
}

#[test]
fn invite_icon_shows_only_while_an_invitation_is_pending() {
    let mut app = invite_icon_app(HudCursorArt::Owned);
    app.world_mut().spawn((
        PartyInviteIcon,
        Node {
            display: Display::None,
            ..default()
        },
    ));
    app.update();
    assert_eq!(icon_display(&mut app), Display::None);

    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .party_invite = Some("Cleanup".into());
    app.update();
    assert_eq!(icon_display(&mut app), Display::Flex);

    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .party_invite = None;
    app.update();
    assert_eq!(icon_display(&mut app), Display::None);
}

/// Without the UI DATs the comparison provider has no art, so nothing appears.
#[test]
fn comparison_invite_icon_stays_hidden_without_art() {
    let mut app = invite_icon_app(HudCursorArt::ClientDat);
    app.world_mut().spawn((
        PartyInviteIcon,
        Node {
            display: Display::None,
            ..default()
        },
    ));
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .party_invite = Some("Cleanup".into());
    app.update();
    assert_eq!(icon_display(&mut app), Display::None);
}

fn child_count(app: &App, entity: Entity) -> usize {
    app.world()
        .get::<Children>(entity)
        .map_or(0, |children| children.len())
}

/// The owned sign draws without an atlas, and a provider change tears down
/// the previous provider's art.
#[test]
fn owned_invite_sign_needs_no_atlas_and_yields_to_the_comparison_provider() {
    let mut app = App::new();
    app.init_resource::<HudCursorArt>()
        .init_resource::<SceneState>()
        .add_systems(Update, update_party_invite_icon_system);
    let icon = app
        .world_mut()
        .spawn((
            PartyInviteIcon,
            Node {
                display: Display::None,
                ..default()
            },
        ))
        .id();
    app.update();
    assert_eq!(
        child_count(&app, icon),
        0,
        "nothing draws before an invitation"
    );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .party_invite = Some("Cleanup".into());
    app.update();
    assert_eq!(icon_display(&mut app), Display::Flex);
    assert!(child_count(&app, icon) > 0);
    assert!(app.world().get::<ImageNode>(icon).is_none());

    *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::ClientDat;
    app.update();
    assert_eq!(child_count(&app, icon), 0, "the owned sign is torn down");
    assert_eq!(
        icon_display(&mut app),
        Display::None,
        "the comparison icon has no art without the UI DATs"
    );
    *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::Owned;
    app.update();
    assert_eq!(icon_display(&mut app), Display::Flex);
}

/// The owned marker draws on the target's row without an atlas, follows the
/// target, and yields to the comparison provider.
#[test]
fn owned_row_pointer_follows_the_target_without_an_atlas() {
    let mut app = App::new();
    app.init_resource::<HudCursorArt>()
        .init_resource::<Time>()
        .insert_resource(Target { id: Some(7) })
        .add_systems(Update, update_party_row_pointer_system);
    let own = app
        .world_mut()
        .spawn((PartyRowPointer(7), Visibility::Hidden))
        .id();
    let other = app
        .world_mut()
        .spawn((PartyRowPointer(8), Visibility::Hidden))
        .id();
    app.update();
    app.update();
    let shown = |app: &App, e| *app.world().get::<Visibility>(e).unwrap() == Visibility::Inherited;
    assert!(shown(&app, own) && !shown(&app, other));
    assert_eq!(child_count(&app, own), 1);
    assert!(app.world().get::<ImageNode>(own).is_none());
    app.update();
    assert_eq!(
        child_count(&app, own),
        1,
        "an unchanged selection keeps its marker"
    );

    app.world_mut().resource_mut::<Target>().id = Some(8);
    app.update();
    assert!(!shown(&app, own) && shown(&app, other));

    *app.world_mut().resource_mut::<HudCursorArt>() = HudCursorArt::ClientDat;
    app.update();
    assert_eq!(child_count(&app, own), 0, "the owned marker is torn down");
    assert_eq!(child_count(&app, other), 0);
    assert!(
        !shown(&app, other),
        "the comparison marker has no art without the UI DATs"
    );
}

#[test]
fn the_solo_frame_carries_one_invite_icon_on_its_corner() {
    let mut app = App::new();
    app.add_systems(Startup, spawn_party_frames);
    app.update();
    let mut q = app
        .world_mut()
        .query_filtered::<(&Node, &ChildOf), With<PartyInviteIcon>>();
    let icons: Vec<_> = q.iter(app.world()).collect();
    assert_eq!(icons.len(), 1);
    let (node, parent) = icons[0];
    let root = app.world().get::<PartyFrameRoot>(parent.parent()).unwrap();
    assert_eq!(root.party_no, 0);
    assert_eq!(node.left, pt(-7.0));
    assert_eq!(node.top, pt(-7.0));
    assert_eq!(node.width, pt(INVITE_ICON_PX));
}

#[test]
fn party_title_survives_member_departure_until_breakup() {
    let mut app = App::new();
    app.init_resource::<SceneState>()
        .init_resource::<Target>()
        .init_resource::<PartyFrameSettings>()
        .init_resource::<NameColorTable>()
        .add_systems(Startup, spawn_party_frames)
        .add_systems(Update, update_party_frame_system);
    let mut leader = test_member("Leader");
    leader.party_no = ffxi_proto::decode::NO_PARTY;
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(leader.id);
        scene.snapshot.party = vec![leader.clone()];
    }
    fn title(app: &mut App) -> String {
        app.update();
        let world = app.world_mut();
        world
            .query::<(&PartyTitle, &Text)>()
            .iter(world)
            .find(|(title, _)| title.party_no == 0)
            .unwrap()
            .1
             .0
            .clone()
    }
    assert_eq!(title(&mut app), "Solo");
    leader.party_no = 0;
    leader.is_party_leader = true;
    // Zone 0 puts both members in the own zone, so their rows have bars.
    leader.zone_no = 0;
    let mut member = test_member("Member");
    member.id = leader.id + 1;
    member.zone_no = 0;
    app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![leader.clone(), member];
    assert_eq!(title(&mut app), "Party");
    let marks = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&PartyLeaderMark>().iter(world).count()
    };
    assert_eq!(marks(&mut app), 1, "only the leader's row has the mark");
    app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![leader.clone()];
    assert_eq!(
        title(&mut app),
        "Party",
        "a remaining leader still owns a party"
    );
    leader.is_party_leader = false;
    leader.party_no = ffxi_proto::decode::NO_PARTY;
    app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![leader];
    assert_eq!(title(&mut app), "Solo");
    assert_eq!(marks(&mut app), 0);
}

/// The reference colour table can land after the first party draw; its content
/// version has to be part of the key or late-loaded colours sit stale until
/// an unrelated field happens to change.
#[test]
fn content_key_tracks_name_color_table_generation() {
    let snap = kuluu_snapshot::SceneSnapshot::default();
    let a = party_content_key(&snap, 0, 0, 0);
    let b = party_content_key(&snap, 1, 0, 0);
    assert_eq!(a.party, b.party, "same scene, only the table moved");
    assert_ne!(a.name_color_generation, b.name_color_generation);
    assert_ne!(a, b, "late table load must force a rebuild");
}

#[test]
fn content_key_tracks_self_identity_for_alliance_grouping() {
    let mut snap = kuluu_snapshot::SceneSnapshot::default();
    let unknown = party_content_key(&snap, 0, 0, 0);
    snap.self_char_id = Some(42);
    assert_ne!(unknown, party_content_key(&snap, 0, 0, 0));
}

#[test]
fn a_party_title_keeps_clear_of_the_panel_above() {
    let mut app = App::new();
    app.add_systems(Startup, spawn_party_frames);
    app.update();
    let world = app.world_mut();
    let margins: Vec<Val> = world
        .query_filtered::<&Node, With<PartyFrameRoot>>()
        .iter(world)
        .map(|node| node.margin.top)
        .collect();
    assert_eq!(margins, vec![style::space::TITLE_PROTRUSION.val(); 3]);
    let titles: Vec<Entity> = world
        .query_filtered::<&ChildOf, With<PartyTitle>>()
        .iter(world)
        .map(|c| c.parent())
        .collect();
    assert_eq!(titles.len(), 3);
    for title in titles {
        let holder = world.get::<ChildOf>(title).unwrap().parent();
        let node = world.get::<Node>(holder).unwrap();
        assert_eq!(node.top, (-style::space::TITLE_RULE_OFFSET).val());
        assert!(world.get::<crate::hud::chrome::TitleRow>(holder).is_some());
        let strokes = world
            .get::<Children>(title)
            .unwrap()
            .iter()
            .filter(|c| world.get::<style::OutlineStroke>(*c).is_some())
            .count();
        assert_eq!(strokes, 8, "titles are outlined like the reference");
    }
}

fn test_member(name: &str) -> kuluu_snapshot::PartyMember {
    kuluu_snapshot::PartyMember {
        id: 5,
        act_index: 0,
        name: Some(name.into()),
        hp: 34,
        mp: 0,
        tp: 0,
        hp_pct: 100,
        mp_pct: 0,
        zone_no: 230,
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
fn reference_name_uses_one_cell_for_the_ellipsis() {
    assert_eq!(reference_name("Launchtwo", 10), "Launchtwo");
    assert_eq!(reference_name("Launchtwo", 9), "Launchtwo");
    assert_eq!(reference_name("Launchtwo", 8), "Launcht…");
    assert_eq!(reference_name("Shadenative", 9), "Shadena…");
    assert_eq!(reference_name("Shadecheck", 9), "Shadech…");
    assert_eq!(reference_name("Shadecheck", 7), "Shadec…");
}

#[test]
fn reference_name_and_value_fit_the_panel_without_touching() {
    let advance = |size: f32| size * style::MONO_ADVANCE_EM;
    let content = style::space::PANEL_WIDTH.pt() - 2.0 - 2.0 * REF_PAD_X;
    for value in ["0", "34", "1234", "9999/9999"] {
        for name in ["Launchtwo", "Abcdefghijklmnop"] {
            let shown = reference_name(name, reference_name_budget(value));
            let used = shown.chars().count() as f32 * advance(style::text_size::NAME.pt())
                + REF_NAME_VALUE_GAP_PX
                + value.chars().count() as f32 * advance(style::text_size::VALUE.pt())
                + REF_MP_COLUMN;
            assert!(
                used <= content || shown.chars().count() <= 4,
                "{shown} + {value} needs {used} of {content}"
            );
        }
    }
}

#[test]
fn content_key_tracks_zone_short_name_generation() {
    let snap = kuluu_snapshot::SceneSnapshot::default();
    assert_ne!(
        party_content_key(&snap, 0, 0, 0),
        party_content_key(&snap, 0, 1, 0),
        "a late short-name table load must force a rebuild"
    );
}

/// Rows for `member` seen from a player in `self_zone`, as (role, text).
fn reference_rows(
    member: kuluu_snapshot::PartyMember,
    self_zone: u16,
) -> Vec<(RefRowText, String)> {
    let parts = reference_row_parts(member, self_zone).into_iter();
    parts.map(|(role, text, _)| (role, text)).collect()
}

/// As [`reference_rows`], with each main text's colour. Self is char 1.
fn reference_row_parts(
    member: kuluu_snapshot::PartyMember,
    self_zone: u16,
) -> Vec<(RefRowText, String, Color)> {
    let mut app = App::new();
    app.add_systems(Startup, move |mut commands: Commands| {
        let snap = kuluu_snapshot::SceneSnapshot {
            zone_id: Some(self_zone),
            ..Default::default()
        };
        let mut short = ZoneShortNames {
            names: vec![String::new(); 232],
            ..Default::default()
        };
        short.names[230] = "SSandOria".into();
        short.names[231] = "NSandOria".into();
        commands.spawn(Node::default()).with_children(|host| {
            spawn_member_row(
                host,
                &member,
                false,
                &PartyFrameSettings::default(),
                &NameColorTable::default(),
                None,
                Some(&short),
                Some(1),
                None,
                &snap,
            );
        });
    });
    app.update();
    let world = app.world_mut();
    world
        .query::<(&RefRowText, &Text, &TextColor)>()
        .iter(world)
        .map(|(role, t, c)| (*role, t.0.clone(), c.0))
        .collect()
}

/// Party list names are white for self and other members alike, and
/// dimmed for a member in another zone (parity-survey-61fc g2 pt1, oz2).
#[test]
fn member_names_draw_white_and_dim_when_away() {
    let white = NameColorTable::default().color(ncol::PC);
    assert_ne!(white, NameColorTable::default().color(ncol::PARTY));
    for (id, zone_no, want) in [(1, 0, white), (2, 0, white), (2, 230, theme::MUTED)] {
        let mut m = test_member("Surveytwon");
        (m.id, m.zone_no) = (id, zone_no);
        let rows = reference_row_parts(m, 100);
        let name = rows.iter().find(|(role, _, _)| *role == RefRowText::Name);
        assert_eq!(name.unwrap().2, want, "member {id} in zone {zone_no}");
    }
}

/// Pair 2026-12-23: the reference cuts a ten-letter absent name to seven
/// letters and draws the zone in the name's dim colour.
#[test]
fn an_absent_member_with_no_hp_truncates_and_dims() {
    let mut away = test_member("Surveyfour");
    away.hp = 0;
    let parts = reference_row_parts(away, 231);
    let (_, name, name_color) = &parts[0];
    let (_, _, zone_color) = parts
        .iter()
        .find(|(role, ..)| *role == RefRowText::Zone)
        .unwrap();
    assert_eq!(name, "Surveyf…");
    assert_eq!((*name_color, *zone_color), (theme::MUTED, theme::MUTED));
}

/// GROUP_LIST/ATTR zone 0 and GROUP_TBL's own zone both mean "here";
/// another nonzero zone puts the zone under the name instead of bars.
#[test]
fn out_of_zone_rows_follow_server_zone_semantics() {
    let mut here = test_member("Readability");
    here.zone_no = 0;
    assert!(reference_rows(here.clone(), 231)
        .iter()
        .any(|(role, _)| *role == RefRowText::Hp));
    here.zone_no = 231;
    assert!(reference_rows(here.clone(), 231)
        .iter()
        .all(|(role, _)| *role != RefRowText::Zone));

    let mut away = test_member("Readability");
    away.zone_no = 230;
    let rows = reference_rows(away, 231);
    assert!(
        rows.contains(&(RefRowText::Zone, "(SSandOria)".into())),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .all(|(role, _)| !matches!(role, RefRowText::Hp | RefRowText::Mp | RefRowText::Tp)),
        "no values for an absent member: {rows:?}"
    );
    let name_of = |rows: &[(RefRowText, String)]| {
        rows.iter()
            .find(|(role, _)| *role == RefRowText::Name)
            .map(|(_, t)| t.clone())
            .unwrap()
    };
    let mut present = test_member("Readability");
    present.zone_no = 0;
    assert_eq!(
        name_of(&rows),
        name_of(&reference_rows(present, 231)),
        "absent and present rows truncate a name alike"
    );
    assert!(
        !name_of(&rows).contains('('),
        "the zone is not appended to the name"
    );
}

#[test]
fn a_member_of_no_zone_draws_its_name_alone() {
    let mut member = test_member("Readability");
    member.zone_no = kuluu_snapshot::PARTY_ZONE_NOWHERE;
    let rows = reference_rows(member, 231);
    assert!(rows.iter().any(|(role, _)| *role == RefRowText::Name));
    assert!(
        rows.iter().all(|(role, _)| !matches!(
            role,
            RefRowText::Zone | RefRowText::Hp | RefRowText::Mp | RefRowText::Tp
        )),
        "{rows:?}"
    );
}

#[test]
fn the_own_row_reads_the_monster_name_over_the_character_name() {
    let mut member = test_member("Trialfk");
    member.id = 7;
    let name = |self_id, monster| member_name(&member, self_id, Some("Trialfk"), monster);
    assert_eq!(name(Some(7), Some("A.M. Rabbit")), "A.M. Rabbit");
    assert_eq!(name(Some(7), None), "Trialfk");
    assert_eq!(name(Some(8), Some("A.M. Rabbit")), "Trialfk");
}

#[test]
fn reference_row_spawns_name_value_and_bars() {
    let mut app = App::new();
    let mut member = test_member("Launchtwo");
    member.mp = 73;
    member.mp_pct = 42;
    member.tp = 1345;
    app.add_systems(Startup, move |mut commands: Commands| {
        commands.spawn(Node::default()).with_children(|host| {
            spawn_row_ref(
                host,
                &member,
                false,
                &PartyFrameSettings { show_tp: false },
                member.name.clone().unwrap(),
                Color::WHITE,
                None,
            );
        });
    });
    app.update();
    let world = app.world_mut();
    let texts: Vec<(RefRowText, String)> = world
        .query::<(&RefRowText, &Text)>()
        .iter(world)
        .map(|(role, t)| (*role, t.0.clone()))
        .collect();
    assert_eq!(
        texts,
        [
            (RefRowText::Name, "Launchtwo".into()),
            (RefRowText::Hp, "34".into()),
            (RefRowText::Mp, "73".into())
        ]
    );
    let mp_color = world
        .query::<(&RefRowText, &TextColor)>()
        .iter(world)
        .find(|(role, _)| **role == RefRowText::Mp)
        .unwrap()
        .1;
    assert_eq!(mp_color.0, theme::TEXT, "TP cannot color the MP numeral");
    let strokes = world
        .query_filtered::<(), With<style::OutlineStroke>>()
        .iter(world)
        .count();
    assert_eq!(
        strokes, 40,
        "name, HP, MP, and the roll slot's header and cell are outlined"
    );
    let gauges: Vec<(Val, Val, UiRect)> = world
        .query_filtered::<&Children, With<Node>>()
        .iter(world)
        .filter_map(|children| {
            let body = children
                .iter()
                .find(|c| world.get::<GaugeTrack>(*c).is_some())?;
            let root = world.get::<ChildOf>(body)?.parent();
            let n = world.get::<Node>(root)?;
            Some((n.width, n.height, n.margin))
        })
        .collect();
    for kind in [GaugeKind::Hp, GaugeKind::Mp] {
        let art = kind.art();
        let margin = match kind {
            GaugeKind::Hp => UiRect::right(pt(REF_HP_GAUGE_RIGHT_PX)),
            GaugeKind::Mp => UiRect::px(0.0, REF_MP_GAUGE_RIGHT_PX, REF_MP_GAUGE_DROP_PX, 0.0),
        };
        assert!(
            gauges.contains(&(
                art.width.val(),
                style::Length::points(art.rows as f32).val(),
                margin
            )),
            "{kind:?} gauge at its measured span and inset: {gauges:?}"
        );
    }
}

#[test]
fn reference_primary_resource_follows_roster_mp_independently_of_tp() {
    let mut app = App::new();
    app.init_resource::<SceneState>()
        .init_resource::<Target>()
        .insert_resource(PartyFrameSettings { show_tp: false })
        .init_resource::<NameColorTable>()
        .add_systems(Startup, spawn_party_frames)
        .add_systems(Update, update_party_frame_system);
    let mut member = test_member("Launchtwo");
    member.party_no = ffxi_proto::decode::NO_PARTY;
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(member.id);
        scene.snapshot.zone_id = Some(member.zone_no);
        scene.snapshot.party = vec![member];
    }
    for (hp, mp, mp_pct, tp) in [
        (25, 0, 0, 462),
        (34, 0, 0, 162),
        (34, 73, 42, 1345),
        (34, 73, 42, 5),
        (34, 12, 7, 5),
    ] {
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let member = &mut scene.snapshot.party[0];
            member.hp = hp;
            member.mp = mp;
            member.mp_pct = mp_pct;
            member.tp = tp;
        }
        app.update();
        let world = app.world_mut();
        let texts: Vec<_> = world
            .query::<(&RefRowText, &Text)>()
            .iter(world)
            .map(|(role, text)| (*role, text.0.clone()))
            .collect();
        assert_eq!(
            texts,
            [
                (RefRowText::Name, "Launchtwo".into()),
                (RefRowText::Hp, hp.to_string()),
                (RefRowText::Mp, mp.to_string()),
            ],
            "HP={hp}, MP={mp}, TP={tp}"
        );
        let fills: Vec<_> = world
            .query_filtered::<(&Node, &ChildOf), With<GaugeFill>>()
            .iter(world)
            .filter(|(_, body)| {
                let root = world.get::<ChildOf>(body.parent()).unwrap().parent();
                world.get::<Node>(root).unwrap().width == GaugeKind::Mp.art().width.val()
            })
            .map(|(node, _)| node.width)
            .collect();
        assert_eq!(fills, [Val::Percent(mp_pct as f32)]);
    }
}

#[test]
fn reference_tp_toggle_preserves_resource_and_gauge_anchors() {
    let mut app = App::new();
    app.init_resource::<SceneState>()
        .init_resource::<Target>()
        .init_resource::<PartyFrameSettings>()
        .init_resource::<NameColorTable>()
        .add_systems(Startup, spawn_party_frames)
        .add_systems(Update, update_party_frame_system);
    let mut member = test_member("Launchtwo");
    member.hp = 30;
    member.party_no = ffxi_proto::decode::NO_PARTY;
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(member.id);
        scene.snapshot.zone_id = Some(member.zone_no);
        scene.snapshot.party = vec![member];
    }
    let geometry = |node: &Node| {
        (
            node.position_type,
            node.width,
            node.height,
            node.left,
            node.right,
            node.top,
            node.bottom,
            node.margin,
        )
    };
    let mut baseline = None;
    for (mp, tp, show_tp) in [
        (12, 0, false),
        (12, 0, true),
        (12, 0, false),
        (73, 1345, false),
        (73, 1345, true),
        (73, 1345, false),
        (0, 5, true),
    ] {
        app.world_mut().resource_mut::<PartyFrameSettings>().show_tp = show_tp;
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.party[0].mp = mp;
            scene.snapshot.party[0].tp = tp;
            scene.snapshot.party[0].mp_pct = 100;
        }
        app.update();
        let world = app.world_mut();
        let mut anchors = Vec::new();
        let mut tp_seen = false;
        for (role, text, color, parent) in world
            .query::<(&RefRowText, &Text, &TextColor, &ChildOf)>()
            .iter(world)
        {
            let node = world.get::<Node>(parent.parent()).unwrap();
            match role {
                RefRowText::Name => assert_eq!(text.0, "Launchtwo"),
                RefRowText::Hp => assert_eq!(text.0, "30"),
                RefRowText::Mp => {
                    assert_eq!(text.0, mp.to_string());
                    assert_eq!(color.0, theme::TEXT);
                    assert_eq!(*node, mp_numeral_node(2));
                }
                RefRowText::Tp => {
                    tp_seen = true;
                    assert!(show_tp);
                    assert_eq!(text.0, tp.to_string());
                    assert_eq!(color.0, tp_numeral_color(tp));
                    assert_eq!(*node, mp_numeral_node(1));
                }
                RefRowText::Zone => panic!("local row must not show a zone label"),
            }
            if *role != RefRowText::Tp {
                anchors.push((*role, geometry(node)));
            }
        }
        assert_eq!(tp_seen, show_tp);
        assert_eq!(anchors.len(), 3);
        let tracks: Vec<_> = world
            .query_filtered::<&ChildOf, With<GaugeTrack>>()
            .iter(world)
            .filter_map(|body| world.get::<Node>(body.parent()))
            .filter(|root| root.width == GaugeKind::Mp.art().width.val())
            .map(geometry)
            .collect();
        assert_eq!(tracks.len(), 1);
        if let Some(expected) = &baseline {
            assert_eq!(
                &(anchors, tracks),
                expected,
                "MP={mp}, TP={tp}, show_tp={show_tp}"
            );
        } else {
            baseline = Some((anchors, tracks));
        }
    }
}

/// A two-word zone whose first word starts with multi-byte chars must not
/// hit a non-char-boundary byte slice (pre-fix this panicked).
#[test]
fn short_zone_two_word_multibyte_first_word_does_not_panic() {
    let resolver = crate::hud::zone_flash::ZoneNameResolver::new(|_: u16| Some("水城 広場"));
    assert_eq!(short_zone(1, Some(&resolver)), "水城広場");
}

#[test]
fn short_zone_rules() {
    assert_eq!(
        short_zone(234, None),
        "Z234",
        "no resolver falls back to the placeholder"
    );
}

#[test]
fn alliance_keeps_self_party_together_in_first_window() {
    for self_party in 0..3 {
        let mut party = Vec::new();
        for party_no in 0..3 {
            party.push(member(u32::from(party_no) * 10 + 1, party_no));
            party.push(member(u32::from(party_no) * 10 + 2, party_no));
        }
        let self_id = u32::from(self_party) * 10 + 2;
        let windows = party_windows(&party, Some(self_id));
        assert_eq!(windows[0][0].id, self_id);
        assert_eq!(windows.map(|window| window.len()), [2, 2, 2]);
        let windows = party_windows(&party, Some(self_id));
        assert!(windows[0].iter().all(|m| m.party_no == self_party));
        assert!(windows[1]
            .iter()
            .all(|m| m.party_no == windows[1][0].party_no));
        assert!(windows[2]
            .iter()
            .all(|m| m.party_no == windows[2][0].party_no));
        assert_ne!(windows[1][0].party_no, windows[2][0].party_no);
    }
}

#[test]
fn solo_self_and_missing_self_group_safely() {
    let party = [member(1, ffxi_proto::decode::NO_PARTY)];
    assert_eq!(party_windows(&party, Some(1))[0][0].id, 1);
    let party = [member(10, 1), member(20, 2)];
    let windows = party_windows(&party, Some(99));
    assert!(windows[0].is_empty());
    assert_eq!(windows[1][0].id, 10);
    assert_eq!(windows[2][0].id, 20);
}

fn member(id: u32, party_no: u8) -> kuluu_snapshot::PartyMember {
    kuluu_snapshot::PartyMember {
        id,
        act_index: 0,
        name: Some("x".into()),
        hp: 800,
        mp: 400,
        tp: 500,
        hp_pct: 80,
        mp_pct: 50,
        zone_no: 1,
        main_job: 1,
        main_job_lv: 99,
        sub_job: 0,
        sub_job_lv: 0,
        is_party_leader: false,
        is_alliance_leader: false,
        party_no,
        is_level_sync: false,
        in_mog_house: false,
    }
}

#[test]
fn own_party_rows_start_with_the_player_whoever_leads() {
    let mut leader = member(7, 0);
    leader.is_party_leader = true;
    let party = [leader, member(9, 0)];
    assert_eq!(own_party_rows(&party, Some(9)), [9, 7]);
    assert_eq!(own_party_rows(&[], Some(9)), [9]);
}

/// Rows follow the list, not the target index, and the first allied party in the list
/// takes the first allied window.
#[test]
fn party_windows_keep_the_list_order() {
    let indexed = |id, party_no, act_index| {
        let mut member = member(id, party_no);
        member.act_index = act_index;
        member
    };
    let party = [
        indexed(7, 0, 1025),
        indexed(9, 0, 1024),
        indexed(31, 2, 1030),
        indexed(8, 0, 0),
        indexed(21, 1, 3),
        indexed(32, 2, 2),
    ];
    let ids = party_windows(&party, Some(9))
        .map(|window| window.iter().map(|m| m.id).collect::<Vec<_>>());
    assert_eq!(ids, [vec![9, 7, 8], vec![31, 32], vec![21]]);
}

#[test]
fn allied_party_leaders_follow_the_allied_windows() {
    let mut own_leader = member(1, 0);
    own_leader.is_party_leader = true;
    let mut ally_leader = member(11, 1);
    ally_leader.is_party_leader = true;
    let party = [own_leader, member(2, 0), ally_leader, member(12, 1)];
    // Self in the first party: only window one holds an ally.
    assert_eq!(allied_party_leader(&party, Some(2), 1), Some(11));
    assert_eq!(allied_party_leader(&party, Some(2), 2), None);
    // Self in the middle party: the first allied window is the other
    // party's leader and the second is the third party's.
    let mut third_leader = member(21, 2);
    third_leader.is_party_leader = true;
    let mut party = party.to_vec();
    party.push(third_leader);
    assert_eq!(allied_party_leader(&party, Some(12), 1), Some(1));
    assert_eq!(allied_party_leader(&party, Some(12), 2), Some(21));
    // The own window and out-of-range windows never name an ally.
    assert_eq!(allied_party_leader(&party, Some(12), 0), None);
    assert_eq!(allied_party_leader(&party, Some(12), 3), None);
    assert_eq!(allied_party_leader(&[], Some(12), 1), None);
}

#[test]
fn allied_party_leader_prefers_the_leader_flag_then_the_first_row() {
    let mut first = member(11, 1);
    first.act_index = 0;
    let mut leader = member(12, 1);
    leader.act_index = 1;
    leader.is_party_leader = true;
    let party = [member(1, 0), first.clone(), leader];
    assert_eq!(allied_party_leader(&party, Some(1), 1), Some(12));
    let party = [member(1, 0), first];
    assert_eq!(allied_party_leader(&party, Some(1), 1), Some(11));
}

#[test]
fn tp_numeral_turns_blue_from_1000_tp() {
    assert_eq!(tp_numeral_color(0), TP_BELOW_FULL);
    assert_eq!(tp_numeral_color(999), TP_BELOW_FULL);
    for tp in [1000, 1999, 2000, 2999, 3000] {
        assert_eq!(tp_numeral_color(tp), TP_FULL);
    }
    assert_eq!(TP_FULL, Color::srgb_u8(57, 138, 211));
}

/// An alliance row draws the name, HP value, HP gauge and MP numeral, and no
/// MP gauge or TP numeral (kuluu-next-f6s0.26.3, live pair 2026-12-16).
#[test]
fn alliance_row_draws_only_the_hp_gauge() {
    let mut app = App::new();
    let mut member = test_member("Surveytwo");
    member.mp = 73;
    member.tp = 1345;
    app.add_systems(Startup, move |mut commands: Commands| {
        commands.spawn(Node::default()).with_children(|host| {
            spawn_row_ref(
                host,
                &member,
                true,
                &PartyFrameSettings { show_tp: true },
                member.name.clone().unwrap(),
                Color::WHITE,
                None,
            );
        });
    });
    app.update();
    let world = app.world_mut();
    let roles: Vec<RefRowText> = world.query::<&RefRowText>().iter(world).copied().collect();
    assert_eq!(roles, [RefRowText::Name, RefRowText::Hp, RefRowText::Mp]);
    let gauges = world
        .query_filtered::<(), With<GaugeTrack>>()
        .iter(world)
        .count();
    assert_eq!(gauges, 1, "the HP gauge only");
}

/// Windows B and C stand in the right column at mid-height, untitled, with
/// room for six rows; window A stays under the target panel.
#[test]
fn alliance_windows_stand_at_the_right_middle() {
    let mut app = App::new();
    app.add_systems(Startup, spawn_party_frames);
    app.update();
    let world = app.world_mut();
    let mut places: Vec<(u8, HudRegion)> = world
        .query::<(&PartyFrameRoot, &HudPlace)>()
        .iter(world)
        .map(|(root, place)| (root.party_no, place.region))
        .collect();
    places.sort_by_key(|(party_no, _)| *party_no);
    assert_eq!(
        places,
        [
            (0, HudRegion::RightColumn),
            (1, HudRegion::RightMiddle),
            (2, HudRegion::RightMiddle)
        ]
    );
    for (host, node) in world.query::<(&PartyRowsHost, &Node)>().iter(world) {
        let want = if host.party_no == 0 {
            Val::Auto
        } else {
            ALLIANCE_ROW_PITCH.times(ALLIANCE_ROW_SLOTS).val()
        };
        assert_eq!(node.min_height, want);
    }
}

#[test]
fn the_alliance_leader_row_draws_a_white_mark_left_of_the_yellow_one() {
    let mut app = App::new();
    app.init_resource::<SceneState>()
        .init_resource::<Target>()
        .init_resource::<PartyFrameSettings>()
        .init_resource::<NameColorTable>()
        .add_systems(Startup, spawn_party_frames)
        .add_systems(Update, update_party_frame_system);
    let mut leader = test_member("Leader");
    leader.party_no = 0;
    leader.zone_no = 0;
    leader.is_party_leader = true;
    leader.is_alliance_leader = true;
    let mut member = test_member("Member");
    member.id = leader.id + 1;
    member.party_no = 0;
    member.zone_no = 0;
    {
        let mut scene = app.world_mut().resource_mut::<SceneState>();
        scene.snapshot.self_char_id = Some(leader.id);
        scene.snapshot.party = vec![leader.clone(), member.clone()];
    }
    app.update();
    app.update();
    let world = app.world_mut();
    let mut q = world.query::<(
        Entity,
        &ChildOf,
        &BackgroundColor,
        Option<&AllianceLeaderMark>,
        Option<&PartyLeaderMark>,
    )>();
    let marks: Vec<_> = q
        .iter(world)
        .filter(|(_, _, _, a, p)| a.is_some() || p.is_some())
        .map(|(e, parent, color, a, _)| (e, parent.parent(), color.0, a.is_some()))
        .collect();
    assert_eq!(marks.len(), 2, "one white and one yellow mark");
    assert_eq!(
        marks[0].1, marks[1].1,
        "both marks share the leader row slot"
    );
    let slot = marks[0].1;
    let order: Vec<Entity> = world.get::<Children>(slot).unwrap().iter().collect();
    let white = marks.iter().find(|m| m.3).unwrap();
    let yellow = marks.iter().find(|m| !m.3).unwrap();
    assert_eq!(white.2, ALLIANCE_LEADER_DOT);
    assert_eq!(yellow.2, LEADER_DOT);
    assert_eq!(order, vec![white.0, yellow.0], "white sits left of yellow");

    // The mark stays when the leader is in another zone (pair 2026-12-23).
    leader.is_alliance_leader = false;
    leader.zone_no = 230;
    app.world_mut().resource_mut::<SceneState>().snapshot.party = vec![leader, member];
    app.update();
    let world = app.world_mut();
    assert_eq!(world.query::<&AllianceLeaderMark>().iter(world).count(), 0);
    assert_eq!(world.query::<&PartyLeaderMark>().iter(world).count(), 1);
}

#[test]
fn every_party_frame_takes_the_plain_panel_chrome() {
    let mut app = App::new();
    app.add_systems(Startup, spawn_party_frames);
    app.update();
    let world = app.world_mut();
    let mut frames = world.query::<(&crate::hud::chrome::PanelChrome, &BorderColor)>();
    let frames: Vec<_> = frames.iter(world).collect();
    assert!(!frames.is_empty());
    for (chrome, border) in frames {
        assert!(!chrome.follows_help_bar);
        assert_eq!(*border, BorderColor::all(crate::hud::chrome::PANEL_EDGE));
    }
}

#[test]
fn the_invite_sign_is_drawn_on_the_opaque_plate() {
    let mut app = App::new();
    app.add_systems(Startup, |mut commands: Commands| {
        commands
            .spawn(Node::default())
            .with_children(owned_art::spawn_invite_sign);
    });
    app.update();
    let (fill, edge) = crate::hud::chrome::opaque_plate();
    let world = app.world_mut();
    let mut plates = world.query::<(&BackgroundColor, &BorderColor)>();
    assert!(plates.iter(world).any(|plate| plate == (&fill, &edge)));
}

/// A party-row cursor takes the marker off the main target, puts it on its own
/// row and colours it; without the cursor the marker is plain again.
#[test]
fn the_party_row_cursor_takes_the_row_marker_from_the_target() {
    use kuluu_render_ui::input_mode::{
        InputMode, PartyRowCursor, SubTargetAction, SubTargetState, ALLIANCE_ROWS, PARTY_ROWS,
    };
    let mut app = App::new();
    app.init_resource::<HudCursorArt>()
        .init_resource::<Time>()
        .insert_resource(Target { id: Some(7) })
        .add_systems(Update, update_party_row_pointer_system);
    let targeted = app
        .world_mut()
        .spawn((PartyRowPointer(7), Visibility::Hidden))
        .id();
    let row = app
        .world_mut()
        .spawn((PartyRowPointer(8), Visibility::Hidden))
        .id();
    let coloured = |app: &mut App| {
        let mut fills = app.world_mut().query::<&BackgroundColor>();
        fills
            .iter(app.world())
            .any(|fill| fill.0 == theme::SUB_TARGET_ARROW)
    };

    let mut rows = [None; ALLIANCE_ROWS];
    rows[0] = Some(8);
    rows[1] = Some(7);
    let mut cursor = PartyRowCursor::new(PARTY_ROWS, None);
    cursor.publish(rows);
    let mut state = SubTargetState::open(SubTargetAction::HeldLine, 0, InputMode::World);
    state.party = Some(cursor);
    app.insert_resource(InputMode::SubTarget(state));
    // The first frame installs the owned marker art; the next one shows it.
    app.update();
    app.update();
    let shown = |app: &App, e| *app.world().get::<Visibility>(e).unwrap() == Visibility::Inherited;
    assert!(shown(&app, row) && !shown(&app, targeted));
    assert!(coloured(&mut app));

    // The Party menu's member picker is the same cursor.
    let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
    stack.party_pick = Some(kuluu_render_ui::menu_nav::PartyMemberPick::open_with_rows(
        kuluu_render_ui::menu_nav::PartyPickAction::ChangeLeader,
        &Default::default(),
        vec![8, 7],
    ));
    let held = std::mem::replace(
        &mut *app.world_mut().resource_mut::<InputMode>(),
        InputMode::Menu(stack),
    );
    app.update();
    app.update();
    assert!(shown(&app, row) && !shown(&app, targeted));
    assert!(coloured(&mut app));
    app.insert_resource(held);

    let InputMode::SubTarget(state) = &mut *app.world_mut().resource_mut::<InputMode>() else {
        panic!("the cursor stays open");
    };
    state.party.as_mut().unwrap().step(true);
    app.update();
    assert!(shown(&app, targeted) && !shown(&app, row));

    *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
    app.update();
    app.update();
    assert!(shown(&app, targeted) && !shown(&app, row));
    assert!(!coloured(&mut app));
}

/// A spell cursor opened from the menu carries no party rows; the plain marker
/// follows its candidate's row.
#[test]
fn a_menu_spell_cursor_marks_its_candidates_row() {
    use kuluu_render_ui::input_mode::{InputMode, SubTargetAction, SubTargetState};
    let mut app = App::new();
    app.init_resource::<HudCursorArt>()
        .init_resource::<Time>()
        .insert_resource(Target { id: Some(8) })
        .add_systems(Update, update_party_row_pointer_system);
    let own = app
        .world_mut()
        .spawn((PartyRowPointer(7), Visibility::Hidden))
        .id();
    let targeted = app
        .world_mut()
        .spawn((PartyRowPointer(8), Visibility::Hidden))
        .id();
    let mut state = SubTargetState::open(SubTargetAction::PickSub, 0, InputMode::World);
    state.candidate = Some(7);
    app.insert_resource(InputMode::SubTarget(state));
    app.update();
    app.update();
    let shown = |app: &App, e| *app.world().get::<Visibility>(e).unwrap() == Visibility::Inherited;
    assert!(shown(&app, own) && !shown(&app, targeted));
}

#[test]
fn the_row_marker_reads_the_members_distance_against_the_command_range() {
    let cure = kuluu_render_ui::input_mode::CommandRange::of_record_code(12).unwrap();
    let mut snapshot = kuluu_snapshot::SceneSnapshot::default();
    snapshot.entities.push(kuluu_snapshot::Entity {
        id: 8,
        act_index: 8,
        kind: kuluu_snapshot::EntityKind::Pc,
        name: None,
        pos: Default::default(),
        heading: 0,
        hp_pct: None,
        bt_target_id: 0,
        name_vis: None,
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
        char_flags: Default::default(),
        monstrosity: false,
        monster_name: None,
        costume: None,
    });
    snapshot.self_char_id = Some(7);
    snapshot.model_radii.insert(7, 4);
    snapshot.model_radii.insert(8, 4);
    for (x, want) in [
        (20.2, CommandReach::Within),
        (20.7, CommandReach::AtLimit),
        (22.0, CommandReach::Beyond),
    ] {
        snapshot.entities[0].pos.x = x;
        assert_eq!(member_reach(&snapshot, 8, cure), want);
    }
    assert_eq!(
        member_reach(&snapshot, 9, cure),
        CommandReach::Within,
        "a member with no actor in the zone"
    );
}

/// The MP line of one row of width [`LINE_WIDTH`], laid out with the bundled
/// font. Returns the line, the MP gauge, the MP numeral and the TP numeral in
/// logical points from the row's corner, and the row.
fn laid_out_mp_line(scale: f32) -> (Rect, [Rect; 3]) {
    use bevy::ui::UiGlobalTransform;
    let mut app = crate::hud::icon_cell::tests::layout_app();
    app.insert_resource(UiScale(scale))
        .add_systems(Startup, |mut commands: Commands| {
            let mut member = test_member("Launchtwo");
            member.mp = 73;
            member.tp = 1345;
            member.mp_pct = 100;
            commands
                .spawn(Node {
                    width: pt(LINE_WIDTH),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexEnd,
                    ..default()
                })
                .with_children(|row| spawn_mp_line(row, &member, true));
        });
    for _ in 0..4 {
        app.update();
    }
    let world = app.world_mut();
    let rect = |world: &World, entity: Entity| {
        let computed = world.get::<ComputedNode>(entity).expect("laid out");
        let transform = world.get::<UiGlobalTransform>(entity).expect("laid out");
        Rect::from_center_size(transform.translation / scale, computed.size() / scale)
    };
    let gauge = world
        .query_filtered::<&ChildOf, With<GaugeTrack>>()
        .single(world)
        .expect("one gauge")
        .parent();
    let numerals: Vec<(RefRowText, Entity)> = world
        .query::<(&RefRowText, &ChildOf)>()
        .iter(world)
        .map(|(role, parent)| (*role, parent.parent()))
        .collect();
    let numeral = |role: RefRowText| {
        numerals
            .iter()
            .find(|(found, _)| *found == role)
            .expect("numeral")
            .1
    };
    let (mp, tp) = (numeral(RefRowText::Mp), numeral(RefRowText::Tp));
    let line = world.get::<ChildOf>(mp).expect("line").parent();
    let row = world.get::<ChildOf>(line).expect("row").parent();
    let origin = rect(world, row).min;
    let at = |entity| {
        let found = rect(world, entity);
        Rect::from_corners(found.min - origin, found.max - origin)
    };
    (at(line), [at(gauge), at(mp), at(tp)])
}

const LINE_WIDTH: f32 = 104.0;

/// The places the gauge margins and the absolute numerals gave at UI Scale 1.
#[test]
fn the_mp_line_keeps_its_reference_places() {
    let (line, [gauge, mp, tp]) = laid_out_mp_line(1.0);
    let art = GaugeKind::Mp.art();
    let height = art.rows as f32 + REF_MP_GAUGE_DROP_PX;
    assert!((line.height() - height).abs() <= 1.0, "{line:?}");
    let right = LINE_WIDTH - REF_MP_GAUGE_RIGHT_PX;
    let gauge_at = Vec2::new(right - art.width.pt(), REF_MP_GAUGE_DROP_PX);
    assert!(gauge.min.abs_diff_eq(gauge_at, 1.0), "{gauge:?}");
    let bottom = height + REF_MP_DROP_PX;
    for (numeral, inset) in [(mp, REF_HP_GAUGE_RIGHT_PX), (tp, REF_TP_RIGHT_PX)] {
        assert!(
            numeral
                .max
                .abs_diff_eq(Vec2::new(LINE_WIDTH - inset, bottom), 1.0),
            "{numeral:?}"
        );
    }
}

#[test]
fn the_mp_line_holds_at_each_ui_scale() {
    for scale in [1.0, 1.5, 2.0] {
        let (line, [gauge, mp, tp]) = laid_out_mp_line(scale);
        assert!(tp.max.x <= mp.min.x + 0.5, "scale {scale}: {tp:?} {mp:?}");
        for part in [gauge, mp, tp] {
            assert!(
                part.min.x >= line.min.x - 0.5 && part.max.x <= line.max.x + 0.5,
                "scale {scale}: {part:?} outside {line:?}"
            );
        }
    }
}
