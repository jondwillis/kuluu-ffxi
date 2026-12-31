use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use ffxi_dat::d3m::D3m;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum D3mBlendMode {
    #[default]
    Additive,

    Blended,

    Subtractive,
}

impl D3mBlendMode {
    pub fn alpha_mode(self) -> AlphaMode {
        match self {
            Self::Additive => AlphaMode::Add,
            Self::Blended => AlphaMode::Blend,
            Self::Subtractive => AlphaMode::Multiply,
        }
    }
}

pub fn d3m_to_mesh(d3m: &D3m) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    let positions: Vec<[f32; 3]> = d3m.vertices.iter().map(|v| v.pos).collect();
    let normals: Vec<[f32; 3]> = d3m.vertices.iter().map(|v| v.normal).collect();
    let uvs: Vec<[f32; 2]> = d3m.vertices.iter().map(|v| v.uv).collect();
    let colors: Vec<[f32; 4]> = d3m.vertices.iter().map(|v| v.color).collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    let indices: Vec<u32> = (0..d3m.vertices.len() as u32).collect();
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

pub fn decoded_texture_to_image(t: &ffxi_dat::texture::DecodedTexture) -> Image {
    convert(t, false)
}

/// [`decoded_texture_to_image`] plus [`ffxi_dat::texture::resolve_dxt3_alpha_dither`], for the
/// camera-follow celestial billboards.
///
/// Same case as `zone_texture::decoded_canopy_texture_to_image`: the celestial set rides fixed
/// spheres around the camera (`SUN_DISTANCE`, `MOON_DISTANCE`), so its on-screen size is set by
/// its own scale rather than by distance, and its sheets are 4-bit-alpha DXT3 (`dat-sky-alpha-histogram`
/// on zone files 210/331: `weat/<type>/kasa` is 100% the nibble 7/8 dithered-opaque pair,
/// `moonshap` a nibble ramp). kuluu-u5mm already made this call for `moonshap` on the
/// moon-material path (moon_material.rs load_moon_sprite_sheet), so the two paths agree on the one sheet they share.
/// Every other D3M particle sheet keeps the plain converter — their on-screen sampling has not
/// been surveyed, and `resolve_dxt3_alpha_dither` declines non-nibble alpha anyway, so widening
/// the set is an argument to make per set, not a correctness gap (kuluu-d9wv).
pub fn decoded_sky_texture_to_image(t: &ffxi_dat::texture::DecodedTexture) -> Image {
    convert(t, true)
}

