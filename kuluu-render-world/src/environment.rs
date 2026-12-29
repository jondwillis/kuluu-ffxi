//! Composition of the zone environment: one provider publishes the sample for the zone, Vana
//! time and weather, and [`EnvironmentPlugins`] holds the consumers that draw it.
//!
//! Each scene field has one owning consumer. [`FogAndAmbientPlugin`] owns distance fog and
//! ambient light; the two share systems that write both, so they are one plugin.
//! [`SunAndMoonPlugin`] owns the sun and moon lights. Its lightning flash also scales the
//! ambient light, and it flashes only while [`FogAndAmbientPlugin`] drives the weather
//! modifier.

use bevy::app::PluginGroupBuilder;
use bevy::prelude::*;

use kuluu_render_actors::scene::EntityMesh;
use kuluu_render_core::schedule_sets::ActorPresentationSet;
use kuluu_render_gfx::sun_moon::{gate_sun_moon_shadow_maps, sun_moon_system};
use kuluu_render_gfx::weather::{
    apply_zone_weather, WeatherPlugin, WeatherSampleSet, ZoneWeatherScenePlugin,
};
use kuluu_render_gfx::weather_fx::{
    apply_weather_to_ambient_and_fog_system, apply_weather_to_sun_system,
    sync_current_weather_from_snapshot, update_weather_modifier_system, ActiveWeatherModifier,
    CurrentWeather, LightningState,
};

use crate::atmosphere::{
    apply_zone_atmosphere_system, suppress_distance_fog_when_overridden, LastAtmosphereZone,
    ZoneAtmosphereProvider,
};
use crate::zone_lines::sync_zone_lines_system;

/// Publishes the resolved sample: the scene weather, its transition and the zone and area
/// records for the current Vana time. It draws nothing, so audio and materials read the
/// sample with every consumer omitted.
pub struct EnvironmentSamplePlugin;

impl Plugin for EnvironmentSamplePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(WeatherPlugin)
            .init_resource::<CurrentWeather>()
            .init_resource::<kuluu_render_core::vana_time::VanaClock>()
            .add_systems(
                Update,
                sync_current_weather_from_snapshot
                    .after(sync_zone_lines_system)
                    .run_if(resource_exists::<EntityMesh>),
            )
            .configure_sets(
                Update,
                WeatherSampleSet.after(sync_current_weather_from_snapshot),
            );
    }
}

/// Distance fog, ground haze, backdrop colour and ambient light.
pub struct FogAndAmbientPlugin;

impl Plugin for FogAndAmbientPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ZoneWeatherScenePlugin)
            .init_resource::<ZoneAtmosphereProvider>()
            .init_resource::<LastAtmosphereZone>()
            .init_resource::<ActiveWeatherModifier>()
            .init_resource::<LightningState>()
            .add_systems(
                Update,
                (
                    apply_zone_atmosphere_system.after(sync_zone_lines_system),
                    (
                        update_weather_modifier_system,
                        apply_weather_to_ambient_and_fog_system,
                        suppress_distance_fog_when_overridden,
                    )
                        .chain()
                        .after(apply_zone_atmosphere_system),
                )
                    .run_if(resource_exists::<EntityMesh>),
            );
    }
}

/// The sun and moon lights and the lighting they publish for materials. Without it
/// `ZoneDirectionalLighting` stays invalid and materials take their ambient fallback.
pub struct SunAndMoonPlugin;

impl Plugin for SunAndMoonPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveWeatherModifier>()
            .init_resource::<LightningState>()
            .add_systems(
                Update,
                (
                    // The lightning flash scales the ambient light that the zone record sets.
                    apply_weather_to_sun_system
                        .after(apply_zone_atmosphere_system)
                        .after(apply_zone_weather)
                        .run_if(resource_exists::<EntityMesh>),
                    // The launcher views zone geometry before the session creates actor meshes.
                    sun_moon_system
                        .after(ActorPresentationSet::Camera)
                        .after(apply_zone_atmosphere_system)
                        .before(apply_weather_to_sun_system)
                        .run_if(any_with_component::<kuluu_render_gfx::weather::ZoneViewCamera>),
                    gate_sun_moon_shadow_maps
                        .after(sun_moon_system)
                        .after(apply_weather_to_sun_system),
                ),
            )
            .configure_sets(Update, WeatherSampleSet.before(sun_moon_system));
    }
}

/// The consumers of the environment sample. Disable a member to omit or replace what it
/// draws; [`EnvironmentSamplePlugin`] is the provider and is not a member.
pub struct EnvironmentPlugins;

