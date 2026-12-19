//! Whole-plugin-composition tests: each builds `ViewerPlugins`, `ViewerCorePlugin` or the
//! graphics-enhancement omission, so they sit above every render layer. Tests that compose plugins
//! from several layers, such as `dialogue_target_hud`, sit here for the same reason.

use bevy::prelude::*;

use crate::actor_motion::{ActorMotionClockPlugin, PlatformMotionClockPlugin};
use crate::actor_pose::{ActorPosePlugin, ActorPosePlugins, ActorPoseSettings, MotionProducer};
use crate::audio::{
    footstep, weapon_draw, AudioPlugin, CombatSoundPlugin, MusicPlugin, ZoneAmbiencePlugin,
};
use crate::graphics::enhanced::{EnhancedGraphicsOwners, EnhancedGraphicsPlugins};
use crate::local_mount_view_visibility::LocalMountViewVisibilityPlugin;
use crate::npc_presentation_adapter::RemoteNpcMotionPlugins;
use crate::system_sound::SystemSoundPlugin;
use crate::zone_point_lights::{EnhancedLampFlickerPlugin, ZonePointLightsPlugin};
use ffxi_actor::animation::AnimationRoleAdmission;
use ffxi_actor::skeleton_instance::PosePolicy;

#[derive(Resource)]
struct EmptySource;

impl crate::SceneSource for EmptySource {
    fn poll_snapshot(&mut self) -> Option<Box<kuluu_snapshot::SceneSnapshot>> {
        None
    }
    fn drain_deltas(&mut self) -> Vec<kuluu_snapshot::SceneDelta> {
        Vec::new()
    }
    fn drain_events(&mut self) -> Vec<kuluu_snapshot::ViewerEvent> {
        Vec::new()
    }
}

fn owners_of(app: &App) -> EnhancedGraphicsOwners {
    EnhancedGraphicsOwners::of(app.world().get_resource::<EnhancedGraphicsOwners>())
}

#[test]
fn viewer_and_group_select_explicit_nonfinite_policy() {
    use ffxi_actor::skeleton_instance::NonfiniteRotationPolicy;
    for nonfinite_rotation in [
        NonfiniteRotationPolicy::Propagate,
        NonfiniteRotationPolicy::BindOrIdentity,
    ] {
        let policy = PosePolicy {
            nonfinite_rotation,
            ..PosePolicy::ACTOR_BASELINE
        };
        let viewer = crate::ViewerCorePlugin::<()>::default().with_pose_policy(policy);
        assert_eq!(viewer.pose_policy, policy);
        let mut app = App::new();
        app.add_plugins(ActorPosePlugins.build().set(ActorPosePlugin {
            policy,
            ..Default::default()
        }));
        assert_eq!(app.world().resource::<ActorPoseSettings>().policy, policy);
        assert!(app.is_plugin_added::<ActorPosePlugin>());
        assert!(app.is_plugin_added::<ActorMotionClockPlugin>());
    }
    assert_eq!(
        crate::ViewerCorePlugin::<()>::default()
            .pose_policy
            .nonfinite_rotation,
        NonfiniteRotationPolicy::Propagate
    );
}

#[test]
fn viewer_role_selection_reaches_the_existing_plugin_group() {
    for admission in [
        AnimationRoleAdmission::ObservedSeven,
        AnimationRoleAdmission::NativeEight,
    ] {
        let viewer = crate::ViewerCorePlugin::<()>::default().with_role_admission(admission);
        assert_eq!(viewer.role_admission, admission);
        let mut app = App::new();
        app.add_plugins(ActorPosePlugins.build().set(ActorPosePlugin {
            role_admission: admission,
            ..Default::default()
        }));
        assert_eq!(
            app.world().resource::<ActorPoseSettings>().role_admission,
            admission
        );
    }
    assert_eq!(
        crate::ViewerCorePlugin::<()>::default().role_admission,
        AnimationRoleAdmission::ObservedSeven
    );
}

