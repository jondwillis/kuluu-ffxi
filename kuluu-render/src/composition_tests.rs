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
        let mut composed = App::new();
        composed.add_plugins(viewer.actor_pose_plugins());
        assert_eq!(
            composed.world().resource::<ActorPoseSettings>().policy,
            policy
        );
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
        crate::zone_point_lights::EnhancedSoftGlowPlugin,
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
        .add(crate::zone_point_lights::EnhancedSoftGlowPlugin)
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
fn the_viewer_selects_the_combat_pose_owner() {
    let mut app = App::new();
    app.add_plugins(crate::ViewerCorePlugin::<()>::default().actor_pose_plugins());
    assert!(app.is_plugin_added::<crate::actor_pose::CombatPosePlugin>());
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
    assert!(!reference.enabled::<crate::zone_point_lights::EnhancedSoftGlowPlugin>());
    assert!(!reference.enabled::<crate::graphics::enhanced::EnhancedBloomPlugin>());
    assert!(reference.enabled::<BaselineActorFadePlugin>());
    assert!(reference.enabled::<crate::actor_outline::ActorOutlinePlugin>());
    assert!(reference.enabled::<crate::outline_pass::OutlinePassPlugin>());
    assert!(reference.enabled::<ZonePointLightsPlugin>());
    assert!(reference.enabled::<crate::ViewerCorePlugin<EmptySource>>());
}

