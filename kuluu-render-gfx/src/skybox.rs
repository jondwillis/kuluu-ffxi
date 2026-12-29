use bevy::asset::embedded_asset;
use bevy::pbr::{Material, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

use crate::weather::ZoneWeather;

/// World radius the camera-centred gradient dome is drawn at. Everything else
/// sky — canopy rim, sun and moon discs — is placed inside it.
pub const SKYBOX_RADIUS: f32 = 5500.0;

/// Frustum headroom past the dome, so the far plane can never clip it.
const SKY_FAR_MARGIN: f32 = 100.0;

/// Transparent-phase sort depths for the camera-anchored sky layers, back to
/// front.
///
/// Bevy ranks `Transparent3d` by the mesh AABB centre's view-space Z
/// (bevy_core_pipeline-0.19.0 src/core_3d/mod.rs TransparentSortingInfo3d), which increases toward the
/// camera. A layer that rides the camera has its centre *on* it, so that rank is
/// 0 — the nearest value there is — and it draws over every other transparent
/// object rather than behind them. Transparent draws leave the depth buffer
/// alone, so against sky the canopy still passed the depth test and blended over
/// the nameplates and particles already there (kuluu-w4jf). Each layer overrides
/// the rank with a `Material::depth_bias` (bevy_pbr material.rs opaque_render_method — added
/// to the sort distance and used for nothing else); the opaque dome bounds
/// everything visible, so a depth at its radius cannot be beaten by world
/// geometry.
pub const SKY_SORT_DEPTH_STARS: f32 = -SKYBOX_RADIUS;
pub const SKY_SORT_DEPTH_CLOUDS: f32 = SKY_SORT_DEPTH_STARS + SKY_LAYER_SORT_STEP;
/// A fogged canopy layer draws before the unfogged one over it.
pub const SKY_SORT_DEPTH_FOGGED_CLOUDS: f32 = SKY_SORT_DEPTH_CLOUDS - SKY_LAYER_SORT_STEP / 2.0;

/// An additive canopy sheet draws a quarter step before the alpha-blended sheet of its
/// fog class, so the blended sheet darkens what the additive one added.
pub const SKY_SORT_ADDITIVE_OFFSET: f32 = -SKY_LAYER_SORT_STEP / 4.0;

/// A sun, moon or glow listed before the canopy generators draws after every sheet, over the
/// clouds; one listed after them takes [`SKY_SORT_DEPTH_UNDER_CANOPY`]. Their authored
/// op 0x30 offset (20000 in every weather of Bibiki Bay, zone 4) sorts them behind the dome,
/// so the canopy covered the glow. The reference draws such a set after the canopy sheets,
/// additive 5/2 (xi-ref-fog dumps c209/c973 then c40/c140). The element's own view depth (up to
/// `SUN_DISTANCE`) adds to this, and two steps keep the sum behind
/// every generator element that draws over the sky.
pub const SKY_SORT_DEPTH_CELESTIAL: f32 = SKY_SORT_DEPTH_CLOUDS + 2.0 * SKY_LAYER_SORT_STEP;

/// A sun or moon whose generator follows the canopy generators in its weather set draws before
/// the canopy, so the blended sheet covers part of its disc and glow. The reference orders these equal-key
/// elements in reverse chunk order: Selbina's `clod` draws `sun1`, then `cld2`, then `cld1`;
/// `suny` lists its sun first and draws it last
/// (docs/weather-flare-transition-paired-implement-b978-w34-20261222.json). Selbina's `fine`
/// lists its moon set after the sheets and draws the moon first. The sun sits up to
/// `SUN_DISTANCE` either side of the camera's view depth, so two steps keep it under them.
pub const SKY_SORT_DEPTH_UNDER_CANOPY: f32 = SKY_SORT_DEPTH_STARS - 2.0 * SKY_LAYER_SORT_STEP;

/// The authored op 0x30 offset of a celestial generator that [`celestial_sort_bias`] removes.
pub const CELESTIAL_AUTHORED_OFFSET: f32 = 20000.0;

/// Sort bias for a celestial element in the sky pass. The authored bias loses its offset, and
/// the remainder (the chunk order, under 1000) keeps the elements in their authored order.
pub fn celestial_sort_bias(authored_bias: f32) -> f32 {
    SKY_SORT_DEPTH_CELESTIAL + celestial_chunk_order(authored_bias)
}

/// [`celestial_sort_bias`] for a sun or moon that draws before the canopy sheets.
pub fn under_canopy_sort_bias(authored_bias: f32) -> f32 {
    SKY_SORT_DEPTH_UNDER_CANOPY + celestial_chunk_order(authored_bias)
}

fn celestial_chunk_order(authored_bias: f32) -> f32 {
    (authored_bias + CELESTIAL_AUTHORED_OFFSET).clamp(0.0, 1000.0)
}

/// The step must outweigh the spread of canopy AABB centres (the sheets sit at different
/// heights), since the centre rank adds to the bias; a one-unit step lost to it.
const SKY_LAYER_SORT_STEP: f32 = 1000.0;

/// Camera far plane.
///
/// The sky sits at fixed world radii and the world ends at the zone draw
/// distance (dat_mzb.rs zone_draw_distance, a few thousand yalms at most), so
/// the frustum only has to reach past the dome. Costs nothing: bevy's perspective is
/// `Mat4::perspective_infinite_reverse_rh(fov, aspect, near)`
/// (bevy_camera-0.19.0 src/projection.rs `impl CameraProjection for PerspectiveProjection`), so `far` feeds frustum culling only and
/// never the depth range.
///
/// Sizing the sky off the frustum instead — retail's
/// `(FarClipPlane - NearClipPlane) * 0.8` (research/XIClient World/Zone/
/// XiZone.cpp DrawSky v17) — is only right in a renderer that draws the sky in its
/// own pass. Sharing the world's depth buffer and fog the way we do, it
/// collapsed the canopy onto the camera at 200 (`layer_scale`'s rim factor
/// clamps at 1.0, so one cloud tile filled the sky) and left the discs behind
/// terrain.
pub const CAMERA_FAR: f32 = SKYBOX_RADIUS + SKY_FAR_MARGIN;
const _: () = assert!(CAMERA_FAR > SKYBOX_RADIUS);

#[derive(Clone, Debug, ShaderType)]
pub struct SkyboxUniform {
    pub colors: [Vec4; 8],
    pub altitudes_packed: [Vec4; 2],

    pub cloud_params: Vec4,

    pub extra: Vec4,
}

/// The dome gradient as retail stores it: the 0x2F ring colours gamma-encoded, with their
/// polar-angle fractions packed four to a vector. Additive sky layers sum against it in gamma
/// space (zone_ffxi.wesl), as the reference does in its non-sRGB target. All zero until a
/// weather record loads, which leaves those layers adding as before.
#[derive(Resource, Clone, Debug, Default, PartialEq, ShaderType)]
pub struct SkyBackdrop {
    pub colors: [Vec4; 8],
    pub altitudes_packed: [Vec4; 2],
}

#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
pub struct SkyboxGradientMaterial {
    #[uniform(0)]
    pub data: SkyboxUniform,
}

impl Default for SkyboxGradientMaterial {
    fn default() -> Self {
        // Gamma-encoded, like a record's ring colours (`dome_ring_colors`).
        let horizon = Vec4::new(0.42, 0.48, 0.63, 1.0);
        let mid = Vec4::new(0.63, 0.77, 0.93, 1.0);
        let zenith = Vec4::new(0.77, 0.88, 0.98, 1.0);
        Self {
            data: SkyboxUniform {
                colors: [horizon, horizon, mid, mid, mid, zenith, zenith, zenith],

                // Coupled to sky_backdrop.wesl's lookup parameter: the shader brackets
                // against a polar-angle fraction in [0, 1] (horizon -> zenith),
                // which is the domain every shipped 0x2F record uses. This
                // placeholder ramp only shows before a record loads, but it has to
                // live in that domain or the fallback gradient reads as a hard
                // band at the horizon.
                altitudes_packed: [
                    Vec4::new(0.0, 1.0 / 7.0, 2.0 / 7.0, 3.0 / 7.0),
                    Vec4::new(4.0 / 7.0, 5.0 / 7.0, 6.0 / 7.0, 1.0),
                ],

                // Procedural FBM clouds retired in favour of the weat/<type>/
                // mesh clouds (zone_clouds.rs); the gradient dome carries no
                // cloud layer, so the uniform stays zero for layout compat.
                cloud_params: Vec4::ZERO,
                extra: Vec4::ZERO,
            },
        }
    }
}

impl Material for SkyboxGradientMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://kuluu_render_gfx/skybox.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.data.extra.x > 0.5 {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        }
    }
}

