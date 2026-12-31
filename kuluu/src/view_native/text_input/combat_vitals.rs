use bevy::prelude::*;
use ffxi_proto::decode::animation;
use kuluu_render::hud::combat_vitals::{CombatResource, CombatTp, CombatVitals, CombatVitalsFrame};
use kuluu_render::hud::combat_vitals_driver::{
    CombatVitalsPulseDriverSet, CombatVitalsUpdateInput,
};
use kuluu_render::{CutsceneMode, SceneState};
use kuluu_snapshot::{SceneSnapshot, Stage};

use super::engaged_action_menu::EngagedActionMenuSet;

pub struct CombatVitalsProjectionPlugin;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CombatVitalsProjectionSet;

impl Plugin for CombatVitalsProjectionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CombatVitalsFrame>()
            .init_resource::<CombatVitalsUpdateInput>()
            .configure_sets(
                Update,
                CombatVitalsProjectionSet
                    .after(EngagedActionMenuSet::Finalize)
                    .before(CombatVitalsPulseDriverSet),
            )
            .add_systems(Update, project.in_set(CombatVitalsProjectionSet));
    }
}

/// A running event keeps a closed panel closed: docs/charts/combat-self-gauge-tp-pulse.md#events
fn project(
    scene: Option<Res<SceneState>>,
    cutscene: Option<Res<CutsceneMode>>,
    mut frame: ResMut<CombatVitalsFrame>,
    mut update: ResMut<CombatVitalsUpdateInput>,
) {
    let held_closed = frame.0.is_none() && cutscene.is_some_and(|mode| mode.active);
    let next = scene
        .as_ref()
        .filter(|_| !held_closed)
        .and_then(|scene| resolved(&scene.snapshot));
    let available_tp = scene
        .as_ref()
        .and_then(|scene| provider_tp(&scene.snapshot));
    let next_update = CombatVitalsUpdateInput {
        available_tp,
        admitted: next.is_some(),
    };
    if *update != next_update {
        *update = next_update;
    }
    if frame.0 != next {
        frame.0 = next;
    }
}

fn provider_tp(snapshot: &SceneSnapshot) -> Option<CombatTp> {
    if snapshot.stage != Stage::InZone || !snapshot.self_vitals_ready {
        return None;
    }
    let self_id = snapshot.self_char_id.filter(|id| *id != 0)?;
    snapshot
        .party
        .iter()
        .find(|member| member.id == self_id)
        .map(|member| CombatTp::new(member.tp))
}

