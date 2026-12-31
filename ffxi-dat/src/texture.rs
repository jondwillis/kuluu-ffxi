use crate::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TexFormat {
    Dxt1,

    Dxt3,

    Bgra32,

    Argb32,
}

impl TexFormat {
    pub fn from_magic(magic: &[u8]) -> Option<Self> {
        match magic {
            b"3TXD" => Some(Self::Dxt3),
            b"1TXD" => Some(Self::Dxt1),
            b"BGRA" => Some(Self::Bgra32),
            b"ARGB" => Some(Self::Argb32),
            _ => None,
        }
    }
}

/// Scale of [`DecodedTexture::rgba`] alpha relative to the alpha stored in the DAT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlphaScale {
    /// Alpha is the stored value, so opaque texels usually read 0x80.
    Stored,
    /// Alpha is the stored value doubled and saturated at 0xFF. `stored` keeps the
    /// stored alpha of each texel in texel order, because the doubling loses stored
    /// values above 0x7F. The reference uploads those values unchanged.
    Doubled { stored: Vec<u8> },
}

#[derive(Debug, Clone)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub format_tag: TexFormat,
    /// Palettized decodes double their alpha. DXT and raw 32-bit decodes keep the
    /// stored alpha. Consumers that need the stored scale use [`Self::stored_rgba`].
    pub alpha_scale: AlphaScale,
    pub rgba: Vec<u8>,
}

impl DecodedTexture {
    /// Builds a palettized decode from texels at the stored DAT scale. [`Self::rgba`]
    /// gets the doubled alpha, saturated at 0xFF, and the stored alpha is kept.
    pub fn palettized(width: u32, height: u32, mut rgba: Vec<u8>) -> Self {
        let stored = rgba.as_chunks::<4>().0.iter().map(|px| px[3]).collect();
        for px in rgba.as_chunks_mut::<4>().0 {
            px[3] = px[3].saturating_mul(2);
        }
        Self {
            width,
            height,
            format_tag: TexFormat::Bgra32,
            alpha_scale: AlphaScale::Doubled { stored },
            rgba,
        }
    }

    /// Alpha of each texel at the stored DAT scale, in texel order.
    pub fn stored_alphas(&self) -> impl Iterator<Item = u8> + '_ {
        self.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .enumerate()
            .map(|(texel, px)| match &self.alpha_scale {
                AlphaScale::Stored => px[3],
                AlphaScale::Doubled { stored } => stored[texel],
            })
    }

    /// This decode with [`Self::rgba`] alpha at the stored scale.
    pub fn into_stored(mut self) -> Self {
        if let AlphaScale::Doubled { stored } = &self.alpha_scale {
            for (px, &alpha) in self.rgba.as_chunks_mut::<4>().0.iter_mut().zip(stored) {
                px[3] = alpha;
            }
            self.alpha_scale = AlphaScale::Stored;
        }
        self
    }

    /// Copy of [`Self::rgba`] with every alpha at the stored scale, so palettized and
    /// DXT textures with the same stored alpha give the same texel.
    pub fn stored_rgba(&self) -> Vec<u8> {
        let mut rgba = self.rgba.clone();
        for (px, alpha) in rgba
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(self.stored_alphas())
        {
            px[3] = alpha;
        }
        rgba
    }
}

/// Raw decoded alpha below this remaps to fully transparent, so
/// `ffxi_alpha_remap(raw) == 0 <=> raw < CUTOUT_TRANSPARENT_MAX`. Consumers key their
/// cutout detection off the same threshold (`zone_texture::has_cutout_alpha`).
pub const CUTOUT_TRANSPARENT_MAX: u8 = 16;

/// FFXI authors texture alpha at half scale (the DXT "bc2/8" convention from
/// Lotus/AltanaViewer), so a fully opaque texel decodes as 0x80, not 0xFF. Double it back
/// to the full range.
///
/// The doubling is continuous, NOT a re-quantization of the top nibble. Reading only the
/// top nibble stretched DXT3's 0x11 alpha step to 32/255, doubling the amplitude of every
/// ordered dither in FFXI's 4-bit alpha (see [`DXT3_ALPHA_DITHER_STEP`]) instead of
/// resolving it, and posterized the 8-bit formats — the BGRA32 `fine`/`suny` sky canopies
/// carry a smooth 0-255 alpha ramp — down to nine levels (kuluu-u5mm).
///
/// The reference uploads texel alpha unchanged and applies its 2x/4x gains in the texture
/// stages (docs/texture-alpha-upload-observations-20261129.json). Apply this remap only
/// where a Kuluu shader does not already apply those gains.
#[inline]
pub fn ffxi_alpha_remap(raw: u8) -> u8 {
    if raw < CUTOUT_TRANSPARENT_MAX {
        return 0;
    }
    (raw as u16 * 2).min(255) as u8
}

/// Apply [`ffxi_alpha_remap`] across an RGBA buffer in place.
pub fn apply_ffxi_alpha_remap(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        px[3] = ffxi_alpha_remap(px[3]);
    }
}

fn token(raw: &[u8]) -> String {
    let s: String = raw
        .iter()
        .map(|&b| {
            if (0x20..0x7f).contains(&b) {
                b as char
            } else {
                '\0'
            }
        })
        .take_while(|&c| c != '\0')
        .collect();
    s.trim().to_string()
}

pub const NAMESPACE_LEN: usize = imginfo::TOKEN_LEN;

// research/xim DatResource.kt TextureName — a fully qualified 16-char texture name splits into
// a namespace (bytes 0..8) and a local name (bytes 8..16).
pub fn split_qualified_name(raw16: &[u8]) -> (String, String) {
    (
        token(&raw16[..imginfo::TOKEN_LEN.min(raw16.len())]),
        token(&raw16[imginfo::TOKEN_LEN.min(raw16.len())..]),
    )
}

/// The 16 raw bytes at Img payload +1, the name a mesh link compares. Unlike
/// [`extract_texture_tokens`] this reads every Img whatever its type byte.
pub fn img_raw_name(body: &[u8]) -> Option<[u8; 16]> {
    body.get(1..imginfo::NAME_END)?.try_into().ok()
}

/// Tier 1 of the reference name resolver: the 16 link bytes equal the Img name bytes.
///
/// The reference compares each link byte sign-extended with the Img byte zero-extended, so a
/// link byte of 0x80 or above never matches (docs/particle-texture-link-name-resolution-
/// 20261220.md, Tier 1).
pub fn link_name_matches_img(link: &[u8; 16], img: &[u8; 16]) -> bool {
    link == img && link.iter().all(u8::is_ascii)
}

/// Tier 2 of the reference name resolver: the local halves, bytes 8..16, are equal.
pub fn local_half(name: &[u8; 16]) -> [u8; 8] {
    name[NAMESPACE_LEN..].try_into().expect("16 - 8 bytes")
}

pub fn extract_texture_tokens(body: &[u8]) -> Option<(String, String)> {
    if body.len() < imginfo::NAME_END || !imginfo::NAMED_HEADER_FLAGS.contains(&body[0]) {
        return None;
    }
    let (namespace, local) = split_qualified_name(&body[1..imginfo::NAME_END]);
    // A blank local token is not a name: keyed into the name maps it would collide with every
    // other blank-named chunk and with every mesh that names no texture at all.
    (!local.is_empty()).then_some((namespace, local))
}

pub fn extract_texture_name(body: &[u8]) -> Option<String> {
    extract_texture_tokens(body).map(|(_, id)| id)
}

mod imginfo {

    pub const FLG_DXT: u8 = 0xA1;

    pub(super) const FLG_PALETTE: u8 = 0x91;

    // research/xim TextureSection.kt read textureId, :73-79 — 0xB1 repeats 0x91's palettised layout with
    // one extra header word, which is why its palette/pixel offsets sit 4 bytes later.
    pub(super) const FLG_PALETTE_EXT: u8 = 0xB1;

    // research/XIClient ImageData.h ImageData — the header is `unsigned char Format;
    // ResourceID TextureName;` with no union or variant, and GameTexture::ConfigureFromImageData
    // (GameTexture.cpp GameTexture::ConfigureFromImageData) copies TextureName as its first statement, before the
    // GetTextureFormat() switch at :212-245. The name field is therefore unconditional across
    // type bytes: these two name themselves exactly where the 0x9x/0xAx/0xBx kinds do.
    // (research/xim TextureSection.kt read `warn`s on them, but that is an unhandled case, not
    // evidence of an absent name; XIClient is the stronger tier per research/AGENTS.md.)
    // The loader reads the kind (bits 4-6) and the compressed bit (bit 7) of the type byte and
    // not its low nibble, so 0x80 and 0x81 take one path
    // (docs/imginfo-0x81-loader-static-implement-2d89-w184-20261229.json).
    pub(super) const FLG_FMT0: u8 = 0x01;

    pub(super) const FLG_FMT0_COMPRESSED: u8 = 0x81;

    pub(super) const FLG_FMT0_COMPRESSED_ALT: u8 = 0x80;

