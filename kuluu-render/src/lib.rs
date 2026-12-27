#![forbid(unsafe_code)]
#![cfg_attr(not(test), deny(clippy::disallowed_methods))]
#![allow(clippy::type_complexity, clippy::too_many_arguments)]

#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::actor_arrival;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::actor_diag;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::actor_draw_budget;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::actor_motion;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::actor_pose;
pub use kuluu_render_actors::combat_stance;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_core::audio_state;
pub use kuluu_render_core::battle_tables;
pub use kuluu_render_core::chat_filter;
pub use kuluu_render_core::components;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::actor_attachment_release;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::audio;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::byte_space_particles;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::celestial_particles;
pub use kuluu_render_gfx::action_assets;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::byte_space_target;
pub use kuluu_render_gfx::fade_alpha;
pub use kuluu_render_ui::byte_space_ui;
pub use kuluu_render_ui::catalogue_art;
pub use kuluu_render_ui::catalogue_panel_gate;
pub use kuluu_render_ui::commands_context;
pub use kuluu_render_windows::catalogue_text;
pub use kuluu_render_windows::command_text;
pub use kuluu_render_world::afterimage;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::area_effect_indicator;
pub use kuluu_render_world::atmosphere;
pub use kuluu_render_world::camera;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::camera_shake;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::character_shadow;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::combat_popup;
#[cfg(test)]
mod composition_tests;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::actor_limit;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::actor_outline;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::chair_seat;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::corpse_fade;
pub use kuluu_render_actors::cutscene_actor_state;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::dat_vos2;
pub use kuluu_render_actors::defeat_latch;
pub use kuluu_render_actors::despawn_sequence;
pub use kuluu_render_actors::drawn_targets;
pub use kuluu_render_actors::event_other_pcs;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::ffxi_actor_render;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::fishing_nudge;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::fishing_rod;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::jump;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::knockback_shove;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::lock_target_anchor;
pub use kuluu_render_actors::look_at_gates;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::look_resolver;
pub use kuluu_render_actors::melee_swing;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::model_slot_visibility;
pub use kuluu_render_actors::motion_facing;
pub use kuluu_render_actors::mount_departure;
pub use kuluu_render_actors::near_camera_fade;
pub use kuluu_render_actors::npc_arrival_timing;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::npc_presentation_adapter;
pub use kuluu_render_actors::npc_presentation_motion;
pub use kuluu_render_actors::pose_update_gate;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::rotation_drives;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::routine_colour;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::routine_overlay;
pub use kuluu_render_actors::routine_timeline;
pub use kuluu_render_actors::scene;
pub use kuluu_render_actors::self_battle_status;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::skeleton_authority;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::teleport_body;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_actors::weapon_routines;
pub use kuluu_render_core::camera_preferences;
pub use kuluu_render_core::chat_mask;
pub use kuluu_render_core::client_settings;
pub use kuluu_render_core::config_values;
pub use kuluu_render_core::coords;
pub use kuluu_render_core::cutscene_mode;
pub use kuluu_render_core::damage_display;
pub use kuluu_render_core::dat_root;
pub use kuluu_render_core::debug_panels;
pub use kuluu_render_core::drawn_view;
pub use kuluu_render_core::effect_filter;
pub use kuluu_render_core::element_sort;
pub use kuluu_render_core::entity_table;
pub use kuluu_render_core::env_flags;
pub use kuluu_render_core::equip_slot;
pub use kuluu_render_core::frame_clock;
pub use kuluu_render_core::graphics_settings;
pub use kuluu_render_core::hud_settings;
pub use kuluu_render_core::input_feedback_settings;
pub use kuluu_render_core::launcher_filter;
pub use kuluu_render_core::lcg;
pub use kuluu_render_core::lock_on;
pub use kuluu_render_core::logout_flow;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_core::map_state;
pub use kuluu_render_core::mog_view_state;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_core::motion_clock;
pub use kuluu_render_core::movement_lock;
pub use kuluu_render_core::name_claim;
pub use kuluu_render_core::nameplate_locator;
pub use kuluu_render_core::nameplate_overlay;
pub use kuluu_render_core::perf_probe;
pub use kuluu_render_core::phase_steps;
pub use kuluu_render_core::pointer_state;
pub use kuluu_render_core::processed_frame_order;
pub use kuluu_render_core::rest_stance;
pub use kuluu_render_core::schedule_sets;
pub use kuluu_render_core::snapshot;
pub use kuluu_render_core::source;
pub use kuluu_render_core::source_receipts;
pub use kuluu_render_core::spell_catalog;
pub use kuluu_render_core::target_state;
pub use kuluu_render_core::term_filter;
pub use kuluu_render_core::vana_time;
pub use kuluu_render_core::view_camera;
pub use kuluu_render_core::zone_arrival;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::cutscene_camera;
pub use kuluu_render_effects::cutscene_control;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::cutscene_self_placement;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::ffxi_particle_material;
pub use kuluu_render_effects::footmark;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::particle_sim;
pub use kuluu_render_effects::scheduler_runtime;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::water_ripple;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::weapon_effect;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::weather_particles;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::zone_clouds;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_effects::zone_particles;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::dat_d3m;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::dat_mmb;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::dat_mzb;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::distortion_pass;
pub use kuluu_render_gfx::distortion_ring;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::ffxi_zone_material;
pub use kuluu_render_gfx::gpu_assets;
pub use kuluu_render_gfx::graphics;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::light_clustering;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::mesh_link;
pub use kuluu_render_gfx::moon_material;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::outline_pass;
pub use kuluu_render_gfx::scene_gamma;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::skeleton_instance;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::skinned_ffxi_material;
pub use kuluu_render_gfx::skybox;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::sub_area_activation;
pub use kuluu_render_gfx::sun_moon;
pub use kuluu_render_gfx::weather;
pub use kuluu_render_gfx::weather_fx;
pub use kuluu_render_gfx::weather_transition;
pub use kuluu_render_gfx::zone_dat;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::zone_lifts;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::zone_lod_readout;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::zone_point_lights;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::zone_spawn_tags;
pub use kuluu_render_gfx::zone_texture;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_gfx::zone_vegetation_sway;
pub use kuluu_render_ui::config_ids;
pub use kuluu_render_ui::entity_typography;
pub use kuluu_render_ui::hud_hide;
pub use kuluu_render_ui::input_mode;
pub use kuluu_render_ui::keybinds;
pub use kuluu_render_ui::list_cursor;
pub use kuluu_render_ui::menu_nav;
pub use kuluu_render_ui::nameplate_color;
pub use kuluu_render_ui::nameplate_marker;
pub use kuluu_render_ui::original_numeric_art;
pub use kuluu_render_ui::search_nav;
pub use kuluu_render_ui::ui_element_atlas;
pub use kuluu_render_ui::ui_font;
pub use kuluu_render_ui::ui_layout;
pub use kuluu_render_ui::ui_style;
pub use kuluu_render_windows::debug_chat;
pub use kuluu_render_windows::hud;
pub use kuluu_render_windows::journal_metadata;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_windows::minimap;
pub use kuluu_render_world::cursor;
pub use kuluu_render_world::cutscene;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::elevators;
pub use kuluu_render_world::event_target;
pub use kuluu_render_world::first_person_aim;
pub use kuluu_render_world::fishing_spot;
pub use kuluu_render_world::game_pointer;
pub use kuluu_render_world::lens_flare;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::local_mount_view_visibility;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::minimap_bake;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::mog_gardening_view;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::mog_house_exit_hold;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::mog_layout;
pub use kuluu_render_world::mog_layout_view;
pub use kuluu_render_world::mouse;
pub use kuluu_render_world::nameplate;
pub use kuluu_render_world::nameplate_billboard;
pub use kuluu_render_world::nameplate_final_pass;
pub use kuluu_render_world::nameplate_icons;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::objective_fence;
pub use kuluu_render_world::picking;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::rumble;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::scene_map_camera;
pub use kuluu_render_world::screen_add_view;
pub use kuluu_render_world::shot_dissolve;
pub use kuluu_render_world::sub_target;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::system_sound;
pub use kuluu_render_world::target_cursor;
pub use kuluu_render_world::target_ring;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::target_strobe;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::zone_doors;
pub use kuluu_render_world::zone_line_hold;
pub use kuluu_render_world::zone_lines;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::zone_sfx;

