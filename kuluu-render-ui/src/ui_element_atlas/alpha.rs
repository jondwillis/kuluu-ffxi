use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::ui_render::prelude::UiMaterial;

use super::{UiElementQuad, ADDITIVE_BODY};

/// Original gamma-space alpha composition over a menu's sampled mean body.
#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct UiAlphaMaterial {
    #[uniform(0)]
    pub color: LinearRgba,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Handle<Image>,
    #[uniform(3)]
    pub body: Vec4,
}

impl UiAlphaMaterial {
    pub fn for_quad(quad: &UiElementQuad) -> Self {
        Self {
            color: quad.color.into(),
            texture: quad.image.clone(),
            body: ADDITIVE_BODY,
        }
    }
}

impl UiMaterial for UiAlphaMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_ui/ui_alpha.wesl".into()
    }
}
