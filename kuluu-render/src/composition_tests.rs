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
            .add_plugins(crate::scheduler_runtime::SchedulerRuntimePlugin)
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
                status: 1,
                char_flags: Default::default(),
                monstrosity: false,
                name_vis: None,
            });
        let mut clips = Vec::new();
        for &(animation, animationsub, frames) in steps {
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