/// Consumers below the HUD read their config key with their own initial constant. Each constant
/// must equal the initial value that the Config page tables give the key.
#[test]
fn consumer_config_initials_match_the_page_tables() {
    use crate::hud::config_page::ConfigKeyExt;
    let consumers = [
        (
            crate::footmark::FOOTSTEP_EFFECTS,
            crate::footmark::FOOTSTEP_EFFECTS_INITIAL,
        ),
        (
            crate::weapon_effect::WEAPON_EFFECT,
            crate::weapon_effect::WEAPON_EFFECT_INITIAL,
        ),
        (
            crate::weather_particles::WEATHER_EFFECTS,
            crate::weather_particles::WEATHER_EFFECTS_INITIAL,
        ),
        (
            crate::damage_display::DAMAGE_DISPLAY,
            crate::damage_display::DAMAGE_DISPLAY_INITIAL,
        ),
        (
            crate::pose_update_gate::ANIMATION_FRAME_RATE,
            crate::pose_update_gate::ANIMATION_FRAME_RATE_INITIAL,
        ),
        (
            kuluu_render_core::config_values::ConfigKey::PC_ARMOR_DISPLAY,
            kuluu_render_actors::static_armor::PC_ARMOR_DISPLAY_INITIAL,
        ),
    ];
    for (key, initial) in consumers {
        assert!(key.field().is_some(), "{} has a page field", key.name());
        assert_eq!(initial, key.initial(), "{} initial", key.name());
    }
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
fn viewer_group_exposes_the_entity_name_face_as_a_member() {
    use crate::entity_typography::{EntityNameFace, EntityTypographyPlugin};
    let group = crate::ViewerPlugins::<EmptySource>::reference().build();
    assert!(group.enabled::<EntityTypographyPlugin>());
    let group = group.set(EntityTypographyPlugin {
        face: EntityNameFace::Regular,
    });
    assert!(group.enabled::<EntityTypographyPlugin>());
    let group = group.disable::<EntityTypographyPlugin>();
    assert!(!group.enabled::<EntityTypographyPlugin>());
    assert!(group.enabled::<crate::ViewerCorePlugin<EmptySource>>());
}

/// Table text reaches many windows unfolded; this member folds it for all of them.
#[test]
fn both_viewer_compositions_fold_game_text() {
    use crate::ui_font::GameTextFoldPlugin;
    assert!(crate::ViewerPlugins::<EmptySource>::default()
        .build()
        .enabled::<GameTextFoldPlugin>());
    assert!(crate::ViewerPlugins::<EmptySource>::reference()
        .build()
        .enabled::<GameTextFoldPlugin>());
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
            monster_name: None,
            costume: None,
        }
    }

    /// An NPC dialogue hides the target panel, arrow and ring. Leaving the
    /// dialogue, by its end event or by a zone change, brings the HUD back for
    /// the next target.
    #[test]
    fn dialogue_hides_and_restores_the_target_hud_including_on_zone_change() {
        use crate::cutscene::{
            drain_cutscene_events, CutsceneMode, EventNameOverrides, FadePrograms, FrameFade,
            ScreenAdd, ScreenColourCueLog, ScreenFade,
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
            .init_resource::<FrameFade>()
            .init_resource::<ScreenAdd>()
            .init_resource::<ScreenColourCueLog>()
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

/// The model wire harness runs the live pose pass with the whole routine scheduler, so it sits
/// above the actors and effects layers.
mod model_wire_tests {
    use bevy::prelude::*;
    use ffxi_dat::datid::DatId;

    use crate::combat_stance;
    use crate::ffxi_actor_render::{
        load_npc, make_render_actor, tick_live_ffxi_actors, FfxiRenderActor, FRAME_RATE,
    };
    use crate::skinned_ffxi_material::FfxiSkinRegistry;

    #[derive(Resource, Default)]
    struct StageSchedulers(Vec<[u8; 4]>);

    fn record_stage_schedulers(
        mut events: MessageReader<crate::scheduler_runtime::SchedulerStageEvent>,
        mut seen: ResMut<StageSchedulers>,
    ) {
        for event in events.read() {
            if !seen.0.contains(&event.scheduler) {
                seen.0.push(event.scheduler);
            }
        }
    }

    /// The state one model run ends in: the idle animation mode, the root joint's height, the
    /// body joint's height off the root, the routines seen running and the clips the pose pass
    /// selected, in order, and the routine colour task the wire entity ends with.
    struct ModelRun {
        idle: u8,
        root_y: f32,
        body_height: f32,
        fired: Vec<[u8; 4]>,
        clips: Vec<DatId>,
        colour: Option<crate::scheduler_runtime::RoutineActorColour>,
    }

    /// Runs model `file_id` through the live pose pass and the routine scheduler with one mob
    /// whose wire sub is `animationsub` from its first sighting. Returns the idle animation mode
    /// the routines selected, the root joint's height, and the routines seen running.
    fn first_sight_model_run(file_id: u32, animationsub: u8) -> Option<(u8, f32, Vec<[u8; 4]>)> {
        let run = model_wire_run(file_id, &[(0, animationsub, 600)])?;
        Some((run.idle, run.root_y, run.fired))
    }

    /// As [`first_sight_model_run`], plus the routine colour task the wire entity ends with.
    fn first_sight_model_colour_run(
        file_id: u32,
        animationsub: u8,
    ) -> Option<(
        u8,
        f32,
        Vec<[u8; 4]>,
        Option<crate::scheduler_runtime::RoutineActorColour>,
    )> {
        let run = model_wire_run(file_id, &[(0, animationsub, 600)])?;
        Some((run.idle, run.root_y, run.fired, run.colour))
    }

    /// Runs model `file_id` through the live pose pass and the routine scheduler with one mob.
    /// Each step sets the wire animation and sub, then ticks that many frames.
    fn model_wire_run(file_id: u32, steps: &[(u8, u8, u32)]) -> Option<ModelRun> {
        model_wire_run_with_flags(file_id, 1, None, steps)
    }

    /// As [`model_wire_run`], for an entity with this wire status and name-visibility byte.
    fn model_wire_run_with_flags(
        file_id: u32,
        status: u8,
        name_vis: Option<u8>,
        steps: &[(u8, u8, u32)],
    ) -> Option<ModelRun> {
        model_wire_run_with_pop(file_id, status, name_vis, steps, None)
    }

    /// As [`model_wire_run_with_flags`], with an s2c 0x05B pop at the start of the last step.
    fn model_wire_run_with_pop(
        file_id: u32,
        status: u8,
        name_vis: Option<u8>,
        steps: &[(u8, u8, u32)],
        pop: Option<[u8; 4]>,
    ) -> Option<ModelRun> {
        let &(animation, animationsub, _) = steps.first()?;
        let root = ffxi_dat::archive::open_test_install()?;
        bevy::tasks::ComputeTaskPool::get_or_init(Default::default);
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let loaded = load_npc(&root, file_id).expect("installed model DAT");
        let mut app = App::new();
        app.set_error_handler(bevy::ecs::error::ignore);
        app.init_resource::<Time>()
            .init_resource::<crate::snapshot::SceneState>()
            .init_resource::<combat_stance::EntityMotion>()
            .init_resource::<combat_stance::RestStance>()
            .init_resource::<combat_stance::WalkMode>()
            .init_resource::<combat_stance::SelfMoveIntent>()
            .init_resource::<FfxiSkinRegistry>()
            .init_resource::<crate::scene::Target>()
            .init_resource::<crate::scene::TrackedEntities>()
            .add_plugins(crate::scheduler_runtime::SchedulerPlugins)
            .init_resource::<StageSchedulers>()
            .add_systems(Update, (tick_live_ffxi_actors, record_stage_schedulers));
        let skin = app
            .world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .alloc_skin();
        let wire = app
            .world_mut()
            .spawn((
                crate::components::WorldEntity {
                    id: 1,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Mob,
                },
                Transform::default(),
                GlobalTransform::default(),
                Visibility::Inherited,
            ))
            .id();
        let visual = app
            .world_mut()
            .spawn((
                make_render_actor(&loaded, skin, Vec::new(), 1, 0.0, 1.0),
                GlobalTransform::default(),
                Visibility::Inherited,
                ChildOf(wire),
            ))
            .id();
        app.world_mut()
            .resource_mut::<crate::scene::TrackedEntities>()
            .by_id
            .insert(1, wire);
        app.world_mut()
            .resource_mut::<crate::snapshot::SceneState>()
            .snapshot
            .entities
            .push(kuluu_snapshot::Entity {
                id: 1,
                act_index: 1,
                kind: kuluu_snapshot::EntityKind::Mob,
                name: Some("Om'yovra".into()),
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
                animation,
                animationsub,
                mount: None,
                status,
                char_flags: Default::default(),
                monstrosity: false,
                monster_name: None,
                costume: None,
                name_vis,
            });
        if pop.is_some() {
            app.init_resource::<crate::snapshot::EventLog>();
        }
        let mut clips = Vec::new();
        for (step, &(animation, animationsub, frames)) in steps.iter().enumerate() {
            if let Some(routine) = pop.filter(|_| step + 1 == steps.len()) {
                app.world_mut()
                    .resource_mut::<crate::snapshot::EventLog>()
                    .push(kuluu_snapshot::ViewerEvent::ActorPopped {
                        actor_id: 1,
                        routine,
                    });
            }
            {
                let mut state = app
                    .world_mut()
                    .resource_mut::<crate::snapshot::SceneState>();
                let entity = &mut state.snapshot.entities[0];
                entity.animation = animation;
                entity.animationsub = animationsub;
                // Wire animation 3 stands for a mob killed: its hp reads 0, which latches `dead`.
                entity.hp_pct = Some(if animation == 3 { 0 } else { 100 });
            }
            for _ in 0..frames {
                app.world_mut()
                    .resource_mut::<Time>()
                    .advance_by(std::time::Duration::from_secs_f32(1.0 / FRAME_RATE));
                app.update();
                let clip = app
                    .world()
                    .get::<FfxiRenderActor>(visual)
                    .unwrap()
                    .last_clip;
                if let Some(clip) = clip.filter(|c| clips.last() != Some(c)) {
                    clips.push(clip);
                }
            }
        }
        let fired = app.world().resource::<StageSchedulers>().0.clone();
        let actor = app.world().get::<FfxiRenderActor>(visual).unwrap();
        let pose = actor.world_pose();
        let run = ModelRun {
            idle: actor.anim_modes().idle(),
            root_y: pose[0].w_axis.y,
            body_height: (pose[1].w_axis.y - pose[0].w_axis.y).abs(),
            fired,
            clips,
            colour: app
                .world()
                .get::<crate::scheduler_runtime::RoutineActorColour>(wire)
                .copied(),
        };
        println!(
            "steps {steps:?}: idle mode {}, root y {}, body height {}, fired {:?}, clips {:?}",
            run.idle,
            run.root_y,
            run.body_height,
            run.fired
                .iter()
                .map(|n| String::from_utf8_lossy(n).into_owned())
                .collect::<Vec<_>>(),
            run.clips
        );
        Some(run)
    }

    /// Mhaura's Laughing Bison sign (model 1315, DAT 2615): its mode routines set idle mode 0
    /// (blue tile face) for sub 0 and 4 and idle mode 1 (beige knot face) for sub 1.
    const MHAURA_SIGN_DAT: u32 = 2615;

    #[test]
    fn mhaura_sign_face_follows_every_sub_change() {
        let mut steps = vec![(0, 4, 600)];
        for (sub, idle) in [(1, 1), (0, 0), (4, 0), (1, 1), (4, 0)] {
            steps.push((0, sub, 600));
            let Some(run) = model_wire_run(MHAURA_SIGN_DAT, &steps) else {
                return;
            };
            assert_eq!(run.idle, idle, "after subs {steps:?}");
        }
    }

    #[test]
    fn mhaura_sign_face_follows_the_spawn_sub() {
        for (sub, idle) in [(0, 0), (1, 1), (4, 0)] {
            let Some((mode, _, _)) = first_sight_model_run(MHAURA_SIGN_DAT, sub) else {
                return;
            };
            assert_eq!(mode, idle, "spawn sub {sub}");
        }
    }

    /// The sign stands at status 0 with name-visibility 4, a Yahse campfire with 104. Only the
    /// first byte lets the sub select the mode, so the same model holds idle mode 0 with 104
    /// (docs/model-special-mode-rule-implement-084c-w531-20261225.json).
    #[test]
    fn mhaura_sign_face_follows_the_sub_only_with_its_name_vis_bit() {
        for (name_vis, idle) in [(4, 1), (104, 0)] {
            let steps: [(u8, u8, u32); 2] = [(0, 4, 600), (0, 1, 600)];
            let Some(run) = model_wire_run_with_flags(MHAURA_SIGN_DAT, 0, Some(name_vis), &steps)
            else {
                return;
            };
            assert_eq!(run.idle, idle, "name_vis {name_vis}");
            assert_eq!(run.fired.contains(b"ini1"), idle == 1, "{:?}", run.fired);
        }
    }

    /// The Yahse campfire model ships `pop0` and `pop1`; the Mhaura sign ships only `pop0`, so
    /// mode 6 starts nothing more on it than its own `init`.
    #[test]
    fn a_pop_starts_the_model_pop_routine_after_the_mode_routine() {
        let campfire = crate::look_resolver::npc_dat_id(2411);
        let steps = [(0, 4, 60), (0, 5, 300)];
        for (file_id, pop, starts) in [
            (campfire, *b"pop0", true),
            (campfire, *b"pop1", true),
            (MHAURA_SIGN_DAT, *b"pop0", true),
            (MHAURA_SIGN_DAT, *b"pop1", false),
        ] {
            let Some(run) = model_wire_run_with_pop(file_id, 1, None, &steps, Some(pop)) else {
                return;
            };
            let at = |name: &[u8; 4]| run.fired.iter().position(|seen| seen == name);
            assert_eq!(at(&pop).is_some(), starts, "{file_id}: {:?}", run.fired);
            assert!(at(b"ini1").is_some(), "{file_id}: {:?}", run.fired);
            if starts {
                assert!(at(b"ini1") < at(&pop), "{file_id}: {:?}", run.fired);
            }
        }
    }

    #[test]
    fn model_641_first_seen_at_animationsub_zero_ends_with_alpha_zero_colour() {
        let id = crate::look_resolver::npc_dat_id(641);
        let Some((_, _, fired, colour)) = first_sight_model_colour_run(id, 0) else {
            return;
        };
        let colour = colour.unwrap_or_else(|| panic!("no colour task, fired {fired:?}"));
        assert_eq!(colour.to[3], 0, "{colour:?}");
        assert!(colour.hides_body(), "{colour:?}");
    }

    #[test]
    fn model_641_first_seen_at_animationsub_one_ends_opaque() {
        let id = crate::look_resolver::npc_dat_id(641);
        let Some((_, _, fired, colour)) = first_sight_model_colour_run(id, 1) else {
            return;
        };
        let colour = colour.unwrap_or_else(|| panic!("no colour task, fired {fired:?}"));
        assert_eq!(colour.to[3], 0x80, "{colour:?}");
        assert!(!colour.hides_body(), "{colour:?}");
    }

    /// The death of a model 641 mob keeps the alpha 0 routine colour: the corpse stays hidden.
    #[test]
    fn model_641_death_keeps_the_alpha_zero_colour() {
        let id = crate::look_resolver::npc_dat_id(641);
        {
            let death = 3u8;
            let Some(run) = model_wire_run(id, &[(0, 0, 600), (1, 0, 150), (death, 0, 600)]) else {
                return;
            };
            let colour = run
                .colour
                .unwrap_or_else(|| panic!("no colour task, fired {:?}", run.fired));
            assert!(
                colour.hides_body(),
                "death {death}: {colour:?} {:?}",
                run.fired
            );
        }
    }

    #[test]
    fn model_612_first_seen_stays_opaque() {
        let id = crate::look_resolver::npc_dat_id(612);
        let Some((_, _, _, colour)) = first_sight_model_colour_run(id, 0) else {
            return;
        };
        assert!(colour.is_none_or(|c| !c.hides_body()), "{colour:?}");
    }

    #[test]
    fn om_yovra_first_seen_with_spawn_sub_six_plays_init_then_ini2_and_settles_down() {
        let Some((idle, y, fired)) =
            first_sight_model_run(crate::look_resolver::npc_dat_id(1148), 6)
        else {
            return;
        };
        let position = |name: &[u8; 4]| fired.iter().position(|f| f == name);
        assert!(
            position(b"init") < position(b"ini2") && position(b"ini2").is_some(),
            "{fired:?}"
        );
        assert_eq!(idle, 1, "ini2 selects the down mode");
        assert!((0.0..=8.0).contains(&y), "root y {y}");
    }

    #[test]
    fn om_yovra_first_seen_with_sub_zero_stays_in_the_up_mode() {
        let Some((idle, _, fired)) =
            first_sight_model_run(crate::look_resolver::npc_dat_id(1148), 0)
        else {
            return;
        };
        assert_eq!(idle, 0);
        assert!(!fired.contains(b"ini2"), "{fired:?}");
    }

    /// A standard look of model 1012 draws model 29: the face word its `init` writes. The pinned reference reads
    /// look word 29 on that actor and traces `btl0`, `ma10` and `cor0`, all clips of the model 29 DAT
    /// (docs/monster-paired-implement-0013-w20-20261212.json). Engaged, that model plays its own `btl0`.
    #[test]
    fn standard_model_1012_draws_the_model_its_init_face_word_names() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        assert_eq!(
            crate::look_resolver::standard_init_model(&root, 1012, &[]),
            Some(29)
        );
        let file_id = crate::look_resolver::npc_dat_id(29);
        let loaded = load_npc(&root, file_id).expect("model 29 loads with its own skeleton");
        for clip in [b"btl0", b"ma10", b"cor0"] {
            assert!(
                loaded
                    .animations
                    .iter()
                    .chain(loaded.all_battle_clips().iter())
                    .any(|a| a.id == DatId::from_name(clip)),
                "model 29 lacks {}",
                String::from_utf8_lossy(clip)
            );
        }
        let Some(run) = model_wire_run(file_id, &[(1, 0, 300)]) else {
            return;
        };
        assert!(
            run.clips.contains(&DatId::from_name(b"btl0")),
            "{:?}",
            run.clips
        );
    }

    /// A model with its own skeleton keeps its wire model word.
    #[test]
    fn standard_model_with_a_skeleton_keeps_its_model_word() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        assert_eq!(
            crate::look_resolver::standard_init_model(&root, 29, &[]),
            None
        );
    }

    /// Om'yovra's real spawn: first seen unengaged with spawn sub 5, then engaged with sub 6.
    /// The live change plays ini2: the descent `dwn?`, then the down idle and battle mode 1.
    /// The wire keeps sub 6 while engaged, so the descent must not stay pinned over the body.
    #[test]
    fn om_yovra_engaged_live_with_sub_six_comes_down() {
        let Some(run) = model_wire_run(
            crate::look_resolver::npc_dat_id(1148),
            &[(0, 5, 150), (1, 6, 150)],
        ) else {
            return;
        };
        assert!(run.fired.contains(b"ini2"), "{:?}", run.fired);
        assert_eq!(run.idle, 1, "ini2 selects the down mode");
        assert!(
            run.clips.contains(&DatId::from_name(b"dwn5")),
            "{:?}",
            run.clips
        );
        assert_eq!(run.clips.last(), Some(&DatId::from_name(b"1tl0")));
        assert!(run.body_height < 8.0, "body height {}", run.body_height);
    }

    /// The disengage that follows: sub 6 back to 5 plays ini1, which sets the up mode at its
    /// first frame and names no motion, so no rise clip plays.
    #[test]
    fn om_yovra_disengaged_live_with_sub_five_goes_back_up() {
        let Some(run) = model_wire_run(
            crate::look_resolver::npc_dat_id(1148),
            &[(0, 5, 150), (1, 6, 150), (0, 5, 150)],
        ) else {
            return;
        };
        assert_eq!(run.idle, 0, "ini1 selects the up mode");
        assert!(
            !run.clips.contains(&DatId::from_name(b"up05")),
            "{:?}",
            run.clips
        );
        assert_eq!(run.clips.last(), Some(&DatId::from_name(b"idl0")));
        assert!(run.body_height > 20.0, "body height {}", run.body_height);
    }

    /// A live change to sub 7 plays ini3: the rise `up0?`, then the up idle and mode 0.
    #[test]
    fn om_yovra_live_sub_seven_rises_back_up() {
        let Some(run) = model_wire_run(
            crate::look_resolver::npc_dat_id(1148),
            &[(0, 6, 150), (0, 7, 200)],
        ) else {
            return;
        };
        assert!(run.fired.contains(b"ini3"), "{:?}", run.fired);
        assert_eq!(run.idle, 0, "ini3 selects the up mode");
        assert!(
            run.clips.contains(&DatId::from_name(b"up05")),
            "{:?}",
            run.clips
        );
        assert_eq!(run.clips.last(), Some(&DatId::from_name(b"idl0")));
        assert!(run.body_height > 20.0, "body height {}", run.body_height);
    }
}

