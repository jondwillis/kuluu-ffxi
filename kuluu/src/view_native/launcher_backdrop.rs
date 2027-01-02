pub(crate) mod creation_movie;
pub(crate) mod nation;
pub(super) mod roster;
mod title;
mod title_environment;
mod title_routes;

use bevy::camera::{visibility::RenderLayers, Camera3dDepthTextureUsage, CameraOutputMode, Hdr};
use bevy::prelude::*;
use bevy::render::render_resource::{BlendState, TextureUsages};
use kuluu_render::launcher_filter::{LauncherFilter, LauncherFilterPlugin};
use kuluu_render::{graphics_settings::GraphicsSettings, SceneState};

use super::launcher_ui::{char_list::CharCursor, LauncherState};
use super::AppPhase;

pub const BACKDROP_RENDER_LAYER: usize = 0;

pub const PREVIEW_RENDER_LAYER: usize = 1;

pub const DEFAULT_BACKDROP_ZONE: u16 = 102;

#[derive(Resource, Debug, Clone, Copy)]
pub struct LauncherBackdropZone(pub u16);

#[derive(Component)]
pub struct BackdropCamera;

#[derive(Component)]
pub(crate) struct BackdropScoped;

const FADE_COLOR: Color = Color::BLACK;

#[derive(Component)]
struct BackdropFadeQuad;

#[derive(Resource)]
struct BackdropFadeMaterial(Handle<StandardMaterial>);

/// Whether the backdrop scene shows through its fade quad.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct BackdropVisibility<'w> {
    fade: Option<Res<'w, BackdropFadeMaterial>>,
    materials: Res<'w, Assets<StandardMaterial>>,
}

impl BackdropVisibility<'_> {
    /// False while the scene behind is loading, and with no backdrop.
    pub(crate) fn visible(&self) -> bool {
        self.fade
            .as_deref()
            .and_then(|fade| self.materials.get(&fade.0))
            .is_some_and(|material| material.base_color.alpha() < 0.5)
    }
}

/// Composite the launcher's SDR overlays above its HDR scene, retaining the scene color.
pub(super) fn overlay_camera(order: isize) -> Camera {
    Camera {
        order,
        clear_color: ClearColorConfig::Custom(Color::NONE),
        output_mode: CameraOutputMode::Write {
            blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            clear_color: ClearColorConfig::None,
        },
        ..default()
    }
}

pub struct LauncherBackdropPlugin;

impl Plugin for LauncherBackdropPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(LauncherFilterPlugin)
            .insert_resource(LauncherBackdropZone(DEFAULT_BACKDROP_ZONE))
            .init_resource::<nation::NationBackdrop>()
            .init_resource::<creation_movie::CreationRace>()
            .init_resource::<creation_movie::CreationView>()
            .insert_resource(ClearColor(Color::NONE))
            .add_systems(OnEnter(AppPhase::Launcher), spawn_backdrop_camera)
            .add_systems(
                OnExit(AppPhase::Launcher),
                (
                    title_environment::clear,
                    despawn_backdrop_camera,
                    nation::release,
                    creation_movie::release,
                ),
            )
            .add_systems(
                OnEnter(LauncherState::CharList),
                (title_environment::enter_roster, title::end_title),
            )
            .add_systems(
                Update,
                (
                    roster::drive_roster
                        .run_if(resource_exists::<CharCursor>)
                        .run_if(not(nation::requested))
                        .run_if(not(creation_movie::requested)),
                    title::drive_title
                        .before(kuluu_render::weather_transition::WeatherTransitionSet)
                        .run_if(not(resource_exists::<CharCursor>))
                        .run_if(not(nation::requested))
                        .run_if(not(creation_movie::requested)),
                    nation::drive_nation
                        .before(kuluu_render::weather_transition::WeatherTransitionSet),
                    creation_movie::drive
                        .before(kuluu_render::weather_transition::WeatherTransitionSet),
                    sync_filter,
                    mirror_backdrop_to_scene_state,
                )
                    .chain()
                    .run_if(in_state(AppPhase::Launcher)),
            );
    }
}

fn spawn_backdrop_camera(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    settings: Res<GraphicsSettings>,
) {
    spawn_backdrop_core(&mut commands, &mut meshes, &mut materials, &settings);
}