#[test]
fn the_enhancement_plugins_own_every_lever() {
    let mut app = App::new();
    app.add_plugins((
        EnhancedGraphicsPlugins,
        crate::zone_point_lights::EnhancedLampFlickerPlugin,
        crate::zone_point_lights::EnhancedPointShadowsPlugin,
        crate::actor_arrival::EnhancedActorArrivalPlugin,
    ));
    assert_eq!(owners_of(&app), EnhancedGraphicsOwners::all());
}

#[test]
fn the_reference_composition_owns_no_lever() {
    let group = EnhancedGraphicsPlugins
        .build()
        .add(crate::zone_point_lights::EnhancedLampFlickerPlugin)
        .add(crate::zone_point_lights::EnhancedPointShadowsPlugin)
        .add(crate::actor_arrival::EnhancedActorArrivalPlugin);
    let mut app = App::new();
    app.add_plugins(crate::omit_graphics_enhancements(group));
    assert_eq!(owners_of(&app), EnhancedGraphicsOwners::default());
    assert!(app
        .world()
        .get_resource::<EnhancedGraphicsOwners>()
        .is_none());
}

#[test]
fn viewer_baseline_selection_composes_the_platform_clock() {
    let mut app = App::new();
    app.add_plugins(
        crate::ViewerCorePlugin::<()>::default()
            .with_motion_producer(MotionProducer::Baseline)
            .actor_pose_plugins(),
    );
    app.finish();
    assert!(app.is_plugin_added::<PlatformMotionClockPlugin>());
    let mut native = App::new();
    native.add_plugins(crate::ViewerCorePlugin::<()>::default().actor_pose_plugins());
    native.finish();
    assert!(!native.is_plugin_added::<PlatformMotionClockPlugin>());
}

#[test]
fn launch_selection_parses_and_reaches_the_viewer_core() {
    assert_eq!("native".parse(), Ok(MotionProducer::Native));
    assert_eq!("baseline".parse(), Ok(MotionProducer::Baseline));
    assert!("Baseline".parse::<MotionProducer>().is_err());
    let viewer = crate::ViewerPlugins::<()>::default();
    assert_eq!(viewer.motion_producer, MotionProducer::Native);
    let viewer = viewer.with_motion_producer(MotionProducer::Baseline);
    assert_eq!(viewer.motion_producer, MotionProducer::Baseline);
}

#[test]
fn full_world_weather_scheduler_and_visual_publication_graph_is_acyclic() {
    use bevy::asset::AssetApp;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<bevy::shader::Shader>()
        .init_asset_loader::<bevy::shader::ShaderLoader>()
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .add_plugins((
            crate::ViewerPlugins::<EmptySource>::default(),
            RemoteNpcMotionPlugins,
        ));
    app.world_mut().schedule_scope(Update, |world, schedule| {
        schedule
            .initialize(world)
            .expect("world publication and presentation graph must be acyclic");
    });
}

#[test]
fn the_reference_viewer_keeps_lights_and_the_baseline_fade_without_enhancements() {
    use crate::actor_arrival::{BaselineActorFadePlugin, EnhancedActorArrivalPlugin};
    let default = crate::ViewerPlugins::<EmptySource>::default().build();
    assert!(default.enabled::<EnhancedActorArrivalPlugin>());
    assert!(default.enabled::<BaselineActorFadePlugin>());
    let reference = crate::ViewerPlugins::<EmptySource>::reference().build();
    assert!(!reference.enabled::<EnhancedActorArrivalPlugin>());
    assert!(!reference.enabled::<EnhancedLampFlickerPlugin>());
    assert!(!reference.enabled::<crate::graphics::enhanced::EnhancedBloomPlugin>());
    assert!(reference.enabled::<BaselineActorFadePlugin>());
    assert!(reference.enabled::<ZonePointLightsPlugin>());
    assert!(reference.enabled::<crate::ViewerCorePlugin<EmptySource>>());
}

