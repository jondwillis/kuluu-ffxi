//! UI-element groups (DAT section kind 0x31) and sprite extraction.
//! Component records are retail menu-shape quads
//! (research/XIClient/src/XIClient/include/UI/MenuShapeFormat.h QuadData); the menu
//! UI DATs address sprites by (group-name, index) — e.g. the Vana'diel clock day
//! orb is group "menu    frames  ", index 106 + element.

use crate::chunk::walk;
use crate::le_read::read_u16_le;
use crate::texture::{decode_texture, DecodedTexture};

pub const UI_ELEMENT_GROUP_KIND: u8 = 0x31;
pub const TEXTURE_KIND: u8 = 0x20;

/// File id of the menu sheet holding the day orbs and weather icons
/// (research/xim/src/jsMain/kotlin/xim/poc/UiResourceManager.kt uiDats);
/// `ROM/119/51.DAT` on the horizonxi-2023 and retail-2026-09
/// [`crate::client_profile::KNOWN_CLIENTS`] rows.
pub const UI_SHEET_FILE_ID: u32 = 39542;

const NAME_LEN: usize = 0x10;

// Packed QuadData layout (research/XIClient/src/XIClient/include/UI/MenuShapeFormat.h).
mod comp {
    pub const UV_WIDTH: usize = 16;
    pub const UV_HEIGHT: usize = 18;
    pub const UV_OFFSET_X: usize = 20;
    pub const UV_OFFSET_Y: usize = 22;
    pub const FLIP_MODE: usize = 24;
    pub const COLORS: usize = 25;
    pub const ALPHA_BLEND_ENABLED: usize = 41;
    pub const SOURCE_BLEND_FACTOR: usize = 42;
    pub const DEST_BLEND_FACTOR: usize = 43;
    pub const BLEND_OPERATION: usize = 44;
    pub const REF: usize = 45;
    pub const LEN: usize = 61;
}

// TexCoordFlags (research/XIClient/src/XIClient/include/UI/MenuShapeFormat.h TexCoordFlags NONE).
const FLIP_HORIZONTAL: u8 = 1;
const FLIP_VERTICAL: u8 = 2;
const FLIP_BOTH: u8 = 3;

// research/XIClient/src/XIClient/include/UI/MenuShapeFormat.h BlendFactor
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum BlendFactor {
    Texture = 0,
    Frame = 1,
    Zero = 2,
}

impl BlendFactor {
    const ALL: [Self; 3] = [Self::Texture, Self::Frame, Self::Zero];

    pub fn from_raw(raw: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|f| *f as u8 == raw)
    }
}

/// How a kind 0x31 quad meets the frame, decoded from its blend bytes
/// (docs/ui-quad-zone-string-resolver-static-research-20261202.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UiQuadBlend {
    /// Blending off: the quad's colour replaces the frame.
    Opaque,
    SourceAlphaOver,
    SourceAlphaAdditive,
    SourceAlphaReverseSubtract,
    /// Writes source times source alpha.
    SourceAlphaReplace,
    /// The reference writes no blend factors, so the quad keeps the previous draw's.
    Inherited,
}

