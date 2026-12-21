//! Bevy light clustering on the CPU.
//!
//! Bevy 0.20 assigns clusterable lights on the GPU when the device supports it. The GPU
//! path adds compute passes and buffer uploads for each camera view, including the
//! character silhouette view. Kuluu scenes cluster few lights, so the CPU path costs less
//! main-thread and driver time (kuluu-next-t9qt.11 records the measurements).
//! The CPU path is the one Bevy uses on devices without compute shaders.

use bevy::light::cluster::GlobalClusterSettings;
use bevy::prelude::*;

/// Selects Bevy's CPU light clustering for every camera.
pub struct CpuLightClusteringPlugin;

impl Plugin for CpuLightClusteringPlugin {
    fn build(&self, app: &mut App) {
        // `PbrPlugin::finish` inserts the settings, so set them at startup.
        app.add_systems(Startup, use_cpu_light_clustering);
    }
}

fn use_cpu_light_clustering(settings: Option<ResMut<GlobalClusterSettings>>) {
    let Some(mut settings) = settings else {
        return;
    };
    if settings.gpu_clustering.take().is_some() {
        info!("light clustering: CPU");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::light::cluster::GlobalClusterGpuSettings;

    fn settings(gpu: bool) -> GlobalClusterSettings {
        GlobalClusterSettings {
            supports_storage_buffers: true,
            clustered_decals_are_usable: false,
            gpu_clustering: gpu.then_some(GlobalClusterGpuSettings {
                initial_z_slice_list_capacity: 1,
                initial_index_list_capacity: 1,
            }),
            max_uniform_buffer_clusterable_objects: 1,
            view_cluster_bindings_max_indices: 1,
        }
    }

    #[test]
    fn startup_turns_off_gpu_clustering() {
        let mut app = App::new();
        app.insert_resource(settings(true))
            .add_plugins(CpuLightClusteringPlugin);
        app.update();
        let settings = app.world().resource::<GlobalClusterSettings>();
        assert!(settings.gpu_clustering.is_none());
        assert!(settings.supports_storage_buffers);
    }

    #[test]
    fn an_app_without_pbr_settings_still_starts() {
        let mut app = App::new();
        app.add_plugins(CpuLightClusteringPlugin);
        app.update();
        assert!(!app.world().contains_resource::<GlobalClusterSettings>());
    }
}
