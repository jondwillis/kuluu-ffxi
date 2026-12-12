use super::*;
use crate::hud::gauge::{GaugeFill, GaugeTrack};
use crate::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

/// Gated on a retail install (self-skips): the marker shows on the main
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
    assert_eq!(node.left, Val::Px(-7.0));
    assert_eq!(node.top, Val::Px(-7.0));
    assert_eq!(node.width, Val::Px(INVITE_ICON_PX));
}

#[test]
fn party_title_survives_member_departure_until_breakup() {
    let mut app = App::new();
    app.init_resource::<SceneState>()
        .init_resource::<Target>()
        .init_resource::<crate::graphics_settings::GraphicsSettings>()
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

/// The retail colour table can land after the first party draw; its content
/// version has to be part of the key or late-loaded colours sit stale until
/// an unrelated field happens to change.
#[test]
fn content_key_tracks_name_color_table_generation() {
    let snap = kuluu_snapshot::SceneSnapshot::default();
    let a = party_content_key(&snap, 0, 0, false);
    let b = party_content_key(&snap, 1, 0, false);
    assert_eq!(a.party, b.party, "same scene, only the table moved");
    assert_ne!(a.name_color_generation, b.name_color_generation);
    assert_ne!(a, b, "late table load must force a rebuild");
}

#[test]
fn content_key_tracks_self_identity_for_alliance_grouping() {
    let mut snap = kuluu_snapshot::SceneSnapshot::default();
    let unknown = party_content_key(&snap, 0, 0, false);
    snap.self_char_id = Some(42);
    assert_ne!(unknown, party_content_key(&snap, 0, 0, false));
}

#[test]
fn content_key_tracks_job_display_gate() {
    let snap = kuluu_snapshot::SceneSnapshot::default();
    let a = party_content_key(&snap, 0, 0, false);
    let b = party_content_key(&snap, 0, 0, true);
    assert_eq!(a.name_color_generation, b.name_color_generation);
    assert_ne!(a.job_display, b.job_display);
    assert_ne!(a, b, "job gate toggle must force a rebuild");
}

#[test]
fn hp_ramp_bands() {
    let hi = hp_ramp(100).to_srgba();
    let lo = hp_ramp(5).to_srgba();
    assert!(hi.green > hi.red, "high hp should be green-dominant");
    assert!(lo.red > lo.green, "low hp should be red-dominant");
}

#[test]
fn baseline_solo_frame_has_no_target_distance() {
    assert!(
        !PartyFrameSettings::default().show_target_distance,
        "the reference Solo frame shows no distance; the target panel owns it"
    );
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
        in_mog_house: false,
    }
}

/// Spawns one L1 row under a host and returns (row node, name line node).
fn spawn_l1_row(name: &str, scale: f32) -> (Node, Node) {
    let mut app = App::new();
    let settings = PartyFrameSettings { scale, ..default() };
    let member = test_member(name);
    app.add_systems(Startup, move |mut commands: Commands| {
        commands.spawn(Node::default()).with_children(|host| {
            spawn_row_l1(
                host,
                &member,
                &settings,
                member.name.clone().unwrap(),
                Color::WHITE,
                None,
                None,
                false,
                false,
                false,
            );
        });
    });
    app.update();
    let world = app.world_mut();
    let row = world
        .query_filtered::<&Node, With<PartyRowTarget>>()
        .single(world)
        .unwrap()
        .clone();
    let name_text = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .find(|(t, _)| t.0 == name)
        .map(|(_, parent)| parent.parent())
        .unwrap();
    let line = world.get::<Node>(name_text).unwrap().clone();
    (row, line)
}

#[test]
fn l1_name_line_sits_above_the_bar_and_reserves_its_rise() {
    for scale in [0.75, 1.0, 1.5] {
        let (row, line) = spawn_l1_row("Launchtwo", scale);
        let name_px = NAME_PX * scale.max(0.75);
        let top = -name_px * L1_NAME_LINE_RISE_EM;
        assert_eq!(line.top, Val::Px(top), "scale {scale}");
        assert_eq!(
            row.margin.top,
            Val::Px(-(L1_ROW_BORDER_PX + top)),
            "the row reserves the name rise at scale {scale}"
        );
        assert_eq!(line.overflow.x, OverflowAxis::Clip);
    }
}

#[test]
fn l2_row_spawns_with_outlined_unwrapped_text() {
    let mut app = App::new();
    let member = test_member("Launchtwo");
    app.add_systems(Startup, move |mut commands: Commands| {
        commands.spawn(Node::default()).with_children(|host| {
            spawn_row_l2(
                host,
                &member,
                &PartyFrameSettings::default(),
                member.name.clone().unwrap(),
                Color::WHITE,
                None,
                false,
                false,
            );
        });
    });
    app.update();
    let world = app.world_mut();
    let texts: Vec<(String, bool)> = world
        .query::<(&Text, Has<TextShadow>)>()
        .iter(world)
        .map(|(t, shadow)| (t.0.clone(), shadow))
        .collect();
    for want in ["Launchtwo", "34"] {
        assert!(
            texts.iter().any(|(t, shadow)| t == want && *shadow),
            "{want} is outlined: {texts:?}"
        );
    }
}

