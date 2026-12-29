//! Builds the operator camera entity from the graphics settings.

use bevy::camera::{Camera3dDepthTextureUsage, Hdr};
use bevy::light::{ShadowFilteringMethod, VolumetricFog};
use bevy::post_process::bloom::{Bloom, BloomPrefilter};
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;

#[cfg(not(target_arch = "wasm32"))]
use bevy::anti_alias::taa::TemporalAntiAliasing;

#[cfg(not(target_arch = "wasm32"))]
use crate::graphics::settings::AaMode;
use crate::graphics::settings::GraphicsSettings;
use kuluu_render_core::view_camera::{OperatorCamera, WORLD_GIZMO_LAYER};

/// The operator camera's bloom. Only highlights above the threshold glow.
pub fn operator_bloom(intensity: f32) -> Bloom {
    Bloom {
        intensity,
        prefilter: BloomPrefilter {
            threshold: 1.0,
            threshold_softness: 0.4,
        },
        ..Bloom::NATURAL
    }
}

/// DLSS SR replaces both MSAA and TAA (settings.msaa() reports Off for
/// AaMode::Dlss, and dlss_active() is not true at the same time as wants_taa()).
/// The component's #[require] pulls in TemporalJitter, MipBias, DepthPrepass,
/// MotionVectorPrepass and Hdr automatically. The insert is gated on
/// dlss_active(), not the raw mode: with the runtime unsupported (or on a
/// default build, where this block does not compile at all) the camera comes
/// up plain and the menu shows DLSS (N/A).
///
/// `restore_view` is the pose and projection of the camera this one replaces.
/// A new projection has an aspect ratio of 1 until Bevy sizes it after
/// `Update`, and systems that read it in that frame draw at the wrong width.
pub fn build_operator_camera(
    commands: &mut Commands,
    settings: &GraphicsSettings,
    restore_view: Option<(Transform, Projection)>,
) {
    let (transform, projection) = restore_view.unwrap_or_else(|| {
        (
            Transform::from_xyz(0.0, 12.0, 18.0).looking_at(Vec3::ZERO, Vec3::Y),
            Projection::Perspective(PerspectiveProjection {
                far: crate::skybox::CAMERA_FAR,
                fov: settings.fov_deg.to_radians(),
                ..default()
            }),
        )
    });
    // Depth texture is allocated per (target, msaa) with the OR of every view's usage on
    // that target (bevy core_3d prepare_core_3d_depth_textures), and re-created when MSAA
    // toggles — so this flag follows the current sample count for free.
    let camera_3d = Camera3d {
        depth_texture_usages: Camera3dDepthTextureUsage::from(
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        ),
        ..Default::default()
    };

    let mut camera = commands.spawn((
        kuluu_render_core::components::InGameEntity,
        OperatorCamera,
        // Required for mesh picking under require_markers=true (kuluu-k929); the
        // render-scale path re-targets this same camera, so one marker covers
        // both native and off-screen scale.
        bevy::picking::mesh_picking::MeshPickingCamera,
        bevy::camera::visibility::RenderLayers::from_layers(&[0, WORLD_GIZMO_LAYER]),
        // The nameplate final pass reads this view's depth buffer to occlude plates
        // against walls. With MSAA on that read is a texture sample of the multi-sample
        // depth buffer (nameplate_final_pass.rs), which requires TEXTURE_BINDING — Bevy
        // only adds it for cameras carrying OcclusionCulling, so set it explicitly here.
        camera_3d,
        Hdr,
        settings.tonemapping(),
        ShadowFilteringMethod::Gaussian,
        settings.msaa(),
        operator_bloom(settings.bloom_intensity),
        projection,
        transform,
    ));

    if settings.volumetric_fog {
        camera.insert(VolumetricFog {
            step_count: settings.fog_step_count,

            ambient_intensity: 0.03,
            ambient_color: Color::srgb(0.85, 0.88, 1.0),
            jitter: 0.0,
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    if matches!(settings.anti_aliasing, AaMode::Taa) {
        camera.insert(TemporalAntiAliasing::default());
    }

    #[cfg(all(not(target_arch = "wasm32"), feature = "dlss"))]
    if settings.dlss_active() {
        camera.insert(bevy::anti_alias::dlss::Dlss::<
            bevy::anti_alias::dlss::DlssSuperResolutionFeature,
        > {
            perf_quality_mode: crate::graphics::dlss::to_bevy_quality(settings.dlss_quality),
            ..Default::default()
        });
    }
}