/// The hover card sits in the HUD, the picking chain in the world. Their order is only testable above both.
#[test]
fn hover_card_cannot_intercept_its_own_world_hover() {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::picking::{
        backend::{HitData, PointerHits},
        hover::{generate_hovermap, HoverMap, PointerCaptureMap, PreviousHoverMap},
        pointer::{PointerId, PointerInput, PointerMap},
    };

    use crate::hud::entity_hover_card::{
        spawn_entity_hover_card, update_entity_hover_card_system, EntityHoverCard,
    };
    use crate::hud::style::pt;
    use crate::pointer_state::{HoveredEntity, MousePointer};
    use crate::snapshot::SceneState;
    use crate::target_state::Target;
    use kuluu_snapshot::EntityKind;

    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .add_message::<PointerHits>()
        .add_message::<PointerInput>()
        .init_resource::<PointerMap>()
        .init_resource::<PointerCaptureMap>()
        .init_resource::<HoverMap>()
        .init_resource::<PreviousHoverMap>()
        .init_resource::<HoveredEntity>()
        .init_resource::<crate::pointer_state::PickBridgePointer>()
        .init_resource::<Target>()
        .init_resource::<UiScale>()
        .insert_resource(MousePointer {
            cursor_pos: Some(Vec2::new(600.0, 300.0)),
            ..default()
        })
        .init_resource::<SceneState>()
        .add_systems(
            Update,
            (
                generate_hovermap,
                crate::picking::update_hovered_entity_system,
                update_entity_hover_card_system,
            )
                .chain(),
        );
    app.world_mut()
        .resource_mut::<SceneState>()
        .snapshot
        .entities
        .push(
            serde_json::from_value(serde_json::json!({
                "id":42, "act_index":1, "kind":"npc", "name":"Guide",
                "pos":{"x":0.0,"y":0.0,"z":0.0}, "heading":0, "hp_pct":100, "bt_target_id":0
            }))
            .unwrap(),
        );
    app.world_mut().spawn(PointerId::Mouse);
    let plate = app
        .world_mut()
        .spawn(crate::components::Nameplate {
            entity_id: 42,
            kind: EntityKind::Npc,
        })
        .id();
    app.world_mut()
        .run_system_once(spawn_entity_hover_card)
        .unwrap();
    let card = app
        .world_mut()
        .query_filtered::<Entity, With<EntityHoverCard>>()
        .single(app.world())
        .unwrap();
    let mut surfaces = vec![card];
    surfaces.extend(app.world().get::<Children>(card).unwrap().iter());
    for _ in 0..6 {
        if app.world().get::<Node>(card).unwrap().display != Display::None {
            for surface in &surfaces {
                app.world_mut().write_message(PointerHits::new(
                    PointerId::Mouse,
                    vec![(*surface, HitData::new(Entity::PLACEHOLDER, 0.0, None, None))],
                    0.5,
                ));
            }
        }
        app.world_mut().write_message(PointerHits::new(
            PointerId::Mouse,
            vec![(plate, HitData::new(Entity::PLACEHOLDER, 5.0, None, None))],
            0.0,
        ));
        app.update();
        assert_eq!(app.world().resource::<HoveredEntity>().id, Some(42));
        assert_eq!(
            app.world().get::<Node>(card).unwrap().display,
            Display::Flex
        );
    }
    for scale in [0.5, 1.0, 1.5] {
        app.world_mut().resource_mut::<UiScale>().0 = scale;
        app.world_mut()
            .run_system_once(update_entity_hover_card_system)
            .unwrap();
        let card = app.world().get::<Node>(card).unwrap();
        assert_eq!(card.left, pt(618.0 / scale));
        assert_eq!(card.top, pt(318.0 / scale));
    }
}

