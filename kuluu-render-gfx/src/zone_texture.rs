use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use ffxi_dat::texture::DecodedTexture;

pub use ffxi_dat::texture::ffxi_alpha_remap;

use ffxi_dat::texture::CUTOUT_TRANSPARENT_MAX as CUTOUT_ALPHA_RAW;

/// Alpha test cutoff used by `FfxiZoneMaterial` (`AlphaMode::Mask(0.5)`), in 8-bit.
const MASK_THRESHOLD_U8: u8 = 128;

/// True when the texture carries cutout transparency — some texel becomes fully
/// transparent after the FFXI alpha remap. Foliage/leaf textures are DXT1
/// punchthrough cutouts whose "transparent" texels are authored as black RGB;
/// such submeshes must alpha-test (Mask) or that black renders opaque.
pub fn has_cutout_alpha(t: &DecodedTexture) -> bool {
    t.stored_alphas().any(|alpha| alpha < CUTOUT_ALPHA_RAW)
}

pub use kuluu_render_core::graphics_settings::TextureQuality;

/// Build a render-ready [`Image`] from a decoded FFXI zone texture: remap alpha →
/// optional sRGB-correct mip chain → the [`zone_sampler_descriptor`] sampler.
///
/// RGB is never modified. FFXI palettized/DXT3 textures store the real surface
/// colour in their low-alpha texels (which render opaque on non-cutout models),
/// so a colour-bleed pass would smear that detail away. XIM does no bleed; we
/// match it.
///
/// The actor (`ffxi_actor_render`) and `dat_vos2` paths have their own,
/// simpler converters; they are intentional future adopters of this one.
pub fn decoded_texture_to_image(t: &DecodedTexture, q: TextureQuality) -> Image {
    let mut img = convert(t, q, false, true);
    img.sampler = ImageSampler::Descriptor(zone_sampler_descriptor(q.anisotropy));
    img
}

/// [`decoded_texture_to_image`] plus [`ffxi_dat::texture::resolve_dxt3_alpha_dither`], for
/// the camera-follow sky shells (cloud canopy, star dome).
///
/// These are the only surfaces drawn magnified enough for FFXI's stored 4-bit alpha dither
/// to resolve into visible screen-space dots instead of averaging away under minification —
/// the whole sky is one 256px texture stretched over the view. Everything else samples at or
/// below 1:1 and must not pay the filter (kuluu-u5mm).
pub fn decoded_sky_texture_to_image(t: &DecodedTexture, q: TextureQuality) -> Image {
    convert(t, q, true, true)
}

/// The texture of the weather sky layers (cloud canopy, star dome), whose stage chain runs on
/// stored bytes: unorm texels, so the sampler filters the stored values, in one level.
///
/// The stars pin this. Their dots are a texel or two wide and drawn about two texels to the
/// pixel; filtering decoded light widens them, and mips average them away
/// (docs/night-sky-filter-space-implement-1462-w85-20261223.json).
///
/// Alpha stays at the stored DAT scale: the canopy's stage table doubles it itself, so the
/// zone remap's doubling and its cutout floor would apply twice. DXT3 canopies already decode
/// at that scale. Palettized canopies decode with doubled alpha, so this reads the stored
/// alpha ([`DecodedTexture::stored_rgba`]).
pub fn decoded_canopy_texture_to_image(t: &DecodedTexture) -> Image {
    let mut img = convert(t, TextureQuality::default(), true, false);
    img.texture_descriptor.format = TextureFormat::Rgba8Unorm;
    img
}

fn convert(t: &DecodedTexture, q: TextureQuality, undither: bool, remap_alpha: bool) -> Image {
    let w = t.width.max(1);
    let h = t.height.max(1);
    let expected = (w as usize) * (h as usize) * 4;

    let mut rgba = t.stored_rgba();
    // A malformed/short buffer would break the box filter's indexing; fall back
    // to a tightly-sized buffer so downstream assumptions hold.
    rgba.resize(expected, 0);
    // Before the remap, which doubles whatever it is handed — see the note on
    // `resolve_dxt3_alpha_dither`.
    if undither {
        ffxi_dat::texture::resolve_dxt3_alpha_dither(&mut rgba, w, h);
    }
    if remap_alpha {
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = ffxi_alpha_remap(px[3]);
        }
    }

    image_with_mips(rgba, w, h, q, has_cutout_alpha(t))
}

