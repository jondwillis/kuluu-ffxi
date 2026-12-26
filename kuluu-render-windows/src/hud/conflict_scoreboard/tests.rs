use bevy::prelude::*;
use kuluu_render_core::snapshot::SceneState;
use kuluu_snapshot::{
    BallistaBase, BallistaGauges, ConflictBoard, Entity as SceneEntity, EntityKind, SelfConflict,
};

use super::{
    BallistaView, ConflictHud, ConflictScoreboard, ConflictScoreboardPlugin, ConflictView, Crest,
};

const SELF_ID: u32 = 7;

/// The values of the fixture `ballista-0x0e6-mode2-scoreboard`.
fn scoreboard_fixture() -> SelfConflict {
    SelfConflict {
        petra_count: 3,
        gate_breach: false,
        board: ConflictBoard {
            score: [120, 80, 40],
            scoreboard: [2, 1],
            match_points: [5, 4, 3],
            match_set: 1,
            flammes: 7,
            flamme_flg: 0,
        },
    }
}

fn view(allegiance: u8, conflict: &SelfConflict) -> Option<ConflictView> {
    ConflictView::new(allegiance, Some(104), conflict)
}

#[test]
fn a_nation_match_shows_only_the_three_nations() {
    let conflict = scoreboard_fixture();
    for allegiance in [0, 1, 5, 6, 0x27, 0x28, 0x2B, 0x2C, 0x63, 0x64] {
        assert_eq!(view(allegiance, &conflict), None, "allegiance {allegiance}");
    }
    let san_doria = view(2, &conflict).unwrap();
    assert_eq!(san_doria.set, Some(1));
    assert_eq!(san_doria.score_line(), "40 -120");
    assert_eq!(
        (san_doria.own.crest, san_doria.other.crest),
        (Crest::SanDoria, Crest::SanDoria)
    );
    let bastok = view(3, &conflict).unwrap();
    assert_eq!(
        (bastok.own.crest, bastok.other.crest),
        (Crest::Bastok, Crest::SanDoria)
    );
    assert_eq!((bastok.own.marks, bastok.other.marks), (2, 2));
    assert_eq!(view(4, &conflict).unwrap().own.crest, Crest::Windurst);
    assert!(bastok.flammes.is_none());
    assert_eq!(bastok.petra_count, 3);
}

#[test]
fn an_empty_board_draws_on_every_match_allegiance() {
    let empty = SelfConflict::default();
    for allegiance in [2, 4, 5, 6, 0x27, 0x2C, 0x62, 0x63] {
        let shown = view(allegiance, &empty).unwrap();
        assert_eq!(shown.set, None);
        assert_eq!(shown.score_line(), "0 -0");
        assert_eq!(
            (shown.own.crest, shown.other.crest),
            (Crest::Wyverns, Crest::Griffons)
        );
    }
    for allegiance in [0, 1, 8, 9, 0x28, 0x29, 0x2B, 0x64, 0x65, 0xFF] {
        assert_eq!(view(allegiance, &empty), None, "allegiance {allegiance}");
    }
    assert!(ConflictView::new(8, Some(286), &empty).is_some());
    assert!(ConflictView::new(9, Some(286), &empty).is_some());
}

#[test]
fn set_number_and_own_column_follow_the_match_values() {
    let mut conflict = scoreboard_fixture();
    for (match_set, set) in [(1, 1), (2, 1), (3, 2), (5, 3), (7, 4)] {
        conflict.board.match_set = match_set;
        assert_eq!(view(3, &conflict).unwrap().set, Some(set));
    }
    conflict.board.scoreboard = [0, 0];
    let shown = view(3, &conflict).unwrap();
    assert_eq!(shown.score_line(), "120 -80");
}

#[test]
fn brenner_burners_light_by_team_half() {
    let mut conflict = scoreboard_fixture();
    conflict.board.scoreboard = [0, 0];
    // The fixture brenner-0x0e6-flammes-team0: three burners, own half 0x012D.
    conflict.board.flammes = 0x0125_012D;
    for allegiance in [5, 6] {
        let flammes = view(allegiance, &conflict).unwrap().flammes.unwrap();
        assert_eq!(flammes.own, [false, true, true]);
        assert_eq!(flammes.other, [true, false, false]);
    }
    assert!(view(2, &conflict).unwrap().flammes.is_none());
    conflict.board.scoreboard = [1, 0];
    let flammes = view(5, &conflict).unwrap().flammes.unwrap();
    assert_eq!(flammes.own, [false, false, true]);
    assert_eq!(flammes.other, [true, true, false]);
    conflict.board.scoreboard = [1, 1];
    assert_eq!(view(5, &conflict), None);
}