    pub(super) const NAMED_HEADER_FLAGS: [u8; 6] = [
        FLG_DXT,
        FLG_PALETTE,
        FLG_PALETTE_EXT,
        FLG_FMT0,
        FLG_FMT0_COMPRESSED,
        FLG_FMT0_COMPRESSED_ALT,
    ];

    pub(super) const NAME_END: usize = 0x11;

    pub(super) const TOKEN_LEN: usize = 8;

    pub(super) const WIDTH_OFF: usize = 0x15;

    pub(super) const HEIGHT_OFF: usize = 0x19;

    pub(super) const DIMS_END: usize = 0x1D;

    // Every type byte shares this header: 0xA1 puts its DXT fourcc here, the palettised kinds
    // their palette.
    pub(super) const HEADER_END: usize = 0x39;

    pub(super) const MAGIC_OFF: usize = HEADER_END;

    pub(super) const MAGIC_END: usize = 0x3D;

    pub(super) const HEADER_SIZE: usize = 0x45;

    pub(super) const PALETTE_OFF: usize = HEADER_END;

    // 256 BGRA entries.
    pub(super) const PALETTE_LEN: usize = 0x400;

    pub(super) const PIXELS_OFF: usize = PALETTE_OFF + PALETTE_LEN;

    // Kind 3 stores its compression level before the raw image payload.
    // See docs/texture-alpha-upload-observations-20261129.json.
    pub(super) const EXT_HEADER_WORD: usize = 4;

    pub(super) const PALETTE_OFF_EXT: usize = PALETTE_OFF + EXT_HEADER_WORD;

    pub(super) const PIXELS_OFF_EXT: usize = PALETTE_OFF_EXT + PALETTE_LEN;

    // The u16 bit count of the embedded bitmap header (BITMAPINFOHEADER biBitCount). A 32-bit
    // 0xB1 image stores raw BGRA rows at PALETTE_OFF_EXT, with no palette, bottom row first.
    pub(super) const BIT_COUNT_OFF: usize = 0x1F;

    pub(super) const BIT_COUNT_32: u16 = 32;

    pub(super) const BIT_COUNT_8: u16 = 8;

    // The colour depth of the destination texture, 16, 24 or 32 bits, which also sets the size
    // of a palette entry.
    pub(super) const DEPTH_OFF: usize = 0x35;

    pub(super) const DEPTH_32: u8 = 32;

    // An appended DXT copy is a fourcc, its byte length, its row pitch, then the blocks.
    pub(super) const APPENDED_DXT_HEADER_LEN: usize = 12;

    // A 4-bit 0xB1 image has 16 BGRA entries and two texels per byte, high nibble first,
    // bottom row first. Reference upload at FFXiMain.dll RVA 0x39F70.
    pub(super) const BIT_COUNT_4: u16 = 4;

    pub(super) const PALETTE_ENTRIES_4BIT: usize = 16;
}

pub use imginfo::FLG_DXT;

pub(crate) const BITMAP_PAYLOAD_OFFSET: usize = imginfo::PALETTE_OFF;
pub(crate) const EXTENDED_BITMAP_PAYLOAD_OFFSET: usize = imginfo::PALETTE_OFF_EXT;

#[derive(Debug, thiserror::Error)]
pub enum TextureError {
    #[error("no recognised FFXI texture magic in chunk body")]
    NoMagic,
    #[error("chunk body truncated at offset {offset}: needed {needed} bytes, have {available}")]
    Truncated {
        offset: usize,
        needed: usize,
        available: usize,
    },
    #[error("invalid dimensions {width}x{height} (must be > 0 and multiple of 4 for DXT)")]
    BadDimensions { width: u32, height: u32 },
    #[error("dimensions {width}x{height} overflow usize when multiplied")]
    SizeOverflow { width: u32, height: u32 },
    #[error("unsupported image layout: {bits} bits per texel, destination depth {depth}")]
    UnsupportedLayout { bits: u16, depth: u8 },
}

pub fn find_texture_format(body: &[u8]) -> Result<Option<(usize, TexFormat)>> {
    for (i, win) in body.windows(4).enumerate() {
        if let Some(fmt) = TexFormat::from_magic(win) {
            return Ok(Some((i, fmt)));
        }
    }
    Ok(None)
}

pub fn decode_texture(body: &[u8]) -> std::result::Result<DecodedTexture, TextureError> {
    if body.is_empty() {
        return Err(TextureError::NoMagic);
    }
    match body[0] {
        imginfo::FLG_DXT => decode_imginfo_a1(body),
        imginfo::FLG_PALETTE => decode_palettized(body, imginfo::PALETTE_OFF, imginfo::PIXELS_OFF),
        imginfo::FLG_PALETTE_EXT if bitmap_bit_count(body) == Some(imginfo::BIT_COUNT_32) => {
            decode_bitmap_bgra32(body, imginfo::PALETTE_OFF_EXT)
        }
        imginfo::FLG_PALETTE_EXT if bitmap_bit_count(body) == Some(imginfo::BIT_COUNT_4) => {
            decode_palettized_4bit(body, imginfo::PALETTE_OFF_EXT)
        }
        imginfo::FLG_PALETTE_EXT => {
            decode_palettized(body, imginfo::PALETTE_OFF_EXT, imginfo::PIXELS_OFF_EXT)
        }
        imginfo::FLG_FMT0 | imginfo::FLG_FMT0_COMPRESSED | imginfo::FLG_FMT0_COMPRESSED_ALT => {
            decode_fmt0(body)
        }
        _ => Err(TextureError::NoMagic),
    }
}

/// A kind 0 Img: raw texels whose layout the bit count and depth give. With the compressed bit
/// of the type byte set, the reference draws the DXT1 or DXT3 copy appended after them instead.
fn decode_fmt0(body: &[u8]) -> std::result::Result<DecodedTexture, TextureError> {
    let (width, height) = bitmap_dimensions(body)?;
    let (Some(bits), Some(&depth)) = (bitmap_bit_count(body), body.get(imginfo::DEPTH_OFF)) else {
        return Err(TextureError::Truncated {
            offset: 0,
            needed: imginfo::PALETTE_OFF,
            available: body.len(),
        });
    };
    let compressed = body[0] != imginfo::FLG_FMT0;
    if compressed {
        if let Some(appended) = decode_appended_dxt(body, width, height, bits, depth)? {
            return Ok(appended);
        }
    }
    match bits {
        imginfo::BIT_COUNT_32 => decode_bitmap_bgra32(body, imginfo::PALETTE_OFF),
        // Only 32-bit palette entries are decoded. The six installed depth 16 chunks of type
        // 0x01 decode wrongly here; their files have no file id, so nothing loads them
        // (docs/imginfo-0x81-loader-static-implement-2d89-w184-20261229.json).
        imginfo::BIT_COUNT_4 | imginfo::BIT_COUNT_8 if compressed && depth != imginfo::DEPTH_32 => {
            Err(TextureError::UnsupportedLayout { bits, depth })
        }
        imginfo::BIT_COUNT_4 => decode_palettized_4bit(body, imginfo::PALETTE_OFF),
        imginfo::BIT_COUNT_8 => decode_palettized(body, imginfo::PALETTE_OFF, imginfo::PIXELS_OFF),
        _ => Err(TextureError::UnsupportedLayout { bits, depth }),
    }
}

/// The DXT copy after the raw texels of a compressed kind 0 Img, or `None` when there is none.
/// Its rows are top row first, unlike the raw texels, and its alpha is at the stored scale.
fn decode_appended_dxt(
    body: &[u8],
    width: u32,
    height: u32,
    bits: u16,
    depth: u8,
) -> std::result::Result<Option<DecodedTexture>, TextureError> {
    let overflow = || TextureError::SizeOverflow { width, height };
    let texels = (width as usize)
        .checked_mul(height as usize)
        .ok_or_else(overflow)?;
    let palette_len = match bits {
        imginfo::BIT_COUNT_4 | imginfo::BIT_COUNT_8 => (1usize << bits) * usize::from(depth / 8),
        _ => 0,
    };
    let texel_len = texels
        .checked_mul(usize::from(bits))
        .ok_or_else(overflow)?
        .div_ceil(8);
    let Some(appended) = imginfo::PALETTE_OFF
        .checked_add(palette_len)
        .and_then(|n| n.checked_add(texel_len))
        .and_then(|offset| body.get(offset..))
    else {
        return Ok(None);
    };
    let (Some(magic), Some(blocks)) = (
        appended.get(..4),
        appended.get(imginfo::APPENDED_DXT_HEADER_LEN..),
    ) else {
        return Ok(None);
    };
    if !width.is_multiple_of(4) || !height.is_multiple_of(4) {
        return Ok(None);
    }
    let (format_tag, rgba) = match TexFormat::from_magic(magic) {
        Some(TexFormat::Dxt1) => (TexFormat::Dxt1, decode_dxt1_blocks(blocks, width, height)?),
        Some(TexFormat::Dxt3) => (TexFormat::Dxt3, decode_dxt3_blocks(blocks, width, height)?),
        _ => return Ok(None),
    };
    Ok(Some(DecodedTexture {
        width,
        height,
        format_tag,
        alpha_scale: AlphaScale::Stored,
        rgba,
    }))
}