#[cfg(test)]
mod frustum_shell_tests {
    use super::*;

    // Bevy sorts Transparent3d ascending on view-space Z, so a *smaller* sort
    // depth draws earlier. Every sky layer must therefore land at or behind the
    // dome — no world object, all of which the opaque dome bounds, can reach
    // that — and the star field must land behind the canopy that occludes it.
    #[test]
    fn every_sky_layer_sorts_behind_the_world_and_in_back_to_front_order() {
        for depth in [SKY_SORT_DEPTH_STARS, SKY_SORT_DEPTH_CLOUDS] {
            assert!(
                depth <= -SKYBOX_RADIUS + SKY_LAYER_SORT_STEP,
                "sky sort depth {depth} is nearer than the {SKYBOX_RADIUS} dome, \
                 so world geometry can sort behind it"
            );
        }
        const { assert!(SKY_SORT_DEPTH_STARS < SKY_SORT_DEPTH_CLOUDS) };
        // The sun at 1000 units adds up to -1000 view depth; its glow must still land after the
        // alpha-blended canopy of both fog classes.
        for authored in [-19342.643, -19351.652, -19332.615] {
            assert!(celestial_sort_bias(authored) - 1000.0 > SKY_SORT_DEPTH_CLOUDS);
            assert!(celestial_sort_bias(authored) < -SKY_LAYER_SORT_STEP);
        }
        const { assert!(SKY_SORT_DEPTH_STARS < SKY_SORT_DEPTH_FOGGED_CLOUDS + SKY_SORT_ADDITIVE_OFFSET) };
        // A sun behind the camera adds up to +1000 view depth and still draws before every
        // canopy sheet.
        for authored in [-19342.643, -19351.652, -19332.615] {
            assert!(
                under_canopy_sort_bias(authored) + 1000.0
                    < SKY_SORT_DEPTH_FOGGED_CLOUDS + SKY_SORT_ADDITIVE_OFFSET
            );
        }
    }

