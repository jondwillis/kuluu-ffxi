use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use bevy::asset::AssetId;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::mesh::RenderMesh;
use bevy::render::render_asset::RenderAssets;
use bevy::render::texture::GpuImage;
use bevy::render::{Render, RenderApp, RenderSystems};

/// Asset IDs carry no ownership; this process-wide mirror follows the render
/// world's residency.
///
/// The sets are built only in render frames that follow a question, so the first question
/// after a quiet period answers not ready. Ask again each frame until the answer is ready.
#[derive(Resource, Default, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct GpuAssetResidency(Arc<Mutex<ResidentAssets>>);

#[derive(Default)]
struct ResidentAssets {
    images: HashSet<AssetId<Image>>,
    meshes: HashSet<AssetId<Mesh>>,
    /// Something asked since the sets were last published.
    wanted: bool,
}

impl ResidentAssets {
    fn publish(
        &mut self,
        images: impl Iterator<Item = AssetId<Image>>,
        meshes: impl Iterator<Item = AssetId<Mesh>>,
    ) {
        self.images.clear();
        self.meshes.clear();
        if std::mem::take(&mut self.wanted) {
            self.images.extend(images);
            self.meshes.extend(meshes);
        }
    }
}

impl GpuAssetResidency {
    pub fn images_ready(&self, images: &[Handle<Image>]) -> bool {
        let mut ready = self.0.lock().unwrap();
        ready.wanted = true;
        images
            .iter()
            .all(|image| ready.images.contains(&image.id()))
    }

    pub fn meshes_ready(&self, meshes: &[Handle<Mesh>]) -> bool {
        let mut ready = self.0.lock().unwrap();
        ready.wanted = true;
        meshes.iter().all(|mesh| ready.meshes.contains(&mesh.id()))
    }
}

fn publish_residency(
    images: Res<RenderAssets<GpuImage>>,
    meshes: Res<RenderAssets<RenderMesh>>,
    ready: Res<GpuAssetResidency>,
) {
    ready.0.lock().unwrap().publish(
        images.iter().map(|(id, _)| id),
        meshes.iter().map(|(id, _)| id),
    );
}

pub struct GpuAssetResidencyPlugin;

impl Plugin for GpuAssetResidencyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GpuAssetResidency>()
            .add_plugins(ExtractResourcePlugin::<GpuAssetResidency>::default());
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(
                Render,
                publish_residency.after(RenderSystems::PrepareAssets),
            );
        }
    }
}

pub fn image_bytes(image: &Image) -> usize {
    let desc = &image.texture_descriptor;
    let (block_width, block_height) = desc.format.block_dimensions();
    let block_bytes = desc.format.block_copy_size(None).unwrap_or(0) as usize;
    (0..desc.mip_level_count)
        .map(|level| {
            let size = desc.size.mip_level_size(level, desc.dimension);
            size.width.div_ceil(block_width) as usize
                * size.height.div_ceil(block_height) as usize
                * size.depth_or_array_layers as usize
                * block_bytes
                * desc.sample_count as usize
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn descriptor_bytes_survive_cpu_data_extraction() {
        let mut image = crate::zone_texture::image_with_mips(
            vec![255; 8 * 8 * 4],
            8,
            8,
            crate::zone_texture::TextureQuality {
                mipmaps: true,
                anisotropy: 1,
            },
            false,
        );
        let bytes = image.data.take().unwrap().len();
        assert_eq!(image_bytes(&image), bytes);
    }

    #[test]
    fn a_partial_look_is_not_ready() {
        let mut images = Assets::<Image>::default();
        let handles = vec![images.add(Image::default()), images.add(Image::default())];
        let ready = GpuAssetResidency::default();
        ready.0.lock().unwrap().images.insert(handles[0].id());
        assert!(!ready.images_ready(&handles));
        ready.0.lock().unwrap().images.insert(handles[1].id());
        assert!(ready.images_ready(&handles));
        ready.0.lock().unwrap().images.remove(&handles[0].id());
        assert!(!ready.images_ready(&handles));
    }

    #[test]
    fn residency_is_published_only_after_a_question() {
        let mut images = Assets::<Image>::default();
        let mut meshes = Assets::<Mesh>::default();
        let image = [images.add(Image::default())];
        let mesh = [meshes.add(Cuboid::default())];
        let residency = GpuAssetResidency::default();
        let publish = || {
            residency
                .0
                .lock()
                .unwrap()
                .publish([image[0].id()].into_iter(), [mesh[0].id()].into_iter());
        };

        publish();
        assert!(!residency.images_ready(&image));
        // One question about either kind publishes both.
        publish();
        assert!(residency.meshes_ready(&mesh));
        publish();
        assert!(residency.images_ready(&image));

        publish();
        publish();
        let sets = residency.0.lock().unwrap();
        assert!(sets.images.is_empty() && sets.meshes.is_empty());
    }

    #[test]
    fn every_mesh_must_be_resident_and_remain_resident() {
        let mut meshes = Assets::<Mesh>::default();
        let handles = vec![meshes.add(Cuboid::default()), meshes.add(Cuboid::default())];
        let ready = GpuAssetResidency::default();
        ready.0.lock().unwrap().meshes.insert(handles[0].id());
        assert!(!ready.meshes_ready(&handles));
        ready.0.lock().unwrap().meshes.insert(handles[1].id());
        assert!(ready.meshes_ready(&handles));
        ready.0.lock().unwrap().meshes.remove(&handles[0].id());
        assert!(!ready.meshes_ready(&handles));
    }
}
