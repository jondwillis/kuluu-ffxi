use bevy::prelude::*;
use kuluu_snapshot::{PartyMember, PartyStatusEffects, SceneSnapshot, Stage};

use super::view::{SelectedPartyIconsName, SelectedPartyIconsPanel};
use super::*;
use crate::hud::party_menu::{PartyMemberPick, PartyMemberPickRows, PartyPickAction};
use crate::hud::ChatTools;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::target_state::Target;
use kuluu_render_ui::input_mode::{InputMode, MenuKind, MenuStack};

fn member(id: u32, name: &str, act_index: u16, zone_no: u16) -> PartyMember {
    PartyMember {
        id,
        act_index,
        name: Some(name.into()),
        hp: 0,
        mp: 0,
        tp: 0,
        hp_pct: 0,
        mp_pct: 0,
        zone_no,
        main_job: 0,
        main_job_lv: 0,
        sub_job: 0,
        sub_job_lv: 0,
        is_party_leader: id == 1,
        is_alliance_leader: false,
        party_no: 0,
        is_level_sync: false,
        in_mog_house: false,
    }
}

/// One player (self), one peer with Protect, a Trust, and an allied member.
fn snapshot() -> SceneSnapshot {
    let mut allied = member(4, "Allied", 0x403, 0);
    allied.party_no = 1;
    SceneSnapshot {
        stage: Stage::InZone,
        self_char_id: Some(1),
        zone_id: Some(230),
        party: vec![
            member(1, "One", 0x400, 0),
            member(2, "Two", 0x401, 0),
            member(3, "Shantotto", 0x700, 0),
            allied,
        ],
        party_status_effects: vec![
            PartyStatusEffects {
                id: 2,
                icons: vec![40, 43],
            },
            PartyStatusEffects {
                id: 4,
                icons: vec![40],
            },
        ],
        ..Default::default()
    }
}

fn picking(snap: &SceneSnapshot, down: usize) -> InputMode {
    let mut stack = MenuStack::root();
    stack.push(MenuKind::Party(crate::hud::party_menu::PartyRole::Leader));
    let mut pick = PartyMemberPick::open(PartyPickAction::ChangeLeader, snap, &Default::default());
    for _ in 0..down {
        pick.step(true);
    }
    stack.party_pick = Some(pick);
    InputMode::Menu(stack)
}

fn on() -> PartyIconDisplay {
    PartyIconDisplay(true)
}

fn unfocused() -> PanelFocus {
    PanelFocus(None)
}

#[test]
fn the_focus_target_holds_the_panel_in_angle_brackets() {
    let snap = snapshot();
    let name = |display, mode: Option<&InputMode>, target| {
        panel_model(display, mode, PanelFocus(Some(2)), target, &snap).map(|model| model.name)
    };
    for target in [None, Some(1), Some(3), Some(2)] {
        assert_eq!(name(on(), None, target).as_deref(), Some("<Two>"));
    }
    assert_eq!(name(PartyIconDisplay(false), None, Some(2)), None);
    assert_eq!(
        name(on(), Some(&picking(&snap, 1)), None).as_deref(),
        Some("Two")
    );
}

#[test]
fn a_held_own_party_peer_shows_its_name_and_icons() {
    let snap = snapshot();
    assert_eq!(
        panel_model(on(), None, unfocused(), Some(2), &snap),
        Some(PanelModel {
            name: "Two".into(),
            icons: vec![40, 43],
        })
    );
}

#[test]
fn self_trust_allied_absent_and_off_draw_nothing() {
    let mut snap = snapshot();
    for target in [1, 3, 4, 99] {
        assert_eq!(
            panel_model(on(), None, unfocused(), Some(target), &snap),
            None,
            "{target}"
        );
    }
    assert_eq!(
        panel_model(on(), None, unfocused(), None, &snap),
        None,
        "no target"
    );
    assert_eq!(
        panel_model(PartyIconDisplay(false), None, unfocused(), Some(2), &snap),
        None,
        "OFF"
    );
    snap.party[1].zone_no = 101;
    assert_eq!(
        panel_model(on(), None, unfocused(), Some(2), &snap),
        None,
        "other zone"
    );
    snap.party[1].zone_no = 230;
    assert!(panel_model(on(), None, unfocused(), Some(2), &snap).is_some());
    snap.stage = Stage::Zoning;
    assert_eq!(
        panel_model(on(), None, unfocused(), Some(2), &snap),
        None,
        "zoning"
    );
}

#[test]
fn a_worn_off_effect_leaves_the_name() {
    let mut snap = snapshot();
    snap.party_status_effects.clear();
    assert_eq!(
        panel_model(on(), None, unfocused(), Some(2), &snap),
        Some(PanelModel {
            name: "Two".into(),
            icons: vec![],
        })
    );
}

#[test]
fn the_member_picker_holds_its_member_instead_of_the_target() {
    let snap = snapshot();
    let name = |mode: &InputMode, target| {
        panel_model(on(), Some(mode), unfocused(), target, &snap).map(|model| model.name)
    };
    assert_eq!(name(&picking(&snap, 0), Some(2)), None, "own row");
    assert_eq!(name(&picking(&snap, 1), None).as_deref(), Some("Two"));
    assert_eq!(name(&InputMode::World, Some(2)).as_deref(), Some("Two"));
}

#[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
struct EnterGame;

fn app() -> App {
    let mut app = App::new();
    app.add_plugins(SelectedPartyIconsPlugin::new(EnterGame))
        .init_resource::<Assets<Image>>();
    app.insert_resource(SceneState {
        snapshot: snapshot(),
        ..Default::default()
    });
    app.world_mut().spawn(ChatTools);
    app.world_mut().run_schedule(EnterGame);
    app
}

fn shown(app: &mut App) -> (Display, String) {
    let panel = app
        .world_mut()
        .query_filtered::<&Node, With<SelectedPartyIconsPanel>>()
        .single(app.world())
        .unwrap()
        .display;
    let name = app
        .world_mut()
        .query_filtered::<&Text, With<SelectedPartyIconsName>>()
        .single(app.world())
        .unwrap()
        .0
        .clone();
    (panel, name)
}

#[test]
fn the_panel_follows_the_target_the_option_and_the_zone() {
    let mut app = app();
    app.update();
    assert_eq!(shown(&mut app).0, Display::None);

    app.world_mut().resource_mut::<Target>().id = Some(2);
    app.update();
    assert_eq!(shown(&mut app), (Display::Flex, "Two".to_string()));

    app.world_mut().resource_mut::<PartyIconDisplay>().0 = false;
    app.update();
    assert_eq!(shown(&mut app).0, Display::None);
    app.world_mut().resource_mut::<PartyIconDisplay>().0 = true;
    app.update();
    assert_eq!(shown(&mut app).0, Display::Flex);

    app.world_mut().resource_mut::<SceneState>().snapshot.stage = Stage::Zoning;
    app.update();
    assert_eq!(shown(&mut app).0, Display::None);
}