#[test]
fn viewer_composition_exposes_optional_flicker_without_disabling_lighting() {
    let plugins = crate::ViewerPlugins::<EmptySource>::default().build();
    assert!(plugins.enabled::<EnhancedLampFlickerPlugin>());
    let plugins = plugins.disable::<EnhancedLampFlickerPlugin>();
    assert!(!plugins.enabled::<EnhancedLampFlickerPlugin>());
    assert!(plugins.enabled::<ZonePointLightsPlugin>());
    assert!(plugins.enabled::<crate::ViewerCorePlugin<EmptySource>>());
}

#[test]
fn viewer_group_exposes_optional_mount_view_owner() {
    let group = crate::ViewerPlugins::<EmptySource>::default().build();
    assert!(group.enabled::<LocalMountViewVisibilityPlugin>());
    let group = group.disable::<LocalMountViewVisibilityPlugin>();
    assert!(!group.enabled::<LocalMountViewVisibilityPlugin>());
    assert!(group.enabled::<crate::ViewerCorePlugin<EmptySource>>());
    assert!(group.enabled::<crate::zone_point_lights::ZonePointLightsPlugin>());
}

/// The viewer group exposes the audio members, so a host can compose a
/// silent client by disabling them; the viewer core keeps the mute
/// settings the menus read.
#[test]
fn the_viewer_group_exposes_the_audio_members() {
    let group = crate::ViewerPlugins::<EmptySource>::default().build();
    assert!(group.enabled::<AudioPlugin>());
    assert!(group.enabled::<MusicPlugin>());
    let silent = group
        .disable::<AudioPlugin>()
        .disable::<MusicPlugin>()
        .disable::<SystemSoundPlugin>()
        .disable::<CombatSoundPlugin>()
        .disable::<footstep::FootstepSoundPlugin>()
        .disable::<ZoneAmbiencePlugin>()
        .disable::<weapon_draw::WeaponDrawSoundPlugin>();
    assert!(!silent.enabled::<AudioPlugin>());
    assert!(silent.enabled::<crate::ViewerCorePlugin<EmptySource>>());
}

/// The target HUD through an NPC dialogue: event target release, the cutscene mode and the
/// target panel, which sit in different layers.
mod dialogue_target_hud {
    use bevy::prelude::*;
    use kuluu_snapshot::{EntityKind, Vec3 as WireVec3};

    use crate::entity_table::EntityTable;
    use crate::event_target::EventTargetPlugin;
    use crate::snapshot::SceneState;
    use crate::target_state::Target;

    /// A fresh authoritative frame carrying `ids`, as ingest would leave it.
    fn push_snapshot(app: &mut App, ids: &[u32]) {
        let mut state = app.world_mut().resource_mut::<SceneState>();
        state.snapshot.entities = ids
            .iter()
            .map(|&id| entity_with_hp(id, Some(100)))
            .collect();
        state.dirty = true;
    }

    fn push_event(app: &mut App, ev: kuluu_snapshot::ViewerEvent) {
        app.world_mut()
            .resource_mut::<crate::snapshot::EventLog>()
            .push(ev);
    }

    fn show_dialog_from(app: &mut App, npc_id: u32) {
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            Some(kuluu_snapshot::DialogState {
                npc_id,
                ..Default::default()
            });
    }