/// The server status alone shows the panel, so it also shows in a fight that the server started.
fn resolved(snapshot: &SceneSnapshot) -> Option<CombatVitals> {
    if snapshot.stage != Stage::InZone
        || !snapshot.self_vitals_ready
        || snapshot.self_server_status != animation::ATTACK
    {
        return None;
    }
    let self_id = snapshot.self_char_id.filter(|id| *id != 0)?;
    let member = snapshot.party.iter().find(|member| member.id == self_id)?;
    Some(CombatVitals {
        self_id,
        zone_generation: snapshot.zone_generation,
        hp: CombatResource {
            current: member.hp,
            percentage: member.hp_pct,
        },
        mp: CombatResource {
            current: member.mp,
            percentage: member.mp_pct,
        },
        tp: CombatTp::new(member.tp),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::InputMode;
    use kuluu_snapshot::{PartyMember, ReactorGoal};

    fn snapshot() -> SceneSnapshot {
        SceneSnapshot {
            stage: Stage::InZone,
            self_char_id: Some(7),
            self_vitals_ready: true,
            self_server_status: animation::ATTACK,
            zone_generation: 3,
            current_goal: Some(ReactorGoal::Engaged {
                target_id: 99,
                attack_issued: true,
            }),
            party: vec![PartyMember {
                id: 7,
                act_index: 1,
                name: None,
                hp: 25,
                mp: 12,
                tp: 390,
                hp_pct: 73,
                mp_pct: 40,
                zone_no: 100,
                main_job: 0,
                main_job_lv: 0,
                sub_job: 0,
                sub_job_lv: 0,
                is_party_leader: false,
                is_alliance_leader: false,
                party_no: 3,
                is_level_sync: false,
                in_mog_house: false,
            }],
            ..Default::default()
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_plugins(CombatVitalsProjectionPlugin);
        app.insert_resource(SceneState {
            snapshot: snapshot(),
            ..Default::default()
        });
        app
    }

    #[test]
    fn projection_publishes_authoritative_values_without_menu_or_selected_target_resources() {
        let mut app = app();
        app.update();
        let frame = app.world().resource::<CombatVitalsFrame>().0.unwrap();
        assert_eq!((frame.self_id, frame.zone_generation), (7, 3));
        assert_eq!((frame.hp.current, frame.hp.percentage), (25, 73));
        assert_eq!((frame.mp.current, frame.mp.percentage), (12, 40));
        assert_eq!(frame.tp.value(), 390);
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            let member = &mut scene.snapshot.party[0];
            member.hp = 0;
            member.mp = 0;
            member.tp = 0;
            member.hp_pct = 0;
            member.mp_pct = 0;
        }
        app.update();
        let frame = app.world().resource::<CombatVitalsFrame>().0.unwrap();
        assert_eq!(
            (frame.hp.current, frame.mp.current, frame.tp.value()),
            (0, 0, 0)
        );
        assert_eq!((frame.hp.fraction(), frame.mp.fraction()), (0.0, 0.0));
    }

    #[test]
    fn projection_clears_stale_frames_for_each_missing_authority_gate() {
        let invalidations: [fn(&mut SceneSnapshot); 8] = [
            |s| s.stage = Stage::Zoning,
            |s| s.stage = Stage::Disconnected,
            |s| s.self_vitals_ready = false,
            |s| s.self_char_id = None,
            |s| s.self_char_id = Some(0),
            |s| s.self_char_id = Some(8),
            |s| s.party.clear(),
            |s| s.self_server_status = animation::NONE,
        ];
        for invalidate in invalidations {
            let mut app = app();
            app.update();
            assert!(app.world().resource::<CombatVitalsFrame>().0.is_some());
            invalidate(&mut app.world_mut().resource_mut::<SceneState>().snapshot);
            app.update();
            assert_eq!(app.world().resource::<CombatVitalsFrame>().0, None);
        }
    }

    #[test]
    fn an_event_that_sets_the_fighting_status_opens_the_panel_only_after_its_end() {
        let mut app = app();
        app.insert_resource(CutsceneMode {
            active: true,
            ..Default::default()
        });
        app.update();
        assert_eq!(app.world().resource::<CombatVitalsFrame>().0, None);
        assert!(!app.world().resource::<CombatVitalsUpdateInput>().admitted);
        app.world_mut().resource_mut::<CutsceneMode>().active = false;
        app.update();
        assert!(app.world().resource::<CombatVitalsFrame>().0.is_some());
    }

    #[test]
    fn an_open_panel_stays_through_an_event_until_the_fighting_status_ends() {
        let mut app = app();
        app.update();
        app.insert_resource(CutsceneMode {
            active: true,
            ..Default::default()
        });
        app.update();
        assert!(app.world().resource::<CombatVitalsFrame>().0.is_some());
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = animation::EVENT;
        app.update();
        assert_eq!(app.world().resource::<CombatVitalsFrame>().0, None);
    }

    #[test]
    fn a_fight_the_server_started_shows_the_panel_without_an_engage_goal() {
        for goal in [None, Some(ReactorGoal::Idle)] {
            let mut app = app();
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .current_goal = goal;
            app.update();
            assert!(app.world().resource::<CombatVitalsFrame>().0.is_some());
        }
    }

    #[test]
    fn projection_replaces_identity_without_retaining_old_values_and_ignores_the_target() {
        let mut app = app();
        app.update();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.self_char_id = Some(8);
            scene.snapshot.zone_generation = 4;
            scene.snapshot.party[0].id = 8;
            scene.snapshot.party[0].hp = 34;
            scene.snapshot.party[0].hp_pct = 100;
            scene.snapshot.party[0].tp = 3100;
            scene.snapshot.current_goal = Some(ReactorGoal::Engaged {
                target_id: 100,
                attack_issued: true,
            });
        }
        app.update();
        let frame = app.world().resource::<CombatVitalsFrame>().0.unwrap();
        assert_eq!((frame.self_id, frame.zone_generation), (8, 4));
        assert_eq!(
            (frame.hp.current, frame.hp.percentage, frame.tp.value()),
            (34, 100, 3000)
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .current_goal = Some(ReactorGoal::Engaged {
            target_id: 101,
            attack_issued: true,
        });
        app.update();
        let changed = app.world().resource::<CombatVitalsFrame>().0.unwrap();
        assert_eq!(changed, frame);
    }

    #[test]
    fn missing_source_clears_only_the_owned_frame_and_plugin_omission_leaves_no_owner() {
        let mut app = app();
        app.insert_resource(InputMode::World);
        app.update();
        assert!(app.world().resource::<CombatVitalsFrame>().0.is_some());
        app.world_mut().remove_resource::<SceneState>();
        app.update();
        assert_eq!(app.world().resource::<CombatVitalsFrame>().0, None);
        assert!(matches!(
            app.world().resource::<InputMode>(),
            InputMode::World
        ));
        app.insert_resource(SceneState {
            snapshot: snapshot(),
            ..Default::default()
        });
        app.update();
        assert!(app.world().resource::<CombatVitalsFrame>().0.is_some());

        let mut omitted = App::new();
        omitted.insert_resource(SceneState {
            snapshot: snapshot(),
            ..Default::default()
        });
        omitted.insert_resource(InputMode::World);
        omitted.update();
        assert!(!omitted.world().contains_resource::<CombatVitalsFrame>());
        assert!(matches!(
            omitted.world().resource::<InputMode>(),
            InputMode::World
        ));
    }

    #[test]
    fn projection_reads_the_same_updates_finalized_by_the_engagement_owner() {
        let mut app = app();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = animation::NONE;
        app.add_systems(
            Update,
            (|mut scene: ResMut<SceneState>| scene.snapshot.self_server_status = animation::ATTACK)
                .in_set(EngagedActionMenuSet::Finalize),
        );
        app.update();
        assert!(app.world().resource::<CombatVitalsFrame>().0.is_some());
    }

    #[test]
    fn provider_availability_survives_unqualified_context_but_not_source_loss() {
        let mut app = app();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.current_goal = None;
            scene.snapshot.self_server_status = animation::NONE;
        }
        app.update();
        assert_eq!(app.world().resource::<CombatVitalsFrame>().0, None);
        assert_eq!(
            *app.world().resource::<CombatVitalsUpdateInput>(),
            CombatVitalsUpdateInput {
                available_tp: Some(CombatTp::new(390)),
                admitted: false,
            }
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_vitals_ready = false;
        app.update();
        assert_eq!(
            *app.world().resource::<CombatVitalsUpdateInput>(),
            CombatVitalsUpdateInput::default()
        );
    }

    #[test]
    fn driver_consumes_current_qualified_projection_once_per_update() {
        use kuluu_render::hud::combat_vitals_driver::{
            CombatVitalsPulseDriverPlugin, CombatVitalsPulseFrame,
        };
        let mut app = app();
        app.add_plugins(CombatVitalsPulseDriverPlugin);
        app.world_mut().resource_mut::<SceneState>().snapshot.party[0].tp = 1000;
        app.update();
        assert_eq!(
            *app.world().resource::<CombatVitalsPulseFrame>(),
            CombatVitalsPulseFrame {
                alpha: 0,
                admitted_updates: 1,
                provider_updates: 1,
            }
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_server_status = animation::NONE;
        app.update();
        assert_eq!(
            app.world()
                .resource::<CombatVitalsPulseFrame>()
                .admitted_updates,
            1
        );
    }

    #[test]
    fn native_group_selects_projection_independently_in_both_menu_profiles() {
        use super::super::provider_menu::NativeCommandMenuPlugins;
        use bevy::app::PluginGroup;
        use bevy::state::app::StatesPlugin;
        use kuluu_render::hud::command_menu::{CommandMenuModelPlugin, CommandMenuProfile};
        for profile in [CommandMenuProfile::Baseline, CommandMenuProfile::Enhanced] {
            for selected in [false, true] {
                let mut app = App::new();
                app.add_plugins((StatesPlugin, bevy::time::TimePlugin))
                    .init_state::<crate::view_native::AppPhase>()
                    .init_resource::<Assets<Image>>();
                app.insert_resource(InputMode::World);
                let mut group = NativeCommandMenuPlugins
                    .build()
                    .set(CommandMenuModelPlugin { profile });
                if !selected {
                    group = group.disable::<CombatVitalsProjectionPlugin>();
                }
                app.add_plugins(group);
                app.update();
                assert_eq!(
                    app.world().contains_resource::<CombatVitalsFrame>(),
                    selected
                );
                assert!(matches!(
                    app.world().resource::<InputMode>(),
                    InputMode::World
                ));
                assert!(app
                    .world()
                    .contains_resource::<kuluu_render::hud::menu::DynamicMenu>());
            }
        }
    }
}