    /// The sun adds up to `SUN_DISTANCE` (1000) of view depth either way to its bias.
    #[test]
    fn every_sky_layer_sorts_after_the_ground_shadows_and_the_under_sky_sheets() {
        use kuluu_render_core::element_sort::{
            constant_key_distance, GROUND_SHADOW_SORT_BIAS, UNDER_SKY_KEY, ZONE_TILE_SORT_BIAS,
        };
        const { assert!(ZONE_TILE_SORT_BIAS < GROUND_SHADOW_SORT_BIAS) };
        let sheet = constant_key_distance(UNDER_SKY_KEY, 0);
        assert!(GROUND_SHADOW_SORT_BIAS < sheet);
        for lowest in [
            under_canopy_sort_bias(-20000.0) - 1000.0,
            SKY_SORT_DEPTH_STARS,
            SKY_SORT_DEPTH_FOGGED_CLOUDS + SKY_SORT_ADDITIVE_OFFSET,
        ] {
            assert!(sheet < lowest);
        }
    }
}

#[derive(Component)]
pub struct SkyboxSphere;

/// Runs once at startup, so the dome carries no `InGameEntity`: the teardown on a return to
/// the launcher would despawn it, and every later login would show the clear colour as sky.
fn spawn_skybox_sphere(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyboxGradientMaterial>>,
) {
    let mesh = meshes.add(Sphere::new(SKYBOX_RADIUS).mesh().uv(32, 16));
    let material = materials.add(SkyboxGradientMaterial::default());
    commands.spawn((
        SkyboxSphere,
        Mesh3d(mesh),
        MeshMaterial3d(material),
        Transform::from_scale(Vec3::new(-1.0, 1.0, 1.0)),
        Visibility::default(),
        bevy::light::NotShadowCaster,
        bevy::light::NotShadowReceiver,
    ));
}

/// The dome's ring colours as the 0x2F record stores them, gamma-encoded and unconverted.
///
/// The reference Gouraud-shades its lathe rings into a non-sRGB target, so the blend between
/// two rings runs on the stored bytes. skybox.wesl blends these and decodes the result; a blend
/// of linear colours lifts every pixel between two rings above the reference.
fn dome_ring_colors(rec: &ffxi_dat::weather::WeatherRecord) -> [Vec4; 8] {
    rec.skybox_colors.map(Vec4::from_array)
}