/// Map tests that compose the windows-layer map plugins with the world-layer top-down bake, floor
/// map number and camera, as the viewer does.
mod map_composition {
    use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
    use bevy::input::ButtonInput;
    use bevy::prelude::*;
    use ffxi_dat::main_dll::MainDll;

    use crate::camera::{ChaseCamera, ViewFov};
    use crate::hud::widescan_tracking::{
        WideScanInputOwner, WideScanTracking, WideScanTrackingPlugin,
    };
    use crate::keybinds::Bindings;
    use crate::map_state::{SelfFloorMapNumber, SelfFloorMapNumberSet};
    use crate::minimap::input::{self, handle_minimap_zoom_input, MinimapHoverGate};
    use crate::minimap::retail::{
        update_current_map_cell, zone_map_to_aabb, CurrentMapCell, MapCalibration, MinimapDatRoot,
    };
    use crate::minimap::{
        overlay, retail, MinimapMode, MinimapPlugin, MinimapState, MinimapView, MinimapZoom,
        ZOOM_DEFAULT_RADIUS, ZOOM_STEP_FACTOR,
    };
    use crate::minimap_bake::{self, update_self_floor_map_number};
    use crate::pointer_state::MousePointer;
    use crate::snapshot::SceneState;
    use crate::view_camera::CameraMode;