pub use camera::{
    camera_transition_system, chase_camera_system, configure_gizmo_render_layer,
    first_person_eye_y, firstperson_camera_system, heading_for_yaw, nameplate_anchor,
    self_visibility_for_camera_mode_system, spawn_camera, third_person_anchor_y,
    toggle_camera_mode, yaw_for_heading, yaw_for_server_heading, CameraMode, CameraTransition,
    ChaseCamera, OperatorCamera, ViewFov, WheelZoom, ZoomArm, WORLD_GIZMO_LAYER,
};
pub use camera_preferences::CameraPreferences;
pub use client_settings::{SettingField, SettingsEdit, SettingsReader, SettingsWriter};
pub use components::{
    CurrRenderPos, EntityModel, HpIndicator, InGameEntity, IsSelf, LookComp, Nameplate,
    PrevRenderPos, WorldEntity,
};
pub use cursor::{system_cursor_icon, CursorPlugin, CursorRequests, CursorStyle};
pub use cutscene::{CutsceneMode, CutscenePlugins, ScreenFade};
#[cfg(not(target_arch = "wasm32"))]
pub use cutscene_camera::{advance_cutscene_camera_task, CutsceneCameraTasks};
pub use entity_table::{EntityRecord, EntityTable};
pub use graphics::enhanced::{
    EnhancedGraphicsOwners, EnhancedGraphicsPlugins, EnhancedLever, GraphicsLevers,
};
pub use graphics_settings::{
    config_fields, dlss_config_fields, graphics_fields, AaMode, CharacterRenderPath, DlssQuality,
    DynamicLights, FidelityMode, GraphicsField, GraphicsSettings, ParityValue, QualityPreset,
    TextureFiltering, ZoneLineDisplay,
};
pub use hud::{add_hud_spawners, HudPlugin, HudPlugins};
pub use hud_settings::{ChatLayout, HudField, HudSettings, MinimapRadar};
pub use input_feedback_settings::{FeedbackField, InputFeedbackSettings};
pub use input_mode::{
    ChatBuffer, ChatHistory, DialogCursor, InputMode, MenuKind, MenuLevel, MenuStack,
    PassiveCursorFocus, PassiveCursorState, CHAT_HISTORY_MAX, DIALOG_MAX_CHOICE,
};
pub use keybinds::{
    Action, AssignList, AssignRow, Bindings, KeyAssignments, KeyBind, Modifiers, PadAction,
    PadBindings, Preset,
};
pub use lock_on::{suppresses_retarget, LockOn, ToggleResult as LockOnToggle};
pub use mouse::{CursorLockRequest, MousePlugin, MousePointer};
pub use picking::{
    click_to_target_system, resolve_click_target, ClickResolution, HoveredEntity, PickingPlugin,
    WorldPickingEnabled,
};
pub use scene::{
    entity_visual_height, ffxi_to_bevy, process_entity_look_changes, setup_world,
    sync_aggro_system, sync_entities_system, sync_entity_looks_system, Aggroing, BakedActor,
    EntityMaterials, EntityMesh, LastTalkTarget, Target, TrackedEntities,
};
pub use schedule_sets::ActorPresentationSet;
pub use snapshot::{
    apply_delta, drain_toast_events, ingest_system, EventLog, SceneState, ToastEvent,
    CHAT_HISTORY_CAP,
};
pub use source::SceneSource;
pub use zone_lines::{
    setup_zone_line_assets, sync_zone_lines_system, ZoneLineAssets, ZoneLineDescriptor,
    ZoneLineMarker, ZoneLineResolver, ZoneLineState,
};

use std::marker::PhantomData;

use bevy::prelude::*;