/// Convert one decoded D3M texture with texel alpha at the stored DAT scale. The reference
/// uploads texel alpha unchanged, and the particle stage tables in `ffxi_particle.wesl` apply
/// its MODULATE2X/4X gains (docs/texture-alpha-upload-observations-20261129.json). When
/// `undither` is set the DXT3 alpha dither is resolved as well.
fn convert(t: &ffxi_dat::texture::DecodedTexture, undither: bool) -> Image {
    use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let mut rgba = t.stored_rgba();
    if undither {
        ffxi_dat::texture::resolve_dxt3_alpha_dither(&mut rgba, t.width, t.height);
    }
    let mut image = Image::new(
        Extent3d {
            width: t.width,
            height: t.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        rgba,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    // Scrolling water sheets (zone-static generators) drive UVs past [0,1]; Repeat
    // tiles the sprite instead of smearing the edge texel.
    //
    // Bevy's default descriptor filters Nearest, which no FFXI surface does: a particle sheet is
    // drawn magnified (the dust-storm sheet is a 128px texture over a 6x4 quad a few yalms from
    // the camera) and reads as blocks of texels. Bilinear matches what zone_texture's
    // `sampler_descriptor` gives every other DAT texture; mips need the graphics-settings
    // TextureQuality this path has no access to.
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::d3m::D3mVertex;

    fn synth_d3m(num_triangles: u16) -> D3m {
        let mut verts = Vec::with_capacity((num_triangles as usize) * 3);
        for i in 0..(num_triangles as usize) * 3 {
            verts.push(D3mVertex {
                pos: [i as f32, 0.0, 0.0],
                normal: [0.0, 1.0, 0.0],
                color: [1.0, 1.0, 1.0, 1.0],
                uv: [0.0, 0.0],
            });
        }
        D3m {
            name: *b"d3m0",
            num_triangles,
            material_count: 1,
            texture_name: *b"flame_a\0\0\0\0\0\0\0\0\0",
            entries: Vec::new(),
            vertices: verts,
        }
    }

    #[test]
    fn blend_mode_maps_to_bevy_alpha() {
        assert_eq!(D3mBlendMode::Additive.alpha_mode(), AlphaMode::Add);
        assert_eq!(D3mBlendMode::Blended.alpha_mode(), AlphaMode::Blend);
        assert_eq!(D3mBlendMode::Subtractive.alpha_mode(), AlphaMode::Multiply);
    }

    #[test]
    fn mesh_has_one_index_per_vertex() {
        let d = synth_d3m(2);
        let mesh = d3m_to_mesh(&d);
        assert!(mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .is_some_and(|a| a.len() == 6));
        match mesh.indices().unwrap() {
            Indices::U32(idx) => {
                assert_eq!(idx.len(), 6);
                assert_eq!(idx[0], 0);
                assert_eq!(idx[5], 5);
            }
            _ => panic!("expected u32 indices"),
        }
    }

    #[test]
    fn empty_d3m_produces_empty_mesh() {
        let d = synth_d3m(0);
        let mesh = d3m_to_mesh(&d);
        assert_eq!(
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
                .map(|a| a.len())
                .unwrap_or(0),
            0
        );
    }

    /// The particle converter keeps the stored alpha of DXT3 and palettized texels, above
    /// 0x7F too. The reference uploads both unchanged (kuluu-next-y6mp.2).
    #[test]
    fn particle_textures_keep_the_stored_alpha() {
        use ffxi_dat::texture::{AlphaScale, DecodedTexture, TexFormat};
        let stored = [0x08, 0x30, 0x80, 0xC0, 0xFF];
        let rgba: Vec<u8> = stored.iter().flat_map(|&a| [10, 20, 30, a]).collect();
        let dxt3 = DecodedTexture {
            width: stored.len() as u32,
            height: 1,
            format_tag: TexFormat::Dxt3,
            alpha_scale: AlphaScale::Stored,
            rgba: rgba.clone(),
        };
        let palettized = DecodedTexture::palettized(stored.len() as u32, 1, rgba);
        let alpha = |img: Image| -> Vec<u8> {
            img.data.expect("converted image carries its texels")[3..]
                .iter()
                .step_by(4)
                .copied()
                .collect()
        };
        assert_eq!(alpha(decoded_texture_to_image(&dxt3)), stored);
        assert_eq!(alpha(decoded_texture_to_image(&palettized)), stored);
    }

    /// A DXT3 alpha plane holds nibble multiples only, so an authored half-opaque 0x80 ships
    /// as the nibble 7/8 pair stippled across neighbours - what `weat/<type>/kasa` is, end to
    /// end. The sky converter averages that back out; the shared particle converter the other
    /// D3M sheets go through leaves the stipple in place.
    /// texture.rs
    #[test]
    fn only_the_sky_converter_resolves_the_dxt3_alpha_stipple() {
        use ffxi_dat::texture::{DecodedTexture, TexFormat};

        const DITHER_LO: u8 = 0x77;
        const DITHER_HI: u8 = 0x88;
        const SIDE: u32 = 8;
        /// 0x80's recovered mean is 127.5, which no 8-bit alpha holds, so it splits 127/128.
        /// One step is the floor, not a slack tolerance.
        /// texture.rs
        const RESOLVED_RESIDUAL_MAX: u8 = 1;

        let mut rgba = Vec::with_capacity((SIDE * SIDE * 4) as usize);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let a = if (x + y) % 2 == 0 {
                    DITHER_LO
                } else {
                    DITHER_HI
                };
                rgba.extend_from_slice(&[40, 50, 60, a]);
            }
        }
        let t = DecodedTexture {
            width: SIDE,
            height: SIDE,
            format_tag: TexFormat::Dxt3,
            alpha_scale: ffxi_dat::texture::AlphaScale::Stored,
            rgba,
        };

        let spread = |img: Image| {
            let alpha: Vec<u8> = img
                .data
                .expect("converted image carries its texels")
                .as_chunks::<4>()
                .0
                .iter()
                .map(|p| p[3])
                .collect();
            let lo = *alpha.iter().min().expect("non-empty");
            let hi = *alpha.iter().max().expect("non-empty");
            (lo, hi - lo)
        };

        assert_eq!(
            spread(decoded_texture_to_image(&t)),
            (DITHER_LO, DITHER_HI - DITHER_LO),
            "the shared particle converter must not undither"
        );
        let (sky_lo, sky_spread) = spread(decoded_sky_texture_to_image(&t));
        assert!(
            sky_spread <= RESOLVED_RESIDUAL_MAX && sky_lo > DITHER_LO,
            "celestial converter left alpha spread {sky_spread} from {sky_lo}"
        );
    }
}