#[test]
fn l1_long_name_does_not_wrap() {
    let mut app = App::new();
    let member = test_member("Abcdefghijklmnop");
    app.add_systems(Startup, move |mut commands: Commands| {
        commands.spawn(Node::default()).with_children(|host| {
            spawn_row_l1(
                host,
                &member,
                &PartyFrameSettings::default(),
                member.name.clone().unwrap(),
                Color::WHITE,
                Some("12.3".into()),
                None,
                false,
                false,
                false,
            );
        });
    });
    app.update();
    let world = app.world_mut();
    let layout = world
        .query::<(&Text, &TextLayout)>()
        .iter(world)
        .find(|(t, _)| t.0 == "Abcdefghijklmnop")
        .map(|(_, l)| *l)
        .expect("name text has an explicit layout");
    assert_eq!(layout.linebreak, bevy::text::LineBreak::NoWrap);
}

#[test]
fn layout_defaults_a_reference_bc_l2() {
    let s = PartyFrameSettings::default();
    assert_eq!(layout_for(0, &s), RowLayout::Reference);
    assert_eq!(layout_for(1, &s), RowLayout::L2);
    assert_eq!(layout_for(2, &s), RowLayout::L2);
}

#[test]
fn layout_override_cycles_through_every_layout() {
    let mut s = PartyFrameSettings::default();
    let mut seen = vec![];
    for _ in 0..LAYOUT_CHOICES {
        cycle_setting(UiSettingKey::LayoutA, &mut s);
        seen.push(layout_for(0, &s));
    }
    assert_eq!(
        seen,
        [
            RowLayout::L1,
            RowLayout::L2,
            RowLayout::Reference,
            RowLayout::Reference
        ]
    );
    assert_eq!(s.layout_a, 0, "a full cycle returns to the default");
    cycle_setting(UiSettingKey::LayoutB, &mut s);
    assert_eq!(layout_for(1, &s), RowLayout::L1, "forced L1 on B");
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
            let shown = reference_name(name, reference_name_budget(value, 1.0));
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
        party_content_key(&snap, 0, 0, false),
        party_content_key(&snap, 0, 1, false),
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
                RowLayout::Reference,
                &PartyFrameSettings::default(),
                &NameColorTable::default(),
                None,
                Some(&short),
                Some(1),
                None,
                &snap,
                snap.self_pos.pos,
                false,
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
                &PartyFrameSettings {
                    show_tp: false,
                    ..default()
                },
                member.name.clone().unwrap(),
                Color::WHITE,
                None,
                false,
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
    assert_eq!(strokes, 24, "name, HP, and MP are outlined");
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
            GaugeKind::Hp => UiRect::right(Val::Px(REF_HP_GAUGE_RIGHT_PX)),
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
        .init_resource::<crate::graphics_settings::GraphicsSettings>()
        .insert_resource(PartyFrameSettings {
            show_tp: false,
            ..default()
        })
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
        .init_resource::<crate::graphics_settings::GraphicsSettings>()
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
                    assert_eq!(node.position_type, PositionType::Absolute);
                    assert_eq!(node.right, Val::Px(REF_HP_GAUGE_RIGHT_PX));
                    assert_eq!(node.bottom, Val::Px(-REF_MP_DROP_PX));
                }
                RefRowText::Tp => {
                    tp_seen = true;
                    assert!(show_tp);
                    assert_eq!(text.0, tp.to_string());
                    assert_eq!(color.0, tp_numeral_color(tp));
                    assert_eq!(node.position_type, PositionType::Absolute);
                    assert_eq!(node.right, Val::Px(REF_TP_RIGHT_PX));
                    assert_eq!(node.bottom, Val::Px(-REF_MP_DROP_PX));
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

#[test]
fn min_rows_cycles_0_to_6() {
    let mut s = PartyFrameSettings::default();
    for _ in 0..7 {
        cycle_setting(UiSettingKey::MinRows, &mut s);
    }
    assert_eq!(s.min_rows, 1, "full cycle returns to default");
}

#[test]
fn activity_marker_priority() {
    use kuluu_snapshot::CharFlags;
    let label = |f: &CharFlags| activity_marker(f).map(|(l, _)| l);
    assert!(label(&CharFlags::default()).is_none());
    let mut f = CharFlags {
        bazaar: true,
        ..Default::default()
    };
    assert_eq!(label(&f), Some("Baz"));
    f.lfg = true;
    assert_eq!(label(&f), Some("LFP"), "lfg outranks bazaar");
    f.away = true;
    assert_eq!(label(&f), Some("Away"), "away outranks lfp");
    f.linkdead = true;
    assert_eq!(label(&f), Some("D/C"), "link-dead is top priority");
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
        in_mog_house: false,
    }
}

#[test]
fn own_party_rows_start_with_the_player_whoever_leads() {
    let mut leader = member(7, 0);
    leader.is_party_leader = true;
    let party = [leader, member(9, 0)];
    assert_eq!(own_party_row_member(&party, Some(9), 0), Some(9));
    assert_eq!(own_party_row_member(&party, Some(9), 1), Some(7));
    assert_eq!(own_party_row_member(&party, Some(9), 2), None);
    assert_eq!(own_party_row_member(&[], Some(9), 0), Some(9));
    assert_eq!(own_party_row_member(&[], Some(9), 1), None);
}

#[test]
fn hp_value_modes() {
    let m = member(1, 0);
    assert_eq!(hp_value_text(&m, 0), "800");
    assert_eq!(hp_value_text(&m, 1), "80%");
    assert_eq!(hp_value_text(&m, 2), "800/1000");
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
