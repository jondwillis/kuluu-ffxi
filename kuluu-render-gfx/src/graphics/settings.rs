use bevy::light::{
    CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap, VolumetricFog,
};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::renderer::RenderAdapter;
use bevy::render::view::Tonemapping;
use bevy::window::{PresentMode, PrimaryWindow};

#[cfg(not(target_arch = "wasm32"))]
use bevy::core_pipeline::prepass::DepthPrepass;
#[cfg(not(target_arch = "wasm32"))]
use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};

use crate::sun_moon::{IsMoon, IsSun};
pub use kuluu_render_core::graphics_settings::*;
use kuluu_render_core::view_camera::OperatorCamera;

#[derive(Resource, Clone, Copy, Debug)]
pub struct MsaaCaps {
    pub mask: u32,
}

impl Default for MsaaCaps {
    fn default() -> Self {
        Self {
            mask: (1 << 1) | (1 << 4),
        }
    }
}

impl MsaaCaps {
    pub fn supports(self, samples: u32) -> bool {
        samples > 0 && samples < 32 && (self.mask & (1 << samples)) != 0
    }

    pub fn clamp(self, want: Msaa) -> Msaa {
        for n in [want.samples(), 4, 2, 1] {
            if n <= want.samples() && self.supports(n) {
                return Msaa::from_samples(n);
            }
        }
        Msaa::Off
    }
}

pub fn init_msaa_caps_system(
    adapter: Option<Res<RenderAdapter>>,
    mut settings: ResMut<GraphicsSettings>,
    mut commands: Commands,
) {
    let caps = if let Some(adapter) = adapter {
        let color = adapter
            .get_texture_format_features(TextureFormat::Rgba16Float)
            .flags;
        let depth = adapter
            .get_texture_format_features(TextureFormat::Depth32Float)
            .flags;
        let mut mask = 0u32;
        for n in [1u32, 2, 4, 8, 16] {
            if color.sample_count_supported(n) && depth.sample_count_supported(n) {
                mask |= 1 << n;
            }
        }
        mask |= (1 << 1) | (1 << 4);
        MsaaCaps { mask }
    } else {
        MsaaCaps::default()
    };
    commands.insert_resource(caps);

    let want = settings.msaa();
    let got = caps.clamp(want);
    if got != want {
        settings.anti_aliasing = match got {
            Msaa::Off => AaMode::Off,
            Msaa::Sample2 => AaMode::Msaa2,
            Msaa::Sample4 => AaMode::Msaa4,
            Msaa::Sample8 => AaMode::Msaa8,
        };
        warn!(
            "MSAA {}x unsupported on this adapter (color+depth intersection); clamped to {}x",
            want.samples(),
            got.samples()
        );
    }
}

pub fn cascade_config_from_settings(s: &GraphicsSettings) -> CascadeShadowConfig {
    CascadeShadowConfigBuilder {
        num_cascades: s.shadow_cascade_count as usize,
        minimum_distance: 0.1,
        maximum_distance: s.shadow_max_distance,
        first_cascade_far_bound: 8.0,
        overlap_proportion: 0.15,
    }
    .build()
}

pub fn apply_shadow_map_size_system(settings: Res<GraphicsSettings>, mut commands: Commands) {
    commands.insert_resource(DirectionalLightShadowMap {
        size: settings.shadow_map_size as usize,
    });
}

pub fn apply_cascade_config_system(
    settings: Res<GraphicsSettings>,
    mut q_lights: Query<&mut CascadeShadowConfig, Or<(With<IsSun>, With<IsMoon>)>>,
) {
    for mut cfg in q_lights.iter_mut() {
        *cfg = cascade_config_from_settings(&settings);
    }
}

/// With DLSS active, keep Dlss as the respawn AA mode (msaa() already
/// reported Off for it, so the reconstruction below would clobber it to
/// AaMode::Off and the camera would come back without its Dlss component).
///
/// The shared camera owner: it reads anti-aliasing and volumetric fog through
/// their enhancement owners, so an omitted plugin keeps the camera plain.
pub fn apply_anti_aliasing_system(
    levers: super::enhanced::GraphicsLevers,
    mut commands: Commands,
    q_cam: Query<
        (Entity, &Transform, &Projection),
        (
            With<OperatorCamera>,
            With<kuluu_render_core::components::InGameEntity>,
        ),
    >,
    caps: Option<Res<MsaaCaps>>,
    mut last_applied: Local<Option<(Msaa, bool, bool, bool, DlssQuality)>>,
) {
    let settings = levers.effective();
    let target_msaa = caps
        .map(|c| c.clamp(settings.msaa()))
        .unwrap_or_else(|| settings.msaa());
    let want_taa = settings.wants_taa();
    // Both DLSS knobs are respawn-keyed: toggling adds/removes the camera's
    // Dlss component, and a quality-tier change goes through a full respawn
    // too — a fresh view entity is guaranteed to re-create the DLSS context
    // at the new internal resolution, where mutating a live component leans
    // on bevy's prepare-side re-creation that we can't compile-verify here.
    // One extra respawn per menu click is cheap; document as a possible
    // in-place optimization once a dlss build is in hand (CONTRIBUTING.md#optional-dlss-and-neural-uplift-builds).
    let want_dlss = settings.dlss_active();
    let dlss_quality = settings.dlss_quality;
    // volumetric_fog is part of the respawn key because bevy's
    // `extract_volumetric_fog` is insert-only into the persistent render-world
    // view entity (its cleanup path only runs when *no* `VolumetricLight`
    // exists, and our sun/moon always carry one — see the `TODO: needs better
    // way to handle clean up` in bevy_pbr::volumetric_fog::render). Removing
    // `VolumetricFog` from a live camera therefore leaves fog rendering
    // forever; despawning the camera and rebuilding it is the only reliable
    // way to toggle it at runtime.
    let next = (
        target_msaa,
        want_taa,
        settings.volumetric_fog,
        want_dlss,
        dlss_quality,
    );

    if *last_applied == Some(next) {
        return;
    }

    let Ok((entity, transform, projection)) = q_cam.single() else {
        // `spawn_camera` builds the camera from these settings, so it starts
        // with this key. Without the record, the first settings write in game
        // respawns a camera that already matches.
        *last_applied = Some(next);
        return;
    };

    tracing::info!(was = ?*last_applied, now = ?next, "operator camera respawn");
    commands.entity(entity).despawn();
    let mut settings_for_respawn = settings.clone();
    let aa = if want_dlss {
        AaMode::Dlss
    } else if want_taa {
        AaMode::Taa
    } else {
        match target_msaa {
            Msaa::Off => AaMode::Off,
            Msaa::Sample2 => AaMode::Msaa2,
            Msaa::Sample4 => AaMode::Msaa4,
            Msaa::Sample8 => AaMode::Msaa8,
        }
    };
    settings_for_respawn.anti_aliasing = aa;
    crate::graphics::operator_camera::build_operator_camera(
        &mut commands,
        &settings_for_respawn,
        Some((*transform, projection.clone())),
    );
    *last_applied = Some(next);
}

pub fn apply_bloom_system(
    settings: Res<GraphicsSettings>,
    mut commands: Commands,
    mut q_cam: Query<(Entity, Option<&mut Bloom>), With<OperatorCamera>>,
) {
    let want = settings.bloom_intensity;
    let on = want > 1e-3;
    for (entity, bloom) in q_cam.iter_mut() {
        match (on, bloom) {
            (true, Some(mut b)) => {
                if (b.intensity - want).abs() > 1e-4 {
                    b.intensity = want;
                }
            }
            (true, None) => {
                commands.entity(entity).insert(Bloom {
                    intensity: want,
                    ..Default::default()
                });
            }
            (false, Some(_)) => {
                commands.entity(entity).remove::<Bloom>();
            }
            (false, None) => {}
        }
    }
}

/// Owns `VolumetricFog` presence + quality (step count) on the operator
/// camera: inserts when the toggle is on and the component is missing (e.g.
/// right after a camera respawn), removes it when toggled off, and keeps
/// `step_count` in sync. Toggle-*off* additionally relies on the camera
/// respawn in [`apply_anti_aliasing_system`] (which keys on
/// `settings.volumetric_fog`), because bevy's render-world extraction is
/// insert-only and a bare `remove` leaves stale render-world state. Ambient
/// color/intensity are owned by `crate::weather::apply_zone_weather`, which
/// derives them from the zone fog DAT and time of day.
pub fn apply_volumetric_fog_system(
    settings: Res<GraphicsSettings>,
    panels: Res<kuluu_render_core::debug_panels::HudPanels>,
    mut commands: Commands,
    mut q_cam: Query<(Entity, Option<&mut VolumetricFog>), With<OperatorCamera>>,
) {
    // The Debug menu Fog row strips the layer too; weather.rs re-removes it
    // per frame while off, so a settings change mid-off cannot resurrect it.
    let on = settings.volumetric_fog && !panels.fog_off;
    for (entity, fog) in q_cam.iter_mut() {
        match (on, fog) {
            (true, Some(mut fog)) => {
                // Only own the quality knob here; ambient_color/intensity are
                // zone/time/weather-derived in weather::apply_zone_weather and
                // must survive settings changes.
                if fog.step_count != settings.fog_step_count {
                    fog.step_count = settings.fog_step_count;
                }
            }
            (true, None) => {
                // Ambient values are placeholders; apply_zone_weather rewrites
                // them from the zone DAT + day/night curve every frame.
                commands.entity(entity).insert(VolumetricFog {
                    step_count: settings.fog_step_count,
                    ambient_intensity: 0.1,
                    ambient_color: Color::srgb(0.85, 0.88, 1.0),
                    jitter: 0.0,
                });
            }
            (false, Some(_)) => {
                commands.entity(entity).remove::<VolumetricFog>();
            }
            (false, None) => {}
        }
    }
}

/// Owns the projection's far plane only. FOV is owned by
/// [`kuluu_render_world::camera::apply_view_fov_system`] (the live view zoom): writing
/// `settings.fov_deg` here on every settings change would stomp a held zoom
/// back to base whenever any unrelated row dirtied the resource.
pub fn apply_projection_system(mut q_cam: Query<&mut Projection, With<OperatorCamera>>) {
    for mut proj in q_cam.iter_mut() {
        if let Projection::Perspective(p) = proj.as_mut() {
            p.far = crate::skybox::CAMERA_FAR;
        }
    }
}