    fn map_plugins() -> bevy::app::PluginGroupBuilder {
        crate::viewer_map_plugins()
    }

    fn server_to_bevy(x: f32, height: f32, z: f32) -> Vec3 {
        crate::coords::ffxi_to_bevy(kuluu_snapshot::Vec3 { x, y: z, z: height })
    }

    fn map_app(plugins: bevy::app::PluginGroupBuilder) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .add_plugins(plugins);
        app
    }

    #[test]
    fn map_data_stands_without_the_minimap_widget() {
        let app = map_app(map_plugins().disable::<MinimapPlugin>());
        let world = app.world();
        assert!(world.contains_resource::<MinimapState>());
        assert!(world.contains_resource::<MinimapMode>());
        assert!(world.contains_resource::<overlay::MarkerFilters>());
        assert!(!world.contains_resource::<MinimapView>());
        assert!(!world.contains_resource::<MinimapZoom>());
        assert!(!world.contains_resource::<input::MinimapDrag>());
    }

    #[test]
    fn each_map_backend_can_be_omitted() {
        let app = map_app(map_plugins().disable::<retail::RetailBackendPlugin>());
        assert!(!app.world().contains_resource::<retail::MapCalibration>());
        assert!(app
            .world()
            .contains_resource::<minimap_bake::TopdownCullPolicy>());
        assert!(app.world().contains_resource::<MinimapView>());

        let app = map_app(map_plugins().disable::<minimap_bake::TopdownBackendPlugin>());
        assert!(!app
            .world()
            .contains_resource::<minimap_bake::TopdownCullPolicy>());
        assert!(app.world().contains_resource::<retail::MapCalibration>());
    }

    #[test]
    fn one_plugin_owns_tracking_inside_the_map_group() {
        let group = map_plugins();
        let app = map_app(group);
        assert!(app.is_plugin_added::<WideScanTrackingPlugin>());
        assert!(app.world().contains_resource::<WideScanTracking>());
        // Adding the group twice must not be possible; the plugin is unique.
        assert!(WideScanTrackingPlugin.is_unique());
    }

    #[test]
    fn omitting_the_plugin_leaves_the_map_data_and_minimap() {
        let app = map_app(map_plugins().disable::<WideScanTrackingPlugin>());
        let world = app.world();
        assert!(!world.contains_resource::<WideScanTracking>());
        assert!(world.contains_resource::<crate::minimap::MinimapState>());
        assert!(world.contains_resource::<crate::minimap::MinimapView>());
    }

    #[test]
    fn the_plugin_is_the_only_input_owner_and_a_second_provider_replaces_it() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .add_plugins(WideScanTrackingPlugin);
        assert!(app.world().contains_resource::<WideScanInputOwner>());

        // A replacement provider disables the first and supplies the same contracts.
        struct OtherProvider;
        impl Plugin for OtherProvider {
            fn build(&self, app: &mut App) {
                app.init_resource::<WideScanTracking>()
                    .init_resource::<WideScanInputOwner>();
            }
        }
        let app = map_app(
            map_plugins()
                .disable::<WideScanTrackingPlugin>()
                .add(OtherProvider),
        );
        assert!(!app.is_plugin_added::<WideScanTrackingPlugin>());
        assert!(app.is_plugin_added::<OtherProvider>());
        assert!(app.world().contains_resource::<WideScanInputOwner>());
        assert!(app.world().contains_resource::<WideScanTracking>());
    }

    #[test]
    fn omitting_the_provider_removes_the_input_owner_but_keeps_map_and_clock_data() {
        let app = map_app(map_plugins().disable::<WideScanTrackingPlugin>());
        assert!(!app.world().contains_resource::<WideScanInputOwner>());
        assert!(app
            .world()
            .contains_resource::<crate::minimap::MinimapState>());
    }

    #[test]
    fn a_new_map_number_reselects_without_a_zone_change() {
        use crate::dat_mzb::{ground_tests::slab_block_at, MzbCollisionGeometry};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<SceneState>()
            .init_resource::<MinimapDatRoot>()
            .init_resource::<MapCalibration>()
            .init_resource::<CurrentMapCell>()
            .init_resource::<SelfFloorMapNumber>()
            .add_systems(
                Update,
                (
                    update_self_floor_map_number.in_set(SelfFloorMapNumberSet),
                    update_current_map_cell.after(SelfFloorMapNumberSet),
                ),
            );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(200);
        let mut block = slab_block_at(Vec2::ZERO, 0.0);
        block.tri_map_number = vec![2; block.indices.len() / 3];
        app.insert_resource(MzbCollisionGeometry::from_block(block));
        app.update();
        assert_eq!(app.world().resource::<CurrentMapCell>().map_number, 2);

        let mut block = slab_block_at(Vec2::ZERO, 0.0);
        block.tri_map_number = vec![14; block.indices.len() / 3];
        app.insert_resource(MzbCollisionGeometry::from_block(block));
        app.update();
        let current = app.world().resource::<CurrentMapCell>();
        assert_eq!((current.zone, current.map_number), (Some(200), 14));

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .self_pos
            .pos
            .x = 500.0;
        app.update();
        assert_eq!(
            app.world().resource::<CurrentMapCell>().map_number,
            0,
            "moving off the floor re-runs the query"
        );
    }

    /// The three points the reference labelled in survey-61fc w4, w10 and g4.
    #[test]
    fn real_dat_collision_selects_the_reference_sub_map() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        bevy::tasks::AsyncComputeTaskPool::get_or_init(Default::default);
        let dll = MainDll::load(root.root()).expect("FFXiMain.dll loads");
        let cases = [
            (200, (-127.756, 0.0, 379.906), 2, ('G', 6)),
            (200, (255.0, 0.0, 19.0), 14, ('K', 8)),
            (4, (-306.0, 0.14, -413.0), 2, ('H', 7)),
        ];
        for (zone, (x, height, z), want_map, want_cell) in cases {
            let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).expect("zone DAT");
            let (submeshes, instances) =
                crate::dat_mzb::load_mzb_placed(&root, file_id, None).expect("MZB loads");
            let geom = crate::dat_mzb::MzbCollisionGeometry::from_block(
                crate::dat_mzb::build_collision_geometry(&submeshes, &instances, Some(file_id)),
            );
            let feet = server_to_bevy(x, height, z);
            let rows = dll.zone_maps(zone);
            let containing = rows
                .iter()
                .filter(|rec| {
                    zone_map_to_aabb(rec)
                        .world_to_uv_or_offscreen(feet)
                        .is_some()
                })
                .count();
            assert!(containing > 1, "zone {zone}: the boxes overlap here");
            let map_number = geom.map_number_at(feet);
            let got = CurrentMapCell::select(zone, map_number, &rows, feet);
            assert_eq!(
                (got.map_number, got.cell),
                (want_map, Some(want_cell)),
                "zone {zone} at ({x}, {height}, {z})"
            );
        }
        // The reference printed a cell in these zones (see the test above), so
        // the key-item gate must not blank them.
        for zone in [230, 111, 245] {
            assert!(
                dll.zone_maps(zone).iter().all(|rec| rec.key_item.is_some()),
                "zone {zone}"
            );
        }
    }

    /// A wheel the minimap claims stays out of both camera channels: the chase rig's distance and
    /// the view zoom's projection focal.
    #[test]
    fn hovered_scroll_steals_the_wheel_from_the_cameras_zoom() {
        let mut hover_gate = MinimapHoverGate::default();
        hover_gate.hovered = true;
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_message::<MouseWheel>()
            .init_resource::<MinimapState>()
            .init_resource::<MinimapMode>()
            .init_resource::<MinimapView>()
            .init_resource::<MinimapZoom>()
            .init_resource::<Bindings>()
            .init_resource::<crate::input_mode::InputMode>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<SceneState>()
            .init_resource::<ChaseCamera>()
            .init_resource::<ViewFov>()
            .insert_resource(hover_gate)
            .insert_resource(MousePointer {
                wheel: 5.0,
                ..Default::default()
            });
        app.insert_resource(CameraMode::Chase);
        let initial = app.world().resource::<ChaseCamera>().distance;
        app.add_systems(
            Update,
            (handle_minimap_zoom_input, crate::mouse::mouse_camera_system).chain(),
        );
        app.world_mut().write_message(MouseWheel {
            phase: bevy::input::touch::TouchPhase::Moved,
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: 5.0,
            window: Entity::PLACEHOLDER,
        });
        app.update();

        assert_eq!(
            app.world().resource::<ChaseCamera>().distance,
            initial,
            "scrolling over the minimap must not move the chase camera"
        );
        let rest_focal = ViewFov::default().focal_length;
        assert_eq!(
            app.world().resource::<ViewFov>().focal_length,
            rest_focal,
            "the claimed wheel must leave the view zoom alone too"
        );
        assert_eq!(
            app.world().resource::<MinimapZoom>().radius_yalms,
            Some(ZOOM_DEFAULT_RADIUS / ZOOM_STEP_FACTOR),
            "the same scroll should have zoomed the minimap instead"
        );
    }
}

