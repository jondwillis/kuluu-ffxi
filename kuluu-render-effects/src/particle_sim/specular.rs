//! The specular-element class: a D3m element that adds a camera-normal environment texture.
//!
//! A generator whose setup sets render-state flag 0x01000000 draws through its own element
//! class. The sec2 0x55 record supplies that class's environment texture, a rotation vector, a
//! colour and a flags word. `docs/particle-specular-element-observations-20261214.json` records
//! the reference draw this module reproduces:
//!
//! - The element draws unlit and unfogged, whatever its own render-state bits say.
//! - The element keeps its raw TEXTUREFACTOR alpha. The blend byte 0x44 promotion does not apply.
//! - After the base stages, `rgb += alpha * env.rgb`, saturated. Alpha is unchanged.
//! - The environment coordinate is the camera-space vertex normal times a texture matrix. The
//!   matrix is a rotation from the 0x55 vector (flags bit 0), times the view rotation (bit 1).
//! - The 0x55 colour scales the texture before the draw: `2 * colour / 255` per channel.
//!   With bit 0 clear, each channel is first scaled by the element colour over 128.
//! - A texture whose name starts `!sp` clamps; any other texture wraps.
//!
//! Life tracks can replace the vector and the colour of each element
//! (docs/charts/effects-stages-and-commands-ignored.md, "Highlight tracks").

use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;

use ffxi_dat::particle_gen::{
    KeyFrameTrack, ParticleGeneratorDef, SpecularParams, SpecularTracks, TrackRef,
};

use super::{
    particle_progress, quantized, rotation_track_angle, D3mDrawPath, LiveGenerator, Particle,
    MESH_KEY_SPATIAL_QUANTUM,
};
use crate::ffxi_particle_material::{
    ParticleSpecular, ATTRIBUTE_SPECULAR_TINT, ATTRIBUTE_SPECULAR_TURN,
};
use crate::scheduler_runtime::ActionAssets;

/// 0x55 flags bit 0: rotate by the record's vector, and use the 0x55 colour unscaled.
const FLAG_VECTOR_ROTATION: u32 = 0x1;
/// 0x55 flags bit 1: rotate the coordinate by the camera's view rotation as well.
const FLAG_VIEW_ROTATION: u32 = 0x2;
/// The texture-name prefix that selects clamped addressing.
const CLAMP_NAME_PREFIX: &[u8; 3] = b"!sp";

/// True for an element drawn by the specular class. Such an element draws unlit and unfogged;
/// the DAT decoder already clears its `lit` and `fog_enabled`.
pub(crate) fn is_specular_element(def: &ParticleGeneratorDef) -> bool {
    def.specular_element
}

/// The texture-matrix rotation of the environment coordinate, as a column-vector matrix in
/// the reference's camera space (x right, y up, z forward).
///
/// With flags bit 0 the angles are `(-x, -(y + pi/2), -z)` of the 0x55 vector; without it they
/// are `(0, -pi/2, 0)`. The draw applies Z, then Y, then X to a row vector, which in column
/// form is `Rx * Ry * Rz`.
pub(crate) fn specular_rotation(params: &SpecularParams) -> Mat3 {
    let [x, y, z] = if params.flags & FLAG_VECTOR_ROTATION != 0 {
        params.vector
    } else {
        [0.0; 3]
    };
    Mat3::from_rotation_x(-x)
        * Mat3::from_rotation_y(-(y + std::f32::consts::FRAC_PI_2))
        * Mat3::from_rotation_z(-z)
}

/// The material uniform of a specular element with a resolved environment texture.
pub(crate) fn specular_uniform(params: &SpecularParams) -> ParticleSpecular {
    let [r, g, b, _] = params.color_rgba;
    let byte = |v: u8| f32::from(v) / f32::from(u8::MAX);
    ParticleSpecular {
        rotation: specular_rotation(params),
        tint: Vec4::new(byte(r), byte(g), byte(b), 1.0),
        params: Vec4::new(
            1.0,
            f32::from(params.flags & FLAG_VIEW_ROTATION != 0),
            f32::from(params.flags & FLAG_VECTOR_ROTATION == 0),
            0.0,
        ),
    }
}

/// The curves of [`SpecularTracks`]. A named track that does not resolve is empty, so it writes 0.
#[derive(Clone, Default)]
pub(super) struct SpecularCurves {
    pub(super) rotation: [Option<KeyFrameTrack>; 3],
    pub(super) color: [Option<KeyFrameTrack>; 3],
}

impl SpecularCurves {
    pub(super) fn resolve(
        tracks: &SpecularTracks,
        curve: impl Fn(TrackRef) -> KeyFrameTrack,
    ) -> Self {
        SpecularCurves {
            rotation: tracks.rotation.map(|track| track.map(&curve)),
            color: tracks.color.map(|track| track.map(&curve)),
        }
    }

