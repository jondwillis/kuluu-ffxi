//! Reflection colour of skinned actor parts.
//!
//! A mesh block can add a view-dependent colour on top of its lit base texture. The block
//! selects the lookup and its strength; the base texel's stored alpha weights it. The paired
//! record docs/character-reflection-colour-paired-implement-084c-w529-20261225.json confirms the
//! selectors and that the colour is added. It takes the strength from a static reading and does
//! not say how the reference makes the shared highlight's lookup. That lookup, with the turn into
//! the axes of the shadow light, is Kuluu's own and unverified: `skinned_ffxi.wesl`
//! (`reflection_coord`, `reflection_texel`).

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use ffxi_dat::texture::DecodedTexture;

/// Which texture lookup supplies the reflection colour of a part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReflectionMode {
    #[default]
    None,
    /// The shared highlight, looked up by the reflection vector. The view moves it, as recorded.
    /// The actor's shadow light moves it too, which is unverified.
    Cube,
    /// The actor's own environment texture, looked up by the camera-space normal.
    SphereMap,
}

impl ReflectionMode {
    /// The value of `FfxiInstance::reflection_mode`, which the shader compares.
    pub fn shader_value(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Cube => 1.0,
            Self::SphereMap => 2.0,
        }
    }
}

/// The reflection that one mesh block asks for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlockReflection {
    pub mode: ReflectionMode,
    /// Multiplies the stored base alpha (0 to 1). The product saturates before it scales the
    /// reflection colour.
    pub strength: f32,
}

impl BlockReflection {
    /// `custom_selector` is the block's own-texture flag. It wins over `spec_enabled`, but only
    /// on an actor that has an environment texture.
    pub fn select(
        custom_selector: bool,
        actor_has_environment: bool,
        spec_enabled: bool,
        spec_power: f32,
    ) -> Self {
        let mode = if custom_selector && actor_has_environment {
            ReflectionMode::SphereMap
        } else if spec_enabled {
            ReflectionMode::Cube
        } else {
            return Self::default();
        };
        Self {
            mode,
            strength: stage_strength(spec_power),
        }
    }

    /// A reflecting block draws every texel, because its base alpha is a reflection weight and
    /// not a cutout.
    pub fn covers_alpha(self) -> bool {
        self.mode != ReflectionMode::None
    }
}

/// The stage alpha is half the block power, truncated to a byte, and the stage doubles it.
fn stage_strength(spec_power: f32) -> f32 {
    2.0 * (spec_power * 0.5).trunc().clamp(0.0, 255.0) / 255.0
}

/// A reflection texture as the stage reads it: stored bytes without sRGB decoding, one level.
pub fn reflection_image(texture: &DecodedTexture) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: texture.width,
            height: texture.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        texture.stored_rgba(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

/// Stands in for the shared highlight until the DAT is read. It adds nothing.
pub fn black_reflection_image() -> Image {
    Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0, 0, 0, 0xFF],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::default(),
    )
}

#[cfg(test)]
mod tests;