/// The ground shadows read Config > Misc. Shadows from the same initial value
/// the page shows.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_shadow_quality_initial_value_is_the_misc_page_value() {
    use crate::character_shadow::{SHADOW_QUALITY_INITIAL, SHADOW_QUALITY_KEY};
    use crate::hud::config_page::ConfigKeyExt;
    assert_eq!(SHADOW_QUALITY_KEY.initial(), SHADOW_QUALITY_INITIAL);
}

/// The party list sits in the HUD and the target apply step in the world.
#[test]
fn a_party_row_press_targets_its_member_in_the_same_update() {
    use bevy::camera::NormalizedRenderTarget;
    use bevy::picking::{
        backend::HitData,
        events::{Pointer, PointerPress},
        pointer::{Location, PointerButton, PointerId},
    };

    use crate::audio::SfxEvent;
    use crate::hud::party_frame::{PartyFramePlugin, PartyRowTarget};
    use crate::target_state::Target;

    const ENEMY: u32 = 0x0100_1001;
    const MEMBER: u32 = 0x0100_0002;
    for owned in [true, false] {
        let mut app = App::new();
        app.add_plugins(PartyFramePlugin::new(Startup))
            .add_message::<PointerPress>()
            .add_message::<SfxEvent>()
            .insert_resource(crate::audio::SystemSfxTable::reference_baseline())
            .init_resource::<crate::nameplate_color::NameColorTable>()
            .init_resource::<Time>()
            .init_resource::<crate::SceneState>()
            // A row press moves a locked target too.
            .insert_resource(crate::LockOn {
                target_id: Some(ENEMY),
                ..default()
            });
        if owned {
            app.add_plugins(crate::target_apply::TargetAssignPlugin);
        }
        app.update();
        app.world_mut().resource_mut::<Target>().id = Some(ENEMY);
        let row = app.world_mut().spawn(PartyRowTarget(MEMBER)).id();
        app.world_mut().write_message(PointerPress {
            entity: row,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None {
                        width: 1,
                        height: 1,
                    },
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            count: 1,
        });
        app.update();
        assert_eq!(
            app.world().resource::<Target>().id,
            Some(if owned { MEMBER } else { ENEMY })
        );
        assert!(app.world().resource::<Messages<SfxEvent>>().is_empty());
    }
}

mod graphics_owners {
    use super::EmptySource;
    use bevy::anti_alias::taa::TemporalAntiAliasing;
    use bevy::app::PluginGroupBuilder;
    use bevy::core_pipeline::prepass::DepthPrepass;
    use bevy::light::VolumetricFog;
    use bevy::picking::pointer::{PointerInput, PointerMap};
    use bevy::post_process::bloom::Bloom;
    use bevy::post_process::dof::DepthOfField;
    use bevy::prelude::*;
    use bevy::window::PrimaryWindow;

    use crate::components::InGameEntity;
    use crate::graphics::enhanced::*;
    use crate::graphics::plugins::GraphicsPlugins;
    use crate::graphics::settings::{AaMode, GraphicsSettings};
    use crate::view_camera::OperatorCamera;

    /// One system per camera component that settings write.
    const CAMERA_WRITERS: [&str; 7] = [
        "apply_anti_aliasing_system",
        "apply_camera_prepass_system",
        "apply_projection_system",
        "apply_tonemapping_system",
        "apply_bloom_system",
        "apply_volumetric_fog_system",
        "apply_depth_of_field_system",
    ];