    /// The 0x55 record of `p` with its tracked words at the element's life progress. The authored
    /// word replaces key 0 of its track.
    fn at(&self, authored: &SpecularParams, progress: f32) -> SpecularParams {
        let mut params = *authored;
        for (angle, track) in params.vector.iter_mut().zip(&self.rotation) {
            if let Some(track) = track {
                *angle = rotation_track_angle(track, progress, *angle);
            }
        }
        for (byte, track) in params.color_rgba.iter_mut().zip(&self.color) {
            if let Some(track) = track {
                let white = f32::from(u8::MAX);
                let value = track.sample_from(progress, Some(f32::from(*byte) / white));
                *byte = (value * white).max(0.0) as u32 as u8;
            }
        }
        params
    }
}

/// The 0x55 record that `p` draws with, for a specular element that a life track changes.
fn tracked_params(g: &LiveGenerator, p: &Particle) -> Option<SpecularParams> {
    let curves = &g.tracks.specular;
    let tracked = curves
        .rotation
        .iter()
        .chain(&curves.color)
        .any(Option::is_some);
    let authored = g.def.specular.as_ref()?;
    (tracked && is_specular_element(&g.def)).then(|| curves.at(authored, particle_progress(p)))
}

/// The tracked words of an element as its mesh key holds them.
pub(super) fn key(g: &LiveGenerator, p: &Particle) -> Option<([i32; 3], [u8; 4])> {
    tracked_params(g, p).map(|params| {
        let angle = |v: f32| quantized(v, MESH_KEY_SPATIAL_QUANTUM);
        (params.vector.map(angle), params.color_rgba)
    })
}

/// The per-vertex rotation and colour of tracked highlights.
#[derive(Default)]
pub(super) struct TrackedVertices {
    turns: Vec<[f32; 4]>,
    tints: Vec<[f32; 3]>,
}

impl TrackedVertices {
    /// Gives the state of `p` to each vertex up to `end` that has none yet.
    pub(super) fn fill(&mut self, g: &LiveGenerator, p: &Particle, end: usize) {
        if let Some(params) = tracked_params(g, p) {
            let uniform = specular_uniform(&params);
            let turn = Quat::from_mat3(&uniform.rotation).to_array();
            self.turns.resize(end, turn);
            self.tints.resize(end, uniform.tint.truncate().to_array());
        }
    }

    /// Adds the attributes to a mesh of `count` vertices. Its layout stays without them for a
    /// generator that no track changes.
    pub(super) fn insert(mut self, mesh: &mut Mesh, count: usize) {
        if self.turns.is_empty() {
            mesh.remove_attribute(ATTRIBUTE_SPECULAR_TURN);
            mesh.remove_attribute(ATTRIBUTE_SPECULAR_TINT);
            return;
        }
        self.turns.resize(count, Quat::IDENTITY.to_array());
        self.tints.resize(count, [0.0; 3]);
        mesh.insert_attribute(ATTRIBUTE_SPECULAR_TURN, self.turns);
        mesh.insert_attribute(ATTRIBUTE_SPECULAR_TINT, self.tints);
    }
}

/// The 0x55 environment texture, from the generator's tier and then the global tier.
///
/// The record names the texture by chunk id. A name that does not match a chunk id falls back
/// to the texture's own name.
pub(crate) fn specular_texture(
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    params: &SpecularParams,
    images: &mut Assets<Image>,
) -> Option<Handle<Image>> {
    let id = params.texture?;
    let name = String::from_utf8_lossy(&id)
        .trim_end_matches(['\0', ' '])
        .to_string();
    let texture = [Some(assets), global]
        .into_iter()
        .flatten()
        .find_map(|a| a.images.get(&id).or_else(|| a.images_by_name.get(&name)))?;
    let mut image = kuluu_render_gfx::dat_d3m::decoded_texture_to_image(texture);
    if id.starts_with(CLAMP_NAME_PREFIX) {
        if let ImageSampler::Descriptor(descriptor) = &mut image.sampler {
            *descriptor = ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::ClampToEdge,
                address_mode_v: ImageAddressMode::ClampToEdge,
                ..descriptor.clone()
            };
        }
    }
    Some(images.add(image))
}