fn parse_imginfo_a1_header(
    body: &[u8],
) -> std::result::Result<(u32, u32, TexFormat), TextureError> {
    if body.len() < imginfo::HEADER_SIZE {
        return Err(TextureError::Truncated {
            offset: 0,
            needed: imginfo::HEADER_SIZE,
            available: body.len(),
        });
    }
    let width = i32::from_le_bytes(
        body[imginfo::WIDTH_OFF..imginfo::HEIGHT_OFF]
            .try_into()
            .unwrap(),
    );
    let height = i32::from_le_bytes(
        body[imginfo::HEIGHT_OFF..imginfo::DIMS_END]
            .try_into()
            .unwrap(),
    );
    if width <= 0 || height <= 0 {
        return Err(TextureError::BadDimensions {
            width: width as u32,
            height: height as u32,
        });
    }
    let width = width as u32;
    let height = height as u32;

    let magic = &body[imginfo::MAGIC_OFF..imginfo::MAGIC_END];
    let fmt = TexFormat::from_magic(magic).ok_or(TextureError::NoMagic)?;
    Ok((width, height, fmt))
}

/// Borrowed level-zero DXT3 data from an existing supported texture header.
/// Other formats are rejected; trailing mip levels or chunk padding are excluded.
#[derive(Debug)]
pub struct EncodedDxt3Level0<'a> {
    pub width: u32,
    pub height: u32,
    pub bytes: &'a [u8],
}

pub fn encoded_dxt3_level0(
    body: &[u8],
) -> std::result::Result<EncodedDxt3Level0<'_>, TextureError> {
    if body.first() != Some(&imginfo::FLG_DXT) {
        return Err(TextureError::NoMagic);
    }
    let (width, height, format) = parse_imginfo_a1_header(body)?;
    if format != TexFormat::Dxt3 {
        return Err(TextureError::NoMagic);
    }
    let layout = dxt_layout(width, height, 16)?;
    let pixels = &body[imginfo::HEADER_SIZE..];
    let bytes = pixels.get(..layout.needed).ok_or(TextureError::Truncated {
        offset: 0,
        needed: layout.needed,
        available: pixels.len(),
    })?;
    Ok(EncodedDxt3Level0 {
        width,
        height,
        bytes,
    })
}

fn decode_imginfo_a1(body: &[u8]) -> std::result::Result<DecodedTexture, TextureError> {
    let (width, height, fmt) = parse_imginfo_a1_header(body)?;
    let pixel_off = imginfo::HEADER_SIZE;
    let pixels = &body[pixel_off..];
    let rgba = match fmt {
        TexFormat::Dxt1 => decode_dxt1_blocks(pixels, width, height)?,
        TexFormat::Dxt3 => decode_dxt3_blocks(pixels, width, height)?,
        TexFormat::Bgra32 => decode_bgra_raw(pixels, width, height)?,
        TexFormat::Argb32 => decode_argb_raw(pixels, width, height)?,
    };
    Ok(DecodedTexture {
        width,
        height,
        format_tag: fmt,
        alpha_scale: AlphaScale::Stored,
        rgba,
    })
}