/// The dome is hidden when the record draws no sky, so the clear colour shows.
fn dome_visibility(rec: Option<&ffxi_dat::weather::WeatherRecord>) -> Visibility {
    match rec {
        Some(rec) if !rec.draws_sky() => Visibility::Hidden,
        _ => Visibility::Inherited,
    }
}

#[allow(clippy::type_complexity)]
fn update_skybox(
    zone_weather: Res<ZoneWeather>,
    cam_q: Query<&Transform, (With<crate::weather::ZoneViewCamera>, Without<SkyboxSphere>)>,
    mut sky_q: Query<
        (
            &mut Transform,
            &MeshMaterial3d<SkyboxGradientMaterial>,
            &mut Visibility,
        ),
        With<SkyboxSphere>,
    >,
    mut mats: ResMut<Assets<SkyboxGradientMaterial>>,
    mut toasts: MessageWriter<kuluu_render_core::snapshot::ToastEvent>,
    mut backdrop: ResMut<SkyBackdrop>,
    vana_clock: Res<kuluu_render_core::vana_time::VanaClock>,
    mut prev_keyframe_time: Local<Option<u32>>,
    mut last_applied: Local<Option<([Vec4; 8], [Vec4; 2])>>,
) {
    let cam_pos = cam_q.single().map(|t| t.translation).unwrap_or(Vec3::ZERO);

    let sky_mat = if let Ok((mut sky_xf, sky_mat, mut visibility)) = sky_q.single_mut() {
        if sky_xf.translation != cam_pos {
            sky_xf.translation = cam_pos;
        }
        let want = dome_visibility(zone_weather.current.as_ref());
        if *visibility != want {
            *visibility = want;
        }
        Some(sky_mat.0.clone())
    } else {
        None
    };

    // Single shared per-frame sample (weather::sample_zone_weather) avoids the
    // skybox/lighting drift from independently re-sampling. research/xim
    // EnvironmentManager.kt computeInterpolatedEnvResource.
    let gradient: Option<([Vec4; 8], [Vec4; 2])> = zone_weather.current.map(|rec| {
        let sky = crate::sun_moon::vana_sky_from_clock(&vana_clock);
        let v_minutes = (sky.hour * 60.0).rem_euclid(1440.0) as u32;
        let active_keyframe_time = zone_weather
            .records
            .iter()
            .rev()
            .find(|r| r.time_minutes <= v_minutes)
            .or_else(|| zone_weather.records.last())
            .map(|r| r.time_minutes);
        if active_keyframe_time.is_some() && *prev_keyframe_time != active_keyframe_time {
            if let (Some(prev), Some(now)) = (*prev_keyframe_time, active_keyframe_time) {
                toasts.write(kuluu_render_core::snapshot::ToastEvent::debug(format!(
                    "🌅 Skybox keyframe V{:02}:{:02} → V{:02}:{:02}",
                    prev / 60,
                    prev % 60,
                    now / 60,
                    now % 60,
                )));
            }
            *prev_keyframe_time = active_keyframe_time;
        }

        let colors = dome_ring_colors(&rec);
        let a = rec.skybox_altitudes;
        let altitudes = [
            Vec4::new(a[0], a[1], a[2], a[3]),
            Vec4::new(a[4], a[5], a[6], a[7]),
        ];
        let gamma = SkyBackdrop {
            colors,
            altitudes_packed: altitudes,
        };
        if *backdrop != gamma {
            *backdrop = gamma;
        }
        (colors, altitudes)
    });

    // Tracked get_mut marks the material Modified (uniform re-encode +
    // bind-group rebuild), so only write when the sampled gradient — which
    // steps once per Vana'diel minute — actually changed.
    if let (Some(handle), Some((colors, altitudes))) = (sky_mat, gradient) {
        if *last_applied != Some((colors, altitudes)) {
            if let Some(mut mat) = mats.get_mut(&handle) {
                mat.data.colors = colors;
                mat.data.altitudes_packed = altitudes;
                *last_applied = Some((colors, altitudes));
            }
        }
    }
}

pub struct SkyboxPlugin;

impl Plugin for SkyboxPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "sky_backdrop.wesl");
        embedded_asset!(app, "skybox.wesl");
        app.add_plugins(MaterialPlugin::<SkyboxGradientMaterial>::default())
            .init_resource::<SkyBackdrop>()
            .add_systems(Startup, spawn_skybox_sphere)
            .add_systems(
                Update,
                update_skybox.after(crate::weather::WeatherSampleSet),
            );
    }
}

#[cfg(test)]
mod dome_colour_tests {
    use super::*;