/// The environment texture and uniform of `def`, when it is a specular element whose 0x55
/// texture resolves. Other elements, and a specular element without a texture, get `None`.
///
/// A specular element whose mesh resolves through the MMB fallback also gets `None`: the
/// reference draws it as a plain MMB element
/// (docs/empyreal-paradox-floor-draws-implement-c399-w63-20261224.json).
pub(crate) fn specular_layer(
    def: &ParticleGeneratorDef,
    draw_path: D3mDrawPath,
    assets: &ActionAssets,
    global: Option<&ActionAssets>,
    images: &mut Assets<Image>,
) -> Option<(Handle<Image>, ParticleSpecular)> {
    if !is_specular_element(def)
        || matches!(draw_path, D3mDrawPath::Mmb | D3mDrawPath::MmbUntextured)
    {
        return None;
    }
    let params = def.specular.as_ref()?;
    let texture = specular_texture(assets, global, params, images)?;
    Some((texture, specular_uniform(params)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(vector: [f32; 3], flags: u32) -> SpecularParams {
        SpecularParams {
            vector,
            texture: Some(*b"kori"),
            unknown_a: 10.0,
            unknown_b: 30.0,
            color_rgba: [128, 128, 128, 255],
            flags,
        }
    }

    #[test]
    fn without_the_vector_flag_the_rotation_is_a_quarter_turn_about_y() {
        let m = specular_rotation(&params([1.0, 2.0, 3.0], 0));
        // Ry(-pi/2) takes +x to +z and +z to -x.
        assert!((m * Vec3::X - Vec3::Z).length() < 1e-6);
        assert!((m * Vec3::Z + Vec3::X).length() < 1e-6);
        assert!((m * Vec3::Y - Vec3::Y).length() < 1e-6);
    }

    #[test]
    fn the_vector_flag_applies_z_then_y_then_x() {
        let v = [-0.524, 0.0, -0.541];
        let m = specular_rotation(&params(v, FLAG_VECTOR_ROTATION));
        let expected = Mat3::from_rotation_x(0.524)
            * Mat3::from_rotation_y(-std::f32::consts::FRAC_PI_2)
            * Mat3::from_rotation_z(0.541);
        assert!(m.abs_diff_eq(expected, 1e-6));
    }

    #[test]
    fn the_uniform_carries_colour_and_flag_bits() {
        let u = specular_uniform(&params([0.0; 3], FLAG_VECTOR_ROTATION | FLAG_VIEW_ROTATION));
        assert_eq!(u.params, Vec4::new(1.0, 1.0, 0.0, 0.0));
        assert!((u.tint.x - 128.0 / 255.0).abs() < 1e-6);
        let mut p = params([0.0; 3], 0);
        p.color_rgba = [10, 20, 30, 255];
        let u = specular_uniform(&p);
        assert_eq!(u.params, Vec4::new(1.0, 0.0, 1.0, 0.0));
        assert!((u.tint.x - 10.0 / 255.0).abs() < 1e-6);
        assert!((u.tint.z - 30.0 / 255.0).abs() < 1e-6);
    }

    fn track(points: &[(f32, f32)]) -> Option<KeyFrameTrack> {
        Some(KeyFrameTrack {
            points: points.to_vec(),
            curve: ffxi_dat::particle_gen::KeyFrameCurve::Linear,
        })
    }

    #[test]
    fn a_rotation_track_replaces_one_angle_and_starts_from_the_record() {
        use std::f32::consts::PI;
        let authored = params([0.1, 0.25 * PI, 0.2], FLAG_VECTOR_ROTATION);
        let mut curves = SpecularCurves::default();
        curves.rotation[1] = track(&[(0.0, 0.9), (0.5, -0.25), (1.0, -1.25)]);
        for (progress, half_turns) in [(0.0, 0.25), (0.25, 0.0), (0.5, -0.25), (1.0, 0.75)] {
            let [x, y, z] = curves.at(&authored, progress).vector;
            assert_eq!((x, z), (0.1, 0.2));
            assert!((y - half_turns * PI).abs() < 1e-5, "{progress}: {y}");
        }
    }

    #[test]
    fn a_colour_track_writes_whole_bytes_and_stops_at_zero() {
        let authored = params([0.0; 3], 0);
        let mut curves = SpecularCurves::default();
        curves.color[0] = track(&[(0.0, 0.0), (0.5, 0.501), (1.0, -0.5)]);
        curves.color[2] = track(&[]);
        let color = |progress| curves.at(&authored, progress).color_rgba;
        // 0.501 x 255 is 127.755, and a track without keys writes 0.
        assert_eq!(color(0.5), [127, 128, 0, 255]);
        assert_eq!(color(1.0), [0, 128, 0, 255]);
        assert_eq!(color(0.0), [128, 128, 0, 255]);
    }

    #[test]
    fn a_plain_element_has_no_specular_layer() {
        let def = ParticleGeneratorDef {
            specular: Some(params([0.0; 3], 0)),
            ..Default::default()
        };
        let mut images = Assets::<Image>::default();
        let assets = ActionAssets::default();
        assert!(specular_layer(&def, D3mDrawPath::D3m, &assets, None, &mut images).is_none());
    }

    #[test]
    fn an_mmb_fallback_element_has_no_specular_layer() {
        let def = ParticleGeneratorDef {
            specular_element: true,
            specular: Some(params([0.0; 3], 0)),
            ..Default::default()
        };
        let mut assets = ActionAssets::default();
        assets.images.insert(
            *b"kori",
            ffxi_dat::texture::DecodedTexture {
                width: 1,
                height: 1,
                format_tag: ffxi_dat::texture::TexFormat::Bgra32,
                alpha_scale: ffxi_dat::texture::AlphaScale::Stored,
                rgba: vec![0x80, 0x80, 0x80, 0x55],
            },
        );
        let mut images = Assets::<Image>::default();
        for (path, layered) in [
            (D3mDrawPath::D3m, true),
            (D3mDrawPath::D3mUntextured, true),
            (D3mDrawPath::Mmb, false),
            (D3mDrawPath::MmbUntextured, false),
        ] {
            let layer = specular_layer(&def, path, &assets, None, &mut images);
            assert_eq!(layer.is_some(), layered, "{path:?}");
        }
    }
}