fn bitmap_bit_count(body: &[u8]) -> Option<u16> {
    let bytes = body.get(imginfo::BIT_COUNT_OFF..imginfo::BIT_COUNT_OFF + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

/// A 4-bit palettised Img: 16 BGRA entries at `palette_off`, then the packed indices.
fn decode_palettized_4bit(
    body: &[u8],
    palette_off: usize,
) -> std::result::Result<DecodedTexture, TextureError> {
    let (width, height) = bitmap_dimensions(body)?;
    let n_pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or(TextureError::SizeOverflow { width, height })?;
    let pixel_off = palette_off + imginfo::PALETTE_ENTRIES_4BIT * 4;
    let packed_len = n_pixels.div_ceil(2);
    let packed = body
        .get(pixel_off..)
        .and_then(|p| p.get(..packed_len))
        .ok_or(TextureError::Truncated {
            offset: pixel_off,
            needed: packed_len,
            available: body.len().saturating_sub(pixel_off),
        })?;
    let palette: Vec<[u8; 4]> = body[palette_off..pixel_off]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[b, g, r, a]| [r, g, b, a])
        .collect();
    let indices: Vec<u8> = packed
        .iter()
        .flat_map(|&byte| [byte >> 4, byte & 0x0F])
        .take(n_pixels)
        .collect();
    let mut rgba = Vec::with_capacity(n_pixels * 4);
    for row in indices.chunks_exact(width as usize).rev() {
        for &index in row {
            rgba.extend_from_slice(&palette[usize::from(index)]);
        }
    }
    Ok(DecodedTexture::palettized(width, height, rgba))
}

/// A 32-bit bitmap Img: raw BGRA texels from `pixel_off`, stored bottom row first like the
/// palettised kinds, so rows flip on decode and the alpha takes the palettised scale.
fn decode_bitmap_bgra32(
    body: &[u8],
    pixel_off: usize,
) -> std::result::Result<DecodedTexture, TextureError> {
    let (width, height) = bitmap_dimensions(body)?;
    let row_len = (width as usize)
        .checked_mul(4)
        .ok_or(TextureError::SizeOverflow { width, height })?;
    let total = row_len
        .checked_mul(height as usize)
        .ok_or(TextureError::SizeOverflow { width, height })?;
    let pixels =
        body.get(pixel_off..)
            .and_then(|p| p.get(..total))
            .ok_or(TextureError::Truncated {
                offset: pixel_off,
                needed: total,
                available: body.len().saturating_sub(pixel_off),
            })?;
    let mut rgba = Vec::with_capacity(total);
    for row in pixels.chunks_exact(row_len).rev() {
        for px in row.as_chunks::<4>().0 {
            rgba.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    Ok(DecodedTexture::palettized(width, height, rgba))
}

fn bitmap_dimensions(body: &[u8]) -> std::result::Result<(u32, u32), TextureError> {
    if body.len() < imginfo::DIMS_END {
        return Err(TextureError::Truncated {
            offset: 0,
            needed: imginfo::DIMS_END,
            available: body.len(),
        });
    }
    let width = i32::from_le_bytes(
        body[imginfo::WIDTH_OFF..imginfo::HEIGHT_OFF]
            .try_into()
            .unwrap(),
    );
    let height = i32::from_le_bytes(
        body[imginfo::HEIGHT_OFF..imginfo::DIMS_END]
            .try_into()
            .unwrap(),
    );
    if width <= 0 || height <= 0 {
        return Err(TextureError::BadDimensions {
            width: width as u32,
            height: height as u32,
        });
    }
    Ok((width as u32, height as u32))
}

fn decode_palettized(
    body: &[u8],
    palette_off: usize,
    pixel_off: usize,
) -> std::result::Result<DecodedTexture, TextureError> {
    let needed_header = pixel_off;
    if body.len() < needed_header {
        return Err(TextureError::Truncated {
            offset: 0,
            needed: needed_header,
            available: body.len(),
        });
    }
    let width = i32::from_le_bytes(
        body[imginfo::WIDTH_OFF..imginfo::HEIGHT_OFF]
            .try_into()
            .unwrap(),
    );
    let height = i32::from_le_bytes(
        body[imginfo::HEIGHT_OFF..imginfo::DIMS_END]
            .try_into()
            .unwrap(),
    );
    if width <= 0 || height <= 0 {
        return Err(TextureError::BadDimensions {
            width: width as u32,
            height: height as u32,
        });
    }
    let width = width as u32;
    let height = height as u32;

    let palette_bytes = &body[palette_off..palette_off + 256 * 4];
    let mut palette: [[u8; 4]; 256] = [[0; 4]; 256];
    for (i, entry) in palette.iter_mut().enumerate() {
        let o = i * 4;
        let b = palette_bytes[o];
        let g = palette_bytes[o + 1];
        let r = palette_bytes[o + 2];
        *entry = [r, g, b, palette_bytes[o + 3]];
    }

    let n_pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or(TextureError::SizeOverflow { width, height })?;
    if body.len() < pixel_off + n_pixels {
        return Err(TextureError::Truncated {
            offset: pixel_off,
            needed: n_pixels,
            available: body.len().saturating_sub(pixel_off),
        });
    }
    let indices = &body[pixel_off..pixel_off + n_pixels];
    let mut rgba: Vec<u8> = Vec::with_capacity(n_pixels * 4);
    // FFXiMain.dll retail-2026-09 RVA 0x39FF2: indexed upload reads height - row - 1.
    for row in indices.chunks_exact(width as usize).rev() {
        for &idx in row {
            rgba.extend_from_slice(&palette[idx as usize]);
        }
    }
    Ok(DecodedTexture::palettized(width, height, rgba))
}

const RGB565_5BIT_MASK: u16 = 0x1F;
const RGB565_6BIT_MASK: u16 = 0x3F;
const DXT_TEXEL_INDEX_MASK: u32 = 0x3;
const DXT3_ALPHA_NIBBLE_MASK: u8 = 0x0F;

fn rgb565_to_rgb888(c: u16) -> (u8, u8, u8) {
    let r5 = ((c >> 11) & RGB565_5BIT_MASK) as u8;
    let g6 = ((c >> 5) & RGB565_6BIT_MASK) as u8;
    let b5 = (c & RGB565_5BIT_MASK) as u8;

    let r = (r5 << 3) | (r5 >> 2);
    let g = (g6 << 2) | (g6 >> 4);
    let b = (b5 << 3) | (b5 >> 2);
    (r, g, b)
}

fn lerp_u8(a: u8, b: u8, num: u32, den: u32) -> u8 {
    (((den - num) * a as u32 + num * b as u32) / den) as u8
}

fn decode_color_block(block: &[u8; 8], out: &mut [u8; 64], punchthrough_alpha: bool) {
    let c0 = u16::from_le_bytes([block[0], block[1]]);
    let c1 = u16::from_le_bytes([block[2], block[3]]);
    let (r0, g0, b0) = rgb565_to_rgb888(c0);
    let (r1, g1, b1) = rgb565_to_rgb888(c1);

    let mut palette = [[0u8; 4]; 4];
    palette[0] = [r0, g0, b0, 255];
    palette[1] = [r1, g1, b1, 255];

    if c0 > c1 || !punchthrough_alpha {
        palette[2] = [
            lerp_u8(r0, r1, 1, 3),
            lerp_u8(g0, g1, 1, 3),
            lerp_u8(b0, b1, 1, 3),
            255,
        ];
        palette[3] = [
            lerp_u8(r0, r1, 2, 3),
            lerp_u8(g0, g1, 2, 3),
            lerp_u8(b0, b1, 2, 3),
            255,
        ];
    } else {
        palette[2] = [
            ((r0 as u16 + r1 as u16) / 2) as u8,
            ((g0 as u16 + g1 as u16) / 2) as u8,
            ((b0 as u16 + b1 as u16) / 2) as u8,
            255,
        ];
        palette[3] = [0, 0, 0, 0];
    }

    let idx_word = u32::from_le_bytes([block[4], block[5], block[6], block[7]]);
    for py in 0..4 {
        for px in 0..4 {
            let i = py * 4 + px;
            let sel = ((idx_word >> (2 * i)) & DXT_TEXEL_INDEX_MASK) as usize;
            let dst = i * 4;
            out[dst..dst + 4].copy_from_slice(&palette[sel]);
        }
    }
}

struct DxtLayout {
    blocks_x: usize,
    blocks_y: usize,
    needed: usize,
    rgba_len: usize,
}

fn dxt_layout(
    width: u32,
    height: u32,
    block_size: usize,
) -> std::result::Result<DxtLayout, TextureError> {
    if width == 0 || height == 0 || !width.is_multiple_of(4) || !height.is_multiple_of(4) {
        return Err(TextureError::BadDimensions { width, height });
    }
    let (w, h) = (width as usize, height as usize);
    let overflow = || TextureError::SizeOverflow { width, height };
    let total_pixels = w.checked_mul(h).ok_or_else(overflow)?;
    let rgba_len = total_pixels.checked_mul(4).ok_or_else(overflow)?;
    let (blocks_x, blocks_y) = (w / 4, h / 4);
    let needed = blocks_x
        .checked_mul(blocks_y)
        .and_then(|blocks| blocks.checked_mul(block_size))
        .ok_or_else(overflow)?;
    Ok(DxtLayout {
        blocks_x,
        blocks_y,
        needed,
        rgba_len,
    })
}

fn decode_dxt_common(
    blocks: &[u8],
    width: u32,
    height: u32,
    block_size: usize,
    mut block_decode: impl FnMut(&[u8], &mut [u8; 64]),
) -> std::result::Result<Vec<u8>, TextureError> {
    let layout = dxt_layout(width, height, block_size)?;
    let (w, blocks_x, blocks_y, needed) = (
        width as usize,
        layout.blocks_x,
        layout.blocks_y,
        layout.needed,
    );
    if blocks.len() < needed {
        return Err(TextureError::Truncated {
            offset: 0,
            needed,
            available: blocks.len(),
        });
    }

    let mut rgba = vec![0u8; layout.rgba_len];
    let mut block = [0u8; 64];
    for by in 0..blocks_y {
        for bx in 0..blocks_x {
            let src = (by * blocks_x + bx) * block_size;
            block_decode(&blocks[src..src + block_size], &mut block);

            for py in 0..4 {
                let dst_row = ((by * 4 + py) * w + bx * 4) * 4;
                let src_row = py * 4 * 4;
                rgba[dst_row..dst_row + 16].copy_from_slice(&block[src_row..src_row + 16]);
            }
        }
    }
    Ok(rgba)
}

pub fn decode_dxt1_blocks(
    blocks: &[u8],
    width: u32,
    height: u32,
) -> std::result::Result<Vec<u8>, TextureError> {
    decode_dxt_common(blocks, width, height, 8, |src, out| {
        let b: &[u8; 8] = src.try_into().unwrap();
        decode_color_block(b, out, true);
    })
}

/// The one step a DXT3 alpha plane can take: alpha is a 4-bit nibble expanded to 8 bits by
/// replicating it (`n -> n * 0x11`), so nothing between two nibbles is representable.
///
/// FFXI's art leans on that gap. An authored value falling between two nibbles is
/// approximated by stippling the pair across neighbouring texels in a 4x4 ordered-dither
/// pattern, and whole sky textures are nothing else: 98.4% of `clod_a01` — the overcast
/// canopy every zone's `weat/clod` hangs off cld1/cld2 — alternates nibble 7 (119) and
/// nibble 8 (136) to reach the half-scale-opaque `0x80` that 4 bits cannot hold, and
/// `star01` alternates nibble 3/4. Retail never shows it: it draws the sky heavily
/// minified, where filtering averages the stipple back out. We draw the same canopy
/// magnified, so it reads as a checkerboard over the whole sky (kuluu-u5mm). Measured with
/// the `dat-sky-alpha-histogram` example, which also confirms the RGB carries no matching
/// stipple — only alpha is dithered.
pub const DXT3_ALPHA_DITHER_STEP: u8 = 0x11;

/// Average an ordered-dithered DXT3 alpha plane back into the continuous value it encodes.
///
/// Restricted to 3x3 neighbourhoods spanning exactly one nibble step, which is precisely
/// the dither signature: a genuine alpha edge (a cutout mask, a sprite border) steps by
/// more than one nibble and is left untouched, and averaging *within* one quantization step
/// cannot destroy detail the format was able to store in the first place.
///
/// **Opt-in, not part of the decode.** The stipple is only visible where a texture is drawn
/// magnified, which in practice means the camera-follow sky shells; every other texture
/// samples it at or below 1:1, where filtering resolves it for free. Running the filter over
/// a whole zone's textures costs ~5x their decode time on the dev profile for no visible
/// gain, so callers opt in per texture (`zone_texture::decoded_canopy_texture_to_image`).
///
/// Must run BEFORE [`ffxi_alpha_remap`]: the remap doubles the recovered mean, whereas
/// averaging after it would smooth values that have already been stretched apart.
pub fn resolve_dxt3_alpha_dither(rgba: &mut [u8], width: u32, height: u32) {
    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return;
    }
    // Two guards on one cheap pass. Every decoded DXT3 alpha is a multiple of the nibble
    // step, so an alpha that is not says this buffer did not come from a 4-bit plane and
    // has no nibble dither to resolve — callers that cannot cheaply name their source
    // format (the moon sheet arrives as a format-erased `GraphicImage`) rely on that rather
    // than on guessing. And a dither needs two levels exactly one nibble apart, so a single
    // level or a punch-through pair at opposite ends has nothing to resolve either.
    let mut present = [false; 16];
    for px in rgba.as_chunks::<4>().0 {
        if px[3] % DXT3_ALPHA_DITHER_STEP != 0 {
            return;
        }
        present[(px[3] / DXT3_ALPHA_DITHER_STEP) as usize] = true;
    }
    if !present.windows(2).any(|pair| pair[0] && pair[1]) {
        return;
    }

    let alpha: Vec<u8> = rgba.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
    for y in 0..h {
        for x in 0..w {
            let (mut lo, mut hi, mut sum, mut n) = (u8::MAX, u8::MIN, 0u32, 0u32);
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let a = alpha[ny * w + nx];
                    lo = lo.min(a);
                    hi = hi.max(a);
                    sum += a as u32;
                    n += 1;
                }
            }
            if hi - lo == DXT3_ALPHA_DITHER_STEP {
                rgba[(y * w + x) * 4 + 3] = ((sum + n / 2) / n) as u8;
            }
        }
    }
}