pub fn apply_vsync_system(
    settings: Res<GraphicsSettings>,
    mut q_window: Query<&mut Window, With<PrimaryWindow>>,
) {
    for mut window in q_window.iter_mut() {
        let target = if settings.vsync {
            PresentMode::Fifo
        } else {
            PresentMode::AutoNoVsync
        };
        if window.present_mode != target {
            window.present_mode = target;
        }
    }
}

pub fn apply_fullscreen_system(
    settings: Res<GraphicsSettings>,
    override_mode: Res<FullscreenOverride>,
    mut q_window: Query<&mut Window, With<PrimaryWindow>>,
) {
    use bevy::window::{MonitorSelection, VideoModeSelection, WindowMode};
    for mut window in q_window.iter_mut() {
        // Three states:
        //   !fullscreen                        -> Windowed (a normal window)
        //   fullscreen && !windowed_fullscreen -> exclusive/true Fullscreen
        //   fullscreen &&  windowed_fullscreen -> borderless windowed-fullscreen
        // The Windowed row toggles the last bit and does nothing visible while
        // we're in plain Windowed mode.
        let target = if override_mode.0 {
            WindowMode::Fullscreen(MonitorSelection::Primary, VideoModeSelection::Current)
        } else if !settings.fullscreen {
            WindowMode::Windowed
        } else if settings.windowed_fullscreen {
            WindowMode::BorderlessFullscreen(MonitorSelection::Primary)
        } else {
            WindowMode::Fullscreen(MonitorSelection::Primary, VideoModeSelection::Current)
        };
        // Compare by variant so re-asserting the same mode doesn't trigger a
        // redundant swap-chain rebuild (the fullscreen variants carry selection
        // payloads that don't derive PartialEq cleanly).
        let same = matches!(
            (&window.mode, &target),
            (WindowMode::Windowed, WindowMode::Windowed)
                | (
                    WindowMode::BorderlessFullscreen(_),
                    WindowMode::BorderlessFullscreen(_)
                )
                | (WindowMode::Fullscreen(_, _), WindowMode::Fullscreen(_, _))
        );
        if !same {
            window.mode = target;
        }
    }
}