/// Assemble a render-ready [`Image`] from final RGBA8-sRGB texels: optional
/// sRGB-correct mip chain + bilinear/anisotropic sampler. `cutout` preserves
/// alpha-test coverage across mips. The caller owns any alpha remap, so the zone
/// path (remapped) and the actor path (decoder alpha as-is) share one mip+sampler
/// builder — bare mip-0 textures alias into a shimmer under camera motion.
pub fn image_with_mips(
    mut rgba: Vec<u8>,
    w: u32,
    h: u32,
    q: TextureQuality,
    cutout: bool,
) -> Image {
    let w = w.max(1);
    let h = h.max(1);
    rgba.resize((w as usize) * (h as usize) * 4, 0);

    let (data, mip_level_count) = if q.mipmaps {
        let target_cov = if cutout {
            Some(alpha_coverage(&rgba))
        } else {
            None
        };
        build_mip_chain(rgba, w, h, target_cov)
    } else {
        (rgba, 1)
    };

    let mut img = Image::new_uninit(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    img.texture_descriptor.mip_level_count = mip_level_count;
    img.data = Some(data);
    img.sampler = ImageSampler::Descriptor(sampler_descriptor(q.anisotropy));
    img
}

/// The sampler a zone (MMB) texture uses. With anisotropy off it is the
/// reference's baseline: point minification and linear magnification over its one
/// level (docs/zone-render-gap-research-20261202.md, item 3). Distant ground
/// therefore speckles as the camera moves. Anisotropy above 1 needs linear
/// filters, so those settings take [`sampler_descriptor`] unchanged.
pub fn zone_sampler_descriptor(anisotropy: u16) -> ImageSamplerDescriptor {
    let linear = sampler_descriptor(anisotropy);
    if anisotropy > 1 {
        return linear;
    }
    ImageSamplerDescriptor {
        min_filter: ImageFilterMode::Nearest,
        ..linear
    }
}

/// The linear sampler of every other DAT texture: bilinear min/mag + trilinear
/// mips, repeat wrap. `anisotropy > 1` raises the anisotropy clamp (filters stay Linear,
/// which anisotropy requires).
pub fn sampler_descriptor(anisotropy: u16) -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        address_mode_w: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: anisotropy.max(1),
        ..Default::default()
    }
}

fn mip_level_count(w: u32, h: u32) -> u32 {
    32 - w.max(h).max(1).leading_zeros()
}