fn scene(allegiance: u8) -> SceneState {
    let mut state = SceneState::default();
    state.snapshot.self_char_id = Some(SELF_ID);
    state.snapshot.zone_id = Some(104);
    state.snapshot.self_conflict = scoreboard_fixture();
    let mut me = SceneEntity {
        id: SELF_ID,
        act_index: 0,
        kind: EntityKind::Pc,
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
    };
    me.char_flags.allegiance = allegiance;
    state.snapshot.entities.push(me);
    state
}

fn boards(app: &mut App) -> usize {
    app.world_mut()
        .query::<&ConflictScoreboard>()
        .iter(app.world())
        .count()
}

#[test]
fn the_scoreboard_follows_the_allegiance_and_stays_single() {
    let mut app = App::new();
    app.add_plugins(ConflictScoreboardPlugin)
        .insert_resource(scene(3));
    app.update();
    app.update();
    assert_eq!(boards(&mut app), 1);
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .self_conflict
        .petra_count = 0;
    app.update();
    assert_eq!(boards(&mut app), 1);
    *app.world_mut().resource_mut::<SceneState>() = scene(1);
    app.update();
    assert_eq!(boards(&mut app), 0);
}

#[test]
fn without_the_plugin_nothing_draws() {
    let mut app = App::new();
    app.insert_resource(scene(3));
    app.update();
    assert_eq!(boards(&mut app), 0);
}

fn gauges(blue_share: u16, red_share: u16) -> BallistaGauges {
    BallistaGauges {
        blue: BallistaBase {
            percent: 50,
            share: blue_share,
            second: 9000,
        },
        red: BallistaBase {
            percent: 101,
            share: red_share,
            second: 0x3FFF,
        },
        stars: 5,
    }
}

#[test]
fn the_base_hud_shows_for_the_two_sides_in_zone_286_without_data() {
    for allegiance in [8, 9] {
        let shown = BallistaView::new(allegiance, Some(286), None).unwrap();
        assert_eq!(shown.gauges, BallistaGauges::default());
        assert_eq!(shown.blue_share(), 0.0);
        assert_eq!(shown.star_line(), "x 00");
    }
    for allegiance in [0, 2, 5, 0x27] {
        assert_eq!(BallistaView::new(allegiance, Some(286), None), None);
    }
    assert_eq!(BallistaView::new(8, Some(104), None), None);
    assert_eq!(BallistaView::new(8, None, None), None);
}

#[test]
fn the_base_hud_fills_follow_the_record_values() {
    let shown = BallistaView::new(8, Some(286), Some(&gauges(100, 300))).unwrap();
    assert_eq!(shown.blue_share(), 0.25);
    assert_eq!(shown.star_line(), "x 05");
    let (blue, red) = (shown.gauges.blue, shown.gauges.red);
    assert_eq!(super::percent_fill(blue), 0.5);
    assert_eq!(super::percent_fill(red), 1.0);
    assert_eq!(super::second_fill(blue), Some(300.0 / 720.0));
    assert_eq!(super::second_fill(red), None);
    let empty = BallistaView::new(9, Some(286), Some(&gauges(0, 0))).unwrap();
    assert_eq!(empty.blue_share(), 0.0);
}

#[test]
fn the_base_hud_shows_when_nation_data_hides_the_scoreboard() {
    let shown = ConflictHud::new(8, Some(286), &scoreboard_fixture(), None).unwrap();
    assert_eq!(shown.scoreboard, None);
    assert!(shown.ballista.is_some());
    assert_eq!(
        ConflictHud::new(8, Some(104), &scoreboard_fixture(), None),
        None
    );
}

fn ballista_scene(allegiance: u8) -> SceneState {
    let mut state = scene(allegiance);
    state.snapshot.zone_id = Some(286);
    state.snapshot.ballista_gauges = Some(gauges(100, 300));
    state
}

fn drawn_base_hud(app: &mut App) -> Option<BallistaView> {
    app.world_mut()
        .query::<&ConflictScoreboard>()
        .single(app.world())
        .ok()
        .and_then(|board| board.0.ballista)
}

#[test]
fn the_base_hud_clears_with_the_zone_and_the_allegiance() {
    let mut app = App::new();
    app.add_plugins(ConflictScoreboardPlugin)
        .insert_resource(ballista_scene(8));
    app.update();
    assert_eq!(drawn_base_hud(&mut app).unwrap().star_line(), "x 05");
    let mut left = ballista_scene(8);
    left.snapshot.zone_id = Some(104);
    left.snapshot.ballista_gauges = None;
    *app.world_mut().resource_mut::<SceneState>() = left;
    app.update();
    assert_eq!(drawn_base_hud(&mut app), None);
    *app.world_mut().resource_mut::<SceneState>() = ballista_scene(0);
    app.update();
    assert_eq!(boards(&mut app), 0);
}
