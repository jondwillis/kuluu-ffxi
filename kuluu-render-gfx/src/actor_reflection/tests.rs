use super::*;
use ffxi_dat::texture::{AlphaScale, TexFormat};

const SHADER: &str = include_str!("../skinned_ffxi.wesl");

/// The block powers of the two pieces in the paired record.
const CROWN_POWER: f32 = 146.0;
const MAIL_POWER: f32 = 64.0;

// CPU mirrors of skinned_ffxi.wesl; `the_mirrors_match_the_shader` pins them.
fn gain(base_alpha: f32, strength: f32, reflection: Vec3) -> Vec3 {
    (base_alpha * strength).clamp(0.0, 1.0) * reflection
}

/// `view` is the camera's world rotation. The camera looks along its own -Z.
fn cube_coord(view: Quat, normal: Vec3, toward_light: Vec3) -> Vec3 {
    let n = view.inverse() * normal;
    let r = 2.0 * n.z * n - Vec3::Z;
    let world = view * Vec3::new(-r.x, r.y, r.z);
    let z = -toward_light;
    let x = Vec3::Y.cross(z).normalize();
    let y = z.cross(x);
    Vec3::new(world.dot(x), world.dot(y), world.dot(z))
}

fn cube_uv(coord: Vec3) -> Option<Vec2> {
    let depth = -coord.z;
    if depth <= 0.0 || coord.x.abs().max(coord.y.abs()) > depth {
        return None;
    }
    Some(Vec2::splat(0.5) - 0.5 * coord.truncate() / depth)
}

#[test]
fn the_mirrors_match_the_shader() {
    for want in [
        "let r = 2.0 * n.z * n - vec3<f32>(0.0, 0.0, 1.0);",
        "view_bindings::view.world_from_view * vec4<f32>(-r.x, r.y, r.z, 0.0)",
        "let z = -toward_light;",
        "let x = normalize(cross(vec3<f32>(0.0, 1.0, 0.0), z));",
        "let y = cross(z, x);",
        "return vec3<f32>(dot(world, x), dot(world, y), dot(world, z));",
        "return vec3<f32>(n.xy, 0.0);",
        "if (depth <= 0.0 || max(abs(coord.x), abs(coord.y)) > depth) {",
        "uv = vec2<f32>(0.5) - 0.5 * coord.xy / depth;",
        "saturate(texel.a * rec.reflection_strength) * reflection_texel(rec.reflection_mode, in.reflection)",
    ] {
        assert!(SHADER.contains(want), "skinned_ffxi.wesl lacks `{want}`");
    }
    for (name, mode) in [
        ("REFLECTION_CUBE", ReflectionMode::Cube),
        ("REFLECTION_SPHERE_MAP", ReflectionMode::SphereMap),
    ] {
        let want = format!("const {name}: f32 = {:.1};", mode.shader_value());
        assert!(SHADER.contains(&want), "skinned_ffxi.wesl lacks `{want}`");
    }
    assert_eq!(ReflectionMode::None.shader_value(), 0.0);
}

#[test]
fn the_block_flags_select_the_lookup() {
    let mode = |custom, environment, spec| {
        BlockReflection::select(custom, environment, spec, MAIL_POWER).mode
    };
    assert_eq!(mode(false, false, false), ReflectionMode::None);
    assert_eq!(mode(false, true, false), ReflectionMode::None);
    assert_eq!(mode(true, false, false), ReflectionMode::None);
    assert_eq!(mode(false, false, true), ReflectionMode::Cube);
    assert_eq!(mode(false, true, true), ReflectionMode::Cube);
    assert_eq!(mode(true, false, true), ReflectionMode::Cube);
    assert_eq!(mode(true, true, false), ReflectionMode::SphereMap);
    assert_eq!(mode(true, true, true), ReflectionMode::SphereMap);
}

#[test]
fn a_block_without_reflection_has_no_strength() {
    let none = BlockReflection::select(false, true, false, CROWN_POWER);
    assert_eq!(none, BlockReflection::default());
    assert!(!none.covers_alpha());
}

#[test]
fn the_strength_truncates_half_the_power() {
    let strength = |power| BlockReflection::select(false, false, true, power).strength;
    assert_eq!(strength(146.0), 2.0 * 73.0 / 255.0);
    assert_eq!(strength(147.0), strength(146.0));
    assert_eq!(strength(-4.0), 0.0);
    assert_eq!(strength(4096.0), 2.0);
}