impl UiQuadBlend {
    /// `None` for an enabled tuple that no client UI DAT holds.
    pub fn decode(enabled: bool, a: BlendFactor, b: BlendFactor, c: BlendFactor) -> Option<Self> {
        use BlendFactor::{Frame as F, Texture as T, Zero as Z};
        if !enabled {
            return Some(Self::Opaque);
        }
        Some(match (a, b, c) {
            (T, Z, F) => Self::SourceAlphaAdditive,
            (T, F, F) => Self::SourceAlphaOver,
            (Z, T, F) | (F, T, F) => Self::SourceAlphaReverseSubtract,
            (T, Z, Z) => Self::SourceAlphaReplace,
            (T, Z, T) => Self::Opaque,
            (Z, T, T) | (Z, T, Z) => Self::Inherited,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone)]
pub struct UiElementComponent {
    pub positions: [(i16, i16); 4],
    pub uv_offset_x: u16,
    pub uv_offset_y: u16,
    pub uv_width: u16,
    pub uv_height: u16,
    pub flip_mode: u8,
    pub colors: [[u8; 4]; 4],
    pub texture_ref: String,
    pub alpha_blend_enabled: bool,
    pub source_blend_factor: BlendFactor,
    pub dest_blend_factor: BlendFactor,
    pub blend_operation: BlendFactor,
}

impl UiElementComponent {
    pub fn blend(&self) -> Option<UiQuadBlend> {
        UiQuadBlend::decode(
            self.alpha_blend_enabled,
            self.source_blend_factor,
            self.dest_blend_factor,
            self.blend_operation,
        )
    }
}

#[derive(Debug, Clone)]
pub struct UiElement {
    pub components: Vec<UiElementComponent>,
}

#[derive(Debug, Clone)]
pub struct UiElementGroup {
    pub name: String,
    pub texture_names: Vec<String>,
    pub elements: Vec<UiElement>,
}

#[derive(Debug, Clone)]
pub struct UiSprite {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

fn read_i16(b: &[u8], o: usize) -> Option<i16> {
    Some(i16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn normalize_name(raw: &[u8]) -> String {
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
    s.trim_end().to_ascii_lowercase()
}

fn parse_component(c: &[u8]) -> Option<UiElementComponent> {
    let mut positions = [(0i16, 0i16); 4];
    for (i, pos) in positions.iter_mut().enumerate() {
        *pos = (read_i16(c, i * 4)?, read_i16(c, i * 4 + 2)?);
    }
    let mut colors = [[0u8; 4]; 4];
    for (i, color) in colors.iter_mut().enumerate() {
        let o = comp::COLORS + i * 4;
        *color = c.get(o..o + 4)?.try_into().ok()?;
    }
    Some(UiElementComponent {
        positions,
        uv_offset_x: read_u16_le(c, comp::UV_OFFSET_X)?,
        uv_offset_y: read_u16_le(c, comp::UV_OFFSET_Y)?,
        uv_width: read_u16_le(c, comp::UV_WIDTH)?,
        uv_height: read_u16_le(c, comp::UV_HEIGHT)?,
        flip_mode: *c.get(comp::FLIP_MODE)?,
        colors,
        texture_ref: normalize_name(c.get(comp::REF..comp::REF + NAME_LEN)?),
        alpha_blend_enabled: *c.get(comp::ALPHA_BLEND_ENABLED)? != 0,
        source_blend_factor: BlendFactor::from_raw(*c.get(comp::SOURCE_BLEND_FACTOR)?)?,
        dest_blend_factor: BlendFactor::from_raw(*c.get(comp::DEST_BLEND_FACTOR)?)?,
        blend_operation: BlendFactor::from_raw(*c.get(comp::BLEND_OPERATION)?)?,
    })
}

fn parse_element(d: &[u8]) -> Option<(UiElement, usize)> {
    let num_components = *d.first()? as usize;
    let mut off = 1;
    let mut components = Vec::with_capacity(num_components);
    for _ in 0..num_components {
        components.push(parse_component(d.get(off..off + comp::LEN)?)?);
        off += comp::LEN;
    }
    Some((UiElement { components }, off))
}

pub fn parse_ui_element_group(data: &[u8]) -> Option<UiElementGroup> {
    let name = normalize_name(data.get(0..NAME_LEN)?);
    let num_sets = *data.get(NAME_LEN)? as usize;
    let mut off = NAME_LEN + 1;

    let mut texture_names = Vec::with_capacity(num_sets);
    for _ in 0..num_sets {
        texture_names.push(normalize_name(data.get(off..off + NAME_LEN)?));
        off += NAME_LEN;
    }

    let count = read_u16_le(data, off)? as usize;
    off += 2;

    let mut elements = Vec::with_capacity(count);
    for _ in 0..count {
        let (element, consumed) = parse_element(data.get(off..)?)?;
        elements.push(element);
        off += consumed;
    }

    Some(UiElementGroup {
        name,
        texture_names,
        elements,
    })
}

pub fn find_ui_element_group(dat_bytes: &[u8], group_name: &str) -> Option<UiElementGroup> {
    let want = normalize_name(group_name.as_bytes());
    walk(dat_bytes)
        .flatten()
        .filter(|c| c.kind == UI_ELEMENT_GROUP_KIND)
        .filter_map(|c| parse_ui_element_group(c.data))
        .find(|g| g.name == want)
}

fn texture_section_name(body: &[u8]) -> Option<String> {
    Some(normalize_name(body.get(1..1 + NAME_LEN)?))
}

pub fn find_texture(dat_bytes: &[u8], name: &str) -> Option<DecodedTexture> {
    walk(dat_bytes)
        .flatten()
        .filter(|c| c.kind == TEXTURE_KIND)
        .filter(|c| texture_section_name(c.data).as_deref() == Some(name))
        .find_map(|c| decode_texture(c.data).ok())
}

pub fn crop_sprite(
    tex: &DecodedTexture,
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    flip_mode: u8,
) -> Option<UiSprite> {
    let (x, y, w, h) = (x as u32, y as u32, w as u32, h as u32);
    if w == 0 || h == 0 || x + w > tex.width || y + h > tex.height {
        return None;
    }
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for row in 0..h {
        for col in 0..w {
            let (sx, sy) = match flip_mode {
                FLIP_HORIZONTAL => (w - 1 - col, row),
                FLIP_VERTICAL => (col, h - 1 - row),
                FLIP_BOTH => (w - 1 - col, h - 1 - row),
                _ => (col, row),
            };
            let src = (((y + sy) * tex.width + (x + sx)) * 4) as usize;
            let dst = ((row * w + col) * 4) as usize;
            rgba[dst..dst + 4].copy_from_slice(&tex.rgba[src..src + 4]);
        }
    }
    Some(UiSprite {
        width: w,
        height: h,
        rgba,
    })
}

pub fn ui_sprite(dat_bytes: &[u8], group_name: &str, index: usize) -> Option<UiSprite> {
    ui_component_sprite(dat_bytes, group_name, index, 0)
}

pub fn ui_component_sprite(
    dat_bytes: &[u8],
    group_name: &str,
    index: usize,
    component_index: usize,
) -> Option<UiSprite> {
    let group = find_ui_element_group(dat_bytes, group_name)?;
    let element = group.elements.get(index)?;
    let component = element.components.get(component_index)?;
    let tex = find_texture(dat_bytes, &component.texture_ref)?;
    crop_sprite(
        &tex,
        component.uv_offset_x,
        component.uv_offset_y,
        component.uv_width,
        component.uv_height,
        component.flip_mode,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texture::TexFormat;

    #[test]
    fn every_shipped_blend_tuple_decodes() {
        use UiQuadBlend::*;
        let decode = |[enabled, a, b, c]: [u8; 4]| {
            UiQuadBlend::decode(
                enabled != 0,
                BlendFactor::from_raw(a).unwrap(),
                BlendFactor::from_raw(b).unwrap(),
                BlendFactor::from_raw(c).unwrap(),
            )
        };
        for (tuple, blend) in [
            ([1, 0, 2, 1], SourceAlphaAdditive),
            ([1, 0, 1, 1], SourceAlphaOver),
            ([1, 2, 0, 1], SourceAlphaReverseSubtract),
            ([1, 1, 0, 1], SourceAlphaReverseSubtract),
            ([1, 0, 2, 2], SourceAlphaReplace),
            ([0, 0, 2, 1], Opaque),
            ([0, 0, 1, 1], Opaque),
            ([0, 0, 2, 2], Opaque),
            ([0, 1, 2, 2], Opaque),
            ([1, 0, 2, 0], Opaque),
            ([1, 2, 0, 0], Inherited),
            ([1, 2, 0, 2], Inherited),
        ] {
            assert_eq!(decode(tuple), Some(blend), "{tuple:?}");
        }
        for a in 0..3 {
            for b in 0..3 {
                for c in 0..3 {
                    assert_eq!(decode([0, a, b, c]), Some(Opaque));
                }
            }
        }
        assert_eq!(decode([1, 2, 2, 1]), None);
    }
    use sha2::{Digest, Sha256};

    const FRAMES_JP: &str = "menu    frames  ";
    const FRAMES_US: &str = "menu    framesus";

    fn sheet_hash(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Read the bare install file rather than resolving through overlays: the
    /// xiview Pivot overlay ships an hxi-era sheet, which would mask the
    /// install's own.
    fn read_icon_sheet_unoverlaid(root: &crate::archive::DatRoot) -> Option<Vec<u8>> {
        let path = match root.resolve(UI_SHEET_FILE_ID) {
            Ok(loc) => loc.join_under(root.root()),
            Err(e) => {
                eprintln!(
                    "SKIP (real-DAT guard): {} does not place file id {UI_SHEET_FILE_ID}: {e}",
                    root.root().display()
                );
                return None;
            }
        };
        match std::fs::read(&path) {
            Ok(bytes) => {
                eprintln!(
                    "REAL-DAT UI sheet (overlays bypassed): {}; sha256={}",
                    path.display(),
                    sheet_hash(&bytes)
                );
                Some(bytes)
            }
            Err(e) => {
                eprintln!(
                    "SKIP (real-DAT guard): {} is unreadable: {e}",
                    path.display()
                );
                None
            }
        }
    }

    fn name16(s: &str) -> [u8; 16] {
        let mut out = [b' '; 16];
        for (i, b) in s.bytes().take(16).enumerate() {
            out[i] = b;
        }
        out
    }

    fn build_component(
        uv: (u16, u16, u16, u16),
        flip: u8,
        source_blend: u8,
        ref_name: &str,
    ) -> Vec<u8> {
        let mut c = vec![0u8; comp::LEN];
        c[comp::UV_WIDTH..comp::UV_WIDTH + 2].copy_from_slice(&uv.2.to_le_bytes());
        c[comp::UV_HEIGHT..comp::UV_HEIGHT + 2].copy_from_slice(&uv.3.to_le_bytes());
        c[comp::UV_OFFSET_X..comp::UV_OFFSET_X + 2].copy_from_slice(&uv.0.to_le_bytes());
        c[comp::UV_OFFSET_Y..comp::UV_OFFSET_Y + 2].copy_from_slice(&uv.1.to_le_bytes());
        c[comp::FLIP_MODE] = flip;
        c[comp::SOURCE_BLEND_FACTOR] = source_blend;
        c[comp::REF..comp::REF + NAME_LEN].copy_from_slice(&name16(ref_name));
        c
    }

    fn build_group(group_name: &str, tex_names: &[&str], elements: &[Vec<Vec<u8>>]) -> Vec<u8> {
        let mut d = Vec::new();
        d.extend_from_slice(&name16(group_name));
        d.push(tex_names.len() as u8);
        for t in tex_names {
            d.extend_from_slice(&name16(t));
        }
        d.extend_from_slice(&(elements.len() as u16).to_le_bytes());
        for components in elements {
            d.push(components.len() as u8);
            for c in components {
                d.extend_from_slice(c);
            }
        }
        d
    }

    fn synth_chunk(name: &[u8; 4], kind: u8, body: &[u8]) -> Vec<u8> {
        let total = 16 + body.len();
        let padded = total.div_ceil(16) * 16;
        let size_units = (padded / 16) as u32;
        let value = (size_units << 7) | (kind as u32 & crate::chunk::CHUNK_KIND_MASK);
        let mut out = Vec::with_capacity(padded);
        out.extend_from_slice(name);
        out.extend_from_slice(&value.to_le_bytes());
        out.extend(std::iter::repeat_n(0u8, 8));
        out.extend_from_slice(body);
        out.extend(std::iter::repeat_n(0u8, padded - total));
        out
    }

    // A minimal type-0x91 palettized texture whose every texel is `color` (RGBA).
    fn synth_palettized(name: &str, w: u16, h: u16, color: [u8; 4]) -> Vec<u8> {
        let pixel_off = 0x439usize;
        let mut body = vec![0u8; pixel_off + (w as usize) * (h as usize)];
        body[0] = 0x91;
        body[1..17].copy_from_slice(&name16(name));
        body[0x15..0x19].copy_from_slice(&(w as i32).to_le_bytes());
        body[0x19..0x1D].copy_from_slice(&(h as i32).to_le_bytes());
        // palette[1] in file order is b,g,r,a_raw; decode halves->doubles alpha.
        let pal1 = 0x39 + 4;
        body[pal1] = color[2];
        body[pal1 + 1] = color[1];
        body[pal1 + 2] = color[0];
        body[pal1 + 3] = (color[3] as u16).div_ceil(2) as u8;
        for px in body[pixel_off..].iter_mut() {
            *px = 1;
        }
        body
    }

    #[test]
    fn parses_group_fields_and_component() {
        let c = build_component((2, 3, 4, 5), 0, 0, "menu    tex0");
        let body = build_group("menu    frames  ", &["menu    frames  "], &[vec![c]]);

        let g = parse_ui_element_group(&body).unwrap();
        assert_eq!(g.name, "menu    frames");
        assert_eq!(g.texture_names, vec!["menu    frames".to_string()]);
        assert_eq!(g.elements.len(), 1);
        let comp = &g.elements[0].components[0];
        assert_eq!(
            (
                comp.uv_offset_x,
                comp.uv_offset_y,
                comp.uv_width,
                comp.uv_height
            ),
            (2, 3, 4, 5)
        );
        assert_eq!(comp.texture_ref, "menu    tex0");
        assert_eq!(comp.source_blend_factor, BlendFactor::Texture);
    }

    #[test]
    fn parses_blend_fields() {
        let mut c = build_component((0, 0, 1, 1), 0, BlendFactor::Zero as u8, "t");
        c[comp::ALPHA_BLEND_ENABLED] = 1;
        c[comp::DEST_BLEND_FACTOR] = BlendFactor::Frame as u8;
        c[comp::BLEND_OPERATION] = BlendFactor::Frame as u8;
        let body = build_group("g", &[], &[vec![c]]);
        let g = parse_ui_element_group(&body).unwrap();
        let comp = &g.elements[0].components[0];
        assert!(comp.alpha_blend_enabled);
        assert_eq!(comp.source_blend_factor, BlendFactor::Zero);
        assert_eq!(comp.dest_blend_factor, BlendFactor::Frame);
        assert_eq!(comp.blend_operation, BlendFactor::Frame);
    }

    #[test]
    fn out_of_range_blend_factor_rejects_component() {
        let out_of_range = BlendFactor::Zero as u8 + 1;
        assert!(BlendFactor::from_raw(out_of_range).is_none());
        let c = build_component((0, 0, 1, 1), 0, out_of_range, "t");
        let body = build_group("g", &[], &[vec![c]]);
        assert!(parse_ui_element_group(&body).is_none());
    }

    #[test]
    fn finds_group_among_sections() {
        let c = build_component((0, 0, 1, 1), 0, 0, "t");
        let group_body = build_group("menu    frames  ", &[], &[vec![c]]);
        let mut dat = synth_chunk(b"junk", 0x04, &[0xABu8; 8]);
        dat.extend(synth_chunk(b"ui31", UI_ELEMENT_GROUP_KIND, &group_body));

        let g = find_ui_element_group(&dat, "menu    frames  ").unwrap();
        assert_eq!(g.name, "menu    frames");
        assert!(find_ui_element_group(&dat, "menu    nope    ").is_none());
    }

    #[test]
    fn crop_extracts_subrect() {
        let mut rgba = vec![0u8; 4 * 4 * 4];
        for i in 0..16 {
            rgba[i * 4] = i as u8;
        }
        let tex = DecodedTexture {
            width: 4,
            height: 4,
            format_tag: TexFormat::Bgra32,
            alpha_scale: crate::texture::AlphaScale::Stored,
            rgba,
        };
        let s = crop_sprite(&tex, 1, 1, 2, 2, 0).unwrap();
        assert_eq!((s.width, s.height), (2, 2));
        // Row 1 of a 4-wide image starts at index 4; cols 1..3 -> texels 5,6.
        assert_eq!(s.rgba[0], 5);
        assert_eq!(s.rgba[4], 6);
    }

    #[test]
    fn crop_vertical_flip_swaps_rows() {
        let mut rgba = vec![0u8; 2 * 2 * 4];
        // First byte of each 4-byte BGRA texel: (0,0)=idx 0, (1,0)=idx 4, (0,1)=idx 8, (1,1)=idx 12.
        rgba[0] = 10; // (0,0)
        rgba[4] = 11; // (1,0)
        rgba[8] = 12; // (0,1)
        rgba[12] = 13; // (1,1)
        let tex = DecodedTexture {
            width: 2,
            height: 2,
            format_tag: TexFormat::Bgra32,
            alpha_scale: crate::texture::AlphaScale::Stored,
            rgba,
        };
        let s = crop_sprite(&tex, 0, 0, 2, 2, FLIP_VERTICAL).unwrap();
        // Vertical flip puts the bottom row (12,13) first.
        assert_eq!(s.rgba[0], 12);
        assert_eq!(s.rgba[4], 13);
    }

    #[test]
    fn crop_rejects_out_of_bounds() {
        let tex = DecodedTexture {
            width: 2,
            height: 2,
            format_tag: TexFormat::Bgra32,
            alpha_scale: crate::texture::AlphaScale::Stored,
            rgba: vec![0u8; 2 * 2 * 4],
        };
        assert!(crop_sprite(&tex, 1, 0, 2, 1, 0).is_none());
        assert!(crop_sprite(&tex, 0, 0, 0, 1, 0).is_none());
    }

    #[test]
    fn ui_sprite_end_to_end_matches_palette_color() {
        let red = [255u8, 0, 0, 255];
        let tex_body = synth_palettized("menu    frames  ", 2, 2, red);
        let comp = build_component((0, 0, 2, 2), 0, 0, "menu    frames  ");
        let group_body = build_group("menu    frames  ", &["menu    frames  "], &[vec![comp]]);

        let mut dat = synth_chunk(b"itex", TEXTURE_KIND, &tex_body);
        dat.extend(synth_chunk(b"uiel", UI_ELEMENT_GROUP_KIND, &group_body));

        let sprite = ui_sprite(&dat, "menu    frames  ", 0).unwrap();
        assert_eq!((sprite.width, sprite.height), (2, 2));
        assert_eq!(&sprite.rgba[0..4], &red);
        assert_eq!(&sprite.rgba[4..8], &red);
    }

    #[test]
    fn real_dat_retail_target_cursor_uses_bronze_sheet() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        if root.profile().name() != "retail-2026-09" {
            eprintln!("SKIP (real-DAT guard): target cursor art requires retail-2026-09");
            return;
        }
        let Some(bytes) = read_icon_sheet_unoverlaid(&root) else {
            return;
        };
        // The client DLL profile does not identify replacement UI DATs.
        // Only this measured sheet supports the retail-art assertions below.
        let hash = sheet_hash(&bytes);
        if hash != "04101ec2bfb642ee6d99a9946796c2c3e424fc1a5c45c69a6b8a73ea992d925d" {
            eprintln!("SKIP (real-DAT guard): unmeasured retail UI sheet {hash}");
            return;
        }
        let group = find_ui_element_group(&bytes, "anc     anc_l   ").unwrap();
        assert_eq!(group.elements.len(), 6);
        let cells = [(0, 1), (0, 22), (0, 43), (32, 1), (32, 22), (32, 43)];
        for (element, cell) in group.elements.iter().zip(cells) {
            assert_eq!(element.components.len(), 1);
            let quad = &element.components[0];
            assert_eq!((quad.uv_offset_x, quad.uv_offset_y), cell);
            assert_eq!((quad.uv_width, quad.uv_height), (32, 20));
            assert_eq!(quad.positions, [(10, -32), (10, 0), (-10, -32), (-10, 0)]);
        }
        let texture = find_texture(&bytes, "anc     anc").unwrap();
        assert_eq!((texture.width, texture.height), (64, 64));
        assert_eq!(texture.format_tag, TexFormat::Dxt3);
        assert!(texture
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 0 && p[0] > p[1] && p[1] > p[2]));
    }

    // Gated on a retail install (self-skips without one). Pins the parser +
    // texture decode + crop against the real day-of-week orbs, which live in
    // ROM/119/51.DAT at index 106 + element. The US sheet names the group
    // "menu    framesus" (measured on KNOWN_CLIENTS horizonxi-2023 and
    // retail-2026-09); research/xim UiResourceManager.kt register aliases the
    // JP "menu    frames  ".
    #[test]
    fn real_dat_day_orbs_extract_14x14() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = read_icon_sheet_unoverlaid(&root) else {
            return;
        };
        let Some(group) = find_ui_element_group(&bytes, FRAMES_US) else {
            return;
        };
        assert!(group.elements.len() > 113, "framesus has the 8 day orbs");

        for idx in 106..=113usize {
            let sprite = ui_sprite(&bytes, FRAMES_US, idx)
                .unwrap_or_else(|| panic!("no sprite for framesus[{idx}]"));
            assert_eq!(
                (sprite.width, sprite.height),
                (14, 14),
                "day orb {idx} is a 14x14 sprite"
            );
            assert_eq!(sprite.rgba.len(), 14 * 14 * 4);
        }
    }

    /// Gated on a retail install (self-skips without one). The US sheet names
    /// the frames group "menu    framesus" and has no JP "menu    frames  "
    /// (measured on KNOWN_CLIENTS horizonxi-2023 and retail-2026-09).
    #[test]
    fn real_dat_51_names_the_frames_group_framesus() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let Some(bytes) = read_icon_sheet_unoverlaid(&root) else {
            return;
        };
        assert!(
            find_ui_element_group(&bytes, FRAMES_US).is_some(),
            "{}: 51.DAT has no {FRAMES_US:?} group",
            root.profile()
        );
        assert!(
            find_ui_element_group(&bytes, FRAMES_JP).is_none(),
            "{}: 51.DAT unexpectedly has a JP {FRAMES_JP:?} group",
            root.profile()
        );
    }

    /// Gated on a retail install (self-skips without one). Pins the +42 byte as
    /// MenuShapeFormat.h's SourceBlendFactor: every quad in the icon sheet decodes
    /// to a valid 0..2 factor, and the counts are the ones measured per
    /// KNOWN_CLIENTS row.
    #[test]
    fn real_dat_framesus_blend_factor_counts() {
        const FRAMESUS_QUADS_BY_CLIENT: &[(&str, usize)] = &[
            ("horizonxi-2023", 2433),
            ("retail-2026-09", 2464),
            ("retail-2026-10", 2464),
            ("retail-2026-11", 2524),
        ];
        const FRAMESUS_ZERO_SOURCE_QUADS: usize = 163;

        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        assert!(
            root.profile().is_known(),
            "install is not in KNOWN_CLIENTS: {}",
            root.profile()
        );
        let client = root.profile().name();
        let Some(&(_, expected_quads)) = FRAMESUS_QUADS_BY_CLIENT
            .iter()
            .find(|(name, _)| *name == client)
        else {
            eprintln!("SKIP (real-DAT guard): no framesus quad count measured for {client}");
            return;
        };
        let Some(bytes) = read_icon_sheet_unoverlaid(&root) else {
            return;
        };
        let group = find_ui_element_group(&bytes, FRAMES_US)
            .unwrap_or_else(|| panic!("{client}: 51.DAT has no {FRAMES_US:?} group"));

        let quads: Vec<&UiElementComponent> = group
            .elements
            .iter()
            .flat_map(|e| e.components.iter())
            .collect();
        assert_eq!(quads.len(), expected_quads, "{client}");
        assert_eq!(
            quads
                .iter()
                .filter(|c| c.source_blend_factor == BlendFactor::Zero)
                .count(),
            FRAMESUS_ZERO_SOURCE_QUADS,
            "{client}"
        );
    }
}