fn mip_chain_byte_len(w: u32, h: u32, levels: u32) -> usize {
    let (mut w, mut h) = (w, h);
    let mut total = 0usize;
    for _ in 0..levels {
        total += (w as usize) * (h as usize) * 4;
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    total
}

/// Each level downsamples from the slice it already occupies in the accumulating
/// chain: a separate `prev` buffer costs a second full-size copy for the whole build.
fn build_mip_chain(mip0: Vec<u8>, w: u32, h: u32, target_cov: Option<f32>) -> (Vec<u8>, u32) {
    let levels = mip_level_count(w, h);
    let mut data = mip0;
    data.reserve_exact(mip_chain_byte_len(w, h, levels).saturating_sub(data.len()));
    let mut prev_off = 0usize;
    let (mut pw, mut ph) = (w, h);
    for _ in 1..levels {
        let nw = (pw / 2).max(1);
        let nh = (ph / 2).max(1);
        let prev_len = (pw as usize) * (ph as usize) * 4;
        let mut next = downsample_box_srgb(&data[prev_off..prev_off + prev_len], pw, ph, nw, nh);
        if let Some(cov) = target_cov {
            rescale_alpha_to_coverage(&mut next, cov);
        }
        prev_off += prev_len;
        data.extend_from_slice(&next);
        pw = nw;
        ph = nh;
    }
    (data, levels)
}

#[inline]
pub fn srgb_to_linear(c: u8) -> f32 {
    let s = c as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn linear_to_srgb(l: f32) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let s = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Box-filter downsample. RGB is averaged in **linear** space (the texture is
/// sRGB-encoded; averaging the bytes directly would darken the result); alpha is
/// linear already and averaged as-is.
fn downsample_box_srgb(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let (sw, sh, dw, dh) = (sw as usize, sh as usize, dw as usize, dh as usize);
    let mut out = vec![0u8; dw * dh * 4];
    for dy in 0..dh {
        for dx in 0..dw {
            let sx0 = (dx * 2).min(sw - 1);
            let sx1 = (dx * 2 + 1).min(sw - 1);
            let sy0 = (dy * 2).min(sh - 1);
            let sy1 = (dy * 2 + 1).min(sh - 1);
            let (mut lr, mut lg, mut lb, mut a) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for &(sx, sy) in &[(sx0, sy0), (sx1, sy0), (sx0, sy1), (sx1, sy1)] {
                let s = (sy * sw + sx) * 4;
                lr += srgb_to_linear(src[s]);
                lg += srgb_to_linear(src[s + 1]);
                lb += srgb_to_linear(src[s + 2]);
                a += src[s + 3] as f32;
            }
            let d = (dy * dw + dx) * 4;
            out[d] = linear_to_srgb(lr / 4.0);
            out[d + 1] = linear_to_srgb(lg / 4.0);
            out[d + 2] = linear_to_srgb(lb / 4.0);
            out[d + 3] = (a / 4.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn alpha_coverage(rgba: &[u8]) -> f32 {
    let n = rgba.len() / 4;
    if n == 0 {
        return 0.0;
    }
    let passing = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[3] >= MASK_THRESHOLD_U8)
        .count();
    passing as f32 / n as f32
}

/// Castaño's "Improved Alpha-Tested Magnification": scale this mip's alpha so the
/// fraction of texels above the mask threshold matches `target` (mip 0's
/// coverage). Binary search on the scale factor.
fn rescale_alpha_to_coverage(rgba: &mut [u8], target: f32) {
    let n = rgba.len() / 4;
    if n == 0 {
        return;
    }
    let thresh = MASK_THRESHOLD_U8 as f32;
    let (mut lo, mut hi) = (0.0f32, 4.0f32);
    let mut scale = 1.0f32;
    for _ in 0..10 {
        scale = 0.5 * (lo + hi);
        let cov = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| (p[3] as f32 * scale).min(255.0) >= thresh)
            .count() as f32
            / n as f32;
        if cov < target {
            lo = scale;
        } else {
            hi = scale;
        }
    }
    for p in rgba.as_chunks_mut::<4>().0 {
        p[3] = (p[3] as f32 * scale).min(255.0).round() as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::texture::{AlphaScale, TexFormat};

    fn tex(width: u32, height: u32, rgba: Vec<u8>) -> DecodedTexture {
        DecodedTexture {
            width,
            height,
            format_tag: TexFormat::Bgra32,
            alpha_scale: AlphaScale::Stored,
            rgba,
        }
    }

    fn image_alpha(img: &Image) -> Vec<u8> {
        img.data
            .as_ref()
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| p[3])
            .collect()
    }

    // Stored alpha values that are not 4-bit nibble steps, so the DXT3 dither pass
    // declines them and the converter's alpha handling is observed alone.
    const STORED_ALPHA: [u8; 4] = [0x00, 0x23, 0x5A, 0x71];

    fn rgba_with_alpha(alpha: &[u8]) -> Vec<u8> {
        alpha.iter().flat_map(|&a| [90, 100, 110, a]).collect()
    }

    #[test]
    fn canopy_receives_stored_alpha_from_a_palettized_texture() {
        let t = DecodedTexture::palettized(2, 2, rgba_with_alpha(&STORED_ALPHA));
        let img = decoded_canopy_texture_to_image(&t);
        assert_eq!(image_alpha(&img), STORED_ALPHA);
    }

    #[test]
    fn canopy_texels_stay_stored_bytes_in_one_level() {
        let t = DecodedTexture::palettized(2, 2, rgba_with_alpha(&STORED_ALPHA));
        let img = decoded_canopy_texture_to_image(&t);
        assert_eq!(img.texture_descriptor.format, TextureFormat::Rgba8Unorm);
        assert_eq!(img.texture_descriptor.mip_level_count, 1);
        assert_eq!(&img.data.as_ref().expect("texels")[..3], [90, 100, 110]);
    }

    #[test]
    fn canopy_keeps_dxt3_alpha_unchanged() {
        let t = DecodedTexture {
            width: 2,
            height: 2,
            format_tag: TexFormat::Dxt3,
            alpha_scale: AlphaScale::Stored,
            rgba: rgba_with_alpha(&STORED_ALPHA),
        };
        let img = decoded_canopy_texture_to_image(&t);
        assert_eq!(image_alpha(&img), STORED_ALPHA);
    }

    /// Stored alpha with no 4-bit nibble steps, from low through above 0x7F.
    const ZONE_STORED_ALPHA: [u8; 4] = [0x23, 0x50, 0xC1, 0xFE];

    #[test]
    fn zone_remap_gives_palettized_and_dxt3_the_same_alpha_at_equal_stored_alpha() {
        let dxt3 = DecodedTexture {
            width: 2,
            height: 2,
            format_tag: TexFormat::Dxt3,
            alpha_scale: AlphaScale::Stored,
            rgba: rgba_with_alpha(&ZONE_STORED_ALPHA),
        };
        let pal = DecodedTexture::palettized(2, 2, rgba_with_alpha(&ZONE_STORED_ALPHA));
        let q = TextureQuality::default();
        let a = image_alpha(&decoded_texture_to_image(&dxt3, q));
        let b = image_alpha(&decoded_texture_to_image(&pal, q));
        assert_eq!(a, b);
        assert_eq!(a[1], 0xA0, "stored 0x50 remaps once to 0xA0, not opaque");
        assert!(!has_cutout_alpha(&pal));
        let low = DecodedTexture::palettized(1, 1, rgba_with_alpha(&[0x0F]));
        assert!(
            has_cutout_alpha(&low),
            "stored 0x0F is a cutout, as for DXT"
        );
    }

    #[test]
    fn alpha_remap_obeys_lotus_spec() {
        assert_eq!(ffxi_alpha_remap(0x00), 0);
        assert_eq!(ffxi_alpha_remap(0x0F), 0, "top nibble 0 -> transparent");
        assert_eq!(ffxi_alpha_remap(0x80), 255);
        assert_eq!(ffxi_alpha_remap(0xFF), 255);
    }

    #[test]
    fn cutout_detected_from_raw_alpha() {
        let opaque = tex(1, 1, vec![10, 20, 30, 0xFF]);
        assert!(!has_cutout_alpha(&opaque));
        let cut = tex(1, 1, vec![10, 20, 30, 0x08]);
        assert!(has_cutout_alpha(&cut), "raw alpha < 16 -> cutout");
    }

    #[test]
    fn rgb_is_never_modified() {
        // A transparent black texel beside an opaque one must keep its black RGB
        // (palettized textures store real colour in low-alpha texels; XIM never
        // bleeds). 2x1, no mips.
        let t = tex(2, 1, vec![0, 200, 0, 255, 0, 0, 0, 0]);
        let img = decoded_texture_to_image(&t, TextureQuality::default());
        let data = img.data.unwrap();
        assert_eq!(&data[4..7], &[0, 0, 0], "transparent texel RGB untouched");
    }

    fn filters(sampler: &ImageSamplerDescriptor) -> (bool, bool) {
        (
            matches!(sampler.min_filter, ImageFilterMode::Nearest),
            matches!(sampler.mag_filter, ImageFilterMode::Linear),
        )
    }

    #[test]
    fn a_vanilla_zone_texture_minifies_by_point_and_magnifies_linearly() {
        let t = tex(4, 4, vec![255; 4 * 4 * 4]);
        let img = decoded_texture_to_image(&t, TextureQuality::default());
        let ImageSampler::Descriptor(sampler) = &img.sampler else {
            panic!("a zone texture names its sampler");
        };
        assert_eq!(filters(sampler), (true, true));
        assert_eq!(sampler.anisotropy_clamp, 1);
    }

    #[test]
    fn anisotropic_zone_samplers_and_other_textures_stay_linear() {
        assert_eq!(filters(&zone_sampler_descriptor(4)), (false, true));
        assert_eq!(filters(&sampler_descriptor(1)), (false, true));
    }

    #[test]
    fn vanilla_is_single_level() {
        let t = tex(4, 4, vec![255; 4 * 4 * 4]);
        let img = decoded_texture_to_image(&t, TextureQuality::default());
        assert_eq!(
            img.texture_descriptor.mip_level_count, 1,
            "no mips by default"
        );
        assert_eq!(img.data.unwrap().len(), 4 * 4 * 4);
    }

    #[test]
    fn mip_chain_byte_length_matches_descriptor() {
        // 4x4 opaque white.
        let t = tex(4, 4, vec![255; 4 * 4 * 4]);
        let img = decoded_texture_to_image(
            &t,
            TextureQuality {
                mipmaps: true,
                anisotropy: 1,
            },
        );
        let levels = img.texture_descriptor.mip_level_count;
        assert_eq!(levels, 3, "4x4 -> mips 4,2,1");
        let mut expected = 0usize;
        let (mut w, mut h) = (4u32, 4u32);
        for _ in 0..levels {
            expected += (w * h * 4) as usize;
            w = (w / 2).max(1);
            h = (h / 2).max(1);
        }
        assert_eq!(img.data.as_ref().unwrap().len(), expected);
    }

    /// The fixture uses distinct opaque texels (a uniform image hides an offset
    /// slip), and keeps alpha at 255 so the cutout coverage rescale does not engage.
    #[test]
    fn mip_levels_match_the_box_filter_reference() {
        fn box_filter(src: &[u8], sw: usize, x: usize, y: usize) -> [u8; 4] {
            let texel = |x: usize, y: usize| -> &[u8] {
                let o = (y * sw + x) * 4;
                &src[o..o + 4]
            };
            let quad = [
                texel(x * 2, y * 2),
                texel(x * 2 + 1, y * 2),
                texel(x * 2, y * 2 + 1),
                texel(x * 2 + 1, y * 2 + 1),
            ];
            let mut out = [255u8; 4];
            for (c, slot) in out.iter_mut().take(3).enumerate() {
                *slot = linear_to_srgb(
                    quad.iter().map(|t| srgb_to_linear(t[c])).sum::<f32>() / quad.len() as f32,
                );
            }
            out[3] =
                (quad.iter().map(|t| t[3] as f32).sum::<f32>() / quad.len() as f32).round() as u8;
            out
        }

        let rgba: Vec<u8> = (0..16)
            .flat_map(|i: u8| [i.wrapping_mul(17), 255 - i * 15, i * 3 + 7, 255])
            .collect();
        let img = decoded_texture_to_image(
            &tex(4, 4, rgba.clone()),
            TextureQuality {
                mipmaps: true,
                anisotropy: 1,
            },
        );
        assert_eq!(img.texture_descriptor.mip_level_count, 3, "4x4 -> 4,2,1");
        let data = img.data.expect("mip chain");

        let mut mip1: Vec<u8> = Vec::new();
        for y in 0..2 {
            for x in 0..2 {
                mip1.extend_from_slice(&box_filter(&rgba, 4, x, y));
            }
        }
        assert_eq!(&data[64..80], &mip1[..], "mip 1 must box-filter mip 0");
        assert_eq!(
            &data[80..84],
            &box_filter(&mip1, 2, 0, 0)[..],
            "mip 2 must box-filter mip 1 — reading the wrong chain offset still \
             yields the right byte count and passes every length assert"
        );
    }

    #[test]
    fn zone_images_stay_cpu_readable() {
        let img =
            decoded_texture_to_image(&tex(1, 1, vec![1, 2, 3, 255]), TextureQuality::default());
        assert_eq!(
            img.asset_usage,
            RenderAssetUsages::default(),
            "dat_mmb::apply_texture_filtering_system patches the sampler of pooled zone \
             textures through Assets<Image>::get_mut; a RENDER_WORLD-only image fails \
             re-extraction (GpuImage::take_gpu_data -> AlreadyExtracted) and the Texture \
             Filtering setting silently stops applying"
        );
    }

    #[test]
    fn coverage_preserving_holds_cutout_fraction() {
        // 4x4 with exactly half the texels opaque (checkerboard). Coverage at
        // mip 0 is 0.5; the 1x1 mip's single texel must stay above threshold so
        // the cutout doesn't vanish.
        let mut rgba = Vec::new();
        for i in 0..16 {
            let a = if i % 2 == 0 { 0xFFu8 } else { 0x00u8 };
            rgba.extend_from_slice(&[120, 120, 120, a]);
        }
        let t = tex(4, 4, rgba);
        let img = decoded_texture_to_image(
            &t,
            TextureQuality {
                mipmaps: true,
                anisotropy: 1,
            },
        );
        let data = img.data.unwrap();
        // Last mip is the final 4 bytes (1x1).
        let last_alpha = data[data.len() - 1];
        assert!(
            last_alpha >= MASK_THRESHOLD_U8,
            "1x1 mip alpha {last_alpha} fell below threshold — cutout dissolved"
        );
    }
}