impl PluginGroup for EnvironmentPlugins {
    fn build(self) -> PluginGroupBuilder {
        let group = PluginGroupBuilder::start::<Self>()
            .add(FogAndAmbientPlugin)
            .add(SunAndMoonPlugin);
        #[cfg(not(target_arch = "wasm32"))]
        let group = group
            .add(kuluu_render_gfx::skybox::SkyboxPlugin)
            .add(kuluu_render_effects::celestial_particles::CelestialParticlesPlugin)
            .add(kuluu_render_effects::weather_particles::WeatherParticlesPlugin)
            .add(kuluu_render_effects::zone_clouds::ZoneCloudsPlugin);
        // The DAT celestial set is native-only, so wasm keeps the hand-authored discs.
        #[cfg(target_arch = "wasm32")]
        let group = group.add(kuluu_render_gfx::sun_moon::ProceduralCelestialDiscsPlugin);
        group
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use ffxi_dat::weather::{WeatherRecord, WeatherSet};
    use kuluu_render_core::snapshot::{SceneState, ToastEvent};
    use kuluu_render_effects::celestial_particles::CelestialParticlesPlugin;
    use kuluu_render_effects::weather_particles::WeatherParticlesPlugin;
    use kuluu_render_effects::zone_clouds::ZoneCloudsPlugin;
    use kuluu_render_gfx::skybox::SkyboxPlugin;
    use kuluu_render_gfx::weather::ZoneWeather;
    use kuluu_render_gfx::zone_dat::{app_awaiting_a_dat, land_empty_dat};

    /// The systems each consumer owns. A scene field's writers all sit in one row.
    const FOG_AND_AMBIENT: &[&str] = &[
        "apply_zone_weather",
        "apply_zone_atmosphere_system",
        "update_weather_modifier_system",
        "apply_weather_to_ambient_and_fog_system",
        "suppress_distance_fog_when_overridden",
    ];
    const SUN_AND_MOON: &[&str] = &["sun_moon_system", "apply_weather_to_sun_system"];
    const SKY: &[&str] = &["update_skybox"];
    const CELESTIAL: &[&str] = &["sync_celestial_particles"];
    const PRECIPITATION: &[&str] = &["sync_weather_particles"];
    const CLOUDS: &[&str] = &["rebuild_zone_clouds"];
    const CONSUMERS: &[&[&str]] = &[
        FOG_AND_AMBIENT,
        SUN_AND_MOON,
        SKY,
        CELESTIAL,
        PRECIPITATION,
        CLOUDS,
    ];
    const SAMPLING: &[&str] = &["sync_current_weather_from_snapshot", "sample_zone_weather"];

    fn composed(group: PluginGroupBuilder) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, bevy::asset::AssetPlugin::default()))
            .init_asset::<bevy::shader::Shader>()
            .init_asset_loader::<bevy::shader::ShaderLoader>()
            .init_asset::<Image>()
            .init_asset::<Mesh>()
            .init_asset::<StandardMaterial>()
            .add_plugins((EnvironmentSamplePlugin, group));
        app
    }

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

    #[test]
    fn each_consumer_is_the_one_owner_of_its_systems_and_can_be_omitted_alone() {
        let all = EnvironmentPlugins.build();
        let cases = [
            (all, None),
            (
                EnvironmentPlugins.build().disable::<FogAndAmbientPlugin>(),
                Some(FOG_AND_AMBIENT),
            ),
            (
                EnvironmentPlugins.build().disable::<SunAndMoonPlugin>(),
                Some(SUN_AND_MOON),
            ),
            (
                EnvironmentPlugins.build().disable::<SkyboxPlugin>(),
                Some(SKY),
            ),
            (
                EnvironmentPlugins
                    .build()
                    .disable::<CelestialParticlesPlugin>(),
                Some(CELESTIAL),
            ),
            (
                EnvironmentPlugins
                    .build()
                    .disable::<WeatherParticlesPlugin>(),
                Some(PRECIPITATION),
            ),
            (
                EnvironmentPlugins.build().disable::<ZoneCloudsPlugin>(),
                Some(CLOUDS),
            ),
        ];
        for (group, omitted) in cases {
            let mut app = composed(group);
            for consumer in CONSUMERS {
                let want = usize::from(omitted != Some(*consumer));
                for name in *consumer {
                    assert_eq!(count(&mut app, name), want, "{name}");
                }
            }
            for name in SAMPLING {
                assert_eq!(count(&mut app, name), 1, "{name}");
            }
        }
    }

    #[test]
    fn the_sample_resolves_with_no_consumer_and_a_zone_change_drops_it() {
        let mut app = app_awaiting_a_dat();
        app.add_message::<ToastEvent>()
            .init_resource::<Time>()
            .init_resource::<Time<Real>>()
            .init_resource::<kuluu_render_core::dat_root::SharedDatRoot>()
            .init_resource::<kuluu_render_gfx::dat_mzb::MzbCollisionGeometry>()
            .add_plugins(EnvironmentSamplePlugin);
        app.update();
        land_empty_dat(&mut app);
        app.world_mut()
            .resource_mut::<ZoneWeather>()
            .sets
            .by_type
            .insert(
                *b"suny",
                WeatherSet {
                    outdoor: vec![WeatherRecord::default()],
                    ..default()
                },
            );
        app.update();
        assert!(app.world().resource::<ZoneWeather>().current.is_some());

        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .event_scene_zone = Some(2);
        land_empty_dat(&mut app);
        let weather = app.world().resource::<ZoneWeather>();
        for record in [weather.current, weather.area_current] {
            assert!(record.is_some_and(|rec| rec.overhead_light));
        }
    }
}