pub(crate) fn spawn_backdrop_core(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    settings: &GraphicsSettings,
) {
    let cam = commands
        .spawn((
            BackdropCamera,
            LauncherFilter::default(),
            BackdropScoped,
            kuluu_render::weather::ZoneViewCamera,
            Camera3d {
                depth_texture_usages: Camera3dDepthTextureUsage::from(
                    TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
                ),
                ..default()
            },
            Hdr,
            settings.tonemapping(),
            settings.msaa(),
            Projection::Perspective(PerspectiveProjection {
                far: kuluu_render::skybox::CAMERA_FAR,
                fov: settings.fov_deg.to_radians(),
                ..default()
            }),
            Camera {
                order: -2,
                ..default()
            },
            RenderLayers::layer(BACKDROP_RENDER_LAYER),
            Transform::from_xyz(0.0, 6.0, 12.0).looking_at(Vec3::new(0.0, 2.0, 0.0), Vec3::Y),
        ))
        .id();

    let quad = meshes.add(Rectangle::new(40.0, 40.0));
    let mat = materials.add(StandardMaterial {
        base_color: FADE_COLOR,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        ..default()
    });
    commands.entity(cam).with_children(|c| {
        c.spawn((
            BackdropFadeQuad,
            BackdropScoped,
            Mesh3d(quad),
            MeshMaterial3d(mat.clone()),
            RenderLayers::layer(BACKDROP_RENDER_LAYER),
            Transform::from_xyz(0.0, 0.0, -0.2),
        ));
    });
    commands.insert_resource(BackdropFadeMaterial(mat));
    commands.insert_resource(title::TitleFlight::default());
    commands.insert_resource(nation::NationFlight::default());
    commands.insert_resource(creation_movie::MovieFlight::default());
}

fn despawn_backdrop_camera(mut commands: Commands, q: Query<Entity, With<BackdropScoped>>) {
    despawn_backdrop_core(&mut commands, &q);
}

/// The title and roster scenes are filtered; the creation movie's field is not.
fn sync_filter(
    roster: Option<Res<CharCursor>>,
    movie: Res<creation_movie::CreationRace>,
    mut cameras: Query<&mut LauncherFilter, With<BackdropCamera>>,
) {
    let wanted = if movie.0.is_some() {
        LauncherFilter::off()
    } else {
        LauncherFilter::for_roster(roster.is_some())
    };
    for mut filter in &mut cameras {
        filter.set_if_neq(wanted);
    }
}

fn mirror_backdrop_to_scene_state(zone: Res<LauncherBackdropZone>, mut scene: ResMut<SceneState>) {
    let desired = Some(zone.0);
    if scene.snapshot.zone_id == desired {
        return;
    }
    scene.snapshot.zone_id = desired;
}

pub(crate) fn despawn_backdrop_core(
    commands: &mut Commands,
    q_scoped: &Query<Entity, With<BackdropScoped>>,
) {
    for e in q_scoped.iter() {
        // try_despawn: despawn() is recursive, so a parent earlier in the query may have
        // already freed this entity; bare despawn() floods the bevy_ecs error handler with
        // "Entity despawned" WARNs at login (same fix as despawn_ingame_entities).
        commands.entity(e).try_despawn();
    }
    commands.remove_resource::<BackdropFadeMaterial>();
    commands.remove_resource::<title::TitleFlight>();
    commands.remove_resource::<nation::NationFlight>();
    commands.remove_resource::<creation_movie::MovieFlight>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn opening_and_leaving_the_roster_switches_the_backdrop_filter() {
        let mut app = App::new();
        let world = app.world_mut();
        let camera = world
            .spawn((BackdropCamera, LauncherFilter::default()))
            .id();
        world.insert_resource(CharCursor(0));
        world.init_resource::<creation_movie::CreationRace>();
        world.run_system_once(sync_filter).unwrap();
        assert!(world.get::<LauncherFilter>(camera) == Some(&LauncherFilter::for_roster(true)));
        world.remove_resource::<CharCursor>();
        world.run_system_once(sync_filter).unwrap();
        assert!(world.get::<LauncherFilter>(camera) == Some(&LauncherFilter::default()));
        world.insert_resource(creation_movie::CreationRace(Some(1)));
        world.run_system_once(sync_filter).unwrap();
        assert!(world.get::<LauncherFilter>(camera) == Some(&LauncherFilter::off()));
    }

    #[test]
    fn launcher_entry_conceals_the_camera_and_exit_releases_scene_state() {
        let mut app = App::new();
        app.init_resource::<GraphicsSettings>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>();
        for _ in 0..2 {
            app.world_mut()
                .run_system_once(spawn_backdrop_camera)
                .unwrap();
            let world = app.world_mut();
            assert_eq!(world.query::<&BackdropCamera>().iter(world).count(), 1);
            let handle = &world.resource::<BackdropFadeMaterial>().0;
            let material = world
                .resource::<Assets<StandardMaterial>>()
                .get(handle)
                .unwrap();
            assert_eq!(material.base_color.alpha(), 1.0);
            world.run_system_once(despawn_backdrop_camera).unwrap();
            assert_eq!(world.query::<&BackdropScoped>().iter(world).count(), 0);
            assert!(!world.contains_resource::<title::TitleFlight>());
            assert!(!world.contains_resource::<BackdropFadeMaterial>());
        }
    }
}
