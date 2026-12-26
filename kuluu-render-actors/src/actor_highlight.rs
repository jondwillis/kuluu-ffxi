//! Loads the highlight texture that every cube-reflecting actor part shares.

use bevy::prelude::*;
use ffxi_dat::{ChunkKind, DatRoot};
use kuluu_render_core::dat_root::SharedDatRoot;
use kuluu_render_gfx::action_assets::GLOBAL_EFFECT_DIR_FILE_ID;
use kuluu_render_gfx::actor_reflection::{black_reflection_image, reflection_image};
use kuluu_render_gfx::skinned_ffxi_material::{FfxiSkinnedMaterial, FfxiSkinnedMaterialCache};

/// The texture's name in the global effect file.
const HIGHLIGHT_NAME: &[u8; 16] = b"cubemap spec    ";

pub struct ActorHighlightPlugin;

impl Plugin for ActorHighlightPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, load_highlight);
    }
}

/// Registers a black texture on the first run, so that parts spawned before the DAT is read hold
/// the handle, and fills it once the DAT root is known.
fn load_highlight(
    mut cache: ResMut<FfxiSkinnedMaterialCache>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
    dat_root: Res<SharedDatRoot>,
    mut tried: Local<bool>,
) {
    if *tried {
        return;
    }
    let highlight = match cache.highlight() {
        Some(highlight) => highlight.clone(),
        None => {
            let highlight = images.add(black_reflection_image());
            cache.set_highlight(highlight.clone());
            highlight
        }
    };
    let Some(root) = dat_root.get() else {
        return;
    };
    *tried = true;
    let Some(image) = highlight_image(root) else {
        warn!("actor highlights off: no `cubemap spec` in file {GLOBAL_EFFECT_DIR_FILE_ID}");
        return;
    };
    if let Some(mut slot) = images.get_mut(&highlight) {
        *slot = image;
    }
    // A bind group keeps the texture view it was built with, so rebuild those that hold it.
    let holders: Vec<_> = materials
        .iter()
        .filter(|(_, material)| material.reflection_texture.as_ref() == Some(&highlight))
        .map(|(id, _)| id)
        .collect();
    for id in holders {
        if let Some(material) = materials.get_mut(id) {
            let _ = material.into_inner();
        }
    }
}

fn highlight_image(root: &DatRoot) -> Option<Image> {
    let path = root
        .resolve(GLOBAL_EFFECT_DIR_FILE_ID)
        .ok()?
        .path_under(root);
    let bytes = std::fs::read(path).ok()?;
    find_highlight(&bytes)
}

fn find_highlight(bytes: &[u8]) -> Option<Image> {
    ffxi_dat::chunk::walk(bytes)
        .flatten()
        .filter(|chunk| ChunkKind::from_u8(chunk.kind) == Some(ChunkKind::Img))
        .find(|chunk| ffxi_dat::texture::img_raw_name(chunk.data).as_ref() == Some(HIGHLIGHT_NAME))
        .and_then(|chunk| ffxi_dat::texture::decode_texture(chunk.data).ok())
        .map(|texture| reflection_image(&texture))
}