    const SELBINA: u16 = 248;
    const NOON_MINUTES: u32 = 12 * 60;

    #[test]
    fn the_dome_outlives_the_in_game_teardown() {
        let mut app = App::new();
        app.init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<SkyboxGradientMaterial>>()
            .add_systems(Startup, spawn_skybox_sphere);
        app.update();
        let world = app.world_mut();
        let mut domes = world
            .query_filtered::<Has<kuluu_render_core::components::InGameEntity>, With<SkyboxSphere>>(
            );
        assert_eq!(domes.iter(world).collect::<Vec<_>>(), [false]);
    }

    #[test]
    fn the_dome_is_hidden_only_for_a_record_that_draws_no_sky() {
        let mut rec = ffxi_dat::weather::WeatherRecord::default();
        assert_eq!(dome_visibility(Some(&rec)), Visibility::Hidden);
        rec.sky_bands = 10;
        assert_eq!(dome_visibility(Some(&rec)), Visibility::Inherited);
        assert_eq!(dome_visibility(None), Visibility::Inherited);
    }

    // Selbina's fine-weather noon record as shipped: the horizon ring's stored bytes.
    #[test]
    fn selbina_noon_horizon_ring_uploads_the_stored_record_colour() {
        let Ok(root) = ffxi_dat::DatRoot::from_env_or_default() else {
            eprintln!("skipping: no retail DAT root (set FFXI_DAT_PATH)");
            return;
        };
        let Some(file_id) = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(SELBINA) else {
            panic!("zone {SELBINA} has no MZB file id");
        };
        let Ok(location) = root.resolve(file_id) else {
            eprintln!("skipping: zone {SELBINA} DAT not installed");
            return;
        };
        let bytes = std::fs::read(location.path_under(&root)).expect("read Selbina MZB");
        let records = ffxi_dat::weather::collect_weather_records(&bytes);
        let rec = ffxi_dat::weather::sample_weather(&records, NOON_MINUTES).expect("noon record");

        let horizon = dome_ring_colors(&rec)[0];
        let stored = Vec4::new(154.0 / 255.0, 185.0 / 255.0, 218.0 / 255.0, 1.0);
        assert!(
            horizon.distance(stored) < 1e-6,
            "horizon ring {horizon} is not the stored record colour {stored}"
        );
    }

    #[test]
    fn ring_colours_upload_unconverted() {
        let mut rec = ffxi_dat::weather::WeatherRecord::default();
        rec.skybox_colors[0] = [0.5, 0.25, 0.75, 1.0];
        rec.skybox_colors[7] = [0.1, 0.2, 0.3, 1.0];
        let colors = dome_ring_colors(&rec);
        assert_eq!(colors[0], Vec4::new(0.5, 0.25, 0.75, 1.0));
        assert_eq!(colors[7], Vec4::new(0.1, 0.2, 0.3, 1.0));
    }
}

// sky_backdrop.wesl `sky_layer_blend` evaluated on the CPU for one grey channel. The
// premultiplied output then meets Bevy's One/OneMinusSrcAlpha blend over `dst`.
#[cfg(test)]
mod sky_blend_space_tests {
    fn decode(g: f32) -> f32 {
        if g <= 0.04045 {
            g / 12.92
        } else {
            ((g + 0.055) / 1.055).powf(2.4)
        }
    }

    fn encode(linear: f32) -> f32 {
        if linear <= 0.003_130_8 {
            linear * 12.92
        } else {
            1.055 * linear.powf(1.0 / 2.4) - 0.055
        }
    }

    fn lit_backdrop(behind_g: f32) -> f32 {
        behind_g + (1.0 - behind_g).clamp(0.05, 0.4)
    }

    fn blended(behind_g: f32, sheet_g: f32, alpha: f32, dst: f32) -> f32 {
        let mixed = behind_g + (sheet_g - behind_g) * alpha;
        let lit = lit_backdrop(behind_g);
        let keep = ((decode(lit + (sheet_g - lit) * alpha) - decode(mixed))
            / (decode(lit) - decode(behind_g)))
        .clamp(0.0, 1.0);
        let (rgb, out_alpha) = (decode(mixed) - keep * decode(behind_g), 1.0 - keep);
        rgb + (1.0 - out_alpha) * dst
    }