pub fn apply_tonemapping_system(
    settings: Res<GraphicsSettings>,
    mut q_cam: Query<&mut Tonemapping, With<OperatorCamera>>,
) {
    let want = settings.tonemapping();
    for mut tm in q_cam.iter_mut() {
        if *tm != want {
            *tm = want;
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn apply_depth_of_field_system(
    settings: Res<GraphicsSettings>,
    mut commands: Commands,
    q_cam: Query<(Entity, Option<&DepthOfField>), With<OperatorCamera>>,
) {
    let Ok((entity, current)) = q_cam.single() else {
        return;
    };
    match (settings.depth_of_field, current.is_some()) {
        (true, false) => {
            commands.entity(entity).insert(DepthOfField {
                mode: DepthOfFieldMode::Bokeh,
                aperture_f_stops: settings.dof_aperture_f_stops,
                // Seed only; focal distance + aperture are kept live by
                // update_depth_of_field_focus_system.
                focal_distance: 18.0,
                ..DepthOfField::default()
            });
        }
        (false, true) => {
            commands.entity(entity).remove::<DepthOfField>();
        }
        _ => {}
    }
}

/// Yalms ahead of the eye to focus in first person when nothing is targeted.
#[cfg(not(target_arch = "wasm32"))]
const DOF_FIRST_PERSON_FOCUS: f32 = 6.0;

/// Keep the focal plane on the current target (sharp subject, bokeh-blurred
/// background), falling back to: a few yalms ahead in first person, or the
/// player in chase view, when nothing is targeted. Also syncs the GUI-tunable
/// aperture onto the live component. Only runs while DoF is present.
#[cfg(not(target_arch = "wasm32"))]
pub fn update_depth_of_field_focus_system(
    settings: Res<GraphicsSettings>,
    target: Res<kuluu_render_core::target_state::Target>,
    mode: Option<Res<kuluu_render_core::view_camera::CameraMode>>,
    q_self: Query<
        &Transform,
        (
            With<kuluu_render_core::components::IsSelf>,
            Without<OperatorCamera>,
        ),
    >,
    q_world: Query<
        (&Transform, &kuluu_render_core::components::WorldEntity),
        Without<OperatorCamera>,
    >,
    mut q_cam: Query<(&Transform, &mut DepthOfField), With<OperatorCamera>>,
) {
    let Ok((cam_t, mut dof)) = q_cam.single_mut() else {
        return;
    };

    let target_dist = target.id.and_then(|tid| {
        q_world
            .iter()
            .find(|(_, w)| w.id == tid)
            .map(|(t, _)| cam_t.translation.distance(t.translation))
    });

    let first_person = matches!(
        mode.as_deref(),
        Some(kuluu_render_core::view_camera::CameraMode::FirstPerson)
    );
    let focal = match target_dist {
        Some(d) => d.max(2.0),
        // No target: first person focuses a few yalms ahead; chase focuses the
        // player (the camera→self distance ≈ the chase zoom).
        None if first_person => DOF_FIRST_PERSON_FOCUS,
        None => q_self
            .single()
            .ok()
            .map(|t| cam_t.translation.distance(t.translation).max(2.0))
            .unwrap_or(DOF_FIRST_PERSON_FOCUS),
    };

    if (dof.focal_distance - focal).abs() > 0.05 {
        dof.focal_distance = focal;
    }
    if (dof.aperture_f_stops - settings.dof_aperture_f_stops).abs() > 1e-4 {
        dof.aperture_f_stops = settings.dof_aperture_f_stops;
    }
}

/// Owns the camera `DepthPrepass`, shared by every consumer that needs scene
/// depth: Depth of Field, and TAA (which also requires it via
/// `#[require(DepthPrepass, …)]`, so we never strip it while TAA is on). The
/// sun flare reads the main pass depth (`lens_flare`) and needs no prepass.
/// NR needs the prepass depth too (when single-sampled), so it keeps the DepthPrepass alive even with SR off and no other depth
/// consumer. Runs every frame (not just on settings change) so the `match`
/// self-heals across the AA camera respawn.
#[cfg(not(target_arch = "wasm32"))]
pub fn apply_camera_prepass_system(
    levers: super::enhanced::GraphicsLevers,
    mut commands: Commands,
    q_cam: Query<(Entity, Option<&DepthPrepass>), With<OperatorCamera>>,
) {
    let Ok((entity, depth)) = q_cam.single() else {
        return;
    };
    let settings = levers.effective();
    let keep_depth = settings.depth_of_field
        || settings.wants_taa()
        || settings.dlss_active()
        || settings.nr_active();
    // try_* so we no-op (not panic) if apply_anti_aliasing_system queued a
    // despawn+respawn of this same camera earlier in the frame.
    match (keep_depth, depth.is_some()) {
        (true, false) => {
            commands.entity(entity).try_insert(DepthPrepass);
        }
        (false, true) => {
            commands.entity(entity).try_remove::<DepthPrepass>();
        }
        _ => {}
    }
}

/// Keep reference HUD metrics fixed in logical pixels at user scale 1.
/// Matched UI/window-resolution captures retain their panel sizes across
/// viewports (docs/hud-reference-baseline.md).
/// Bevy applies the window DPI factor; applying it here would double it.
/// Touch UiScale after either physical axis changes so viewport-relative
/// layout updates even when the selected scale stays unchanged.
pub fn apply_ui_scale_system(
    settings: Res<GraphicsSettings>,
    windows: bevy::ecs::system::Query<
        &bevy::window::Window,
        bevy::ecs::query::With<bevy::window::PrimaryWindow>,
    >,
    mut ui: ResMut<bevy::ui::UiScale>,
    mut prev_size: bevy::ecs::system::Local<bevy::math::UVec2>,
) {
    let Ok(w) = windows.single() else {
        return;
    };
    let ph = w.physical_size();
    let resize_fired = *prev_size != ph;
    *prev_size = ph;
    let want = settings.ui_scale.max(0.25);
    let changed = (ui.0 - want).abs() > 0.001;
    if changed {
        ui.0 = want;
    } else if resize_fired {
        ui.set_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_scale_keeps_reference_metrics_across_viewports_and_dpi() {
        use bevy::window::{PrimaryWindow, WindowResolution};
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>()
            .init_resource::<bevy::ui::UiScale>()
            .add_systems(Update, apply_ui_scale_system);
        let window = app
            .world_mut()
            .spawn((bevy::window::Window::default(), PrimaryWindow))
            .id();
        for (width, height, dpi) in [
            (1280, 720, 1.0),
            (1728, 1080, 1.0),
            (2560, 1440, 2.0),
            (1920, 1080, 1.0),
            (3840, 2160, 2.0),
            (900, 720, 1.0),
        ] {
            app.world_mut()
                .get_mut::<bevy::window::Window>(window)
                .unwrap()
                .resolution = WindowResolution::new(width, height).with_scale_factor_override(dpi);
            app.update();
            assert_eq!(app.world().resource::<bevy::ui::UiScale>().0, 1.0);
        }
        app.world_mut().resource_mut::<GraphicsSettings>().ui_scale = 1.5;
        app.update();
        assert_eq!(app.world().resource::<bevy::ui::UiScale>().0, 1.5);
        app.world_mut().resource_mut::<GraphicsSettings>().ui_scale = 0.0;
        app.update();
        assert_eq!(app.world().resource::<bevy::ui::UiScale>().0, 0.25);
    }

    #[test]
    fn hud_scale_marks_viewport_layout_changed_on_either_resize_axis() {
        use bevy::window::{PrimaryWindow, WindowResolution};
        #[derive(Resource, Default)]
        struct Changes(u32);
        fn observe(scale: Res<bevy::ui::UiScale>, mut changes: ResMut<Changes>) {
            changes.0 += u32::from(scale.is_changed());
        }
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>()
            .init_resource::<bevy::ui::UiScale>()
            .init_resource::<Changes>()
            .add_systems(Update, (apply_ui_scale_system, observe).chain());
        let window = app
            .world_mut()
            .spawn((
                bevy::window::Window {
                    resolution: WindowResolution::new(1280, 720),
                    ..default()
                },
                PrimaryWindow,
            ))
            .id();
        app.update();
        app.update();
        assert_eq!(app.world().resource::<Changes>().0, 1);
        for (width, height) in [(1440, 720), (1440, 900)] {
            app.world_mut()
                .get_mut::<bevy::window::Window>(window)
                .unwrap()
                .resolution = WindowResolution::new(width, height);
            app.update();
        }
        assert_eq!(app.world().resource::<Changes>().0, 3);
    }

    #[test]
    fn anti_aliasing_respawns_only_in_game_owned_cameras() {
        const ROOM_CAMERA_ORDER: isize = 3;
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>()
            .insert_resource(crate::graphics::enhanced::EnhancedGraphicsOwners::all())
            .add_systems(Update, apply_anti_aliasing_system);
        let room_camera = app
            .world_mut()
            .spawn((
                OperatorCamera,
                Camera3d::default(),
                Camera {
                    order: ROOM_CAMERA_ORDER,
                    ..default()
                },
                Transform::default(),
            ))
            .id();
        app.update();
        assert!(app.world().get_entity(room_camera).is_ok());
        assert_eq!(
            app.world().get::<Camera>(room_camera).unwrap().order,
            ROOM_CAMERA_ORDER
        );
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<kuluu_render_core::components::InGameEntity>>()
                .iter(app.world())
                .count(),
            0
        );
        app.world_mut().despawn(room_camera);
        let game_camera = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::InGameEntity,
                OperatorCamera,
                Camera3d::default(),
                Transform::default(),
            ))
            .id();
        app.update();
        assert!(app.world().get_entity(game_camera).is_ok());
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .anti_aliasing = AaMode::Msaa4;
        app.update();
        assert!(app.world().get_entity(game_camera).is_err());
        let mut cameras = app.world_mut().query_filtered::<Entity, (
            With<OperatorCamera>,
            With<kuluu_render_core::components::InGameEntity>,
        )>();
        assert_eq!(cameras.iter(app.world()).count(), 1);
    }

    /// The camera that `spawn_camera` builds matches the settings, so a
    /// settings write that leaves the anti-aliasing key alone keeps it. Each
    /// menu key is such a write.
    #[test]
    fn a_camera_spawned_from_the_settings_is_not_respawned() {
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>().add_systems(
            Update,
            apply_anti_aliasing_system.run_if(resource_changed::<GraphicsSettings>),
        );
        // The settings change before the game camera exists.
        app.update();
        let settings = app.world().resource::<GraphicsSettings>().clone();
        crate::graphics::operator_camera::build_operator_camera(
            &mut app.world_mut().commands(),
            &settings,
            None,
        );
        app.world_mut().flush();
        let mut cameras = app.world_mut().query_filtered::<Entity, (
            With<OperatorCamera>,
            With<kuluu_render_core::components::InGameEntity>,
        )>();
        let camera = cameras.single(app.world()).unwrap();
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .set_changed();
        app.update();
        assert_eq!(cameras.single(app.world()).unwrap(), camera);
    }

    #[test]
    fn an_anti_aliasing_respawn_keeps_the_view() {
        const ASPECT: f32 = 16.0 / 9.0;
        const FOV: f32 = 0.5;
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>()
            .insert_resource(crate::graphics::enhanced::EnhancedGraphicsOwners::all())
            .add_systems(Update, apply_anti_aliasing_system);
        app.update();
        let pose = Transform::from_xyz(1.0, 2.0, 3.0);
        let before = app
            .world_mut()
            .spawn((
                kuluu_render_core::components::InGameEntity,
                OperatorCamera,
                pose,
                Projection::Perspective(PerspectiveProjection {
                    aspect_ratio: ASPECT,
                    fov: FOV,
                    ..default()
                }),
            ))
            .id();
        app.world_mut()
            .resource_mut::<GraphicsSettings>()
            .anti_aliasing = AaMode::Msaa4;
        app.update();
        let mut cameras = app
            .world_mut()
            .query_filtered::<(Entity, &Transform, &Projection), (
                With<OperatorCamera>,
                With<kuluu_render_core::components::InGameEntity>,
            )>();
        let (after, transform, projection) = cameras.single(app.world()).unwrap();
        assert_ne!(after, before);
        assert_eq!(*transform, pose);
        let Projection::Perspective(p) = projection else {
            panic!("perspective projection expected")
        };
        assert_eq!((p.aspect_ratio, p.fov), (ASPECT, FOV));
    }

    /// Enough cycles to visit every slot of the longest value list.
    const CYCLE_SWEEP_STEPS: usize = 8;

    #[test]
    fn default_is_low_preset() {
        let s = GraphicsSettings::default();
        assert_eq!(s.preset, QualityPreset::Low);
        assert_eq!(s.shadow_map_size, 1024);
        assert_eq!(s.shadow_cascade_count, 2);
        assert!((s.shadow_max_distance - 200.0).abs() < 1e-6);
        assert_eq!(s.anti_aliasing, AaMode::Off);
        assert_eq!(s.texture_filtering, TextureFiltering::Vanilla);
    }

    #[test]
    fn minimum_is_the_cheapest_preset_on_every_lever() {
        let m = GraphicsSettings::for_preset(QualityPreset::Minimum);
        assert_eq!(m.dynamic_lights, DynamicLights::Off);
        assert_eq!(m.shadowed_lights, 0);
        assert!(!m.light_flicker);
        assert_eq!(m.model_light_count, MIN_MODEL_LIGHT_COUNT);
        assert!(!m.realistic_character_lighting);
        assert!(!m.faithful_shadow_receive);
        assert!(!m.character_shadow_cast);
        assert!(!m.zone_shadow_cast);
        assert!(!m.depth_of_field);
        assert!(!m.volumetric_fog);
        assert_eq!(m.anti_aliasing, AaMode::Off);
        assert_eq!(m.texture_filtering, TextureFiltering::Vanilla);
        assert!(m.bloom_intensity <= 1e-3);
        for &preset in PRESET_CYCLE {
            let s = GraphicsSettings::for_preset(preset);
            assert!(m.shadow_map_size <= s.shadow_map_size, "{preset:?}");
            assert!(
                m.shadow_cascade_count <= s.shadow_cascade_count,
                "{preset:?}"
            );
            assert!(m.shadow_max_distance <= s.shadow_max_distance, "{preset:?}");
            assert!(m.draw_distance_scale <= s.draw_distance_scale, "{preset:?}");
            assert!(m.fog_step_count <= s.fog_step_count, "{preset:?}");
            assert!(m.model_light_count <= s.model_light_count, "{preset:?}");
        }
        assert_eq!(PRESET_CYCLE[0], QualityPreset::Minimum);
    }

    #[test]
    fn shadow_map_size_slots_are_power_of_two() {
        for &size in SHADOW_MAP_SIZE_SLOTS {
            assert!(
                size.is_power_of_two(),
                "shadow_map_size slot {size} is not a power of two; bevy_light rounds it up"
            );
        }
    }

    #[test]
    fn preset_values_are_slot_aligned() {
        for &preset in PRESET_CYCLE {
            let s = GraphicsSettings::for_preset(preset);
            assert!(
                SHADOW_MAP_SIZE_SLOTS.contains(&s.shadow_map_size),
                "preset {:?} shadow_map_size {} not in slot list",
                preset,
                s.shadow_map_size
            );
            assert!(SHADOW_CASCADE_COUNT_SLOTS.contains(&s.shadow_cascade_count));
            assert!(SHADOW_MAX_DISTANCE_SLOTS
                .iter()
                .any(|x| (x - s.shadow_max_distance).abs() < 1e-3));
            assert!(BLOOM_SLOTS
                .iter()
                .any(|x| (x - s.bloom_intensity).abs() < 1e-3));
            assert!(FOG_STEP_SLOTS.contains(&s.fog_step_count));
            assert!(DRAW_DISTANCE_SCALE_SLOTS
                .iter()
                .any(|x| (x - s.draw_distance_scale).abs() < 1e-3));
            assert!(FOV_SLOTS.iter().any(|x| (x - s.fov_deg).abs() < 1e-3));
            assert!(AA_SLOTS.contains(&s.anti_aliasing));
            assert!(TEXTURE_FILTERING_CYCLE.contains(&s.texture_filtering));
            assert!(
                RENDER_SCALE_SLOTS
                    .iter()
                    .any(|x| (x - s.render_scale).abs() < 1e-3),
                "preset {preset:?} render_scale {} not in slot list",
                s.render_scale
            );
        }
    }

    #[test]
    fn default_fov_derives_from_retail_focal_length() {
        assert!(
            (DEFAULT_FOV_DEG - retail_default_fov_deg()).abs() < 1e-3,
            "DEFAULT_FOV_DEG {} != 2*atan({}/{}) = {}",
            DEFAULT_FOV_DEG,
            RETAIL_PROJECTION_HALF_HEIGHT,
            RETAIL_DEFAULT_FOCAL_LENGTH,
            retail_default_fov_deg()
        );
        assert!(FOV_SLOTS.iter().any(|x| (x - DEFAULT_FOV_DEG).abs() < 1e-3));
    }

    #[test]
    fn json_roundtrip_preserves_all_fields() {
        let s = GraphicsSettings::for_preset(QualityPreset::Ultra);
        let json = serde_json::to_string(&s).unwrap();
        let back: GraphicsSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn legacy_dynamic_light_count_key_still_loads() {
        let s = GraphicsSettings {
            model_light_count: 16,
            ..GraphicsSettings::default()
        };
        let legacy = serde_json::to_string(&s)
            .unwrap()
            .replace("\"model_light_count\"", "\"dynamic_light_count\"");
        assert!(
            legacy.contains("dynamic_light_count"),
            "the pre-rename key name must actually be present for this to test anything"
        );

        let back: GraphicsSettings = serde_json::from_str(&legacy).unwrap();
        assert_eq!(
            back.model_light_count, 16,
            "a graphics.json written before the rename must keep the player's value"
        );
    }

    #[test]
    fn cycling_a_lever_marks_preset_custom() {
        let mut s = GraphicsSettings::default();
        assert_eq!(s.preset, QualityPreset::Low);
        s.cycle(GraphicsField::ShadowMapSize, 1);
        assert_eq!(s.preset, QualityPreset::Custom);

        let mut s = GraphicsSettings::default();
        assert!(!s.volumetric_fog, "no retail light shafts at any tier");
        s.cycle(GraphicsField::VolumetricFog, 1);
        assert_eq!(s.preset, QualityPreset::Custom);
        assert!(s.volumetric_fog, "toggled on");
    }

    #[test]
    fn cycling_preset_overwrites_all_fields() {
        let mut s = GraphicsSettings::for_preset(QualityPreset::High);
        s.shadow_map_size = 1024;
        s.preset = QualityPreset::Custom;

        s.cycle(GraphicsField::Preset, 1);
        let low = GraphicsSettings::for_preset(QualityPreset::Low);
        assert_eq!(s, low);
    }

    #[test]
    fn sky_and_water_have_no_style_fork() {
        // The Enhanced sky/water variants were removed: the retail-faithful path is
        // the only path, so no field may reintroduce a user-selectable fork.
        assert!(!graphics_fields()
            .iter()
            .any(|f| f.label().contains("Sky") || f.label().contains("Water")));
        assert_eq!(
            GraphicsSettings::default().tonemapping(),
            Tonemapping::Linear
        );
    }

    #[test]
    fn settings_saved_before_the_sky_water_removal_still_load() {
        // GraphicsSettings has no deny_unknown_fields, so a user's existing
        // graphics.json keeps loading after a field is dropped. Pin that.
        let current = serde_json::to_string(&GraphicsSettings::default()).unwrap();
        let legacy = current.replacen('{', r#"{"sky_style":"Enhanced","enhanced_water":true,"#, 1);
        let s: GraphicsSettings =
            serde_json::from_str(&legacy).expect("legacy graphics.json loads");
        assert_eq!(s, GraphicsSettings::default());
    }

    #[test]
    fn tuning_a_light_knob_marks_custom_only_in_enhanced() {
        let mut s = GraphicsSettings::default();
        assert_eq!(
            s.value_label(GraphicsField::DynamicLights),
            "Lamps (Vanilla)"
        );
        s.cycle(GraphicsField::ShadowedLights, 1);
        assert_eq!(
            s.value_label(GraphicsField::DynamicLights),
            "Lamps (Vanilla)",
            "the shadow count is inert in Vanilla, so the mode label must not read Custom"
        );
        assert_eq!(s.preset, QualityPreset::Low, "light knob ⟂ quality tier");

        s.cycle(GraphicsField::DynamicLights, 1);
        assert_eq!(s.dynamic_lights, DynamicLights::Enhanced);
        assert_eq!(
            s.preset,
            QualityPreset::Custom,
            "the light mode is preset-owned, so leaving it marks Custom"
        );
        assert!(
            s.lights_fine_is_default(),
            "mode cycle reset the fine knobs"
        );
        assert_eq!(
            s.value_label(GraphicsField::DynamicLights),
            "Lamps + Shadows (Enhanced)"
        );

        s.cycle(GraphicsField::ShadowedLights, 1);
        assert_eq!(
            s.value_label(GraphicsField::DynamicLights),
            "Custom (Enhanced)"
        );
        assert_eq!(
            s.dynamic_lights,
            DynamicLights::Enhanced,
            "mode unchanged by knob tuning"
        );
    }

    #[test]
    fn light_defaults_are_slot_aligned() {
        assert!(SHADOWED_LIGHTS_SLOTS.contains(&DEFAULT_SHADOWED_LIGHTS));
        assert!(MODEL_LIGHT_COUNT_SLOTS.contains(&DEFAULT_MODEL_LIGHT_COUNT));
    }

    #[test]
    fn fps_cap_cycles_slots_and_stays_preset_orthogonal() {
        let mut s = GraphicsSettings::default();
        let tier = s.preset;
        assert_eq!(s.value_label(GraphicsField::FrameRateCap), "Off");
        s.cycle(GraphicsField::FrameRateCap, 1);
        assert_eq!(s.fps_cap, 30);
        assert_eq!(s.value_label(GraphicsField::FrameRateCap), "30 fps");
        assert_eq!(s.preset, tier, "fps cap is preset-orthogonal");
        s.cycle(GraphicsField::FrameRateCap, -1);
        assert_eq!(s.fps_cap, 0, "cycle wraps back to Off");
        s.fps_cap = 60;
        s.cycle(GraphicsField::Preset, 1);
        assert_eq!(s.fps_cap, 60, "preset cycle kept the cap");
    }

    #[test]
    fn preset_cycle_preserves_vsync_and_vsync_keeps_preset() {
        let mut s = GraphicsSettings::default();
        let tier = s.preset;
        s.cycle(GraphicsField::VSync, 1);
        assert!(!s.vsync);
        assert_eq!(s.preset, tier, "vsync is preset-orthogonal");
        s.cycle(GraphicsField::Preset, 1);
        assert!(!s.vsync, "preset cycle kept vsync off");
    }

    #[test]
    fn dynamic_lights_cycles_off_vanilla_enhanced() {
        let mut s = GraphicsSettings::default();
        assert_eq!(s.dynamic_lights, DynamicLights::Vanilla);
        assert!(s.dynamic_lights.faithful_enabled());
        assert!(!s.dynamic_lights.point_shadows_enabled());

        s.cycle(GraphicsField::DynamicLights, 1);
        assert_eq!(s.dynamic_lights, DynamicLights::Enhanced);
        assert_eq!(
            s.preset,
            QualityPreset::Custom,
            "the light mode is a quality lever"
        );
        assert!(s.dynamic_lights.faithful_enabled());
        assert!(s.dynamic_lights.point_shadows_enabled());

        s.cycle(GraphicsField::DynamicLights, 1);
        assert_eq!(s.dynamic_lights, DynamicLights::Off, "wrapped");
        assert!(!s.dynamic_lights.faithful_enabled());
        assert!(!s.dynamic_lights.point_shadows_enabled());

        s.cycle(GraphicsField::DynamicLights, 1);
        assert_eq!(s.dynamic_lights, DynamicLights::Vanilla, "full cycle");
    }

    #[test]
    fn preset_cycle_applies_the_preset_light_mode() {
        let mut s = GraphicsSettings::default();
        s.cycle(GraphicsField::DynamicLights, -1);
        assert_eq!(s.dynamic_lights, DynamicLights::Off);
        s.cycle(GraphicsField::Preset, 1);
        assert_eq!(s.preset, QualityPreset::Low);
        assert_eq!(s.dynamic_lights, DynamicLights::Vanilla, "Low pins Vanilla");
        s.cycle(GraphicsField::Preset, -1);
        assert_eq!(s.preset, QualityPreset::Minimum);
        assert_eq!(s.dynamic_lights, DynamicLights::Off, "Minimum pins Off");
    }

    #[test]
    fn presets_pin_dynamic_lights_per_tier_and_preset_cycle_drops_carry_over() {
        for &preset in PRESET_CYCLE {
            let want = match preset {
                QualityPreset::Minimum => DynamicLights::Off,
                QualityPreset::Ultra | QualityPreset::Maximum => DynamicLights::Enhanced,
                _ => DynamicLights::Vanilla,
            };
            assert_eq!(
                GraphicsSettings::for_preset(preset).dynamic_lights,
                want,
                "preset {preset:?} light mode drifted"
            );
        }
        let mut s = GraphicsSettings::default();
        s.cycle(GraphicsField::DynamicLights, 1);
        assert_eq!(s.dynamic_lights, DynamicLights::Enhanced);
        s.cycle(GraphicsField::Preset, 1);
        assert_eq!(s.preset, QualityPreset::Low);
        assert_eq!(
            s.dynamic_lights,
            DynamicLights::Vanilla,
            "picking a preset applies its light mode instead of carrying Enhanced over"
        );
    }

    #[test]
    fn presets_pin_minimap_radar_vanilla_and_preset_cycle_preserves_it() {
        for &preset in PRESET_CYCLE {
            assert_eq!(
                GraphicsSettings::for_preset(preset).minimap_radar,
                MinimapRadar::Vanilla,
                "preset {preset:?} must pin the retail map mode"
            );
        }

        let mut s = GraphicsSettings::default();
        s.cycle(GraphicsField::MinimapRadar, 1);
        assert_eq!(s.minimap_radar, MinimapRadar::Enhanced);
        s.cycle(GraphicsField::Preset, 1);
        assert_eq!(
            s.minimap_radar,
            MinimapRadar::Enhanced,
            "preset cycle kept the opt-in"
        );
    }

    #[test]
    fn minimap_radar_cycles_vanilla_enhanced() {
        let mut s = GraphicsSettings::default();
        assert_eq!(
            s.value_label(GraphicsField::MinimapRadar),
            "Compass (Vanilla)"
        );
        assert!(!s.minimap_radar.panel_visible());
        assert!(!s.minimap_radar.entity_radar());

        s.cycle(GraphicsField::MinimapRadar, 1);
        assert_eq!(
            s.value_label(GraphicsField::MinimapRadar),
            "Terrain Map (Enhanced)"
        );
        assert!(s.minimap_radar.panel_visible());
        assert!(s.minimap_radar.entity_radar());

        s.cycle(GraphicsField::MinimapRadar, 1);
        assert_eq!(s.minimap_radar, MinimapRadar::Vanilla, "wrapped");
        s.cycle(GraphicsField::MinimapRadar, -1);
        assert_eq!(s.minimap_radar, MinimapRadar::Enhanced, "wraps backwards");
    }

    #[test]
    fn legacy_dynamic_lights_strings_load_as_vanilla() {
        for legacy in ["\"Few\"", "\"Many\""] {
            let v: DynamicLights = serde_json::from_str(legacy).unwrap();
            assert_eq!(v, DynamicLights::Vanilla, "legacy {legacy} maps to Vanilla");
        }
        for (json, want) in [
            ("\"Off\"", DynamicLights::Off),
            ("\"Vanilla\"", DynamicLights::Vanilla),
            ("\"Enhanced\"", DynamicLights::Enhanced),
        ] {
            let v: DynamicLights = serde_json::from_str(json).unwrap();
            assert_eq!(v, want);
            assert_eq!(serde_json::to_string(&v).unwrap(), json, "roundtrip");
        }
    }

    #[test]
    fn cycle_wraps_in_both_directions() {
        let mut s = GraphicsSettings::default();

        s.cycle(GraphicsField::ShadowMapSize, -1);
        assert_eq!(s.shadow_map_size, 4096, "wrapped past 1024");
        s.cycle(GraphicsField::ShadowMapSize, 1);
        assert_eq!(s.shadow_map_size, 1024, "wrapped back");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn taa_implies_msaa_off() {
        let s = GraphicsSettings {
            anti_aliasing: AaMode::Taa,
            ..Default::default()
        };
        assert_eq!(s.msaa(), Msaa::Off);
        assert!(s.wants_taa());
    }

    #[test]
    fn value_label_smoke() {
        let s = GraphicsSettings {
            preset: QualityPreset::Ultra,
            shadow_map_size: 2048,
            shadow_cascade_count: 3,
            shadow_max_distance: 400.0,
            volumetric_fog: true,
            fov_deg: 90.0,
            ui_scale: 1.0,
            camera_spring: true,
            camera_leash_yalms: DEFAULT_CAMERA_LEASH_YALMS,
            chat_layout: ChatLayout::default(),
            debug_chat: false,
            ..Default::default()
        };
        assert_eq!(s.value_label(GraphicsField::Preset), "Ultra");
        assert_eq!(s.value_label(GraphicsField::ShadowMapSize), "2048px");
        assert_eq!(s.value_label(GraphicsField::ShadowCascadeCount), "3");
        assert_eq!(s.value_label(GraphicsField::ShadowMaxDistance), "400m");
        assert_eq!(s.value_label(GraphicsField::VolumetricFog), "On (Enhanced)");
        assert_eq!(s.value_label(GraphicsField::Fov), "90 deg (Enhanced)");
    }

    #[test]
    fn model_shadows_default_on_for_all_presets_above_minimum() {
        for &preset in PRESET_CYCLE {
            if preset == QualityPreset::Minimum {
                continue;
            }
            assert!(
                GraphicsSettings::for_preset(preset).faithful_shadow_receive,
                "preset {preset:?} should default to receiving shadows"
            );
        }
        assert!(GraphicsSettings::default().faithful_shadow_receive);
    }

    #[test]
    fn model_shadows_toggle_is_orthogonal() {
        let mut s = GraphicsSettings::default();
        assert_eq!(
            s.value_label(GraphicsField::CharacterShadowReceive),
            "On (Vanilla)"
        );
        s.cycle(GraphicsField::CharacterShadowReceive, 1);
        assert!(!s.faithful_shadow_receive);
        assert_eq!(
            s.value_label(GraphicsField::CharacterShadowReceive),
            "Off (Reduced)"
        );
        assert_eq!(
            s.preset,
            QualityPreset::Low,
            "shadow receipt ⟂ quality tier"
        );

        s.cycle(GraphicsField::Preset, 1);
        assert!(!s.faithful_shadow_receive, "preset cycle kept receipt off");
    }

    #[test]
    fn model_shadow_casting_follows_preset_tier() {
        assert!(!GraphicsSettings::for_preset(QualityPreset::Minimum).character_shadow_cast);
        assert!(!GraphicsSettings::for_preset(QualityPreset::Low).character_shadow_cast);
        assert!(!GraphicsSettings::for_preset(QualityPreset::Medium).character_shadow_cast);
        assert!(GraphicsSettings::for_preset(QualityPreset::High).character_shadow_cast);
        assert!(GraphicsSettings::for_preset(QualityPreset::Ultra).character_shadow_cast);
        assert!(GraphicsSettings::for_preset(QualityPreset::Maximum).character_shadow_cast);
        assert!(!GraphicsSettings::default().character_shadow_cast);
    }

    #[test]
    fn model_shadow_casting_is_quality_lever_tied_to_tier() {
        let mut s = GraphicsSettings::for_preset(QualityPreset::High);
        assert_eq!(
            s.value_label(GraphicsField::CharacterShadowCast),
            "On (Enhanced)"
        );
        s.cycle(GraphicsField::CharacterShadowCast, 1);
        assert!(!s.character_shadow_cast);
        assert_eq!(
            s.value_label(GraphicsField::CharacterShadowCast),
            "Off (Vanilla)"
        );
        assert_eq!(s.preset, QualityPreset::Custom, "casting is a quality knob");

        // Unlike shadow receipt (orthogonal/sticky), casting tracks the tier: a
        // preset change resets it to that tier's default, not the toggled value.
        s.cycle(GraphicsField::Preset, -1);
        assert_eq!(s.preset, QualityPreset::Maximum);
        assert!(
            s.character_shadow_cast,
            "preset cycle reset casting to the tier default, not the toggled-off value"
        );
    }

    #[test]
    fn zone_shadow_casting_is_off_below_maximum_and_preset_owned() {
        for preset in PRESET_CYCLE {
            assert_eq!(
                GraphicsSettings::for_preset(*preset).zone_shadow_cast,
                *preset == QualityPreset::Maximum,
                "{preset:?} zone shadow casting drifted"
            );
        }
        let mut s = GraphicsSettings::default();
        assert_eq!(
            s.value_label(GraphicsField::ZoneShadowCast),
            "Off (Vanilla)"
        );
        s.cycle(GraphicsField::ZoneShadowCast, 1);
        assert!(s.zone_shadow_cast);
        assert_eq!(
            s.value_label(GraphicsField::ZoneShadowCast),
            "On (Enhanced)"
        );
        assert_eq!(
            s.preset,
            QualityPreset::Custom,
            "zone casting is the dominant town render cost, so it is a quality lever"
        );
        s.cycle(GraphicsField::Preset, 1);
        assert!(
            !s.zone_shadow_cast,
            "picking a preset turns zone casting back off"
        );
    }

    #[test]
    fn config_preferences_survive_graphics_presets_and_reset() {
        let mut settings = GraphicsSettings::default();
        for field in config_fields() {
            assert!(!graphics_fields().contains(&field));
            settings.cycle(field, 1);
        }
        let preferences = (
            settings.minimap_radar,
            settings.ui_scale,
            settings.chat_layout,
            settings.debug_chat,
            settings.vibration,
        );
        assert_eq!(settings.preset, QualityPreset::Low);
        settings.cycle(GraphicsField::Preset, 1);
        assert_eq!(
            (
                settings.minimap_radar,
                settings.ui_scale,
                settings.chat_layout,
                settings.debug_chat,
                settings.vibration
            ),
            preferences
        );
        settings.reset_to_minimum();
        assert_eq!(settings.preset, QualityPreset::Minimum);
        assert_eq!(
            (
                settings.minimap_radar,
                settings.ui_scale,
                settings.chat_layout,
                settings.debug_chat,
                settings.vibration
            ),
            preferences
        );
    }

    #[test]
    fn chat_layout_cycles_persists_and_defaults_for_old_settings() {
        let mut settings = GraphicsSettings::default();
        assert_eq!(settings.chat_layout, ChatLayout::Unified);
        for expected in [
            ChatLayout::Tabbed,
            ChatLayout::Vertical,
            ChatLayout::SideBySide,
            ChatLayout::Unified,
        ] {
            settings.cycle(GraphicsField::ChatLayout, 1);
            assert_eq!(settings.chat_layout, expected);
            let json = serde_json::to_string(&settings).unwrap();
            assert_eq!(
                serde_json::from_str::<GraphicsSettings>(&json)
                    .unwrap()
                    .chat_layout,
                expected
            );
        }
        let mut old = serde_json::to_value(&settings).unwrap();
        old.as_object_mut().unwrap().remove("chat_layout");
        assert_eq!(
            serde_json::from_value::<GraphicsSettings>(old)
                .unwrap()
                .chat_layout,
            ChatLayout::Unified
        );
    }

    #[test]
    fn debug_chat_is_opt_in_and_persists_independently() {
        let mut settings = GraphicsSettings::default();
        assert!(!settings.debug_chat);
        settings.cycle(GraphicsField::DebugChat, 1);
        assert!(settings.debug_chat);
        let mut saved = serde_json::to_value(&settings).unwrap();
        assert!(
            serde_json::from_value::<GraphicsSettings>(saved.clone())
                .unwrap()
                .debug_chat
        );
        saved.as_object_mut().unwrap().remove("debug_chat");
        assert!(
            !serde_json::from_value::<GraphicsSettings>(saved)
                .unwrap()
                .debug_chat
        );
    }

    #[test]
    fn reset_returns_to_minimum() {
        let mut s = GraphicsSettings::for_preset(QualityPreset::High);
        s.bloom_intensity = 0.16;
        s.zone_shadow_cast = true;
        s.dynamic_lights = DynamicLights::Enhanced;
        s.preset = QualityPreset::Custom;
        s.reset_to_minimum();
        assert_eq!(s, GraphicsSettings::for_preset(QualityPreset::Minimum));
    }

    #[test]
    fn presets_are_dof_and_taa_free_below_maximum() {
        for &preset in PRESET_CYCLE {
            let s = GraphicsSettings::for_preset(preset);
            assert_eq!(
                s.depth_of_field,
                preset == QualityPreset::Maximum,
                "{preset:?} DoF drifted"
            );
            assert_ne!(
                s.anti_aliasing,
                AaMode::Taa,
                "{preset:?} must not default to TAA (forces a prepass)"
            );
        }
    }

    #[test]
    fn depth_of_field_flips_the_quality_tier() {
        let mut s = GraphicsSettings::default();
        s.cycle(GraphicsField::DepthOfField, 1);
        assert!(s.depth_of_field);
        assert_eq!(s.preset, QualityPreset::Custom, "DoF is a quality knob");
    }

    #[test]
    fn depth_of_field_toggles() {
        let mut s = GraphicsSettings::default();
        assert_eq!(s.value_label(GraphicsField::DepthOfField), "Off (Vanilla)");
        s.cycle(GraphicsField::DepthOfField, 1);
        assert!(s.depth_of_field);
        assert_eq!(s.value_label(GraphicsField::DepthOfField), "On (Enhanced)");
    }

    #[test]
    fn dof_aperture_cycles_through_f_stops() {
        let mut s = GraphicsSettings::default();
        assert_eq!(s.value_label(GraphicsField::DofAperture), "f/2.8");
        assert!(DOF_APERTURE_SLOTS.contains(&DEFAULT_DOF_APERTURE));
        s.cycle(GraphicsField::DofAperture, 1);
        assert_eq!(s.dof_aperture_f_stops, 4.0);
        assert_eq!(
            s.preset,
            QualityPreset::Custom,
            "aperture is a quality knob"
        );
        s.cycle(GraphicsField::DofAperture, -1);
        assert_eq!(s.dof_aperture_f_stops, 2.8);
    }

    #[test]
    fn preset_cycle_resets_dof_to_the_tier_default() {
        let mut s = GraphicsSettings::default();
        s.cycle(GraphicsField::DepthOfField, 1);

        s.cycle(GraphicsField::Preset, 1);
        assert_eq!(s.preset, QualityPreset::Low);
        assert!(
            !s.depth_of_field,
            "preset cycle reset DoF to the tier default"
        );
    }

    #[test]
    fn advanced_fields_are_exactly_the_indented_knobs() {
        let advanced: Vec<_> = graphics_fields()
            .iter()
            .copied()
            .filter(|f| f.is_advanced())
            .collect();
        assert_eq!(advanced.len(), 3, "advanced set drifted: {advanced:?}");
        // Every advanced field is an indented child row ("  …"); no basic field is.
        for f in graphics_fields() {
            assert_eq!(
                f.is_advanced(),
                f.label().starts_with("  "),
                "{f:?}: is_advanced disagrees with its indented label"
            );
        }
    }

    #[test]
    fn actor_arrival_is_explicit_persisted_and_independent_of_presets() {
        let mut settings = GraphicsSettings::default();
        assert!(!settings.enhanced_actor_arrival);
        let preset = settings.preset;
        settings.cycle(GraphicsField::ActorArrival, 1);
        assert!(settings.enhanced_actor_arrival);
        assert_eq!(settings.preset, preset);
        settings.cycle(GraphicsField::Preset, 1);
        assert!(settings.enhanced_actor_arrival);
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            serde_json::from_str::<GraphicsSettings>(&json).unwrap(),
            settings
        );
        settings.cycle(GraphicsField::ActorArrival, -1);
        assert!(!settings.enhanced_actor_arrival);
        let mut old = serde_json::to_value(&settings).unwrap();
        old.as_object_mut()
            .unwrap()
            .remove("enhanced_actor_arrival");
        assert!(
            !serde_json::from_value::<GraphicsSettings>(old)
                .unwrap()
                .enhanced_actor_arrival
        );
    }

    #[test]
    fn zone_line_display_cycles_three_modes_orthogonal_to_tier() {
        let mut s = GraphicsSettings::default();
        assert_eq!(s.zone_line_display, ZoneLineDisplay::Off);
        assert_eq!(
            s.value_label(GraphicsField::ZoneLineDisplay),
            "Off (Vanilla)"
        );

        s.cycle(GraphicsField::ZoneLineDisplay, 1);
        assert_eq!(s.zone_line_display, ZoneLineDisplay::Pillar);
        assert_eq!(s.preset, QualityPreset::Low, "display ⟂ quality tier");

        s.cycle(GraphicsField::ZoneLineDisplay, 1);
        assert_eq!(s.zone_line_display, ZoneLineDisplay::Gate);
        s.cycle(GraphicsField::ZoneLineDisplay, 1);
        assert_eq!(s.zone_line_display, ZoneLineDisplay::Off, "wrapped");
        s.cycle(GraphicsField::ZoneLineDisplay, -1);
        assert_eq!(s.zone_line_display, ZoneLineDisplay::Gate, "wrapped back");
    }

    #[test]
    fn preset_cycle_preserves_zone_line_display() {
        let mut s = GraphicsSettings::default();
        s.cycle(GraphicsField::ZoneLineDisplay, 1);
        assert_eq!(s.zone_line_display, ZoneLineDisplay::Pillar);
        s.cycle(GraphicsField::Preset, 1);
        assert_eq!(
            s.zone_line_display,
            ZoneLineDisplay::Pillar,
            "preset cycle kept the zone-line mode"
        );
    }

    #[test]
    fn render_scale_defaults_to_full_and_is_a_quality_lever() {
        let mut s = GraphicsSettings::default();
        assert!((s.render_scale - 1.0).abs() < 1e-6);
        assert_eq!(s.value_label(GraphicsField::RenderScale), "100%");
        assert!(!s.wants_render_scale(), "100% is the no-op native path");

        s.cycle(GraphicsField::RenderScale, -1);
        assert!(s.render_scale < 1.0, "stepped below native");
        assert!(s.wants_render_scale());
        assert_eq!(
            s.preset,
            QualityPreset::Custom,
            "render scale is a quality knob"
        );

        // Wraps and remains slot-aligned in both directions.
        let mut s = GraphicsSettings::default();
        s.cycle(GraphicsField::RenderScale, 1);
        assert!(s.render_scale > 1.0, "stepped into supersampling");
        assert_eq!(s.value_label(GraphicsField::RenderScale), "125%");
    }

    #[test]
    fn effect_fields_survive_json_roundtrip() {
        let s = GraphicsSettings {
            depth_of_field: true,
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: GraphicsSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
    }

    #[test]
    fn dlss_rows_refuse_while_unsupported() {
        let mut s = GraphicsSettings::default();
        assert!(!s.dlss_supported, "capability starts undetected");
        assert_eq!(s.value_label(GraphicsField::Dlss), "N/A");
        assert_eq!(s.value_label(GraphicsField::DlssQuality), "N/A");

        s.cycle(GraphicsField::Dlss, 1);
        assert!(!matches!(s.anti_aliasing, AaMode::Dlss));
        s.cycle(GraphicsField::DlssQuality, 1);
        assert_eq!(s.dlss_quality, DlssQuality::Auto);
        assert_eq!(s.preset, QualityPreset::Low);

        s.anti_aliasing = AaMode::Off;
        for _ in 0..AA_SLOTS.len() {
            s.cycle(GraphicsField::AntiAliasing, 1);
            assert!(!matches!(s.anti_aliasing, AaMode::Dlss));
        }
    }

    #[test]
    fn dlss_gate_off_by_default_keeps_everything_na() {
        let mut s = GraphicsSettings {
            dlss_supported: true,
            ..Default::default()
        };
        assert!(!s.dlss_selectable(), "gate defaults to off");
        assert_eq!(s.value_label(GraphicsField::Dlss), "N/A");
        assert_eq!(s.value_label(GraphicsField::DlssQuality), "N/A");

        s.cycle(GraphicsField::Dlss, 1);
        assert!(!matches!(s.anti_aliasing, AaMode::Dlss));
        assert_eq!(
            s.preset,
            QualityPreset::Low,
            "refused cycle must not dirty preset"
        );

        s.anti_aliasing = AaMode::Dlss;
        assert!(!s.dlss_active());
        assert_eq!(s.value_label(GraphicsField::AntiAliasing), "DLSS (N/A)");

        s.dlss_menu_enabled = true;
        assert!(s.dlss_selectable());
        assert!(s.dlss_active(), "gate + capability + Dlss mode => active");
        assert_eq!(s.value_label(GraphicsField::Dlss), "On");

        s.dlss_menu_enabled = false;
        assert!(!s.dlss_active());
    }

    #[test]
    fn retail_gates_survive_preset_cycle_and_reset() {
        let mut s = GraphicsSettings {
            dlss_menu_enabled: true,
            mob_hp_under: true,
            ..Default::default()
        };
        s.cycle(GraphicsField::Preset, 1);
        assert!(
            s.dlss_menu_enabled && s.mob_hp_under,
            "preset cycle kept the gates"
        );
        s.reset_to_minimum();
        assert!(
            s.dlss_menu_enabled && s.mob_hp_under,
            "menu reset kept the gates"
        );
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn dlss_toggle_and_cycler_when_supported() {
        let mut s = GraphicsSettings {
            dlss_supported: true,
            dlss_menu_enabled: true,
            ..Default::default()
        };
        assert_eq!(s.value_label(GraphicsField::Dlss), "Off");

        s.cycle(GraphicsField::Dlss, 1);
        assert!(matches!(s.anti_aliasing, AaMode::Dlss));
        assert!(s.dlss_active());
        assert_eq!(s.value_label(GraphicsField::Dlss), "On");
        assert_eq!(
            s.value_label(GraphicsField::AntiAliasing),
            "DLSS (Enhanced)"
        );
        assert_eq!(s.msaa(), Msaa::Off, "DLSS implies multisampling off");
        assert!(!s.wants_taa(), "DLSS implies TAA off");

        let scale_before = s.render_scale;
        s.cycle(GraphicsField::RenderScale, 1);
        assert_eq!(s.render_scale, scale_before);
        assert_eq!(s.value_label(GraphicsField::RenderScale), "DLSS");

        s.cycle(GraphicsField::Dlss, 1);
        assert!(matches!(s.anti_aliasing, AaMode::Off));

        s.anti_aliasing = AaMode::Taa;
        s.cycle(GraphicsField::AntiAliasing, 1);
        assert!(matches!(s.anti_aliasing, AaMode::Off));
    }

    #[test]
    fn dlss_quality_cycles_and_survives_preset_and_reset() {
        let mut s = GraphicsSettings {
            dlss_supported: true,
            dlss_menu_enabled: true,
            ..Default::default()
        };
        s.cycle(GraphicsField::Dlss, 1);
        s.cycle(GraphicsField::DlssQuality, 1);
        assert_eq!(s.dlss_quality, DlssQuality::Dlaa);

        s.cycle(GraphicsField::Preset, 1);
        assert!(s.dlss_active(), "preset cycle kept DLSS on");
        assert_eq!(s.dlss_quality, DlssQuality::Dlaa);
        assert!(s.dlss_supported);

        s.reset_dlss_config();
        assert_eq!(s.dlss_quality, DlssQuality::Auto);
        assert!(s.dlss_active(), "config reset left on/off alone");

        s.reset_to_minimum();
        assert!(!matches!(s.anti_aliasing, AaMode::Dlss));
        assert!(s.dlss_supported, "reset preserved capability");
        assert!(s.dlss_menu_enabled, "reset preserved the Retail+ gate");
    }

    #[test]
    fn ui_never_says_retail() {
        let mut s = GraphicsSettings {
            dlss_supported: true,
            dlss_menu_enabled: true,
            ..Default::default()
        };
        let pages = [graphics_fields(), config_fields(), dlss_config_fields()];
        for page in &pages {
            for &f in page {
                for _ in 0..CYCLE_SWEEP_STEPS {
                    for text in [f.label().to_string(), s.value_label(f)] {
                        assert!(
                            !text.to_lowercase().contains("retail"),
                            "{f:?} renders {text:?}"
                        );
                    }
                    s.cycle(f, 1);
                }
            }
        }
        for section in GRAPHICS_SECTIONS
            .iter()
            .chain(CONFIG_SECTIONS)
            .chain(DLSS_CONFIG_SECTIONS)
        {
            assert!(
                !section.header.to_lowercase().contains("retail"),
                "section header {:?}",
                section.header
            );
        }
    }

    #[test]
    fn parity_tags_come_from_the_shared_constants() {
        assert_eq!(Parity::Vanilla.tag(), Some(VANILLA));
        assert_eq!(Parity::Enhanced.tag(), Some(ENHANCED));
        assert_eq!(Parity::Reduced.tag(), Some(REDUCED));
        assert_eq!(Parity::Neutral.tag(), None);
        assert_eq!(
            BoolParity::VanillaOff.of(false),
            Parity::Vanilla,
            "the retail client anti-aliases nothing and draws no zone shadow map"
        );
        assert_eq!(BoolParity::VanillaOff.of(true), Parity::Enhanced);
        assert_eq!(BoolParity::VanillaOn.of(false), Parity::Reduced);
        assert_eq!(AaMode::Off.parity(), Parity::Vanilla);
        assert_eq!(parity_label("Fade", Parity::Vanilla), "Fade (Vanilla)");
        assert_eq!(parity_label("60 fps", Parity::Neutral), "60 fps");
    }

    #[test]
    fn toggle_rows_read_on_or_off_in_title_case() {
        let s = GraphicsSettings::default();
        for &f in &[
            GraphicsField::CameraSpring,
            GraphicsField::VSync,
            GraphicsField::Fullscreen,
            GraphicsField::DebugChat,
        ] {
            let value = s.value_label(f);
            let head = value.split(' ').next().unwrap_or_default();
            assert!(
                head == "On" || head == "Off",
                "{f:?} reads {value:?}; toggle rows use On/Off, never on/off"
            );
        }
    }

    /// A row that reads N/A on every build and cycles nothing is a dead
    /// placeholder, not an option: anything on this page responds once DLSS is
    /// selectable.
    #[test]
    fn every_dlss_config_row_is_live() {
        let mut s = GraphicsSettings {
            dlss_supported: true,
            dlss_menu_enabled: true,
            ..Default::default()
        };
        for f in dlss_config_fields() {
            let before = s.clone();
            s.cycle(f, 1);
            if s.nr_selectable() || f == GraphicsField::DlssQuality {
                assert_ne!(s, before, "{f:?} is inert while selectable");
            }
        }
    }

    #[test]
    #[cfg(all(target_os = "windows", feature = "enhanced-neural-uplift"))]
    fn neural_uplift_rows_are_live_when_supported() {
        let mut s = GraphicsSettings::default();
        assert_eq!(s.value_label(GraphicsField::DlssNeuralUplift), "N/A");
        s.cycle(GraphicsField::DlssNeuralUplift, 1);
        assert!(
            !s.neural_uplift,
            "an unsupported build refuses to cycle the toggle"
        );

        s.dlss_supported = true;
        s.dlss_menu_enabled = true;
        assert_eq!(s.value_label(GraphicsField::DlssNeuralUplift), "Off");
        assert!(!s.nr_active());

        s.cycle(GraphicsField::DlssNeuralUplift, 1);
        assert!(s.neural_uplift);
        assert!(
            !s.nr_active(),
            "NR is a DLSS-family effect: the toggle alone, outside Dlss mode, stays off"
        );

        s.anti_aliasing = AaMode::Dlss;
        assert!(s.nr_active(), "toggle + support + Dlss mode => nr_active");
        assert_eq!(s.value_label(GraphicsField::DlssNeuralUplift), "On");

        s.anti_aliasing = AaMode::Msaa4;
        assert!(
            !s.nr_active(),
            "leaving Dlss mode turns NR off even with the toggle on"
        );

        assert!(
            (s.nr_intensity - 1.01).abs() < 1e-6,
            "default NR intensity is the addon's 1.01"
        );
        s.cycle(GraphicsField::DlssNrIntensity, 1);
        assert!(
            (s.nr_intensity - 1.25).abs() < 1e-6,
            "the knob cycles to its next slot"
        );

        s.cycle(GraphicsField::Preset, 1);
        assert!(
            s.neural_uplift && (s.nr_intensity - 1.25).abs() < 1e-6,
            "a preset cycle outside Dlss mode leaves the NR toggle and knob state alone"
        );
        assert!(
            !matches!(s.anti_aliasing, AaMode::Dlss),
            "the preset applies its own AA"
        );
        assert!(
            !s.nr_active(),
            "outside Dlss mode the preset cycle leaves NR off"
        );

        s.anti_aliasing = AaMode::Dlss;
        s.cycle(GraphicsField::Preset, 1);
        assert!(
            matches!(s.anti_aliasing, AaMode::Dlss),
            "presets carry the Dlss mirror over"
        );
        assert!(
            s.nr_active(),
            "NR stays active across a preset cycle inside DLSS mode"
        );

        s.anti_aliasing = AaMode::Msaa4;
        s.cycle(GraphicsField::Dlss, 1);
        s.reset_dlss_config();
        assert!(!s.neural_uplift);
        assert!((s.nr_intensity - 1.01).abs() < 1e-6);
        assert!(
            matches!(s.anti_aliasing, AaMode::Dlss),
            "reset left SR on/off alone"
        );

        let s2 = GraphicsSettings {
            neural_uplift: true,
            ..Default::default()
        };
        assert!(
            !s2.nr_active(),
            "a json-set toggle without a supported build stays inert"
        );
    }

    #[test]
    #[cfg(not(all(target_os = "windows", feature = "enhanced-neural-uplift")))]
    fn neural_uplift_is_unavailable_without_supported_build() {
        let mut settings = GraphicsSettings {
            dlss_supported: true,
            dlss_menu_enabled: true,
            anti_aliasing: AaMode::Dlss,
            neural_uplift: true,
            ..Default::default()
        };
        let json = serde_json::to_string(&settings).unwrap();
        settings = serde_json::from_str(&json).unwrap();
        settings.dlss_supported = true;
        assert!(settings.neural_uplift);
        assert!(settings.dlss_active());
        assert!(!settings.nr_selectable());
        assert!(!settings.nr_active());
        for field in [
            GraphicsField::DlssNeuralUplift,
            GraphicsField::DlssNrIntensity,
            GraphicsField::DlssNrLocalTone,
            GraphicsField::DlssNrStructure,
        ] {
            assert_eq!(settings.value_label(field), "N/A");
            let before = settings.clone();
            settings.cycle(field, 1);
            assert_eq!(settings, before);
        }
    }

    #[test]
    fn neural_uplift_is_off_in_every_preset() {
        for preset in [
            QualityPreset::Minimum,
            QualityPreset::Low,
            QualityPreset::Medium,
            QualityPreset::High,
            QualityPreset::Ultra,
            QualityPreset::Custom,
        ] {
            let settings = GraphicsSettings::for_preset(preset);
            assert!(!settings.neural_uplift, "{preset:?}");
            assert!(!settings.nr_active(), "{preset:?}");
        }
    }

    #[test]
    fn dlss_mode_in_json_is_inert_on_default_builds() {
        // A graphics.json written by a dlss build round-trips: the mode
        // deserializes, but with capability undetected everything reads N/A
        // and dlss_active is false — pure no-op.
        let s = GraphicsSettings {
            anti_aliasing: AaMode::Dlss,
            dlss_quality: DlssQuality::Performance,
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: GraphicsSettings = serde_json::from_str(&json).unwrap();
        assert!(matches!(back.anti_aliasing, AaMode::Dlss));
        assert_eq!(back.dlss_quality, DlssQuality::Performance);
        assert!(!back.dlss_supported, "serde(skip) field never persists");
        assert!(!back.dlss_active());
        assert_eq!(back.value_label(GraphicsField::AntiAliasing), "DLSS (N/A)");
    }
    #[test]
    fn exclusive_override_does_not_change_persisted_preferences() {
        let mut app = App::new();
        let settings = GraphicsSettings {
            fullscreen: false,
            windowed_fullscreen: true,
            ..default()
        };
        app.insert_resource(settings.clone())
            .insert_resource(FullscreenOverride(true))
            .add_systems(Update, apply_fullscreen_system);
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.update();
        assert!(matches!(
            app.world().get::<Window>(window).unwrap().mode,
            bevy::window::WindowMode::Fullscreen(..)
        ));
        assert_eq!(*app.world().resource::<GraphicsSettings>(), settings);
        app.world_mut().resource_mut::<FullscreenOverride>().0 = false;
        app.update();
        assert!(matches!(
            app.world().get::<Window>(window).unwrap().mode,
            bevy::window::WindowMode::Windowed
        ));
    }

    /// Levers whose Reference value differs from an Enhanced cell. Every other
    /// field of a Reference cell equals the Enhanced cell of the same level.
    fn assert_reference_levers(s: &GraphicsSettings, context: &str) {
        assert_eq!(s.fidelity, FidelityMode::Reference, "{context}");
        assert_eq!(
            s.dynamic_lights,
            DynamicLights::Vanilla,
            "{context}: Reference keeps the authored zone lamps"
        );
        assert_eq!(s.anti_aliasing, AaMode::Off, "{context}");
        assert!(!s.neural_uplift, "{context}");
        assert_eq!(s.texture_filtering, TextureFiltering::Vanilla, "{context}");
        assert!(s.bloom_intensity <= 1e-3, "{context}");
        assert!(!s.volumetric_fog, "{context}");
        assert!(
            s.draw_distance_scale <= ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
            "{context}: Clipping Plane tops out at the authored distance"
        );
        assert!(s.draw_distance_scale >= 0.5, "{context}");
        assert_eq!(s.fov_deg, DEFAULT_FOV_DEG, "{context}");
        assert_eq!(
            s.character_render_path,
            CharacterRenderPath::FfxiFaithful,
            "{context}"
        );
        assert!(!s.realistic_character_lighting, "{context}");
        assert!(!s.character_shadow_cast, "{context}");
        assert!(!s.zone_shadow_cast, "{context}");
        assert!(!s.depth_of_field, "{context}");
        assert!(!s.enhanced_actor_arrival, "{context}");
        assert!(s.is_reference_clean(), "{context}");
    }

    #[test]
    fn preset_table_covers_both_axes_and_reference_keeps_lamps_at_every_level() {
        for &preset in PRESET_CYCLE {
            let enhanced = GraphicsSettings::for_level(preset, FidelityMode::Enhanced);
            let reference = GraphicsSettings::for_level(preset, FidelityMode::Reference);
            assert_eq!(enhanced, GraphicsSettings::for_preset(preset), "{preset:?}");
            assert_eq!(enhanced.fidelity, FidelityMode::Enhanced, "{preset:?}");
            assert_eq!(reference.preset, preset);
            assert_reference_levers(&reference, &format!("Reference {preset:?}"));
            assert_eq!(
                reference,
                GraphicsSettings {
                    draw_distance_scale: ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
                    ..enhanced.reference_clamped()
                },
                "{preset:?}"
            );
            // Cost levers and reference Config fields follow the quality level
            // on both axes.
            assert_eq!(reference.shadow_map_size, enhanced.shadow_map_size);
            assert_eq!(
                reference.shadow_cascade_count,
                enhanced.shadow_cascade_count
            );
            assert_eq!(reference.shadow_max_distance, enhanced.shadow_max_distance);
            assert_eq!(reference.fog_step_count, enhanced.fog_step_count);
            assert_eq!(reference.model_light_count, enhanced.model_light_count);
            assert_eq!(
                reference.faithful_shadow_receive,
                enhanced.faithful_shadow_receive
            );
            assert_eq!(reference.render_scale, enhanced.render_scale);
            assert_eq!(
                reference.draw_distance_scale,
                ffxi_dat::mzb::RETAIL_DRAW_DISTANCE_SCALE,
                "{preset:?}: cells keep the full Clipping Plane distance"
            );
        }
        let lowest = GraphicsSettings::for_level(QualityPreset::Minimum, FidelityMode::Reference);
        assert_eq!(lowest.dynamic_lights, DynamicLights::Vanilla);
        assert_eq!(
            GraphicsSettings::default(),
            GraphicsSettings::for_level(QualityPreset::Low, FidelityMode::Reference)
        );
    }

    #[test]
    fn enhanced_levels_keep_the_pre_axis_preset_values() {
        use AaMode::*;
        use DynamicLights as L;
        use TextureFiltering as T;
        // (level, lights, AA, filtering, bloom, draw distance, character cast,
        // zone cast, DoF, volumetric fog, shadow map, model lights, receive)
        #[rustfmt::skip]
        let table = [
            (QualityPreset::Minimum, L::Off, Off, T::Vanilla, 0.0, 0.5, false, false, false, false, 1024, 4, false),
            (QualityPreset::Low, L::Vanilla, Off, T::Vanilla, 0.0, 1.0, false, false, false, false, 1024, 8, true),
            (QualityPreset::Medium, L::Vanilla, Msaa4, T::Aniso2x, 0.04, 1.0, false, false, false, false, 2048, 8, true),
            (QualityPreset::High, L::Vanilla, Msaa4, T::Aniso4x, 0.08, 1.0, true, false, false, false, 2048, 8, true),
            (QualityPreset::Ultra, L::Enhanced, Msaa8, T::Aniso8x, 0.12, 1.5, true, false, false, true, 4096, 12, true),
            (QualityPreset::Maximum, L::Enhanced, Msaa8, T::Aniso16x, 0.16, 2.0, true, true, true, true, 4096, 16, true),
        ];
        for (preset, lights, aa, tf, bloom, draw, cast, zone, dof, fog, map, model, receive) in
            table
        {
            let s = GraphicsSettings::for_level(preset, FidelityMode::Enhanced);
            assert_eq!(s.dynamic_lights, lights, "{preset:?}");
            assert_eq!(s.anti_aliasing, aa, "{preset:?}");
            assert_eq!(s.texture_filtering, tf, "{preset:?}");
            assert_eq!(s.bloom_intensity, bloom, "{preset:?}");
            assert_eq!(s.draw_distance_scale, draw, "{preset:?}");
            assert_eq!(s.character_shadow_cast, cast, "{preset:?}");
            assert_eq!(s.zone_shadow_cast, zone, "{preset:?}");
            assert_eq!(s.depth_of_field, dof, "{preset:?}");
            assert_eq!(s.volumetric_fog, fog, "{preset:?}");
            assert_eq!(s.shadow_map_size, map, "{preset:?}");
            assert_eq!(s.model_light_count, model, "{preset:?}");
            assert_eq!(s.faithful_shadow_receive, receive, "{preset:?}");
        }
    }

    #[test]
    fn both_axes_are_selectable_from_the_quality_section() {
        let quality = &GRAPHICS_SECTIONS[0];
        assert_eq!(quality.header, "Quality");
        assert_eq!(
            quality.fields,
            &[GraphicsField::Preset, GraphicsField::Fidelity]
        );
        let mut s = GraphicsSettings::default();
        assert_eq!(s.value_label(GraphicsField::Fidelity), VANILLA);
        for _ in 0..PRESET_CYCLE.len() {
            s.cycle(GraphicsField::Preset, 1);
            assert_reference_levers(&s, &format!("after cycling to {:?}", s.preset));
            let cell = GraphicsSettings::for_level(s.preset, FidelityMode::Reference);
            assert_eq!(s.draw_distance_scale, cell.draw_distance_scale);
            assert_eq!(s.shadow_map_size, cell.shadow_map_size);
        }
        let mut s = GraphicsSettings::for_level(QualityPreset::Minimum, FidelityMode::Reference);
        s.cycle(GraphicsField::Fidelity, 1);
        assert_eq!(s.value_label(GraphicsField::Fidelity), ENHANCED);
        assert_eq!(s, GraphicsSettings::for_preset(QualityPreset::Minimum));
        s.cycle(GraphicsField::Fidelity, -1);
        assert_eq!(
            s,
            GraphicsSettings::for_level(QualityPreset::Minimum, FidelityMode::Reference)
        );
        s.cycle(GraphicsField::Fidelity, 0);
        assert_eq!(
            s.fidelity,
            FidelityMode::Reference,
            "a zero step changes nothing"
        );
    }

    #[test]
    fn preset_and_fidelity_cycles_keep_user_preferences() {
        let mut s = GraphicsSettings::for_level(QualityPreset::High, FidelityMode::Enhanced);
        s.ui_scale = 1.5;
        s.fps_cap = 30;
        s.vsync = false;
        s.enhanced_actor_arrival = true;
        s.cycle(GraphicsField::Fidelity, 1);
        assert_eq!((s.ui_scale, s.fps_cap, s.vsync), (1.5, 30, false));
        assert!(
            !s.enhanced_actor_arrival,
            "Reference omits the arrival enhancement"
        );
        s.cycle(GraphicsField::Preset, -1);
        assert_eq!(s.preset, QualityPreset::Medium);
        assert_eq!((s.ui_scale, s.fps_cap, s.vsync), (1.5, 30, false));
        assert_reference_levers(&s, "Reference Medium");
    }

    #[test]
    fn leaving_the_reference_clamp_switches_to_enhanced() {
        let reference = GraphicsSettings::default();

        // A cost lever or a reference Config field keeps the Reference axis.
        let mut s = reference.clone();
        s.cycle(GraphicsField::ShadowMapSize, 1);
        assert_eq!(
            (s.preset, s.fidelity),
            (QualityPreset::Custom, FidelityMode::Reference)
        );
        let mut s = reference.clone();
        s.cycle(GraphicsField::DrawDistanceScale, -1);
        assert_eq!(s.fidelity, FidelityMode::Reference);
        let mut s = reference.clone();
        s.cycle(GraphicsField::CharacterShadowReceive, 1);
        assert_eq!(s.fidelity, FidelityMode::Reference);

        // Enhancements and reductions leave it.
        for (field, delta) in [
            (GraphicsField::DynamicLights, 1),
            (GraphicsField::DynamicLights, -1),
            (GraphicsField::DrawDistanceScale, 1),
            (GraphicsField::AntiAliasing, 1),
            (GraphicsField::TextureFiltering, 1),
            (GraphicsField::BloomIntensity, 1),
            (GraphicsField::VolumetricFog, 1),
            (GraphicsField::DepthOfField, 1),
            (GraphicsField::ZoneShadowCast, 1),
            (GraphicsField::CharacterShadowCast, 1),
            (GraphicsField::CharacterLighting, 1),
            (GraphicsField::ActorArrival, 1),
            (GraphicsField::Fov, 1),
        ] {
            let mut s = reference.clone();
            s.cycle(field, delta);
            assert_eq!(s.fidelity, FidelityMode::Enhanced, "{field:?} {delta}");
        }

        // A direct write is reconciled the same way.
        let mut s = reference.clone();
        s.dynamic_lights = DynamicLights::Off;
        s.reconcile_fidelity();
        assert_eq!(s.fidelity, FidelityMode::Enhanced);

        // Custom selects Reference by clamping its levers, keeping the rest.
        let mut s = GraphicsSettings::for_level(QualityPreset::Ultra, FidelityMode::Enhanced);
        s.cycle(GraphicsField::ShadowMapSize, -1);
        assert_eq!(s.preset, QualityPreset::Custom);
        let custom = s.clone();
        s.cycle(GraphicsField::Fidelity, 1);
        assert_eq!(s.preset, QualityPreset::Custom);
        assert_eq!(s, custom.reference_clamped());
        assert_reference_levers(&s, "Reference Custom");
        s.cycle(GraphicsField::Fidelity, 1);
        assert_eq!(s.fidelity, FidelityMode::Enhanced);
        assert_eq!(s.shadow_map_size, custom.shadow_map_size);
    }

    #[test]
    fn reset_keeps_the_fidelity_axis() {
        let mut s = GraphicsSettings::for_level(QualityPreset::High, FidelityMode::Reference);
        s.reset_to_minimum();
        assert_eq!(
            s,
            GraphicsSettings::for_level(QualityPreset::Minimum, FidelityMode::Reference)
        );
    }

    #[test]
    fn graphics_json_from_before_the_fidelity_axis_migrates() {
        fn legacy(s: &GraphicsSettings) -> GraphicsSettings {
            let mut v = serde_json::to_value(s).unwrap();
            assert!(v.as_object_mut().unwrap().remove("fidelity").is_some());
            let mut old: GraphicsSettings = serde_json::from_value(v).unwrap();
            old.adopt_legacy_preset();
            old
        }
        for &preset in PRESET_CYCLE {
            let old = GraphicsSettings::for_preset(preset);
            let migrated = legacy(&old);
            if preset == QualityPreset::Minimum {
                assert_eq!(
                    migrated,
                    GraphicsSettings::for_level(preset, FidelityMode::Reference),
                    "old Minimum becomes Reference Minimum with lamps"
                );
            } else {
                assert_eq!(migrated, old, "{preset:?} keeps its levers on Enhanced");
            }
        }
        let mut custom = GraphicsSettings::for_preset(QualityPreset::Low);
        custom.preset = QualityPreset::Custom;
        custom.fps_cap = 60;
        let migrated = legacy(&custom);
        assert_eq!(migrated.fidelity, FidelityMode::Enhanced);
        assert_eq!(migrated.fps_cap, 60);
    }
}