    fn update_systems_named(app: &mut App, name: &str) -> usize {
        app.world_mut().schedule_scope(Update, |world, schedule| {
            schedule
                .initialize(world)
                .expect("the apply order must be acyclic");
            schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| system.name().as_string().ends_with(name))
                .count()
        })
    }

    #[test]
    fn the_viewer_registers_one_writer_for_each_camera_component() {
        use bevy::asset::AssetApp;
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<bevy::shader::Shader>()
            .init_asset_loader::<bevy::shader::ShaderLoader>()
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .add_plugins(crate::ViewerPlugins::<EmptySource>::default());
        for name in CAMERA_WRITERS {
            assert_eq!(update_systems_named(&mut app, name), 1, "{name}");
        }
    }

    #[test]
    fn graphics_owners_compose_with_each_optional_effect_left_out() {
        type Omit = fn(PluginGroupBuilder) -> PluginGroupBuilder;
        let omissions: [Omit; 10] = [
            |group| group.disable::<EnhancedAntiAliasingPlugin>(),
            |group| group.disable::<EnhancedNeuralUpliftPlugin>(),
            |group| group.disable::<EnhancedBloomPlugin>(),
            |group| group.disable::<EnhancedVolumetricFogPlugin>(),
            |group| group.disable::<EnhancedDepthOfFieldPlugin>(),
            |group| group.disable::<EnhancedCharacterShadowCastPlugin>(),
            |group| group.disable::<EnhancedZoneShadowCastPlugin>(),
            |group| group.disable::<EnhancedCharacterShadingPlugin>(),
            |group| group.disable::<EnhancedTextureFilteringPlugin>(),
            |group| group.disable::<EnhancedCharacterRenderPathPlugin>(),
        ];
        for omit in omissions {
            let mut app = App::new();
            app.add_plugins(GraphicsPlugins);
            app.add_plugins(omit(EnhancedGraphicsPlugins.build()));
            assert_eq!(
                update_systems_named(&mut app, "apply_anti_aliasing_system"),
                1
            );
        }
        let mut baseline = App::new();
        baseline.add_plugins(GraphicsPlugins);
        assert_eq!(update_systems_named(&mut baseline, "apply_bloom_system"), 0);
    }

    fn graphics_app() -> App {
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>()
            .init_resource::<crate::hud_settings::HudSettings>()
            .init_resource::<bevy::ui::UiScale>()
            .init_resource::<crate::debug_panels::HudPanels>()
            .init_resource::<crate::debug_panels::GraphicsDebugState>()
            .init_resource::<crate::pointer_state::PickBridgePointer>()
            .init_resource::<PointerMap>()
            .init_resource::<crate::target_state::Target>()
            .init_resource::<Assets<Image>>()
            .add_message::<PointerInput>()
            .add_plugins((
                GraphicsPlugins,
                EnhancedBloomPlugin,
                EnhancedVolumetricFogPlugin,
                EnhancedDepthOfFieldPlugin,
            ))
            .insert_resource(EnhancedGraphicsOwners::all());
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let settings = app.world().resource::<GraphicsSettings>().clone();
        crate::camera::build_operator_camera(&mut app.world_mut().commands(), &settings, None);
        app.world_mut().flush();
        app.update();
        app
    }

    fn set(app: &mut App, change: impl FnOnce(&mut GraphicsSettings)) -> Entity {
        change(&mut app.world_mut().resource_mut::<GraphicsSettings>());
        app.update();
        app.world_mut()
            .query_filtered::<Entity, (With<OperatorCamera>, With<InGameEntity>)>()
            .single(app.world())
            .expect("exactly one operator camera")
    }

    fn has<C: Component>(app: &App, camera: Entity) -> bool {
        app.world().get::<C>(camera).is_some()
    }

    /// The render-scale composite is the only 2D camera that these plugins spawn.
    fn composites(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<(), With<Camera2d>>()
            .iter(app.world())
            .count()
    }

    fn assert_effects(app: &App, camera: Entity, on: bool) {
        assert_eq!(has::<Bloom>(app, camera), on, "bloom");
        assert_eq!(has::<VolumetricFog>(app, camera), on, "volumetric fog");
        assert_eq!(has::<DepthOfField>(app, camera), on, "depth of field");
        assert_eq!(has::<DepthPrepass>(app, camera), on, "depth prepass");
    }

    #[test]
    fn one_reconstruction_path_runs_and_a_rebuilt_camera_keeps_its_effects() {
        let mut app = graphics_app();
        let msaa = set(&mut app, |s| {
            s.anti_aliasing = AaMode::Msaa4;
            s.bloom_intensity = 0.04;
            s.volumetric_fog = true;
            s.depth_of_field = true;
            s.render_scale = 0.5;
        });
        assert_effects(&app, msaa, true);
        assert_eq!(app.world().get::<Msaa>(msaa), Some(&Msaa::Sample4));
        assert!(!has::<TemporalAntiAliasing>(&app, msaa));
        assert_eq!(composites(&mut app), 1);

        let taa = set(&mut app, |s| s.anti_aliasing = AaMode::Taa);
        assert_ne!(taa, msaa);
        assert_effects(&app, taa, true);
        assert_eq!(app.world().get::<Msaa>(taa), Some(&Msaa::Off));
        assert!(has::<TemporalAntiAliasing>(&app, taa));
        assert_eq!(composites(&mut app), 1);

        let dlss = set(&mut app, |s| {
            s.anti_aliasing = AaMode::Dlss;
            s.dlss_menu_enabled = true;
            s.dlss_supported = true;
        });
        assert_ne!(dlss, taa);
        assert_effects(&app, dlss, true);
        assert_eq!(app.world().get::<Msaa>(dlss), Some(&Msaa::Off));
        assert!(!has::<TemporalAntiAliasing>(&app, dlss));
        assert_eq!(composites(&mut app), 0, "DLSS owns the upscale");
    }

    #[test]
    fn an_effect_turned_off_takes_its_component_off_the_camera() {
        let mut app = graphics_app();
        let on = set(&mut app, |s| {
            s.bloom_intensity = 0.04;
            s.volumetric_fog = true;
            s.depth_of_field = true;
        });
        assert_effects(&app, on, true);
        let same = set(&mut app, |s| {
            s.bloom_intensity = 0.0;
            s.depth_of_field = false;
        });
        assert_eq!(same, on, "neither effect rebuilds the camera");
        assert!(!has::<Bloom>(&app, same));
        assert!(!has::<DepthOfField>(&app, same));
        assert!(!has::<DepthPrepass>(&app, same));
        let rebuilt = set(&mut app, |s| s.volumetric_fog = false);
        assert_ne!(rebuilt, on);
        assert!(!has::<VolumetricFog>(&app, rebuilt));
        // The builder seeds a bloom that adds nothing at zero intensity.
        assert_eq!(app.world().get::<Bloom>(rebuilt).unwrap().intensity, 0.0);
    }
}

fn update_system_count(app: &mut App, name: &str) -> usize {
    app.world_mut().schedule_scope(Update, |world, schedule| {
        schedule.initialize(world).expect("schedule builds");
        schedule
            .systems()
            .unwrap()
            .filter(|(_, system)| system.name().as_string().ends_with(name))
            .count()
    })
}

#[test]
fn each_remote_motion_output_has_one_owner() {
    let mut app = App::new();
    app.add_plugins((
        crate::ViewerCorePlugin::<()>::default().actor_pose_plugins(),
        crate::remote_motion::RemoteMotionPlugins,
    ));
    for name in [
        "predict_entities_system",
        "ground_remote_movers_system",
        "ground_mount_actors_system",
        "pin_mount_actors_system",
        "track_entity_motion_system",
    ] {
        assert_eq!(update_system_count(&mut app, name), 1, "{name}");
    }
}