    #[test]
    fn a_half_alpha_sheet_over_mid_grey_mixes_gamma_values() {
        let (backdrop, sheet) = (0.5, 1.0);
        let out = blended(backdrop, sheet, 0.5, decode(backdrop));
        assert!(
            (out - decode(0.75)).abs() < 1e-6,
            "{out} vs {}",
            decode(0.75)
        );
        let linear_mix = 0.5 * decode(sheet) + 0.5 * decode(backdrop);
        assert!(linear_mix - out > 0.05);
    }

    // An additive layer drawn before the sheet lifts the backdrop off the dome.
    #[test]
    fn a_lifted_backdrop_stays_near_the_gamma_mix() {
        let (dome, lifted, sheet, alpha) = (0.806, 0.9125, 0.711, 0.35);
        let out = blended(dome, sheet, alpha, decode(lifted));
        let gamma_mix = decode(lifted + (sheet - lifted) * alpha);
        let linear_mix = alpha * decode(sheet) + (1.0 - alpha) * decode(lifted);
        assert!((out - gamma_mix).abs() < (linear_mix - gamma_mix).abs() / 4.0);
    }

    // The reference mixes in its gamma frame, so half a cloud takes half a star's gamma value.
    #[test]
    fn a_star_behind_a_night_cloud_dims_in_gamma() {
        for (dome, cloud) in [(0.04, 0.15), (0.06, 0.18), (0.09, 0.22)] {
            for alpha in [0.2, 0.4, 0.6, 0.8] {
                for lift in [0.03, 0.12, 0.25, 0.5] {
                    let star = dome + lift;
                    let out = blended(dome, cloud, alpha, decode(star));
                    let expected = star + (cloud - star) * alpha;
                    let error = encode(out) - expected;
                    assert!(
                        error.abs() < 5.0 / 255.0,
                        "dome {dome} cloud {cloud} alpha {alpha} star {star}: off by {error}"
                    );
                }
            }
        }
    }

    // sky_backdrop.wesl `sky_layer_subtract` for one grey channel, blended over `dst`.
    fn subtracted(behind_g: f32, taken_g: f32, dst: f32) -> f32 {
        let left = decode((behind_g - taken_g).max(0.0));
        let lit = lit_backdrop(behind_g);
        let keep = ((decode((lit - taken_g).max(0.0)) - left) / (decode(lit) - decode(behind_g)))
            .clamp(0.0, 1.0);
        left - keep * decode(behind_g) + keep * dst
    }

    #[test]
    fn a_subtracting_sheet_takes_its_gamma_value_from_the_dome() {
        for (dome, taken) in [(0.12, 0.05), (0.5, 0.05), (0.03, 0.05)] {
            let out = subtracted(dome, taken, decode(dome));
            assert!((out - decode((dome - taken).max(0.0))).abs() < 1e-6);
        }
    }

    // A star drawn before the sheet loses about as much as in the reference's gamma frame.
    #[test]
    fn a_star_behind_a_subtracting_sheet_dims_in_gamma() {
        let (dome, taken) = (0.12, 0.05);
        for star in [0.2, 0.35, 0.52, 0.7] {
            let out = subtracted(dome, taken, decode(star));
            let expected = decode(star - taken);
            assert!(out < decode(star));
            assert!(
                (out - expected).abs() < (decode(star) - expected) * 0.5,
                "{star}: {out} vs {expected}"
            );
        }
    }

    #[test]
    fn the_shader_forms_the_premultiplied_gamma_difference() {
        let src = include_str!("sky_backdrop.wesl");
        for line in [
            "const BACKDROP_LIFT: f32 = 0.4;",
            "const BACKDROP_LIFT_MIN: f32 = 0.05;",
            "let left = decode(max(behind - taken, vec3<f32>(0.0)));",
            "return vec4<f32>(left - keep * decode(behind), 1.0 - keep);",
        ] {
            assert!(src.contains(line), "sky_backdrop.wesl lost `{line}`");
        }
    }

    #[test]
    fn the_shader_forms_the_premultiplied_gamma_mix() {
        let src = include_str!("sky_backdrop.wesl");
        for line in [
            "let mixed = mix(behind, gamma_rgb, alpha);",
            "let lit = lit_backdrop(behind);",
            "secant_keep(decode(mix(lit, gamma_rgb, alpha)) - decode(mixed), decode(lit) - decode(behind))",
            "return vec4<f32>(decode(mixed) - keep * decode(behind), 1.0 - keep);",
        ] {
            assert!(src.contains(line), "sky_backdrop.wesl lost `{line}`");
        }
    }
}