    fn entity_with_hp(id: u32, hp_pct: Option<u8>) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id,
            act_index: 0,
            kind: EntityKind::Mob,
            name: None,
            pos: WireVec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            heading: 0,
            hp_pct,
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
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
        }
    }

    /// An NPC dialogue hides the target panel, arrow and ring. Leaving the
    /// dialogue, by its end event or by a zone change, brings the HUD back for
    /// the next target.
    #[test]
    fn dialogue_hides_and_restores_the_target_hud_including_on_zone_change() {
        use crate::cutscene::{
            drain_cutscene_events, CutsceneMode, EventNameOverrides, FadePrograms, ScreenAdd,
            ScreenAddPrograms, ScreenFade,
        };
        use crate::hud::target_panel::{TargetPanel, TargetPanelPlugin};
        const NPC: u32 = 17_739_860;
        const OTHER: u32 = 17_739_893;

        let mut app = App::new();
        app.init_resource::<crate::snapshot::EventLog>()
            .init_resource::<SceneState>()
            .init_resource::<Target>()
            .init_resource::<crate::lock_on::LockOn>()
            .init_resource::<crate::InputMode>()
            .init_resource::<CutsceneMode>()
            .init_resource::<ScreenFade>()
            .init_resource::<ScreenAdd>()
            .init_resource::<ScreenAddPrograms>()
            .init_resource::<FadePrograms>()
            .init_resource::<EventNameOverrides>()
            .init_resource::<EntityTable>()
            .init_resource::<crate::nameplate_color::NameColorTable>()
            .init_resource::<crate::ui_element_atlas::UiElementAtlas>()
            .init_resource::<crate::ui_element_atlas::UiElementDatRoot>()
            .init_resource::<Assets<Image>>()
            .add_plugins((EventTargetPlugin, TargetPanelPlugin::new(Startup)))
            .add_systems(
                Update,
                drain_cutscene_events.before(crate::hud::target_panel::TargetPanelSet),
            );
        push_snapshot(&mut app, &[NPC]);
        app.world_mut().resource_mut::<Target>().id = Some(NPC);
        app.update();
        let panel = |app: &mut App| {
            let world = app.world_mut();
            let mut q = world.query_filtered::<&Node, With<TargetPanel>>();
            q.single(world).unwrap().display
        };
        let hud_shown = |app: &mut App, want: Option<u32>| {
            let target = Target {
                id: app.world().resource::<Target>().id,
            };
            let mode = *app.world().resource::<CutsceneMode>();
            let subject = crate::target_cursor::cursor_subject(
                Some(&crate::InputMode::World),
                &target,
                |_| None,
            );
            let ring = crate::target_ring::ring_target(&target, Some(&mode), false);
            let panel_display = panel(app);
            (
                panel_display == Display::Flex,
                subject.map(|(id, _)| id),
                ring,
            ) == (want.is_some(), want, want)
        };
        assert!(
            hud_shown(&mut app, Some(NPC)),
            "a held target draws the HUD"
        );

        // Talk: the dialogue frame arrives and the event takes over.
        show_dialog_from(&mut app, NPC);
        push_event(
            &mut app,
            kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 32000 },
        );
        app.update();
        assert!(app.world().resource::<CutsceneMode>().active);
        assert!(hud_shown(&mut app, None), "dialogue hides the target HUD");

        // Leave by the event's own end. The event releases the NPC target, so
        // the HUD returns for the next target taken.
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        push_event(&mut app, kuluu_snapshot::ViewerEvent::CutsceneEnded);
        push_snapshot(&mut app, &[NPC, OTHER]);
        app.world_mut().resource_mut::<Target>().id = Some(OTHER);
        app.update();
        assert!(!app.world().resource::<CutsceneMode>().active);
        assert!(
            hud_shown(&mut app, Some(OTHER)),
            "the target HUD returns after the dialogue ends"
        );

        // Enter again and leave by a zone change.
        show_dialog_from(&mut app, NPC);
        push_event(
            &mut app,
            kuluu_snapshot::ViewerEvent::CutsceneStarted { event_id: 32000 },
        );
        app.update();
        assert!(hud_shown(&mut app, None));
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        push_snapshot(&mut app, &[NPC, OTHER]);
        push_event(
            &mut app,
            kuluu_snapshot::ViewerEvent::ZoneChanged {
                from: Some(146),
                to: 230,
            },
        );
        app.world_mut().resource_mut::<Target>().id = Some(OTHER);
        app.update();
        assert!(!app.world().resource::<CutsceneMode>().active);
        assert!(
            hud_shown(&mut app, Some(OTHER)),
            "the target HUD returns after a zone change"
        );
    }
}