#[test]
fn omitting_remote_grounding_leaves_predicted_transforms() {
    use crate::combat_stance::EntityPrediction;
    use crate::remote_motion::{RemoteGroundingPlugin, RemoteMotionPlugins};
    use crate::scene::{mount_actor_id, TrackedEntities};

    const RIDER_ID: u32 = 0x0100_0042;
    const COLLISION_HEIGHT: f32 = 2.0;
    const WIRE_HEIGHT: f32 = 1.5;

    let mut app = App::new();
    app.init_resource::<Time>()
        .init_resource::<crate::snapshot::SceneState>()
        .init_resource::<crate::scheduler_runtime::CutsceneActorState>()
        .init_resource::<TrackedEntities>()
        .insert_resource(crate::dat_mzb::MzbCollisionGeometry::from_block(
            crate::dat_mzb::ground_tests::slab_block(&[(COLLISION_HEIGHT, Vec3::Y)]),
        ))
        .add_plugins(
            RemoteMotionPlugins
                .build()
                .disable::<RemoteGroundingPlugin>(),
        );
    assert_eq!(
        update_system_count(&mut app, "ground_remote_movers_system"),
        0
    );

    let [rider, mount] = [RIDER_ID, mount_actor_id(RIDER_ID)].map(|id| {
        let entity = app
            .world_mut()
            .spawn((
                crate::components::WorldEntity {
                    id,
                    act_index: 1,
                    kind: kuluu_snapshot::EntityKind::Pc,
                },
                Transform::default(),
            ))
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(id, entity);
        entity
    });
    app.world_mut().resource_mut::<EntityPrediction>().observe(
        RIDER_ID,
        Vec3::new(0.0, WIRE_HEIGHT, 0.0),
        0,
        40,
        40,
    );
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
    app.update();

    let rider_tf = *app.world().get::<Transform>(rider).unwrap();
    assert!((rider_tf.translation.y - WIRE_HEIGHT).abs() < 1e-4);
    assert_eq!(*app.world().get::<Transform>(mount).unwrap(), rider_tf);
}

const ACTOR_SCENE_UPDATE_SYSTEMS: [&str; 17] = [
    "::apply_server_retarget_system",
    "::auto_clear_target_system",
    "::sync_entities_system",
    "::sync_riding_camera_span",
    "::apply_invis_flag_system",
    "::sync_entity_looks_system",
    "::ensure_self_lookcomp_system",
    "::ensure_self_render_pos_system",
    "::process_entity_look_changes",
    "::dispatch_mount_models",
    "::camera_transition_system",
    "::sync_aggro_system",
    "::update_nameplates_system",
    "::sync_zone_lines_system",
    "::feed_event_mouth",
    "::track_joint_nameplate_offsets",
    "::apply_character_shadow_cast",
];

const ACTOR_LIGHTING_SYSTEMS: [&str; 3] = [
    "::update_ffxi_render_actor_lighting",
    "::update_ffxi_actor_point_lights",
    "::apply_character_shadow_cast",
];

#[test]
fn each_actor_scene_system_has_one_owner_in_the_viewer() {
    use bevy::asset::AssetApp;
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
        .init_asset::<bevy::shader::Shader>()
        .init_asset_loader::<bevy::shader::ShaderLoader>()
        .init_asset::<Image>()
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .add_plugins(crate::ViewerPlugins::<EmptySource>::default());
    for name in ACTOR_SCENE_UPDATE_SYSTEMS
        .into_iter()
        .chain(ACTOR_LIGHTING_SYSTEMS.into_iter().take(2))
    {
        assert_eq!(update_system_count(&mut app, name), 1, "{name}");
    }
    let bounds = app
        .world_mut()
        .schedule_scope(PostUpdate, |world, schedule| {
            schedule.initialize(world).expect("schedule builds");
            schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| {
                    system
                        .name()
                        .as_string()
                        .ends_with("::update_actor_mesh_aabbs")
                })
                .count()
        });
    assert_eq!(bounds, 1);
}

#[test]
fn omitting_actor_lighting_and_target_upkeep_leaves_the_rest() {
    use crate::actor_scene::{ActorLightingPlugin, TargetUpkeepPlugin};
    let mut app = App::new();
    app.add_plugins(
        crate::ActorScenePlugins
            .build()
            .disable::<ActorLightingPlugin>()
            .disable::<TargetUpkeepPlugin>(),
    );
    let omitted = [
        "::apply_server_retarget_system",
        "::auto_clear_target_system",
    ]
    .into_iter()
    .chain(ACTOR_LIGHTING_SYSTEMS);
    for name in omitted.clone() {
        assert_eq!(update_system_count(&mut app, name), 0, "{name}");
    }
    let omitted: Vec<&str> = omitted.collect();
    for name in ACTOR_SCENE_UPDATE_SYSTEMS {
        if !omitted.contains(&name) {
            assert_eq!(update_system_count(&mut app, name), 1, "{name}");
        }
    }
}

/// The members are added in the reverse of their run order, so a missing edge
/// shows as a wrong position.
#[test]
fn the_snapshot_chain_keeps_its_order_across_its_plugins() {
    use crate::actor_scene::{ActorLookPlugin, EntityLifecyclePlugin, TargetUpkeepPlugin};
    let mut app = App::new();
    app.add_plugins(crate::entity_followers::EntityFollowerPlugin);
    app.add_plugins(ActorLookPlugin);
    app.add_plugins(EntityLifecyclePlugin);
    app.add_plugins(TargetUpkeepPlugin);
    let names: Vec<String> = app.world_mut().schedule_scope(Update, |world, schedule| {
        schedule.initialize(world).expect("schedule builds");
        schedule
            .systems()
            .unwrap()
            .map(|(_, system)| system.name().as_string())
            .collect()
    });
    let position = |wanted: &str| {
        names
            .iter()
            .position(|name| name.ends_with(wanted))
            .unwrap_or_else(|| panic!("{wanted} is not scheduled"))
    };
    let chain = [
        "::auto_clear_target_system",
        "::sync_entities_system",
        "::sync_riding_camera_span",
        "::apply_invis_flag_system",
        "::sync_entity_looks_system",
        "::ensure_self_lookcomp_system",
        "::ensure_self_render_pos_system",
        "::process_entity_look_changes",
        "::dispatch_mount_models",
        "::camera_transition_system",
        "::sync_aggro_system",
        "::update_nameplates_system",
        "::sync_zone_lines_system",
    ];
    for pair in chain.windows(2) {
        assert!(position(pair[0]) < position(pair[1]), "{pair:?}");
    }
}

#[test]
fn the_viewer_can_leave_out_the_routine_particles_and_sounds() {
    use crate::scheduler_runtime::{
        RoutineMotionPlugin, RoutineParticlePlugin, RoutineSoundPlugin, SchedulerRuntimePlugin,
    };
    let viewer = crate::ViewerPlugins::<EmptySource>::default().build();
    assert!(viewer.enabled::<SchedulerRuntimePlugin>());
    assert!(viewer.enabled::<RoutineMotionPlugin>());
    let reduced = viewer
        .disable::<RoutineParticlePlugin>()
        .disable::<RoutineSoundPlugin>();
    assert!(reduced.enabled::<SchedulerRuntimePlugin>());
    assert!(reduced.enabled::<RoutineMotionPlugin>());
    assert!(!reduced.enabled::<RoutineParticlePlugin>());
    assert!(!reduced.enabled::<RoutineSoundPlugin>());
}