/// The smooth right-hand spike of the crown gained (74..75, 61, 19) in recorded views 1 and 5.
/// It is opaque, and its environment texel is (131, 109, 32).
#[test]
fn the_crown_spike_gains_the_recorded_colour() {
    let strength = BlockReflection::select(true, true, false, CROWN_POWER).strength;
    let got = gain(1.0, strength, Vec3::new(131.0, 109.0, 32.0));
    assert!(
        got.abs_diff_eq(Vec3::new(74.5, 61.5, 18.5), 1.0),
        "crown spike gain {got}"
    );
}

/// Normals that face left and down read the first texel, (8, 8, 8). The recorded gain there
/// was (4..5, 4..5, 4..5).
#[test]
fn the_dark_side_of_the_crown_gains_the_recorded_colour() {
    let strength = BlockReflection::select(true, true, false, CROWN_POWER).strength;
    let got = gain(1.0, strength, Vec3::splat(8.0));
    assert!(got.abs_diff_eq(Vec3::splat(4.6), 0.1), "{got}");
}

/// The recorded mail highlight peaked at (58, 64, 65), close to the spot's white at full base
/// alpha.
#[test]
fn the_mail_highlight_peaks_near_the_recorded_colour() {
    let strength = BlockReflection::select(false, false, true, MAIL_POWER).strength;
    let got = gain(1.0, strength, Vec3::splat(255.0));
    assert!(got.abs_diff_eq(Vec3::splat(64.0), 0.01), "{got}");
}

#[test]
fn the_weight_saturates_at_one() {
    assert_eq!(gain(1.0, 2.0, Vec3::ONE), Vec3::ONE);
}

/// Three poses of the light and camera. The spot is in the middle of the painted face.
#[test]
fn the_highlight_sits_where_the_reflection_meets_the_light() {
    let centre = Vec2::splat(0.5);
    // The light is behind the camera: a surface that faces the camera shows the spot.
    let uv = cube_uv(cube_coord(Quat::IDENTITY, Vec3::Z, Vec3::Z)).unwrap();
    assert!(uv.abs_diff_eq(centre, 1e-5), "{uv}");

    // The camera and the light turn together.
    let turned = Quat::from_euler(EulerRot::YXZ, 2.2, -0.4, 0.0);
    let toward = turned * Vec3::Z;
    let uv = cube_uv(cube_coord(turned, toward, toward)).unwrap();
    assert!(uv.abs_diff_eq(centre, 1e-5), "{uv}");

    // The light is above and behind the camera: the spot is on normals tilted halfway up.
    let raised = Vec3::new(0.0, 0.5, 0.75_f32.sqrt());
    let half = (raised + Vec3::Z).normalize();
    let uv = cube_uv(cube_coord(Quat::IDENTITY, half, raised)).unwrap();
    assert!(uv.abs_diff_eq(centre, 1e-5), "{uv}");
}

#[test]
fn a_light_in_front_of_the_camera_gives_no_highlight_on_facing_normals() {
    assert_eq!(
        cube_uv(cube_coord(Quat::IDENTITY, Vec3::Z, Vec3::NEG_Z)),
        None
    );
}

/// The camera-space X of the lookup is mirrored, so the spot for a light to the camera's right
/// is on normals tilted left.
#[test]
fn the_highlight_mirrors_the_camera_space_x_axis() {
    let light = Vec3::new(0.5, 0.0, 0.75_f32.sqrt());
    let left = (Vec3::new(-light.x, light.y, light.z) + Vec3::Z).normalize();
    let uv = cube_uv(cube_coord(Quat::IDENTITY, left, light)).unwrap();
    assert!(uv.abs_diff_eq(Vec2::splat(0.5), 1e-5), "{uv}");
}

#[test]
fn a_reflection_image_keeps_the_stored_bytes() {
    let image = reflection_image(&DecodedTexture {
        width: 1,
        height: 1,
        format_tag: TexFormat::Dxt3,
        alpha_scale: AlphaScale::Stored,
        rgba: vec![131, 109, 32, 255],
    });
    assert_eq!(image.texture_descriptor.format, TextureFormat::Rgba8Unorm);
    assert_eq!(image.texture_descriptor.mip_level_count, 1);
    assert_eq!(image.data.as_deref(), Some(&[131, 109, 32, 255][..]));
}