pub fn decode_dxt3_blocks(
    blocks: &[u8],
    width: u32,
    height: u32,
) -> std::result::Result<Vec<u8>, TextureError> {
    decode_dxt_common(blocks, width, height, 16, |src, out| {
        let color: &[u8; 8] = src[8..16].try_into().unwrap();
        decode_color_block(color, out, false);
        for i in 0..8 {
            let a_byte = src[i];
            let a_lo_4 = (a_byte & DXT3_ALPHA_NIBBLE_MASK) as u16;
            let a_hi_4 = (a_byte >> 4) as u16;

            let a_lo = ((a_lo_4 << 4) | a_lo_4) as u8;
            let a_hi = ((a_hi_4 << 4) | a_hi_4) as u8;

            out[(2 * i) * 4 + 3] = a_lo;
            out[(2 * i + 1) * 4 + 3] = a_hi;
        }
    })
}

pub fn decode_bgra_raw(
    pixels: &[u8],
    width: u32,
    height: u32,
) -> std::result::Result<Vec<u8>, TextureError> {
    if width == 0 || height == 0 {
        return Err(TextureError::BadDimensions { width, height });
    }
    let total = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or(TextureError::SizeOverflow { width, height })?;
    if pixels.len() < total {
        return Err(TextureError::Truncated {
            offset: 0,
            needed: total,
            available: pixels.len(),
        });
    }
    let mut out = vec![0u8; total];
    for i in 0..(total / 4) {
        let s = i * 4;
        out[s] = pixels[s + 2];
        out[s + 1] = pixels[s + 1];
        out[s + 2] = pixels[s];
        out[s + 3] = pixels[s + 3];
    }
    Ok(out)
}