/// Default viewer composition with selectable view and lighting features.
/// The default includes every graphics enhancement plugin; [`Self::reference`]
/// omits them. Position-derived sub-area selection is an optional port addition
/// and stays omitted unless selected with `with_position_derived_sub_area_fallback`.
/// Entity names draw oblique; `set` the
/// [`entity_typography::EntityTypographyPlugin`] member to change the face, or
/// disable it to keep the body face.
pub struct ViewerPlugins<S> {
    _marker: PhantomData<fn() -> S>,
    enhanced_graphics: bool,
    #[cfg(not(target_arch = "wasm32"))]
    position_derived_sub_areas: bool,
    #[cfg(not(target_arch = "wasm32"))]
    byte_space_particles: bool,
    #[cfg(not(target_arch = "wasm32"))]
    motion_producer: actor_pose::MotionProducer,
}

impl<S> Default for ViewerPlugins<S> {
    fn default() -> Self {
        Self {
            _marker: PhantomData,
            enhanced_graphics: true,
            #[cfg(not(target_arch = "wasm32"))]
            position_derived_sub_areas: false,
            #[cfg(not(target_arch = "wasm32"))]
            byte_space_particles: true,
            #[cfg(not(target_arch = "wasm32"))]
            motion_producer: actor_pose::MotionProducer::Native,
        }
    }
}

impl<S> ViewerPlugins<S> {
    /// The Reference graphics composition: no member of
    /// [`graphics::enhanced::EnhancedGraphicsPlugins`], no lamp flicker, no point
    /// shadows and no arrival dissolve. Every enhancement lever then acts at its
    /// reference value. Its menu row reads N/A, or skips the enhanced value on the
    /// shared Dynamic Lights row. The baseline arrival fade stays.
    pub fn reference() -> Self {
        Self {
            enhanced_graphics: false,
            ..Self::default()
        }
    }

    /// Selects Kuluu's position-derived sub-area port addition.
    ///
    /// The feature only acts when the server reports boundary zero and the
    /// player is inside a loadable sub-area shell. It is omitted by default
    /// because the reference has no counterpart for this behavior.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_position_derived_sub_area_fallback(mut self) -> Self {
        self.position_derived_sub_areas = true;
        self
    }

    /// Omits [`byte_space_particles::ByteSpaceParticlePlugin`], so source-alpha particle
    /// elements and fading actors blend in the linear HDR target instead of on stored bytes.
    /// Both default compositions include the plugin because the reference blends stored bytes.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_linear_particle_blending(mut self) -> Self {
        self.byte_space_particles = false;
        self
    }

    /// Selects the actor motion producer of the contained [`ViewerCorePlugin`].
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_motion_producer(mut self, producer: actor_pose::MotionProducer) -> Self {
        self.motion_producer = producer;
        self
    }
}

/// The camera and the presentation attached to world actors, each placed in
/// the ordered [`ActorPresentationSet`] stages. Disable a member to omit or
/// replace it. The target cursor is the reference's arrow; the target ring
/// is a native addition the reference does not draw.
pub struct WorldPresentationPlugins;

impl PluginGroup for WorldPresentationPlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        let group = bevy::app::PluginGroupBuilder::start::<Self>()
            .add(camera::CameraViewPlugin)
            .add(camera::CameraPresentationPlugin)
            .add(camera::ReferenceProjectionAspectPlugin)
            .add(near_camera_fade::NearCameraFadePlugin)
            .add_group(NameplatePlugins)
            .add(target_cursor::TargetCursorPlugin)
            .add(target_ring::TargetRingPlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group.add(area_effect_indicator::AreaEffectIndicatorPlugin);
        group
    }
}

/// Self-contained viewer features that read shared scene state and that no
/// other system needs: the gameplay gamma pass, lens flare, the scheduler
/// afterimage, and on native also the objective fence, camera rumble, the DAT celestial particles,
/// weather particles, zone clouds and retail character ground shadows. Disable
/// a member to omit it; the zone particle, zone sound and debug chat owners
/// stay in [`ViewerCorePlugin`] because the native teardown resets their state.
pub struct ViewerFeaturePlugins;

impl PluginGroup for ViewerFeaturePlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        let group = bevy::app::PluginGroupBuilder::start::<Self>()
            .add(scene_gamma::SceneGammaPlugin)
            .add(lens_flare::LensFlarePlugin)
            .add(afterimage::AfterimagePlugin)
            .add(fishing_spot::FishingEligibilityPlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group
            .add(objective_fence::ObjectiveFencePlugin)
            .add(rumble::RumblePlugin)
            .add(camera_shake::CameraShakePlugin)
            .add(celestial_particles::CelestialParticlesPlugin)
            .add(weather_particles::WeatherParticlesPlugin)
            .add(zone_clouds::ZoneCloudsPlugin)
            .add(zone_vegetation_sway::ZoneVegetationSwayPlugin)
            .add(character_shadow::CharacterShadowPlugin);
        group
    }
}

/// The overhead nameplate presentation: billboard placement, job and status
/// icons, and the final render pass that draws the plates. The name colour
/// table and the per-actor label data stay in [`ViewerCorePlugin`], because
/// the target panel and party frames read them too.
pub struct NameplatePlugins;

impl PluginGroup for NameplatePlugins {
    fn build(self) -> bevy::app::PluginGroupBuilder {
        bevy::app::PluginGroupBuilder::start::<Self>()
            .add(nameplate_billboard::NameplateBillboardPlugin)
            .add(nameplate_icons::NameplateIconsPlugin)
            .add(nameplate_final_pass::NameplateFinalPassPlugin)
    }
}

