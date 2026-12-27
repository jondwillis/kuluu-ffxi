//! The lights of the race movie's actor. The reference draws it with four
//! directional lights that turn with the camera, no ambient term and one
//! times the texture, unlike the actors of the world
//! (docs/character-creation-actor-light-implement-084c-w760-20261226.json).

use bevy::asset::embedded_asset;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::ShaderRef;
use ffxi_dat::creation_model::ModelMaterial;

/// Toward each light in view space, and its grey level in `w`.
const LIGHTS: [Vec4; 4] = [
    Vec4::new(0.781, 0.163, 0.607, 0.9),
    Vec4::new(-0.927, 0.133, 0.355, 0.45),
    Vec4::new(0.028, -0.472, 0.882, 0.15),
    Vec4::new(0.0, 0.0, 1.0, 0.45),
];

#[derive(Debug, Clone, Copy, ShaderType)]
struct ActorSurface {
    /// The colour the lights reach, and in `w` the texture alpha below which a
    /// pixel is cut.
    diffuse: Vec4,
    /// The colour that shows with no light.
    emissive: Vec4,
    lights: [Vec4; 4],
}

impl ActorSurface {
    /// A skin material shows its texture as stored; the others add their own
    /// colour to the lights they take.
    fn of(material: &ModelMaterial, cut: Option<f32>) -> Self {
        let shares = (!material.unlit).then_some((material.diffuse, material.emissive));
        Self::shaded(Vec3::from(material.tint), shares, cut)
    }

    /// `shares` are how much of the tint the lights reach and how much shows
    /// without them; a skin material has none.
    fn shaded(tint: Vec3, shares: Option<(f32, f32)>, cut: Option<f32>) -> Self {
        let (diffuse, emissive) = shares.map_or((Vec3::ZERO, Vec3::ONE), |(lit, own)| {
            (tint * lit, tint * own)
        });
        Self {
            diffuse: diffuse.extend(cut.unwrap_or(0.0)),
            emissive: emissive.extend(0.0),
            lights: LIGHTS,
        }
    }
}

/// The texture holds the file's bytes: the reference lights them as they are
/// stored, without a conversion to linear light.
#[derive(Asset, AsBindGroup, Debug, Clone, TypePath)]
pub(super) struct CreationActorMaterial {
    #[uniform(0)]
    surface: ActorSurface,
    #[texture(1)]
    #[sampler(2)]
    texture: Option<Handle<Image>>,
    cut: bool,
}

impl CreationActorMaterial {
    pub(super) fn new(
        material: &ModelMaterial,
        texture: Option<Handle<Image>>,
        cut: Option<f32>,
    ) -> Self {
        Self {
            surface: ActorSurface::of(material, cut),
            texture,
            cut: cut.is_some(),
        }
    }
}

impl Material for CreationActorMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu/view_native/launcher_ui/char_create_preview/creation_actor.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.cut {
            AlphaMode::Mask(self.surface.diffuse.w)
        } else {
            AlphaMode::Opaque
        }
    }

    /// The reference draws both sides and keeps the stored normal on the back.
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// The preview camera of the movie's actor. A tone curve would move the
/// stored colours.
pub(super) fn camera_colours() -> Tonemapping {
    Tonemapping::None
}

pub(super) fn register(app: &mut App) {
    embedded_asset!(app, "creation_actor.wesl");
    app.add_plugins(MaterialPlugin::<CreationActorMaterial>::default());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader's rule for one pixel, in stored bytes.
    fn shade(texel: [f32; 3], surface: ActorSurface, normal: Vec3) -> Vec3 {
        let sum: f32 = surface
            .lights
            .iter()
            .map(|light| light.w * normal.dot(light.truncate()).max(0.0))
            .sum();
        let light = surface.diffuse.truncate() * sum + surface.emissive.truncate();
        Vec3::from(texel) * light.min(Vec3::ONE)
    }

    fn lit(diffuse: f32, emissive: f32) -> ActorSurface {
        ActorSurface::shaded(Vec3::ONE, Some((diffuse, emissive)), None)
    }

    #[test]
    fn a_surface_facing_the_camera_shows_its_texture_at_full_strength() {
        let texel = [66.0, 61.0, 64.0];
        assert_eq!(shade(texel, lit(0.8, 0.0), Vec3::Z), Vec3::from(texel));
    }

    #[test]
    fn a_surface_facing_left_takes_the_left_light_alone() {
        let shown = shade([200.0; 3], lit(0.8, 0.0), Vec3::NEG_X);
        assert!(
            (shown.x - 200.0 * 0.8 * 0.45 * 0.927).abs() < 0.01,
            "{shown}"
        );
    }

    #[test]
    fn a_surface_facing_away_keeps_only_its_own_colour() {
        assert_eq!(shade([200.0; 3], lit(0.8, 0.0), Vec3::NEG_Z), Vec3::ZERO);
        assert_eq!(
            shade([200.0; 3], lit(0.8, 0.25), Vec3::NEG_Z),
            Vec3::splat(50.0)
        );
    }

    #[test]
    fn a_skin_material_shows_its_texture_from_every_side() {
        let skin = ActorSurface::shaded(Vec3::ONE, None, None);
        assert_eq!(shade([187.0; 3], skin, Vec3::NEG_Z), Vec3::splat(187.0));
    }

    #[test]
    fn only_a_cut_surface_asks_for_a_mask() {
        let mode = |cut| {
            CreationActorMaterial {
                surface: ActorSurface {
                    diffuse: Vec3::ONE.extend(cut),
                    ..lit(1.0, 0.0)
                },
                texture: None,
                cut: cut > 0.0,
            }
            .alpha_mode()
        };
        assert_eq!(mode(0.0), AlphaMode::Opaque);
        assert_eq!(mode(0.4), AlphaMode::Mask(0.4));
    }
}