pub fn decode_argb_raw(
    pixels: &[u8],
    width: u32,
    height: u32,
) -> std::result::Result<Vec<u8>, TextureError> {
    if width == 0 || height == 0 {
        return Err(TextureError::BadDimensions { width, height });
    }
    let total = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or(TextureError::SizeOverflow { width, height })?;
    if pixels.len() < total {
        return Err(TextureError::Truncated {
            offset: 0,
            needed: total,
            available: pixels.len(),
        });
    }
    let mut out = vec![0u8; total];
    for i in 0..(total / 4) {
        let s = i * 4;
        out[s] = pixels[s + 1];
        out[s + 1] = pixels[s + 2];
        out[s + 2] = pixels[s + 3];
        out[s + 3] = pixels[s];
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn ext_4_bit_image_decodes_high_nibble_first_bottom_row_first() {
        const WIDTH: u32 = 2;
        const HEIGHT: u32 = 2;
        let pixel_off = imginfo::PALETTE_OFF_EXT + imginfo::PALETTE_ENTRIES_4BIT * 4;
        let mut body = vec![0; pixel_off + (WIDTH * HEIGHT) as usize / 2];
        body[0] = imginfo::FLG_PALETTE_EXT;
        body[imginfo::WIDTH_OFF..imginfo::HEIGHT_OFF].copy_from_slice(&WIDTH.to_le_bytes());
        body[imginfo::HEIGHT_OFF..imginfo::DIMS_END].copy_from_slice(&HEIGHT.to_le_bytes());
        body[imginfo::BIT_COUNT_OFF..imginfo::BIT_COUNT_OFF + 2]
            .copy_from_slice(&imginfo::BIT_COUNT_4.to_le_bytes());
        for index in 0..imginfo::PALETTE_ENTRIES_4BIT {
            let offset = imginfo::PALETTE_OFF_EXT + index * 4;
            let base = index as u8;
            body[offset..offset + 4].copy_from_slice(&[base, base + 20, base + 40, base]);
        }
        body[pixel_off..].copy_from_slice(&[0x12, 0x3F]);

        let decoded = decode_texture(&body).expect("4-bit texture");

        assert_eq!((decoded.width, decoded.height), (WIDTH, HEIGHT));
        let texel = |index: u8| [index + 40, index + 20, index, index * 2];
        assert_eq!(
            decoded.rgba,
            [texel(3), texel(15), texel(1), texel(2)].concat()
        );
        assert_eq!(decoded.stored_alphas().collect::<Vec<_>>(), [3, 15, 1, 2]);
    }

    #[test]
    fn retail_4_bit_ji_image_decodes_from_file_271() {
        let Some(root) = crate::archive::open_retail_test_install() else {
            return;
        };
        let bytes = std::fs::read(root.resolve(271).expect("file 271").path_under(&root))
            .expect("read file 271");
        let chunk = crate::chunk::walk(&bytes)
            .filter_map(std::result::Result::ok)
            .find(|chunk| {
                chunk.data.first() == Some(&imginfo::FLG_PALETTE_EXT)
                    && bitmap_bit_count(chunk.data) == Some(imginfo::BIT_COUNT_4)
            })
            .expect("a 4-bit Img in file 271");

        let decoded = decode_texture(chunk.data).expect("4-bit texture");

        assert_eq!((decoded.width, decoded.height), (128, 128));
        let alphas: Vec<u8> = decoded.stored_alphas().collect();
        assert_eq!(alphas.iter().filter(|&&a| a == 0).count(), 14442);
        assert_eq!(alphas.iter().map(|&a| u32::from(a)).sum::<u32>(), 82521);
        let row = 12 * 128;
        assert_eq!(&alphas[row + 8..row + 16], [0, 32, 59, 32, 59, 45, 0, 32]);
    }

    #[test]
    fn indexed_texture_upload_reverses_rows_without_reversing_columns() {
        const WIDTH: u32 = 2;
        const HEIGHT: u32 = 2;
        let colors = [
            [11, 21, 31, 0],
            [12, 22, 32, 0],
            [13, 23, 33, 0],
            [14, 24, 34, 0],
        ];
        for (flag, palette_offset, pixel_offset) in [
            (
                imginfo::FLG_PALETTE,
                imginfo::PALETTE_OFF,
                imginfo::PIXELS_OFF,
            ),
            (
                imginfo::FLG_PALETTE_EXT,
                imginfo::PALETTE_OFF_EXT,
                imginfo::PIXELS_OFF_EXT,
            ),
            (imginfo::FLG_FMT0, imginfo::PALETTE_OFF, imginfo::PIXELS_OFF),
            (
                imginfo::FLG_FMT0_COMPRESSED,
                imginfo::PALETTE_OFF,
                imginfo::PIXELS_OFF,
            ),
            (
                imginfo::FLG_FMT0_COMPRESSED_ALT,
                imginfo::PALETTE_OFF,
                imginfo::PIXELS_OFF,
            ),
        ] {
            let mut body = vec![0; pixel_offset + (WIDTH * HEIGHT) as usize];
            body[0] = flag;
            body[imginfo::WIDTH_OFF..imginfo::HEIGHT_OFF].copy_from_slice(&WIDTH.to_le_bytes());
            body[imginfo::HEIGHT_OFF..imginfo::DIMS_END].copy_from_slice(&HEIGHT.to_le_bytes());
            body[imginfo::BIT_COUNT_OFF..imginfo::BIT_COUNT_OFF + 2]
                .copy_from_slice(&imginfo::BIT_COUNT_8.to_le_bytes());
            body[imginfo::DEPTH_OFF] = imginfo::DEPTH_32;
            for (index, color) in colors.iter().enumerate() {
                let offset = palette_offset + index * color.len();
                body[offset..offset + color.len()].copy_from_slice(color);
            }
            body[pixel_offset..].copy_from_slice(&[0, 1, 2, 3]);
            let decoded = decode_texture(&body).expect("indexed texture");
            assert_eq!(
                decoded.rgba,
                [33, 23, 13, 0, 34, 24, 14, 0, 31, 21, 11, 0, 32, 22, 12, 0]
            );
            assert_eq!(
                decoded.alpha_scale,
                AlphaScale::Doubled { stored: vec![0; 4] }
            );
        }
    }

    fn ext_body(bits: u16, width: i32, height: i32, tail: &[u8], pixel_off: usize) -> Vec<u8> {
        let mut body = vec![0; pixel_off + tail.len()];
        body[0] = imginfo::FLG_PALETTE_EXT;
        body[imginfo::WIDTH_OFF..imginfo::HEIGHT_OFF].copy_from_slice(&width.to_le_bytes());
        body[imginfo::HEIGHT_OFF..imginfo::DIMS_END].copy_from_slice(&height.to_le_bytes());
        body[imginfo::BIT_COUNT_OFF..imginfo::BIT_COUNT_OFF + 2]
            .copy_from_slice(&bits.to_le_bytes());
        body[pixel_off..].copy_from_slice(tail);
        body
    }

    #[test]
    fn ext_32_bit_image_decodes_raw_bgra_bottom_row_first() {
        // Stored rows: bottom row first. BGRA (1,2,3,0x10) is the bottom-left texel.
        let tail = [
            1, 2, 3, 0x10, 4, 5, 6, 0x20, 7, 8, 9, 0x30, 10, 11, 12, 0x40,
        ];
        let body = ext_body(32, 2, 2, &tail, imginfo::PALETTE_OFF_EXT);
        let decoded = decode_texture(&body).expect("32-bit ext image");
        assert_eq!((decoded.width, decoded.height), (2, 2));
        assert_eq!(
            decoded.stored_rgba(),
            [9, 8, 7, 0x30, 12, 11, 10, 0x40, 3, 2, 1, 0x10, 6, 5, 4, 0x20]
        );
    }

    #[test]
    fn ext_8_bit_image_still_decodes_through_the_palette() {
        let mut body = ext_body(8, 2, 1, &[0, 1], imginfo::PIXELS_OFF_EXT);
        body[imginfo::PALETTE_OFF_EXT..imginfo::PALETTE_OFF_EXT + 8]
            .copy_from_slice(&[1, 2, 3, 0x10, 4, 5, 6, 0x20]);
        let decoded = decode_texture(&body).expect("8-bit ext image");
        assert_eq!(decoded.stored_rgba(), [3, 2, 1, 0x10, 6, 5, 4, 0x20]);
    }

    /// A 4x4 kind 0 Img whose raw texels are all palette entry 0, or zero BGRA.
    fn fmt0_body(flag: u8, bits: u16, depth: u8) -> Vec<u8> {
        let palette_len = match bits {
            imginfo::BIT_COUNT_4 | imginfo::BIT_COUNT_8 => (1 << bits) * usize::from(depth / 8),
            _ => 0,
        };
        let len = imginfo::PALETTE_OFF + palette_len + 16 * usize::from(bits) / 8;
        let mut body = vec![0; len];
        body[0] = flag;
        body[imginfo::WIDTH_OFF..imginfo::HEIGHT_OFF].copy_from_slice(&4i32.to_le_bytes());
        body[imginfo::HEIGHT_OFF..imginfo::DIMS_END].copy_from_slice(&4i32.to_le_bytes());
        body[imginfo::BIT_COUNT_OFF..imginfo::BIT_COUNT_OFF + 2]
            .copy_from_slice(&bits.to_le_bytes());
        body[imginfo::DEPTH_OFF] = depth;
        body
    }

    /// Appends one DXT block: opaque white colour, and every alpha nibble 8.
    fn append_dxt(body: &mut Vec<u8>, magic: &[u8; 4]) {
        let color = [0xFF, 0xFF, 0xFF, 0xFF, 0, 0, 0, 0];
        let block: Vec<u8> = if magic == b"3TXD" {
            [[0x88; 8], color].concat()
        } else {
            color.to_vec()
        };
        body.extend_from_slice(magic);
        body.extend_from_slice(&(block.len() as u32).to_le_bytes());
        body.extend_from_slice(&8u32.to_le_bytes());
        body.extend_from_slice(&block);
    }

    #[test]
    fn compressed_fmt0_decodes_the_appended_dxt_copy() {
        for flag in [
            imginfo::FLG_FMT0_COMPRESSED,
            imginfo::FLG_FMT0_COMPRESSED_ALT,
        ] {
            for (bits, depth) in [(4, 32), (8, 32), (8, 16), (32, 32)] {
                for (magic, format, alpha) in [
                    (b"3TXD", TexFormat::Dxt3, 0x88),
                    (b"1TXD", TexFormat::Dxt1, 0xFF),
                ] {
                    let mut body = fmt0_body(flag, bits, depth);
                    append_dxt(&mut body, magic);
                    let decoded = decode_texture(&body).expect("appended copy");
                    assert_eq!(decoded.format_tag, format, "{flag:#x} {bits} {depth}");
                    assert_eq!(decoded.alpha_scale, AlphaScale::Stored);
                    assert_eq!(decoded.rgba, [0xFF, 0xFF, 0xFF, alpha].repeat(16));
                }
            }
        }
    }

    #[test]
    fn compressed_fmt0_without_a_copy_decodes_its_raw_texels_by_bit_count() {
        for bits in [4, 8, 32] {
            let body = fmt0_body(imginfo::FLG_FMT0_COMPRESSED, bits, 32);
            let decoded = decode_texture(&body).expect("raw texels");
            assert_eq!(decoded.format_tag, TexFormat::Bgra32, "{bits}");
            assert_eq!(decoded.rgba, vec![0; 64]);
        }
    }

    #[test]
    fn uncompressed_fmt0_ignores_trailing_bytes_that_look_like_a_copy() {
        let mut body = fmt0_body(imginfo::FLG_FMT0, 8, 32);
        append_dxt(&mut body, b"3TXD");
        let decoded = decode_texture(&body).expect("raw texels");
        assert_eq!(decoded.format_tag, TexFormat::Bgra32);
    }

    #[test]
    fn fmt0_rejects_the_layouts_it_has_no_evidence_for() {
        for (bits, depth) in [(16, 32), (24, 32), (8, 16)] {
            let body = fmt0_body(imginfo::FLG_FMT0_COMPRESSED, bits, depth);
            assert!(matches!(
                decode_texture(&body),
                Err(TextureError::UnsupportedLayout { .. })
            ));
        }
    }

    #[test]
    fn palettized_alpha_doubles_and_recovers_the_stored_value() {
        let mut body = vec![0; imginfo::PIXELS_OFF + 2];
        body[0] = imginfo::FLG_PALETTE;
        body[imginfo::WIDTH_OFF..imginfo::HEIGHT_OFF].copy_from_slice(&2i32.to_le_bytes());
        body[imginfo::HEIGHT_OFF..imginfo::DIMS_END].copy_from_slice(&1i32.to_le_bytes());
        body[imginfo::PALETTE_OFF + 3] = 0x71;
        body[imginfo::PALETTE_OFF + 4 + 3] = 0x90;
        body[imginfo::PIXELS_OFF..].copy_from_slice(&[0, 1]);
        let decoded = decode_texture(&body).expect("indexed texture");
        assert_eq!((decoded.rgba[3], decoded.rgba[7]), (0xE2, 0xFF));
        let stored = decoded.stored_rgba();
        assert_eq!((stored[3], stored[7]), (0x71, 0x90));
    }

    /// The reference uploads palette alpha unchanged (kuluu-next-y6mp.2), so stored
    /// alpha above 0x7F survives the doubled decode.
    #[test]
    fn palettized_stored_alpha_above_0x7f_survives_decode() {
        let stored = [0x80, 0xC0, 0xFF];
        let mut body = vec![0; imginfo::PIXELS_OFF + stored.len()];
        body[0] = imginfo::FLG_PALETTE;
        body[imginfo::WIDTH_OFF..imginfo::HEIGHT_OFF].copy_from_slice(&3i32.to_le_bytes());
        body[imginfo::HEIGHT_OFF..imginfo::DIMS_END].copy_from_slice(&1i32.to_le_bytes());
        for (index, alpha) in stored.iter().enumerate() {
            body[imginfo::PALETTE_OFF + index * 4 + 3] = *alpha;
        }
        body[imginfo::PIXELS_OFF..].copy_from_slice(&[0, 1, 2]);
        let decoded = decode_texture(&body).expect("indexed texture");
        assert_eq!(decoded.stored_alphas().collect::<Vec<_>>(), stored);
        assert!(decoded
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .all(|px| px[3] == 0xFF));
    }

    // Emitter/consumer coupling guard: zone_texture, moon_material and the particle texture
    // path all read alpha out of the same decoded buffer, so the top-nibble expansion has to
    // be one function. 0x80 is FFXI's "opaque" and must reach 0xFF, or an additive sprite
    // (Bevy blends Add by src alpha) draws at half its authored strength.
    #[test]
    fn ffxi_alpha_remap_expands_the_top_nibble() {
        assert_eq!(ffxi_alpha_remap(0x00), 0);
        assert_eq!(ffxi_alpha_remap(0x0F), 0, "raw < 16 is fully transparent");
        assert_eq!(ffxi_alpha_remap(0x80), 255, "0x80 is FFXI-opaque");
        assert_eq!(
            ffxi_alpha_remap(0x88),
            255,
            "the real moon sheet peaks at 0x88"
        );
        assert_eq!(ffxi_alpha_remap(0xFF), 255);
        for raw in 0..=254u8 {
            assert!(ffxi_alpha_remap(raw) <= ffxi_alpha_remap(raw + 1));
        }
    }

    #[test]
    fn apply_ffxi_alpha_remap_touches_only_alpha() {
        let mut rgba = vec![10, 20, 30, 0x80, 40, 50, 60, 0x00];
        apply_ffxi_alpha_remap(&mut rgba);
        assert_eq!(rgba, vec![10, 20, 30, 255, 40, 50, 60, 0]);
    }

    // File 3020 (Poison) carries the 16 bytes `venom1  fir     ` in both its 0xA1 Img and its
    // 0x21 sprite sheet. research/xim DatResource.kt TextureName splits that into namespace/local.
    pub(crate) const QUALIFIED_FIR: &[u8; 16] = b"venom1  fir     ";

    pub(crate) fn img_body_named(raw16: &[u8; 16]) -> Vec<u8> {
        img_body_named_with_flag(imginfo::FLG_DXT, raw16)
    }

    fn img_body_named_with_flag(flag: u8, raw16: &[u8; 16]) -> Vec<u8> {
        let mut body = vec![0u8; imginfo::NAME_END];
        body[0] = flag;
        body[1..imginfo::NAME_END].copy_from_slice(raw16);
        body
    }

    #[test]
    fn extract_texture_name_is_the_local_token() {
        let body = img_body_named(QUALIFIED_FIR);
        assert_eq!(
            extract_texture_tokens(&body),
            Some(("venom1".to_string(), "fir".to_string()))
        );
        assert_eq!(extract_texture_name(&body).as_deref(), Some("fir"));
    }

    // research/XIClient GameTexture.cpp GameTexture::ConfigureFromImageData — TextureName is copied before any format branch,
    // so a palettised Img names itself exactly like a DXT one and has to enter the name-keyed
    // maps too or it can never be linked by name.
    #[test]
    fn extract_texture_tokens_accepts_every_named_header_flag() {
        for flag in imginfo::NAMED_HEADER_FLAGS {
            let body = img_body_named_with_flag(flag, QUALIFIED_FIR);
            assert_eq!(
                extract_texture_tokens(&body),
                Some(("venom1".to_string(), "fir".to_string())),
                "flag {flag:#04x}"
            );
        }
    }

    // The ImageData header at ROM/0/28.DAT offset 3389984 (file 100, chunk `smok`), verbatim:
    // the 0x81 type byte, the qualified name, SubsequentDataSize (0x28, "observed to be
    // consistently 40" per research/XIClient ImageData.h ImageData), then Width and Height. That
    // file's `smok` 0x21 sprite sheet names this exact texture, so keeping 0x81 out of the name
    // tiers left the sheet -- and every other texture in the zone, all 25 of which are 0x81 --
    // unlinkable.
    const RETAIL_0X81_IMG_HEADER: [u8; 29] = [
        0x81, b'e', b'f', b'f', b'e', b'c', b't', b' ', b' ', b's', b'm', b'o', b'k', b'e', b'0',
        b'1', b' ', 0x28, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00, 0x80, 0x00, 0x00, 0x00,
    ];

    #[test]
    fn extract_texture_tokens_accepts_the_retail_0x81_image_header() {
        assert_eq!(
            extract_texture_tokens(&RETAIL_0X81_IMG_HEADER),
            Some(("effect".to_string(), "smoke01".to_string()))
        );
        let dims = |off: usize| {
            i32::from_le_bytes(
                RETAIL_0X81_IMG_HEADER[off..off + 4]
                    .try_into()
                    .expect("4-byte dimension word"),
            )
        };
        assert_eq!(
            (dims(imginfo::WIDTH_OFF), dims(imginfo::HEIGHT_OFF)),
            (128, 128),
            "the constant offsets must land on the retail Width/Height words"
        );
    }

    #[test]
    fn extract_texture_tokens_rejects_a_blank_local_name() {
        for flag in imginfo::NAMED_HEADER_FLAGS {
            let body = img_body_named_with_flag(flag, b"                ");
            assert_eq!(extract_texture_tokens(&body), None, "flag {flag:#04x}");
            let body = img_body_named_with_flag(flag, b"venom1          ");
            assert_eq!(extract_texture_tokens(&body), None, "flag {flag:#04x}");
        }
    }

    #[test]
    fn split_qualified_name_trims_both_tokens() {
        assert_eq!(
            split_qualified_name(QUALIFIED_FIR),
            ("venom1".to_string(), "fir".to_string())
        );
        assert_eq!(
            split_qualified_name(b"moon    moonshap"),
            ("moon".to_string(), "moonshap".to_string())
        );
    }

    #[test]
    fn detects_dxt3_magic() {
        let mut buf = vec![0u8; 16];
        buf.extend_from_slice(b"3TXD");
        buf.extend_from_slice(&[0u8; 32]);
        let (off, fmt) = find_texture_format(&buf).unwrap().unwrap();
        assert_eq!(off, 16);
        assert_eq!(fmt, TexFormat::Dxt3);
    }

    #[test]
    fn detects_dxt1_magic() {
        let buf = b"1TXD".to_vec();
        let (off, fmt) = find_texture_format(&buf).unwrap().unwrap();
        assert_eq!(off, 0);
        assert_eq!(fmt, TexFormat::Dxt1);
    }

    #[test]
    fn no_magic_returns_none() {
        let buf = vec![0xFF; 32];
        assert!(find_texture_format(&buf).unwrap().is_none());
    }

    fn dxt1_red_blue_block() -> [u8; 8] {
        let c0: u16 = 0xF800;
        let c1: u16 = 0x001F;

        let indices: u32 = 0b01 << 2;
        let mut block = [0u8; 8];
        block[0..2].copy_from_slice(&c0.to_le_bytes());
        block[2..4].copy_from_slice(&c1.to_le_bytes());
        block[4..8].copy_from_slice(&indices.to_le_bytes());
        block
    }

    #[test]
    fn dxt1_decodes_corner_pixels() {
        let block = dxt1_red_blue_block();

        let rgba = decode_dxt1_blocks(&block, 4, 4).unwrap();
        assert_eq!(rgba.len(), 4 * 4 * 4);

        assert_eq!(&rgba[0..4], &[255, 0, 0, 255]);

        assert_eq!(&rgba[4..8], &[0, 0, 255, 255]);

        assert_eq!(&rgba[8..12], &[255, 0, 0, 255]);

        let row1_col0 = 4 * 4;
        assert_eq!(&rgba[row1_col0..row1_col0 + 4], &[255, 0, 0, 255]);
    }

    #[test]
    fn dxt1_punchthrough_alpha() {
        let c0: u16 = 0x0000;
        let c1: u16 = 0xFFFF;
        let indices: u32 = 0b11;
        let mut block = [0u8; 8];
        block[0..2].copy_from_slice(&c0.to_le_bytes());
        block[2..4].copy_from_slice(&c1.to_le_bytes());
        block[4..8].copy_from_slice(&indices.to_le_bytes());
        let rgba = decode_dxt1_blocks(&block, 4, 4).unwrap();
        assert_eq!(&rgba[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn dxt3_alpha_block() {
        let mut block = [0u8; 16];
        block[0] = 0xF0;

        let c0: u16 = 0xF800;
        let c1: u16 = 0x001F;
        block[8..10].copy_from_slice(&c0.to_le_bytes());
        block[10..12].copy_from_slice(&c1.to_le_bytes());

        let rgba = decode_dxt3_blocks(&block, 4, 4).unwrap();

        assert_eq!(&rgba[0..4], &[255, 0, 0, 0]);

        assert_eq!(&rgba[4..8], &[255, 0, 0, 255]);

        assert_eq!(&rgba[8..12], &[255, 0, 0, 0]);
    }

    // Builds a DXT3 alpha plane from a per-texel closure, so a test can state the stipple
    // it cares about instead of hand-packing nibbles.
    fn dxt3_with_alpha(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Vec<u8> {
        let blocks_x = w.div_ceil(4) as usize;
        let mut out = vec![0u8; blocks_x * (h.div_ceil(4) as usize) * 16];
        for y in 0..h {
            for x in 0..w {
                let block = (y / 4) as usize * blocks_x + (x / 4) as usize;
                let texel = (y % 4) * 4 + (x % 4);
                let byte = block * 16 + (texel / 2) as usize;
                let nibble = f(x, y) & DXT3_ALPHA_NIBBLE_MASK;
                out[byte] |= nibble << (4 * (texel % 2));
            }
        }
        out
    }

    // Post-remap ripple a resolved dither may still carry. A 3x3 mean over a checkerboard
    // covers 5 texels of one phase and 4 of the other, so neighbouring centres land 0x11/9
    // apart and round to adjacent 8-bit codes. One code is the quantization floor — a
    // stipple that small is unrepresentable, where the raw pair is 2*0x11 = 34 codes apart
    // after the remap.
    const RESOLVED_RIPPLE_MAX: u8 = 1;

    fn interior_alpha(rgba: &[u8], side: usize) -> Vec<u8> {
        (1..side - 1)
            .flat_map(|y| (1..side - 1).map(move |x| (y * side + x) * 4 + 3))
            .map(|i| rgba[i])
            .collect()
    }

    fn ripple(values: &[u8]) -> u8 {
        values.iter().max().unwrap() - values.iter().min().unwrap()
    }

    // The whole bug in one assertion: a nibble-7/8 checkerboard is FFXI's way of writing
    // the half-scale-opaque 0x80 that 4-bit alpha cannot hold, and it has to come out of
    // the decode->remap chain flat. Pinning both ends together (rather than the decoder or
    // the remap alone) is what stops a future "restore the exact DXT3 expansion" or a
    // re-quantizing `ffxi_alpha_remap` from silently putting the sky checkerboard back.
    #[test]
    fn dxt3_ordered_dither_decodes_flat() {
        let blocks = dxt3_with_alpha(8, 8, |x, y| if (x + y) % 2 == 0 { 7 } else { 8 });
        let mut rgba = decode_dxt3_blocks(&blocks, 8, 8).unwrap();
        resolve_dxt3_alpha_dither(&mut rgba, 8, 8);
        let remapped: Vec<u8> = interior_alpha(&rgba, 8)
            .into_iter()
            .map(ffxi_alpha_remap)
            .collect();
        assert!(
            ripple(&remapped) <= RESOLVED_RIPPLE_MAX,
            "a nibble 7/8 stipple still ripples after remap: {remapped:?}"
        );
        assert!(
            *remapped.iter().min().unwrap() >= 238,
            "the opaque pair must stay opaque, got {remapped:?}"
        );
    }

    // The same encoder trick around a different target: `star01` alternates nibble 3/4.
    // A fix that only knew about the opaque pair would leave the star dome stippled.
    #[test]
    fn dxt3_dither_resolves_at_any_nibble_pair() {
        for lo in 0u8..15 {
            let blocks = dxt3_with_alpha(8, 8, |x, y| if (x + y) % 2 == 0 { lo } else { lo + 1 });
            let mut rgba = decode_dxt3_blocks(&blocks, 8, 8).unwrap();
            resolve_dxt3_alpha_dither(&mut rgba, 8, 8);
            assert!(
                ripple(&interior_alpha(&rgba, 8)) <= RESOLVED_RIPPLE_MAX,
                "nibble {lo}/{} stipple survived",
                lo + 1
            );
        }
    }

    // Callers that cannot name their source format (the moon sheet arrives as a
    // format-erased `GraphicImage`) hand this any buffer, so it has to recognize 8-bit alpha
    // and decline. Averaging a real 8-bit gradient would soften art nothing was wrong with.
    #[test]
    fn declines_alpha_that_did_not_come_from_a_nibble_plane() {
        let mut rgba: Vec<u8> = (0..8u32 * 8)
            .flat_map(|i| [0, 0, 0, (100 + i % 5) as u8])
            .collect();
        let before = rgba.clone();
        resolve_dxt3_alpha_dither(&mut rgba, 8, 8);
        assert_eq!(rgba, before, "8-bit alpha must pass through untouched");
    }

    // The guard that keeps the averaging honest: a cutout mask steps by more than one
    // nibble, so it must come through the decoder untouched. Blur it and every alpha-tested
    // leaf/fence card in the game grows a soft fringe.
    #[test]
    fn dxt3_leaves_genuine_alpha_edges_alone() {
        let blocks = dxt3_with_alpha(8, 8, |x, _| if x < 4 { 0 } else { 15 });
        let mut rgba = decode_dxt3_blocks(&blocks, 8, 8).unwrap();
        resolve_dxt3_alpha_dither(&mut rgba, 8, 8);
        for y in 0..8 {
            for x in 0..8 {
                let a = rgba[(y * 8 + x) * 4 + 3];
                let want = if x < 4 { 0 } else { 255 };
                assert_eq!(a, want, "edge softened at ({x},{y})");
            }
        }
    }

    #[test]
    fn bgra_raw_round_trip() {
        let pixels: Vec<u8> = vec![
            10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 130, 140, 150, 160,
        ];
        let rgba = decode_bgra_raw(&pixels, 2, 2).unwrap();
        assert_eq!(&rgba[0..4], &[30, 20, 10, 40]);
        assert_eq!(&rgba[4..8], &[70, 60, 50, 80]);
    }

    #[test]
    fn argb_raw_round_trip() {
        let pixels = vec![255u8, 10, 20, 30];
        let rgba = decode_argb_raw(&pixels, 1, 1).unwrap();
        assert_eq!(&rgba, &[10, 20, 30, 255]);
    }

    #[test]
    fn dxt1_rejects_non_multiple_of_4() {
        let block = [0u8; 8];
        let err = decode_dxt1_blocks(&block, 3, 4).unwrap_err();
        assert!(matches!(err, TextureError::BadDimensions { .. }));
    }

    #[test]
    fn dxt3_rejects_truncated() {
        let short = [0u8; 8];
        let err = decode_dxt3_blocks(&short, 4, 4).unwrap_err();
        assert!(matches!(err, TextureError::Truncated { .. }));
    }

    #[test]
    fn decode_texture_dxt1_round_trip() {
        use imginfo::*;
        let mut body = vec![0u8; HEADER_SIZE];
        body[0] = FLG_DXT;
        body[WIDTH_OFF..HEIGHT_OFF].copy_from_slice(&4i32.to_le_bytes());
        body[HEIGHT_OFF..DIMS_END].copy_from_slice(&4i32.to_le_bytes());
        body[MAGIC_OFF..MAGIC_END].copy_from_slice(b"1TXD");
        body.extend_from_slice(&dxt1_red_blue_block());
        let dec = decode_texture(&body).unwrap();
        assert_eq!(dec.width, 4);
        assert_eq!(dec.height, 4);
        assert_eq!(dec.format_tag, TexFormat::Dxt1);
        assert_eq!(dec.alpha_scale, AlphaScale::Stored);

        assert_eq!(&dec.rgba[0..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn encoded_dxt3_level_zero_reuses_header_and_checked_payload_bounds() {
        use imginfo::*;
        let mut body = vec![0; HEADER_SIZE];
        body[0] = FLG_DXT;
        body[WIDTH_OFF..HEIGHT_OFF].copy_from_slice(&4i32.to_le_bytes());
        body[HEIGHT_OFF..DIMS_END].copy_from_slice(&4i32.to_le_bytes());
        body[MAGIC_OFF..MAGIC_END].copy_from_slice(b"3TXD");
        assert!(matches!(
            encoded_dxt3_level0(&body),
            Err(TextureError::Truncated { .. })
        ));
        body.extend_from_slice(&[7; 16]);
        body.extend_from_slice(&[9; 12]);
        let payload = encoded_dxt3_level0(&body).unwrap();
        assert_eq!((payload.width, payload.height), (4, 4));
        assert_eq!(payload.bytes, &[7; 16]);
        assert_eq!(
            decode_texture(&body).unwrap().rgba,
            decode_dxt3_blocks(payload.bytes, 4, 4).unwrap()
        );
        body[MAGIC_OFF..MAGIC_END].copy_from_slice(b"1TXD");
        assert!(matches!(
            encoded_dxt3_level0(&body),
            Err(TextureError::NoMagic)
        ));
        body[0] = FLG_PALETTE;
        assert!(matches!(
            encoded_dxt3_level0(&body),
            Err(TextureError::NoMagic)
        ));
        assert!(matches!(
            encoded_dxt3_level0(&[FLG_DXT; 4]),
            Err(TextureError::Truncated { .. })
        ));
        assert!(matches!(
            dxt_layout(u32::MAX - 3, u32::MAX - 3, 16),
            Err(TextureError::SizeOverflow { .. })
        ));
        assert!(matches!(
            dxt_layout(3, 4, 16),
            Err(TextureError::BadDimensions { .. })
        ));
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified October English menu file"]
    fn canonical_ordinary_font_encoded_payload_matches_qualified_source() {
        let root = crate::archive::DatRoot::open(
            std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"),
        )
        .unwrap()
        .with_overlays(Vec::new());
        let bytes = std::fs::read(root.resolve(39542).unwrap().path_under(&root)).unwrap();
        assert_eq!(
            crate::resource_sha256(&bytes),
            "04101ec2bfb642ee6d99a9946796c2c3e424fc1a5c45c69a6b8a73ea992d925d"
        );
        let mut chunks = crate::chunk::walk(&bytes).flatten().filter(|chunk| {
            chunk.kind == crate::ui_element::TEXTURE_KIND
                && extract_texture_tokens(chunk.data)
                    .is_some_and(|(namespace, local)| namespace == "font" && local == "moji")
        });
        let chunk = chunks.next().unwrap();
        assert!(chunks.next().is_none());
        let payload = encoded_dxt3_level0(chunk.data).unwrap();
        assert_eq!(
            (payload.width, payload.height, payload.bytes.len()),
            (1024, 2048, 1024 * 2048)
        );
        assert_eq!(
            crate::resource_sha256(payload.bytes),
            "a0ea6385b3bb44c37c6a2de9b03017f9d6feaaee21f423f85a748eb190cef4ab"
        );
        assert_eq!(
            decode_texture(chunk.data).unwrap().rgba,
            decode_dxt3_blocks(payload.bytes, payload.width, payload.height).unwrap()
        );
    }

    #[test]
    fn decode_texture_no_magic_errors() {
        let body = vec![0u8; 64];
        let err = decode_texture(&body).unwrap_err();
        assert!(matches!(err, TextureError::NoMagic));
    }
}