impl<S: SceneSource + Resource + Component<Mutability = bevy::ecs::component::Mutable>> PluginGroup
    for ViewerPlugins<S>
{
    fn build(self) -> bevy::app::PluginGroupBuilder {
        let core = ViewerCorePlugin::<S>::default();
        #[cfg(not(target_arch = "wasm32"))]
        let core = core.with_motion_producer(self.motion_producer);
        let group = bevy::app::PluginGroupBuilder::start::<Self>()
            .add(core)
            .add(entity_typography::EntityTypographyPlugin::default())
            .add(ui_font::GameTextFoldPlugin)
            .add(scheduler_runtime::BaselineRoutineClockPlugin)
            .add_group(WorldPresentationPlugins)
            .add_group(ViewerFeaturePlugins)
            .add_group(graphics::enhanced::EnhancedGraphicsPlugins);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group
            .add_group(viewer_map_plugins())
            .add_group(system_sound::AudioPlugins)
            .add(local_mount_view_visibility::LocalMountViewVisibilityPlugin)
            .add(actor_draw_budget::ActorDrawBudgetPlugin)
            .add(mount_departure::BaselineMountDeparturePlugin)
            .add(fishing_rod::FishingActorPresentationPlugin)
            .add(chair_seat::ChairSeatPlugin)
            .add(jump::JumpPlugin)
            .add(weapon_effect::WeaponEffectPlugin)
            .add(ffxi_actor_render::equipment_idle::EquipmentIdlePlugin)
            .add(water_ripple::WaterRipplePlugin)
            .add(footmark::FootmarkPlugin)
            .add(target_strobe::TargetHighlightPlugin)
            .add(target_strobe::SubTargetPulsePlugin)
            .add_group(zone_point_lights::ZoneLightingPlugins)
            .add_group(actor_arrival::ActorArrivalPlugins)
            .add(outline_pass::OutlinePassPlugin)
            .add(actor_outline::ActorOutlinePlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = if self.position_derived_sub_areas {
            group.add(sub_area_activation::PositionDerivedSubAreaPlugin)
        } else {
            group
        };
        #[cfg(not(target_arch = "wasm32"))]
        let group = if self.byte_space_particles {
            group.add(byte_space_particles::ByteSpaceParticlePlugin)
        } else {
            group
        };
        if self.enhanced_graphics {
            group
        } else {
            omit_graphics_enhancements(group)
        }
    }
}

/// `minimap::MapPlugins` with the world-layer top-down bake and floor map number
/// writer, which the map group cannot name from its layer. The bake keeps its
/// place right after `MapDataPlugin`.
#[cfg(not(target_arch = "wasm32"))]
fn viewer_map_plugins() -> bevy::app::PluginGroupBuilder {
    minimap::MapPlugins
        .build()
        .add_after::<minimap::MapDataPlugin>(minimap_bake::TopdownBackendPlugin)
        .add_after::<minimap_bake::TopdownBackendPlugin>(minimap_bake::SelfFloorMapPlugin)
}

/// Disables every graphics enhancement plugin in a viewer composition.
fn omit_graphics_enhancements(
    group: bevy::app::PluginGroupBuilder,
) -> bevy::app::PluginGroupBuilder {
    use graphics::enhanced::*;
    let group = group
        .disable::<EnhancedAntiAliasingPlugin>()
        .disable::<EnhancedNeuralUpliftPlugin>()
        .disable::<EnhancedBloomPlugin>()
        .disable::<EnhancedVolumetricFogPlugin>()
        .disable::<EnhancedDepthOfFieldPlugin>()
        .disable::<EnhancedCharacterShadowCastPlugin>()
        .disable::<EnhancedZoneShadowCastPlugin>()
        .disable::<EnhancedCharacterShadingPlugin>()
        .disable::<EnhancedTextureFilteringPlugin>()
        .disable::<EnhancedCharacterRenderPathPlugin>();
    #[cfg(not(target_arch = "wasm32"))]
    let group = group
        .disable::<zone_point_lights::EnhancedLampFlickerPlugin>()
        .disable::<zone_point_lights::EnhancedPointShadowsPlugin>()
        .disable::<actor_arrival::EnhancedActorArrivalPlugin>();
    group
}

/// Shared viewer services. Use `ViewerPlugins` for the default lighting composition.
pub struct ViewerCorePlugin<S> {
    _marker: PhantomData<fn() -> S>,
    #[cfg(not(target_arch = "wasm32"))]
    pose_policy: ffxi_actor::skeleton_instance::PosePolicy,
    #[cfg(not(target_arch = "wasm32"))]
    role_admission: ffxi_actor::animation::AnimationRoleAdmission,
    #[cfg(not(target_arch = "wasm32"))]
    motion_clock: Option<(ffxi_actor::motion_clock::CappedClockSettings, u32)>,
    #[cfg(not(target_arch = "wasm32"))]
    motion_producer: actor_pose::MotionProducer,
}

impl<S> Default for ViewerCorePlugin<S> {
    fn default() -> Self {
        Self {
            _marker: PhantomData,
            #[cfg(not(target_arch = "wasm32"))]
            pose_policy: ffxi_actor::skeleton_instance::PosePolicy::ACTOR_BASELINE,
            #[cfg(not(target_arch = "wasm32"))]
            role_admission: ffxi_actor::animation::AnimationRoleAdmission::ObservedSeven,
            #[cfg(not(target_arch = "wasm32"))]
            motion_clock: None,
            #[cfg(not(target_arch = "wasm32"))]
            motion_producer: actor_pose::MotionProducer::Native,
        }
    }
}

impl<S> ViewerCorePlugin<S> {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_capped_motion_clock(
        mut self,
        settings: ffxi_actor::motion_clock::CappedClockSettings,
        initial_timestamp: u32,
    ) -> Self {
        self.motion_clock = Some((settings, initial_timestamp));
        self
    }

    /// Selects motion-role admission before actors begin execution; existing actors cannot switch profiles.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_role_admission(
        mut self,
        admission: ffxi_actor::animation::AnimationRoleAdmission,
    ) -> Self {
        self.role_admission = admission;
        self
    }

    /// Baseline selection also publishes the capped clock from the platform millisecond counter,
    /// using the settings from `with_capped_motion_clock` when given and starting at timestamp zero.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_motion_producer(mut self, producer: actor_pose::MotionProducer) -> Self {
        self.motion_producer = producer;
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_pose_policy(mut self, policy: ffxi_actor::skeleton_instance::PosePolicy) -> Self {
        self.pose_policy = policy;
        self
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl<S> ViewerCorePlugin<S> {
    fn actor_pose_plugins(&self) -> bevy::app::PluginGroupBuilder {
        let baseline = self.motion_producer == actor_pose::MotionProducer::Baseline;
        let clock = if baseline {
            Some((
                self.motion_clock.map(|value| value.0).unwrap_or_default(),
                0,
            ))
        } else {
            self.motion_clock
        };
        let group = actor_pose::ActorPosePlugins
            .build()
            .set(actor_pose::ActorPosePlugin {
                policy: self.pose_policy,
                role_admission: self.role_admission,
                producer: self.motion_producer,
            })
            .set(actor_motion::ActorMotionClockPlugin {
                capped: clock.map(|value| value.0),
                initial_timestamp: clock.map_or(0, |value| value.1),
            });
        if baseline {
            group.enable::<actor_motion::PlatformMotionClockPlugin>()
        } else {
            group
        }
    }
}

fn tolerate_command_entity_despawn(
    error: bevy::ecs::error::BevyError,
    ctx: bevy::ecs::error::ErrorContext,
) {
    use bevy::ecs::error::ErrorContext;
    use bevy::ecs::world::error::EntityMutableFetchError;

    let is_despawn_race = error
        .downcast_ref::<EntityMutableFetchError>()
        .is_some_and(|e| matches!(e, EntityMutableFetchError::NotSpawned(_)))
        || error
            .downcast_ref::<bevy::ecs::entity::EntityNotSpawnedError>()
            .is_some();

    if is_despawn_race && matches!(ctx, ErrorContext::Command { .. }) {
        warn!("command skipped: target entity despawned before flush ({error})");
        return;
    }

    bevy::ecs::error::panic(error, ctx);
}

/// Registers remote rider transform writers and the mount pin that copies them.
///
/// Prediction moves each remote entity along its tween. On native targets,
/// grounding then replaces Y with the collision height. LSB's POS Y is a Detour
/// waypoint height (pathfind.cpp `CPathFind::StepTo`), not the render surface.
/// Both run in [`combat_stance::RemoteTransformSet`], after snapshot sync and
/// before motion tracking reads the result.
///
/// The mount pin runs after every rider transform writer: that set for remote
/// riders and the yaw smoother for self. The native floor snap runs after the
/// pin, so it sees rider and mount already agreeing.
fn add_rider_transform_systems(app: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    app.add_systems(
        Update,
        (
            combat_stance::predict_entities_system,
            combat_stance::ground_remote_movers_system,
        )
            .chain()
            .in_set(combat_stance::RemoteTransformSet)
            .after(sync_entities_system)
            .before(combat_stance::track_entity_motion_system),
    );
    #[cfg(target_arch = "wasm32")]
    app.add_systems(
        Update,
        combat_stance::predict_entities_system
            .in_set(combat_stance::RemoteTransformSet)
            .after(sync_entities_system),
    );
    app.add_systems(
        Update,
        scene::pin_mount_actors_system
            .after(combat_stance::RemoteTransformSet)
            .after(scene::self_visual_yaw_system),
    );
}

impl<S: SceneSource + Resource + Component<Mutability = bevy::ecs::component::Mutable>> Plugin
    for ViewerCorePlugin<S>
{
    fn build(&self, app: &mut App) {
        app.set_error_handler(tolerate_command_entity_despawn);

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(self.actor_pose_plugins());

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins((
            dat_mmb::DatOverlayPlugin,
            ffxi_actor_render::ActorLoadPlugin,
            corpse_fade::BaselineCorpseFadePlugin,
            model_slot_visibility::ModelSlotVisibilityPlugin,
            teleport_body::BaselineTeleportBodyPlugin,
            transport::TransportPlugin,
            static_look_model::StaticLookModelPlugin,
            combat_popup::CombatPresentationPlugins,
            mog_house::MogHousePlugins,
            kuluu_render_actors::self_battle_status::SelfBattleStatusPlugin,
        ));

        // Menus, Config pages and the audio store read the mute and volume
        // settings whether or not the audio plugins are composed.
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<audio::AudioMuteState>();

        app.add_plugins((weather::WeatherPlugin, sun_moon::SceneLightPlugin));

        app.add_plugins(ui_element_atlas::UiElementAtlasPlugin);

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(graphics::render_scale::RenderScalePlugin);

        app.add_plugins((
            scheduler_runtime::SchedulerRuntimePlugin,
            kuluu_render_actors::item_use_presentation::ItemUsePresentationPlugin,
            scheduler_runtime::ServerActorRoutinePlugin,
            scheduler_runtime::SynthesisEffectPlugin,
            scheduler_runtime::NpcTurnRoutinePlugin,
            scheduler_runtime::ZoneAmbientRoutinePlugin,
            scheduler_runtime::GeoIndiAuraPlugin,
        ));

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(skybox::SkyboxPlugin);
        app.add_plugins(moon_material::MoonMaterialPlugin);

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(skinned_ffxi_material::FfxiMaterialPlugin);

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(ffxi_zone_material::FfxiZoneMaterialPlugin);

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(ffxi_particle_material::FfxiParticleMaterialPlugin);

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(distortion_pass::DistortionPassPlugin);

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(zone_particles::ZoneParticlesPlugin);

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins((
            zone_doors::ZoneDoorsPlugin,
            elevators::ElevatorsPlugin,
            mog_house_exit_hold::MogHouseExitHoldPlugin,
        ));

        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(zone_sfx::ZoneSfxPlugin);

        // The DAT celestial set is native-only, so wasm keeps the hand-authored discs.
        #[cfg(target_arch = "wasm32")]
        app.add_plugins(sun_moon::ProceduralCelestialDiscsPlugin);

        app.add_plugins(cutscene::CutscenePlugins);

        app.add_plugins(debug_chat::DebugChatPlugin);
        app.init_resource::<SceneState>()
            // Read by sun_moon_system on every platform; only celestial_particles (native)
            // ever sets it true.
            .init_resource::<sun_moon::DatCelestials>()
            .init_resource::<EventLog>()
            .init_resource::<TrackedEntities>()
            .init_resource::<EntityTable>()
            .init_resource::<Target>()
            .init_resource::<InputMode>()
            .init_resource::<ChatHistory>()
            .init_resource::<Bindings>()
            .init_resource::<CameraMode>()
            .add_plugins((
                lock_on::LockOnPlugin,
                event_target::EventTargetPlugin,
                zone_line_hold::ZoneLineHoldPlugin,
            ))
            .init_resource::<ZoneLineState>()
            .add_plugins(client_settings::ClientSettingsPlugin)
            .init_resource::<graphics::settings::FullscreenOverride>()
            .init_resource::<graphics::settings::MsaaCaps>()
            .add_systems(PreStartup, graphics::settings::init_msaa_caps_system)
            .init_resource::<atmosphere::ZoneAtmosphereProvider>()
            .init_resource::<atmosphere::LastAtmosphereZone>()
            .init_resource::<sun_moon::VanaSky>()
            .init_resource::<weather::ZoneDirectionalLighting>()
            .init_resource::<vana_time::VanaClock>()
            .init_resource::<weather_fx::ActiveWeatherModifier>()
            .init_resource::<weather_fx::LightningState>()
            .init_resource::<weather_fx::CurrentWeather>()
            .init_resource::<fishing_spot::FishingSpot>()
            .init_resource::<scene::SelfAppearance>()
            .init_resource::<nameplate_billboard::BillboardFont>()
            .init_resource::<nameplate_billboard::NameplateLettering>()
            .init_resource::<nameplate_billboard::OverheadNames>()
            .init_resource::<nameplate_billboard::NameplateBillboardDebug>()
            .init_resource::<ui_font::UiFont>()
            .add_plugins(nameplate_color::NameColorPlugin)
            .add_plugins(PickingPlugin)
            .add_plugins((CursorPlugin, game_pointer::GamePointerSpritePlugin))
            .add_message::<ToastEvent>()
            .add_systems(Startup, ui_font::load_ui_font)
            .add_systems(
                Update,
                (
                    ui_font::apply_ui_font,
                    ui_font::reapply_ui_font_on_profile_change.after(ui_font::apply_ui_font),
                ),
            )
            .add_systems(PreUpdate, ingest_system::<S>.run_if(resource_exists::<S>))
            .add_systems(PostUpdate, drain_toast_events)
            .add_systems(
                PreUpdate,
                vana_time::ingest_vana_time.after(ingest_system::<S>),
            )
            .add_systems(
                Update,
                (
                    (
                        (
                            (
                                sync_entities_system,
                                kuluu_render_actors::riding_camera::sync_riding_camera_span,
                            )
                                .chain(),
                            scene::apply_invis_flag_system,
                            sync_entity_looks_system,
                            scene::ensure_self_lookcomp_system,
                            scene::ensure_self_render_pos_system,
                            process_entity_look_changes,
                            camera_transition_system,
                            sync_aggro_system,
                            nameplate::update_nameplates_system,
                            sync_zone_lines_system,
                            atmosphere::apply_zone_atmosphere_system,
                        )
                            .chain(),
                        (
                            weather_fx::sync_current_weather_from_snapshot,
                            weather_fx::update_weather_modifier_system,
                            weather_fx::apply_weather_to_ambient_and_fog_system,
                            atmosphere::suppress_distance_fog_when_overridden,
                            weather_fx::apply_weather_to_sun_system,
                        ),
                    )
                        .chain()
                        .run_if(resource_exists::<EntityMesh>),
                    // The launcher views zone geometry before the session creates actor meshes.
                    sun_moon::sun_moon_system
                        .after(ActorPresentationSet::Camera)
                        .after(atmosphere::apply_zone_atmosphere_system)
                        .before(weather_fx::apply_weather_to_sun_system)
                        .run_if(any_with_component::<weather::ZoneViewCamera>),
                ),
            )
            .add_systems(
                bevy::prelude::RunFixedMainLoop,
                scene::interpolate_self_transform_system
                    .in_set(bevy::prelude::RunFixedMainLoopSystems::AfterFixedMainLoop),
            );

        // Native only: mount dispatch feeds the dat_mmb mesh loader, which the
        // wasm build does not carry. Slotted where it sat in the chained tuple:
        // after look changes it consumes, before the cameras.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            look_resolver::dispatch_mount_models
                .after(process_entity_look_changes)
                .before(camera_transition_system)
                .run_if(resource_exists::<EntityMesh>),
        );

        app.configure_sets(
            Update,
            weather::WeatherSampleSet
                .before(sun_moon::sun_moon_system)
                .after(weather_fx::sync_current_weather_from_snapshot),
        );

        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            (
                ffxi_actor_render::update_ffxi_render_actor_lighting
                    .after(sun_moon::sun_moon_system),
                ffxi_actor_render::track_joint_nameplate_offsets
                    .in_set(ActorPresentationSet::Attachments)
                    .before(nameplate_billboard::update_nameplate_billboards_system),
            ),
        );

        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(Update, ffxi_actor_render::apply_character_shadow_cast);

        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            PostUpdate,
            ffxi_actor_render::update_actor_mesh_aabbs
                .in_set(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
        );

        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            ffxi_actor_render::update_ffxi_actor_point_lights
                .after(ffxi_actor_render::update_ffxi_render_actor_lighting)
                .after(zone_point_lights::build_active_scene_lights),
        );

        app.init_resource::<combat_stance::EntityMotion>();
        app.configure_sets(
            Update,
            (
                (
                    ActorPresentationSet::Camera,
                    ActorPresentationSet::Attachments,
                )
                    .chain(),
                schedule_sets::ChatFeedSet::Source.before(schedule_sets::ChatFeedSet::Sink),
            ),
        );

        app.init_resource::<combat_stance::EntityPrediction>();
        app.insert_resource(combat_stance::MotionProbe::init());
        app.init_resource::<combat_stance::RestStance>();
        app.init_resource::<combat_stance::AnimationBlends>();
        app.init_resource::<combat_stance::WalkMode>();
        app.add_plugins(combat_stance::SelfMotionStatePlugin);
        app.init_resource::<camera::CameraTransition>();

        app.add_plugins(scene::SelfFacingPlugin);
        add_rider_transform_systems(app);
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            (
                combat_stance::track_entity_motion_system,
                ffxi_actor_render::feed_event_mouth,
            )
                .before(ffxi_actor_render::tick_live_ffxi_actors),
        );

        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            ffxi_actor_render::tick_live_ffxi_actors
                .in_set(actor_motion::ActorMotionSystems::Pose)
                .after(scene::apply_invis_flag_system),
        );

        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            combat_stance::reconcile_self_rest_stance_system
                .before(ffxi_actor_render::tick_live_ffxi_actors),
        );

        // Process-wide: one lazily-loaded copy of the zone-invariant spell DAT
        // (ROM/118/114.DAT), shared by dispatch_action_overlay and
        // scheduler_runtime::dispatch_cast_routine_started; no session drain.
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<ffxi_actor_render::SpellSuffixCache>();

        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            ffxi_actor_render::dispatch_action_overlay
                .before(ffxi_actor_render::tick_live_ffxi_actors),
        );

        app.add_systems(
            Update,
            (
                scene::apply_server_retarget_system,
                scene::auto_clear_target_system,
            )
                .chain()
                .before(sync_entities_system),
        );

        app.add_systems(
            Update,
            (
                graphics::settings::apply_shadow_map_size_system,
                graphics::settings::apply_cascade_config_system,
                graphics::settings::apply_projection_system,
                graphics::settings::apply_vsync_system,
                graphics::settings::apply_fullscreen_system,
                graphics::settings::apply_anti_aliasing_system,
                graphics::settings::apply_tonemapping_system,
            )
                .chain()
                .run_if(resource_changed::<GraphicsSettings>),
        );

        app.add_systems(Update, graphics::settings::apply_ui_scale_system);

        // Runs every frame (not gated on settings changes) so the DepthPrepass
        // self-heals across the AA camera despawn/respawn.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            graphics::settings::apply_camera_prepass_system
                .after(graphics::settings::apply_anti_aliasing_system),
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::mog_house;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::static_look_model;
#[cfg(not(target_arch = "wasm32"))]
pub use kuluu_render_world::transport;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod rider_transform_tests {
    use super::*;
    use crate::combat_stance::{EntityPrediction, MotionProbe};
    use crate::dat_mzb::MzbCollisionGeometry;
    use crate::scene::{mount_actor_id, TrackedEntities};
    use bevy::ecs::schedule::{LogLevel, ScheduleBuildSettings};
    use kuluu_snapshot::EntityKind;

    const RIDER_ID: u32 = 0x0100_0042;
    const COLLISION_HEIGHT: f32 = 2.0;
    const WIRE_HEIGHT: f32 = 1.5;

    fn world_entity(app: &mut App, id: u32) -> Entity {
        let entity = app
            .world_mut()
            .spawn((
                WorldEntity {
                    id,
                    act_index: 1,
                    kind: EntityKind::Pc,
                },
                Transform::default(),
            ))
            .id();
        app.world_mut()
            .resource_mut::<TrackedEntities>()
            .by_id
            .insert(id, entity);
        entity
    }

    /// A remote rider whose wire height differs from the collision floor must
    /// share one transform with its mount after every update. Ambiguity
    /// detection rejects any remaining unordered rider transform writer.
    #[test]
    fn remote_mount_matches_grounded_rider_every_frame() {
        let mut app = App::new();
        app.edit_schedule(Update, |schedule| {
            schedule.set_build_settings(ScheduleBuildSettings {
                ambiguity_detection: LogLevel::Error,
                ..default()
            });
        });
        app.init_resource::<Time>()
            .init_resource::<EntityPrediction>()
            .init_resource::<crate::scheduler_runtime::CutsceneActorState>()
            .init_resource::<TrackedEntities>()
            .insert_resource(MotionProbe::init())
            .insert_resource(MzbCollisionGeometry::from_block(
                crate::dat_mzb::ground_tests::slab_block(&[(COLLISION_HEIGHT, Vec3::Y)]),
            ));
        add_rider_transform_systems(&mut app);

        let rider = world_entity(&mut app, RIDER_ID);
        let mount = world_entity(&mut app, mount_actor_id(RIDER_ID));
        app.world_mut().resource_mut::<EntityPrediction>().observe(
            RIDER_ID,
            Vec3::new(0.0, WIRE_HEIGHT, 0.0),
            0,
            40,
            40,
        );

        for frame in 0..40 {
            if frame == 10 {
                app.world_mut().resource_mut::<EntityPrediction>().observe(
                    RIDER_ID,
                    Vec3::new(1.5, WIRE_HEIGHT, 0.5),
                    64,
                    40,
                    40,
                );
            }
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
            app.update();
            let rider_tf = *app.world().get::<Transform>(rider).unwrap();
            let mount_tf = *app.world().get::<Transform>(mount).unwrap();
            assert!(
                (rider_tf.translation.y - COLLISION_HEIGHT).abs() < 1e-4,
                "frame {frame}: rider stands on the collision floor, not the wire height"
            );
            assert_eq!(
                rider_tf, mount_tf,
                "frame {frame}: the mount copies the grounded rider transform"
            );
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod position_derived_sub_area_composition_tests {
    use super::*;
    use crate::sub_area_activation::PositionDerivedSubAreaPlugin;

    #[derive(Resource)]
    struct EmptySource;

    impl SceneSource for EmptySource {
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

    #[test]
    fn position_derived_sub_areas_are_explicitly_selected() {
        assert!(!ViewerPlugins::<EmptySource>::default()
            .build()
            .contains::<PositionDerivedSubAreaPlugin>());
        assert!(!ViewerPlugins::<EmptySource>::reference()
            .build()
            .contains::<PositionDerivedSubAreaPlugin>());
        assert!(ViewerPlugins::<EmptySource>::default()
            .with_position_derived_sub_area_fallback()
            .build()
            .contains::<PositionDerivedSubAreaPlugin>());
    }

    #[test]
    fn byte_space_particles_are_in_both_compositions_until_omitted() {
        use crate::byte_space_particles::ByteSpaceParticlePlugin;
        assert!(ViewerPlugins::<EmptySource>::default()
            .build()
            .contains::<ByteSpaceParticlePlugin>());
        assert!(ViewerPlugins::<EmptySource>::reference()
            .build()
            .contains::<ByteSpaceParticlePlugin>());
        assert!(!ViewerPlugins::<EmptySource>::default()
            .with_linear_particle_blending()
            .build()
            .contains::<ByteSpaceParticlePlugin>());
    }

    #[test]
    fn the_near_camera_fade_is_omitted_without_other_render_changes() {
        use crate::byte_space_particles::ByteSpaceParticlePlugin;
        use crate::near_camera_fade::NearCameraFadePlugin;
        let baseline = ViewerPlugins::<EmptySource>::reference().build();
        assert!(baseline.enabled::<NearCameraFadePlugin>());
        let omitted = baseline.disable::<NearCameraFadePlugin>();
        assert!(!omitted.enabled::<NearCameraFadePlugin>());
        assert!(omitted.enabled::<ByteSpaceParticlePlugin>());
        assert!(omitted.enabled::<crate::actor_arrival::BaselineActorFadePlugin>());
    }
}

#[cfg(any(test, feature = "test-support"))]
pub use kuluu_render_core::test_support;

#[cfg(test)]
mod world_presentation_tests {
    use super::*;

    fn count(app: &mut App, name: &str) -> usize {
        app.world_mut().schedule_scope(Update, |world, schedule| {
            schedule.initialize(world).unwrap();
            schedule
                .systems()
                .unwrap()
                .filter(|(_, system)| system.name().as_string().ends_with(name))
                .count()
        })
    }

    const SYSTEMS: [&str; 3] = [
        "firstperson_camera_system",
        "update_nameplate_billboards_system",
        "draw_target_ring_system",
    ];

    /// Each member adds its one system; disabling a member removes only its own.
    #[test]
    fn each_world_presentation_member_can_be_omitted_alone() {
        // The nameplate final pass embeds its shader through the asset plugin.
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.add_plugins(WorldPresentationPlugins);
        for name in SYSTEMS {
            assert_eq!(count(&mut app, name), 1, "{name}");
        }
        let mut app = App::new();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.add_plugins(
            WorldPresentationPlugins
                .build()
                .disable::<nameplate_billboard::NameplateBillboardPlugin>(),
        );
        assert_eq!(count(&mut app, "update_nameplate_billboards_system"), 0);
        assert_eq!(count(&mut app, "firstperson_camera_system"), 1);
        assert_eq!(count(&mut app, "draw_target_ring_system"), 1);
    }

    /// Each self-contained feature is a member that a host can disable alone.
    #[test]
    fn viewer_features_are_members_that_can_be_disabled_alone() {
        let group = ViewerFeaturePlugins.build();
        assert!(group.enabled::<scene_gamma::SceneGammaPlugin>());
        assert!(group.enabled::<lens_flare::LensFlarePlugin>());
        assert!(group.enabled::<afterimage::AfterimagePlugin>());
        #[cfg(not(target_arch = "wasm32"))]
        {
            assert!(group.enabled::<zone_clouds::ZoneCloudsPlugin>());
            assert!(group.enabled::<objective_fence::ObjectiveFencePlugin>());
            let without = ViewerFeaturePlugins
                .build()
                .disable::<weather_particles::WeatherParticlesPlugin>();
            assert!(!without.enabled::<weather_particles::WeatherParticlesPlugin>());
            assert!(without.enabled::<character_shadow::CharacterShadowPlugin>());
        }
    }

    /// The view state and the fade and lens systems come only from their plugin.
    #[test]
    fn the_camera_view_state_comes_only_from_its_plugin() {
        const VIEW_SYSTEMS: [&str; 3] = [
            "apply_view_fov_system",
            "self_body_fade_system",
            "self_visibility_for_camera_mode_system",
        ];
        let compose = |group: bevy::app::PluginGroupBuilder| {
            let mut app = App::new();
            app.add_plugins(bevy::asset::AssetPlugin::default());
            app.add_plugins(group);
            app
        };
        let mut app = compose(WorldPresentationPlugins.build());
        for name in VIEW_SYSTEMS {
            assert_eq!(count(&mut app, name), 1, "{name}");
        }
        assert!(app.world().contains_resource::<camera::ViewFov>());
        assert!(app.world().contains_resource::<camera::AnchorFollow>());

        let mut app = compose(
            WorldPresentationPlugins
                .build()
                .disable::<camera::CameraViewPlugin>(),
        );
        for name in VIEW_SYSTEMS {
            assert_eq!(count(&mut app, name), 0, "{name}");
        }
        assert!(!app.world().contains_resource::<camera::ViewFov>());
        assert!(!app.world().contains_resource::<camera::AnchorFollow>());
    }

    /// The plates still have their icon source when the icon loader is
    /// omitted, so the billboards draw without icons instead of failing.
    #[test]
    fn omitting_nameplate_icons_keeps_the_billboards() {
        let mut app = App::new();
        app.add_plugins(
            NameplatePlugins
                .build()
                .disable::<nameplate_icons::NameplateIconsPlugin>()
                .disable::<nameplate_final_pass::NameplateFinalPassPlugin>(),
        );
        assert_eq!(count(&mut app, "update_nameplate_billboards_system"), 1);
        assert_eq!(count(&mut app, "load_nameplate_icons_system"), 0);
        assert!(app
            .world()
            .contains_resource::<nameplate_icons::NameplateIcons>());
    }
}
