use crate::{DatError, Result};

pub(crate) mod keys;

const KEY_INDEX_XOR: u8 = 0xF0;
const KEY_BYTE_MASK: i32 = 0xFF;
const BLOCK_SWAP_MARKER: u8 = 0xFF;
const VERTEX_SIZE_MAX: u32 = u16::MAX as u32;

#[derive(Debug, thiserror::Error)]
pub enum MmbError {
    #[error("MMB buffer too small: need at least 8 bytes for header, got {0}")]
    TooSmall(usize),
}

impl From<MmbError> for DatError {
    fn from(e: MmbError) -> Self {
        DatError::Mmb(format!("{e}"))
    }
}

pub fn decrypt_in_place(data: &mut [u8]) -> Result<()> {
    if data.len() < 8 {
        return Err(MmbError::TooSmall(data.len()).into());
    }

    if data[3] >= 5 {
        let key_seed = keys::KEY_TABLE[(data[5] ^ KEY_INDEX_XOR) as usize] as i32;
        let mut key: i32 = key_seed;
        let mut key_count: i32 = 0;

        for byte in data.iter_mut().skip(8) {
            let key_low = key & KEY_BYTE_MASK;
            let x = (key_low << 8) | key_low;
            key_count = key_count.wrapping_add(1);
            key = key.wrapping_add(key_count);

            let shift = (key & 7) as u32;

            let mask = ((x >> shift) & KEY_BYTE_MASK) as u8;
            *byte ^= mask;

            key_count = key_count.wrapping_add(1);
            key = key.wrapping_add(key_count);
        }
    }

    if data[6] == BLOCK_SWAP_MARKER && data[7] == BLOCK_SWAP_MARKER {
        // The swap halves span the 24-bit length the MMB declares, not the container chunk, which
        // pads the MMB to a 16-byte boundary. Sizing them from the padded chunk shifts the second
        // half by 8 bytes whenever the padding crosses a 16-byte step.
        let declared = u32::from_le_bytes([data[0], data[1], data[2], 0]) as usize;
        let len = if (8..=data.len()).contains(&declared) {
            declared
        } else {
            data.len()
        };
        let mut key1: i32 = (data[5] ^ KEY_INDEX_XOR) as i32;
        let mut key2: i32 = keys::KEY_TABLE_2[key1 as usize] as i32;

        let len2 = (((len - 8) & !0xf) >> 1) as i32;

        let mut offset1: usize = 8;
        let mut offset2: usize = (8 + len2) as usize;

        let mut i: i32 = 0;
        while i < len2 {
            if (key2 & 1) == 1 {
                let mut tmp = [0u8; 8];
                tmp.copy_from_slice(&data[offset1..offset1 + 8]);
                let (left, right) = data.split_at_mut(offset2);
                left[offset1..offset1 + 8].copy_from_slice(&right[..8]);
                right[..8].copy_from_slice(&tmp);
            }

            key1 = key1.wrapping_add(9);
            key2 = key2.wrapping_add(key1);
            offset1 += 8;
            offset2 += 8;
            i += 8;
        }
    }

    Ok(())
}

pub fn decrypt(data: &[u8]) -> Result<Vec<u8>> {
    let mut buf = data.to_vec();
    decrypt_in_place(&mut buf)?;
    Ok(buf)
}

/// The decrypted offset of the 16-byte model name ([`MmbHeader::zone_mesh_name`]).
const MODEL_NAME_AT: usize = 16;
pub const MODEL_NAME_LEN: usize = 16;

/// The 16-byte model name at decrypted offset 16, computed without decrypting the rest.
///
/// Gives the same bytes as `decrypt(data)[16..32]`. A caller that indexes every MMB in a zone
/// DAT by model name needs only these bytes, and a full decrypt of each model costs time
/// in proportion to its size. Returns `None` for a chunk too short to hold the name.
pub fn decrypted_model_name(data: &[u8]) -> Option<[u8; MODEL_NAME_LEN]> {
    if data.len() < MODEL_NAME_AT + MODEL_NAME_LEN {
        return None;
    }
    let mut out = [0u8; MODEL_NAME_LEN];
    for (k, byte) in out.iter_mut().enumerate() {
        let src = block_swap_source(data, MODEL_NAME_AT + k);
        *byte = data[src] ^ xor_mask_at(data, src);
    }
    Some(out)
}

/// The XOR mask `decrypt_in_place` applies at byte `pos`, in closed form.
///
/// Before byte `n = pos - 8` the key stream has stepped `2n` times, so the counter is `2n`
/// and the key is `seed + n(2n + 1)`. The shift reads the key after one more step.
fn xor_mask_at(data: &[u8], pos: usize) -> u8 {
    if data[3] < 5 || pos < 8 {
        return 0;
    }
    let seed = keys::KEY_TABLE[(data[5] ^ KEY_INDEX_XOR) as usize] as i32;
    let n = (pos - 8) as i32;
    let step = n.wrapping_mul(2).wrapping_add(1);
    let key = seed.wrapping_add(n.wrapping_mul(step));
    let key_low = key & KEY_BYTE_MASK;
    let x = (key_low << 8) | key_low;
    let shift = (key.wrapping_add(step) & 7) as u32;
    ((x >> shift) & KEY_BYTE_MASK) as u8
}

/// The encrypted-buffer position whose byte lands at `pos` after the block swap.
fn block_swap_source(data: &[u8], pos: usize) -> usize {
    if data[6] != BLOCK_SWAP_MARKER || data[7] != BLOCK_SWAP_MARKER || pos < 8 {
        return pos;
    }
    let declared = u32::from_le_bytes([data[0], data[1], data[2], 0]) as usize;
    let len = if (8..=data.len()).contains(&declared) {
        declared
    } else {
        data.len()
    };
    let half = ((len - 8) & !0xf) >> 1;
    let (block, partner) = if pos < 8 + half {
        ((pos - 8) & !7, pos + half)
    } else if pos < 8 + 2 * half {
        ((pos - 8 - half) & !7, pos - half)
    } else {
        return pos;
    };
    let mut key1: i32 = (data[5] ^ KEY_INDEX_XOR) as i32;
    let mut key2: i32 = keys::KEY_TABLE_2[key1 as usize] as i32;
    for _ in 0..block / 8 {
        key1 = key1.wrapping_add(9);
        key2 = key2.wrapping_add(key1);
    }
    if (key2 & 1) == 1 {
        partner
    } else {
        pos
    }
}

#[derive(Debug, Clone)]
pub struct MmbHeader<'a> {
    pub version: u8,
    pub key_index: u8,
    pub feature_flags: u16,
    pub asset_name: &'a [u8],

    pub header_window: &'a [u8],

    pub payload: &'a [u8],
}

impl<'a> MmbHeader<'a> {
    pub fn parse(decrypted: &'a [u8]) -> Result<Self> {
        if decrypted.len() < 32 {
            return Err(MmbError::TooSmall(decrypted.len()).into());
        }
        Ok(Self {
            version: decrypted[3],
            key_index: decrypted[5],
            feature_flags: u16::from_le_bytes([decrypted[6], decrypted[7]]),
            asset_name: &decrypted[8..32],
            header_window: &decrypted[0..32],
            payload: &decrypted[32..],
        })
    }

    pub fn asset_name_str(&self) -> String {
        let raw: String = self
            .asset_name
            .iter()
            .map(|&b| if b == 0 { '.' } else { b as char })
            .collect();
        raw.trim_end().to_string()
    }

    // Model-local AABB from the payload head: u32 record count, then min/max
    // pairs per axis (x_min, x_max, y_min, y_max, z_min, z_max). Verified
    // against zone 345: lowsea (±1.4 flat sea tile) and the tshimonowater
    // stub (±20, zero mesh sections — the AABB is all it carries).
    pub fn local_bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        let b = self.payload.get(4..28)?;
        let f = |i: usize| f32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
        Some(([f(0), f(2), f(4)], [f(1), f(3), f(5)]))
    }

    pub fn zone_mesh_name(&self) -> String {
        self.header_window[16..32]
            .iter()
            .map(|&b| {
                if (0x20..0x7f).contains(&b) {
                    b as char
                } else {
                    '\0'
                }
            })
            .take_while(|&c| c != '\0')
            .collect::<String>()
            .trim()
            .to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MmbVertex {
    pub pos: [f32; 3],
    /// Displacement stored at record offset 12 of a vertex-blend section (stride 48); the
    /// client's final blend stream is `pos + delta`. Zero in plain sections.
    pub delta: [f32; 3],
    pub normal: [f32; 3],
    pub rgba: [u8; 4],
    pub uv: [f32; 2],
}

// research/XIClient Rendering/Direct3D8Manager.cpp Direct3D8Manager::InitializeRenderStateBlocks,395 — the MMB vertex colour reaches
// fixed-function T&L as D3DMCS_COLOR1, i.e. a D3DCOLOR, so its natural scale is byte/255 and
// the stage-0 MODULATE2X (ZoneRenderer.cpp ZoneRenderer::ApplyDefaultRenderState) lives in the shader, not in this decode.
pub const VERTEX_COLOR_DIVISOR: f32 = u8::MAX as f32;
// ZoneRenderer.cpp ZoneRenderer::ApplyDefaultRenderState pairs that MODULATE2X with an ALPHAOP of MODULATE4X, so the alpha
// channel carries one extra doubling, which is why alpha alone normalises against a
// half-scale divisor. The shader applies the other half to the stored texel alpha.
pub const VERTEX_ALPHA_DIVISOR: f32 = VERTEX_COLOR_DIVISOR / 2.0;

/// Neutral (identity) vertex colour: retail authors the unshaded MMB vertex at byte 128, so a
/// generated mesh that wants to defer entirely to its texture/tint must use this value.
pub const VERTEX_COLOR_NEUTRAL_BYTE: u8 = 128;

pub const D3DCOLOR_CHANNEL_MASK: u32 = 0xFF;

// The MMB vertex diffuse is a D3DCOLOR, i.e. ARGB packed little-endian, so the file bytes run
// B,G,R,A (research/XIClient/src/XIClient/include/Rendering/Color/ARGBByte.h). `crate::d3m`
// unpacks the identical record that way, and xim walks this same 36-byte vertex with
// `nextBGRA` (research/xim ParticleMeshSection.kt read color, WeightedMeshSection.kt read).
fn d3dcolor_rgba(b: &[u8], off: usize) -> [u8; 4] {
    [b[off + 2], b[off + 1], b[off], b[off + 3]]
}

pub fn vertex_color_to_linear(rgba: [u8; 4]) -> [f32; 4] {
    [
        rgba[0] as f32 / VERTEX_COLOR_DIVISOR,
        rgba[1] as f32 / VERTEX_COLOR_DIVISOR,
        rgba[2] as f32 / VERTEX_COLOR_DIVISOR,
        rgba[3] as f32 / VERTEX_ALPHA_DIVISOR,
    ]
}

pub fn vertex_color_neutral() -> [f32; 4] {
    vertex_color_to_linear([VERTEX_COLOR_NEUTRAL_BYTE; 4])
}

#[derive(Debug, Clone, Copy)]
pub struct MmbSubRecord<'a> {
    pub offset: usize,

    pub tag: &'a [u8],

    pub variant_name: &'a [u8],

    pub count: u32,

    pub blending: u16,

    pub body: &'a [u8],
}

impl<'a> MmbSubRecord<'a> {
    pub fn find_all(payload: &'a [u8]) -> Vec<MmbSubRecord<'a>> {
        let mut starts: Vec<usize> = Vec::new();
        let mut i = 0;
        while i + 24 <= payload.len() {
            let tag_word = &payload[i..i + 8];
            let variant = &payload[i + 8..i + 16];

            let vertexsize = u16::from_le_bytes([payload[i + 16], payload[i + 17]]) as u32;
            if is_ascii_tag(tag_word)
                && is_ascii_variant(variant)
                && vertexsize > 0
                && vertexsize <= VERTEX_SIZE_MAX
            {
                starts.push(i);
                i += 20;
                continue;
            }

            i += 4;
        }

        starts
            .iter()
            .enumerate()
            .map(|(idx, &start)| {
                let end = starts.get(idx + 1).copied().unwrap_or(payload.len());
                let vertexsize = u16::from_le_bytes([payload[start + 16], payload[start + 17]]);
                let blending = u16::from_le_bytes([payload[start + 18], payload[start + 19]]);
                MmbSubRecord {
                    offset: start,
                    tag: &payload[start..start + 8],
                    variant_name: &payload[start + 8..start + 16],
                    count: vertexsize as u32,
                    blending,
                    body: &payload[start + 20..end],
                }
            })
            .collect()
    }

    /// Decoded view of the `blending` word; see [`MmbRenderState`].
    pub fn render_state(&self) -> MmbRenderState {
        MmbRenderState::from_blending(self.blending)
    }

    pub fn parse_triangle_strip(&self) -> Vec<u16> {
        let vert_bytes = self.count as usize * 36;
        if vert_bytes >= self.body.len() {
            return Vec::new();
        }
        let leftover = &self.body[vert_bytes..];
        leftover
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect()
    }

    pub fn parse_triangle_list(&self) -> Vec<[u16; 3]> {
        const HEADER_BYTES: usize = 4;
        let vert_bytes = self.count as usize * 36;
        if vert_bytes + HEADER_BYTES > self.body.len() {
            return Vec::new();
        }
        let count_off = vert_bytes;
        let num = u16::from_le_bytes([self.body[count_off], self.body[count_off + 1]]) as usize;
        if num < 3 {
            return Vec::new();
        }
        let strip_off = count_off + HEADER_BYTES;
        let bytes_needed = num * 2;
        if strip_off + bytes_needed > self.body.len() {
            return Vec::new();
        }
        let read = |i: usize| -> u16 {
            let p = strip_off + i * 2;
            u16::from_le_bytes([self.body[p], self.body[p + 1]])
        };
        let mut out = Vec::with_capacity(num.saturating_sub(2));
        for i in 0..num - 2 {
            let i1 = read(i);
            let i2 = read(i + 1);
            let i3 = read(i + 2);
            if i1 == i2 || i2 == i3 {
                continue;
            }
            let tri = if i % 2 == 1 {
                [i2, i1, i3]
            } else {
                [i1, i2, i3]
            };
            out.push(tri);
        }
        out
    }

    pub fn parse_vertices(&self) -> Option<Vec<MmbVertex>> {
        const STRIDE: usize = 36;
        let needed = self.count as usize * STRIDE;
        if needed > self.body.len() {
            return None;
        }
        let mut out = Vec::with_capacity(self.count as usize);
        for i in 0..self.count as usize {
            let off = i * STRIDE;
            let pos = [
                f32::from_le_bytes(self.body[off..off + 4].try_into().ok()?),
                f32::from_le_bytes(self.body[off + 4..off + 8].try_into().ok()?),
                f32::from_le_bytes(self.body[off + 8..off + 12].try_into().ok()?),
            ];
            let normal = [
                f32::from_le_bytes(self.body[off + 12..off + 16].try_into().ok()?),
                f32::from_le_bytes(self.body[off + 16..off + 20].try_into().ok()?),
                f32::from_le_bytes(self.body[off + 20..off + 24].try_into().ok()?),
            ];
            let rgba = d3dcolor_rgba(self.body, off + 24);
            let uv = [
                f32::from_le_bytes(self.body[off + 28..off + 32].try_into().ok()?),
                f32::from_le_bytes(self.body[off + 32..off + 36].try_into().ok()?),
            ];
            out.push(MmbVertex {
                pos,
                delta: [0.0; 3],
                normal,
                rgba,
                uv,
            });
        }
        Some(out)
    }

    pub fn variant_name_str(&self) -> String {
        self.variant_name
            .iter()
            .map(|&b| if b == 0 { '.' } else { b as char })
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    pub fn texture_name_str(&self) -> String {
        let s: String = self
            .variant_name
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
        s.trim_end().to_string()
    }

    pub fn tag<'b>(&'b self, payload: &'a [u8]) -> &'a [u8]
    where
        'a: 'b,
    {
        &payload[self.offset..self.offset + 8]
    }
}

fn is_ascii_tag(b: &[u8]) -> bool {
    if b.len() != 8 || b[0] == b' ' || b[0] == 0 {
        return false;
    }
    b.iter()
        .all(|&c| c == 0 || c.is_ascii_alphanumeric() || c == b'_' || c == b' ')
}

fn is_ascii_variant(b: &[u8]) -> bool {
    if b.len() != 8 {
        return false;
    }
    b.iter()
        .all(|&c| c == 0 || c.is_ascii_alphanumeric() || c == b'_' || c == b' ')
}

/// Per-mesh render state decoded from the 16-bit flags word at sub-record
/// offset 18 (`MmbSubRecord::blending` / `MmbModel::blending`).
///
/// Bit layout follows xim's zone-mesh parser
/// (research/xim/src/jsMain/kotlin/xim/resource/ZoneMeshSection.kt parseMesh blendEnabled):
/// - `0x8000`: alpha blending enabled (`blendEnabled`)
/// - `0x2000`: back-face culling DISABLED (culling defaults to on/CCW;
///   the set bit turns it off)
///
/// Derived state (not stored in the DAT, reproduced from xim):
/// - depth bias: `blendEnabled` -> `ZBiasLevel.High`, else `Normal`
///   (ZoneMeshSection.kt parseMesh), applied by the GL layer as
///   `polygonOffset(zBias * -1, 1)` (GLDrawer.kt drawXim, :363).
/// - depth write: disabled for blended meshes (GLDrawer.kt drawXim, :332-342).
/// - discard threshold: 0.375 when the zone-mesh *name* starts with `_`
///   (ZoneMeshSection.kt parseMesh discardThreshold) — i.e. the name-prefix heuristic in
///   `dat_mmb.rs::submesh_alpha_mode` is retail-faithful, not a guess.
///
/// NOTE: `vertexBlendEnabled` is NOT in this word. It is the section-level
/// config bit `0x2` (ZoneMeshSection.kt read vertexBlendEnabled), which for SMMB corresponds to
/// `d3 == 2` / vertex stride 48 (`MmbModel::vertex_blend_enabled`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MmbRenderState {
    /// Alpha blending on (bit `0x8000`). Implies high depth bias and no
    /// depth write.
    pub blend_enabled: bool,
    /// Back-face culling on (bit `0x2000` CLEAR).
    pub back_face_culling: bool,
}

// research/XIClient Rendering/ZoneRenderer.cpp ZoneRenderer::ZoneRenderer, 1269-1275 — blended terrain
// uses the legacy D3D8 integer Z-bias layer 8 so it stays in front of its coplanar base.
pub const TRANSPARENT_Z_BIAS_LEVEL: u8 = 8;

const BLEND_ENABLED_BIT: u16 = 0x8000;
const BACK_FACE_CULL_DISABLED_BIT: u16 = 0x2000;

impl MmbRenderState {
    pub fn from_blending(blending: u16) -> Self {
        Self {
            blend_enabled: blending & BLEND_ENABLED_BIT != 0,
            back_face_culling: blending & BACK_FACE_CULL_DISABLED_BIT == 0,
        }
    }

    /// XIClient ZoneRenderer.cpp ZoneRenderer::ZoneRenderer, 1269-1275 — blended zone meshes use
    /// `TransparentZBias` (8), opaque meshes use `OpaqueZBias` (0).
    pub fn z_bias_level(&self) -> u8 {
        if self.blend_enabled {
            TRANSPARENT_Z_BIAS_LEVEL
        } else {
            0
        }
    }

    /// GLDrawer.kt drawXim — blended meshes do not write depth.
    pub fn depth_write(&self) -> bool {
        !self.blend_enabled
    }
}

#[derive(Debug, Clone)]
pub struct MmbModel {
    pub texture_name: String,
    pub blending: u16,
    /// Decoded view of `blending`; see [`MmbRenderState`].
    pub render_state: MmbRenderState,
    /// Section-level vertex-blend flag (`d3 == 2`, stride-48 layout).
    /// Mirrors xim's `vertexBlendEnabled` (ZoneMeshSection.kt).
    pub vertex_blend_enabled: bool,
    pub vertices: Vec<MmbVertex>,

    pub indices: Vec<u16>,

    /// The triangles of [`Self::indices`] that stop the reference camera, or `None` for a section
    /// stored as a list.
    ///
    /// Reference observation: of the triangles a stored strip spells out, counted from 0 with the
    /// degenerate ones included, the reference camera stops only at those in odd places
    /// (docs/furniture-camera-collision-strip-rule-observations-20261223.json).
    pub camera_indices: Option<Vec<u16>>,
}

// research/xim ZoneMeshSection.kt parseMesh — the section vertex record is 16-byte texture name,
// u16 count, u16 flags, then pos vec3 + normal vec3 + BGRA + uv (36 bytes), with a second vec3
// interleaved when the section's vertex-blend config is set (48).
const VERTEX_STRIDE_PLAIN: usize = 36;
const VERTEX_STRIDE_VERTEX_BLEND: usize = 48;
// research/XIClient/src/XIClient/source/World/Zone/Terrain/MeshBlockManager.cpp MeshBlockManager::AddFromData;
// FFXiMain.dll horizonxi-2023 RVA 0x16D14B / retail-2026-09 RVA 0x16FD9B (`mov eax,[esi+4];
// and eax,0xff` reads the type byte at section offset 4 without comparing the signature first).
const MESH_TYPE_OFFSET: usize = 4;
const MESH_TYPE_STATIC_STRIP: u8 = 1;
const CONFIG_VERTEX_BLEND: u8 = 2;

fn vertex_stride(config: u8) -> usize {
    if config == CONFIG_VERTEX_BLEND {
        VERTEX_STRIDE_VERTEX_BLEND
    } else {
        VERTEX_STRIDE_PLAIN
    }
}

pub fn parse_models(decrypted: &[u8]) -> Vec<MmbModel> {
    const SMMB_HEAD_SIZE: usize = 16;
    const SMMB_HEADER_SIZE: usize = 48;

    if decrypted.len() < SMMB_HEAD_SIZE + SMMB_HEADER_SIZE {
        return Vec::new();
    }

    let d3 = decrypted[MESH_TYPE_OFFSET];
    let vertex_stride = vertex_stride(d3);

    let header_off = SMMB_HEAD_SIZE;
    let pieces = u32::from_le_bytes([
        decrypted[header_off + 16],
        decrypted[header_off + 17],
        decrypted[header_off + 18],
        decrypted[header_off + 19],
    ]) as usize;
    let offset_block_header = u32::from_le_bytes([
        decrypted[header_off + 44],
        decrypted[header_off + 45],
        decrypted[header_off + 46],
        decrypted[header_off + 47],
    ]) as usize;

    let mut offset_list: Vec<usize> = Vec::new();
    let mut cursor = header_off + SMMB_HEADER_SIZE;
    if offset_block_header == 0 {
        if pieces != 0 {
            for _ in 0..8 {
                if cursor + 4 > decrypted.len() {
                    break;
                }
                let po = u32::from_le_bytes([
                    decrypted[cursor],
                    decrypted[cursor + 1],
                    decrypted[cursor + 2],
                    decrypted[cursor + 3],
                ]) as usize;
                if po != 0 {
                    offset_list.push(po);
                }
                cursor += 4;
            }
        } else {
            offset_list.push(cursor);
        }
    } else {
        offset_list.push(offset_block_header);
        if offset_block_header > cursor {
            let pad = offset_block_header - cursor;
            for _ in (0..pad).step_by(4) {
                if cursor + 4 > decrypted.len() {
                    break;
                }
                let po = u32::from_le_bytes([
                    decrypted[cursor],
                    decrypted[cursor + 1],
                    decrypted[cursor + 2],
                    decrypted[cursor + 3],
                ]) as usize;
                if po != 0 {
                    offset_list.push(po);
                }
                cursor += 4;
            }
        }
    }

    let mut models: Vec<MmbModel> = Vec::new();
    for piece_idx in 0..pieces {
        let piece_off = match offset_list.get(piece_idx).copied() {
            Some(o) => o,
            None => break,
        };
        if piece_off + 32 > decrypted.len() {
            break;
        }
        let num_model = u32::from_le_bytes([
            decrypted[piece_off],
            decrypted[piece_off + 1],
            decrypted[piece_off + 2],
            decrypted[piece_off + 3],
        ]) as usize;

        if num_model > 100 {
            break;
        }
        let mut off = piece_off + 32;

        for _ in 0..num_model {
            if off + 20 > decrypted.len() {
                break;
            }

            let texture_name = {
                let name_bytes = &decrypted[off + 8..off + 16];
                let s: String = name_bytes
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
                s.trim_end().to_string()
            };
            let vertexsize =
                u16::from_le_bytes([decrypted[off + 16], decrypted[off + 17]]) as usize;
            let blending = u16::from_le_bytes([decrypted[off + 18], decrypted[off + 19]]);
            off += 20;

            let vert_bytes = vertexsize * vertex_stride;
            if off + vert_bytes > decrypted.len() {
                break;
            }
            let mut vertices = Vec::with_capacity(vertexsize);
            for vi in 0..vertexsize {
                let vo = off + vi * vertex_stride;
                let pos = [
                    f32::from_le_bytes([
                        decrypted[vo],
                        decrypted[vo + 1],
                        decrypted[vo + 2],
                        decrypted[vo + 3],
                    ]),
                    f32::from_le_bytes([
                        decrypted[vo + 4],
                        decrypted[vo + 5],
                        decrypted[vo + 6],
                        decrypted[vo + 7],
                    ]),
                    f32::from_le_bytes([
                        decrypted[vo + 8],
                        decrypted[vo + 9],
                        decrypted[vo + 10],
                        decrypted[vo + 11],
                    ]),
                ];

                let delta = if d3 == CONFIG_VERTEX_BLEND {
                    let f = |o: usize| {
                        f32::from_le_bytes([
                            decrypted[vo + o],
                            decrypted[vo + o + 1],
                            decrypted[vo + o + 2],
                            decrypted[vo + o + 3],
                        ])
                    };
                    [f(12), f(16), f(20)]
                } else {
                    [0.0; 3]
                };

                let normal_base = if d3 == CONFIG_VERTEX_BLEND {
                    vo + 24
                } else {
                    vo + 12
                };
                let normal = [
                    f32::from_le_bytes([
                        decrypted[normal_base],
                        decrypted[normal_base + 1],
                        decrypted[normal_base + 2],
                        decrypted[normal_base + 3],
                    ]),
                    f32::from_le_bytes([
                        decrypted[normal_base + 4],
                        decrypted[normal_base + 5],
                        decrypted[normal_base + 6],
                        decrypted[normal_base + 7],
                    ]),
                    f32::from_le_bytes([
                        decrypted[normal_base + 8],
                        decrypted[normal_base + 9],
                        decrypted[normal_base + 10],
                        decrypted[normal_base + 11],
                    ]),
                ];
                let color_base = normal_base + 12;
                let rgba = d3dcolor_rgba(decrypted, color_base);
                let uv_base = color_base + 4;
                let uv = [
                    f32::from_le_bytes([
                        decrypted[uv_base],
                        decrypted[uv_base + 1],
                        decrypted[uv_base + 2],
                        decrypted[uv_base + 3],
                    ]),
                    f32::from_le_bytes([
                        decrypted[uv_base + 4],
                        decrypted[uv_base + 5],
                        decrypted[uv_base + 6],
                        decrypted[uv_base + 7],
                    ]),
                ];
                vertices.push(MmbVertex {
                    pos,
                    delta,
                    normal,
                    rgba,
                    uv,
                });
            }
            off += vert_bytes;

            if off + 4 > decrypted.len() {
                break;
            }
            let num_indices = u16::from_le_bytes([decrypted[off], decrypted[off + 1]]) as usize;
            off += 4;

            let mut indices: Vec<u16> = Vec::new();
            let mut odd_places: Vec<u16> = Vec::new();
            let is_list = d3 != MESH_TYPE_STATIC_STRIP;
            if off + num_indices * 2 > decrypted.len() {
                break;
            }
            if is_list {
                for i in 0..num_indices {
                    let p = off + i * 2;
                    indices.push(u16::from_le_bytes([decrypted[p], decrypted[p + 1]]));
                }
            } else if num_indices >= 3 {
                for i in 0..(num_indices - 2) {
                    let p = off + i * 2;
                    let i1 = u16::from_le_bytes([decrypted[p], decrypted[p + 1]]);
                    let i2 = u16::from_le_bytes([decrypted[p + 2], decrypted[p + 3]]);
                    let i3 = u16::from_le_bytes([decrypted[p + 4], decrypted[p + 5]]);
                    if i1 == i2 || i2 == i3 {
                        continue;
                    }
                    if i % 2 == 1 {
                        indices.extend_from_slice(&[i2, i1, i3]);
                        odd_places.extend_from_slice(&[i2, i1, i3]);
                    } else {
                        indices.extend_from_slice(&[i1, i2, i3]);
                    }
                }
            }
            off += num_indices * 2;
            if !num_indices.is_multiple_of(2) {
                off += 2;
            }

            if !indices.is_empty() && !vertices.is_empty() {
                models.push(MmbModel {
                    texture_name,
                    blending,
                    render_state: MmbRenderState::from_blending(blending),
                    vertex_blend_enabled: d3 == CONFIG_VERTEX_BLEND,
                    vertices,
                    indices,
                    camera_indices: (!is_list).then_some(odd_places),
                });
            }
        }
    }

    models
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_below_5_is_noop_for_pass1() {
        let mut buf = vec![b'M', b'M', b'B', 4, 0x12, 0x34, 0x00, 0x00, 0xAA, 0xBB];
        decrypt_in_place(&mut buf).unwrap();
        assert_eq!(&buf[8..], &[0xAA, 0xBB]);
    }

    // Synthetic chunks over every key index, both swap modes, and lengths where the name
    // sits in either swap half or outside the swapped span.
    #[test]
    fn decrypted_model_name_matches_the_full_decrypt() {
        let mut state = 0x9E37_79B9_u32;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        };
        let mut checked = 0;
        for len in [32usize, 40, 48, 56, 64, 72, 200, 1632, 4160] {
            for key_index in 0..=u8::MAX {
                for swap in [false, true] {
                    let mut buf: Vec<u8> = (0..len).map(|_| next()).collect();
                    let declared = (len as u32 - (u32::from(next()) % 8)).max(8);
                    buf[..3].copy_from_slice(&declared.to_le_bytes()[..3]);
                    buf[3] = 5;
                    buf[5] = key_index;
                    if swap {
                        buf[6] = BLOCK_SWAP_MARKER;
                        buf[7] = BLOCK_SWAP_MARKER;
                    }
                    let full = decrypt(&buf).unwrap();
                    assert_eq!(
                        decrypted_model_name(&buf).unwrap()[..],
                        full[MODEL_NAME_AT..MODEL_NAME_AT + MODEL_NAME_LEN],
                        "len {len} key {key_index} swap {swap}"
                    );
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 9 * 256 * 2);
        assert_eq!(decrypted_model_name(&[0u8; 31]), None);
    }

    #[test]
    fn too_small_errors() {
        let mut buf = [0u8; 4];
        let err = decrypt_in_place(&mut buf).unwrap_err();
        assert!(matches!(err, DatError::Mmb(_)));
    }

    #[test]
    fn zone_mesh_name_is_bytes_16_to_32_not_asset_name() {
        let mut hdr = vec![0u8; 40];
        hdr[3] = 4;
        hdr[8..16].copy_from_slice(b"bastok  ");
        hdr[16..32].copy_from_slice(b"8\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
        let h = MmbHeader::parse(&hdr).unwrap();

        assert_eq!(h.zone_mesh_name(), "8");

        assert_ne!(h.asset_name_str(), "8");
        assert!(h.asset_name_str().starts_with("bastok"));
    }

    #[test]
    fn round_trip_is_identity_when_version_below_5() {
        let original = vec![
            b'M', b'M', b'B', 4, 0x12, 0x34, 0x00, 0x00, 1, 2, 3, 4, 5, 6, 7, 8,
        ];
        let once = decrypt(&original).unwrap();
        let twice = decrypt(&once).unwrap();
        assert_eq!(once, twice);
        assert_eq!(once, original);
    }

    #[test]
    fn pass1_xor_is_involutive() {
        let mut bytes = vec![b'M', b'M', b'B', 5, 0xAA, 0x42, 0x00, 0x00];
        bytes.extend((0..64).map(|i| i as u8));
        let original = bytes.clone();

        decrypt_in_place(&mut bytes).unwrap();
        assert_ne!(bytes[8..], original[8..], "pass 1 should change bytes");
        decrypt_in_place(&mut bytes).unwrap();
        assert_eq!(bytes, original, "applying twice should be identity");
    }

    const KABU_DECRYPTED_HEAD: [u8; 64] = [
        0xe4, 0x72, 0x00, 0x05, 0x01, 0xb7, 0x47, 0x9f, 0x74, 0x65, 0x6e, 0x73, 0x61, 0x6b, 0x61,
        0x00, 0x6b, 0x61, 0x62, 0x75, 0x73, 0x65, 0x5f, 0x6d, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20,
        0x20, 0x20, 0x01, 0x00, 0x00, 0x00, 0xe6, 0xee, 0x3a, 0xc2, 0x34, 0x22, 0xca, 0x41, 0xb3,
        0xaa, 0x76, 0xc2, 0x99, 0xaa, 0xf6, 0xc1, 0xcd, 0xcc, 0x50, 0xc2, 0x00, 0x00, 0xd4, 0x41,
        0x40, 0x00, 0x00, 0x00,
    ];

    fn synth_payload() -> Vec<u8> {
        let mut buf = Vec::new();

        buf.extend_from_slice(b"model   ");
        buf.extend_from_slice(b"con_wi1 ");
        buf.extend_from_slice(&348u32.to_le_bytes());
        buf.extend(std::iter::repeat_n(0xFFu8, 28));
        buf.extend(std::iter::repeat_n(0xFEu8, 192));

        buf.extend_from_slice(b"clod    ");
        buf.extend_from_slice(b"clod_a01");
        buf.extend_from_slice(&71u32.to_le_bytes());
        buf.extend(std::iter::repeat_n(0xFFu8, 28));
        buf.extend(std::iter::repeat_n(0xFDu8, 48));
        buf
    }

    #[test]
    fn sub_record_walker_finds_mixed_tag_kinds() {
        let payload = synth_payload();
        let records = MmbSubRecord::find_all(&payload);
        assert_eq!(
            records.len(),
            2,
            "should find both 'model   ' and 'clod    ' headers"
        );
        assert_eq!(records[0].variant_name_str(), "con_wi1");
        assert_eq!(records[0].count, 348);
        assert_eq!(&records[0].tag(&payload), b"model   ");
        assert_eq!(records[1].variant_name_str(), "clod_a01");
        assert_eq!(records[1].count, 71);
        assert_eq!(&records[1].tag(&payload), b"clod    ");
    }

    #[test]
    fn texture_name_str_returns_name_half_only() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"model   ");
        buf.extend_from_slice(b"kabe_3\0\0");
        buf.extend_from_slice(&8u16.to_le_bytes());
        buf.extend_from_slice(&0u16.to_le_bytes());
        buf.extend(std::iter::repeat_n(0xFFu8, 64));
        let recs = MmbSubRecord::find_all(&buf);
        assert_eq!(recs.len(), 1, "scanner should accept the model record");
        assert_eq!(
            recs[0].texture_name_str(),
            "kabe_3",
            "NUL-padded short name should compare equal to IMG-side bare name"
        );

        let mut buf2 = Vec::new();
        buf2.extend_from_slice(b"model   ");
        buf2.extend_from_slice(b"jimeni_0");
        buf2.extend_from_slice(&8u16.to_le_bytes());
        buf2.extend_from_slice(&0u16.to_le_bytes());
        buf2.extend(std::iter::repeat_n(0xFFu8, 64));
        let recs2 = MmbSubRecord::find_all(&buf2);
        assert_eq!(recs2[0].texture_name_str(), "jimeni_0");
    }

    #[test]
    fn scanner_accepts_records_with_nonzero_blending() {
        let mut buf = Vec::new();
        buf.extend_from_slice(b"glass01\0\0\0\0\0\0\0\0\0");
        buf.extend_from_slice(&42u16.to_le_bytes());
        buf.extend_from_slice(&0x8000u16.to_le_bytes());
        buf.extend(std::iter::repeat_n(0xFFu8, 64));
        let recs = MmbSubRecord::find_all(&buf);
        assert_eq!(
            recs.len(),
            1,
            "non-zero blending must not reject the record"
        );
        assert_eq!(recs[0].count, 42);
        assert_eq!(recs[0].blending, 0x8000);
    }

    #[test]
    fn render_state_decodes_blend_and_cull_bits() {
        // ZoneMeshSection.kt parseMesh blendEnabled — 0x8000 = blend, 0x2000 = cull DISABLED.
        let opaque = MmbRenderState::from_blending(0x0000);
        assert!(!opaque.blend_enabled);
        assert!(opaque.back_face_culling);
        assert_eq!(opaque.z_bias_level(), 0);
        assert!(opaque.depth_write());

        let blended = MmbRenderState::from_blending(0x8000);
        assert!(blended.blend_enabled);
        assert!(blended.back_face_culling);
        assert_eq!(blended.z_bias_level(), TRANSPARENT_Z_BIAS_LEVEL);
        assert!(!blended.depth_write());

        let no_cull = MmbRenderState::from_blending(0x2000);
        assert!(!no_cull.blend_enabled);
        assert!(!no_cull.back_face_culling);

        let both = MmbRenderState::from_blending(0xA000);
        assert!(both.blend_enabled);
        assert!(!both.back_face_culling);
    }

    #[test]
    fn render_state_ignores_unrelated_bits() {
        // Bits other than 0x8000/0x2000 are not render state per xim.
        let s = MmbRenderState::from_blending(0x1FFF);
        assert!(!s.blend_enabled);
        assert!(s.back_face_culling);
    }

    #[test]
    fn parses_real_kabu_header() {
        let h = MmbHeader::parse(&KABU_DECRYPTED_HEAD).unwrap();
        assert_eq!(h.version, 0x05);
        assert_eq!(h.key_index, 0xB7);
        assert_eq!(h.feature_flags, 0x9F47);
        assert_eq!(h.asset_name_str(), "tensaka.kabuse_m");

        let count = u32::from_le_bytes([h.payload[0], h.payload[1], h.payload[2], h.payload[3]]);
        assert_eq!(count, 1);

        let f0 = f32::from_le_bytes([h.payload[4], h.payload[5], h.payload[6], h.payload[7]]);
        let f1 = f32::from_le_bytes([h.payload[8], h.payload[9], h.payload[10], h.payload[11]]);
        let f2 = f32::from_le_bytes([h.payload[12], h.payload[13], h.payload[14], h.payload[15]]);
        assert!((f0 + 46.73).abs() < 0.1, "f0 was {f0}");
        assert!((f1 - 25.27).abs() < 0.1, "f1 was {f1}");
        assert!((f2 + 61.67).abs() < 0.1, "f2 was {f2}");
    }

    #[test]
    fn neutral_vertex_colour_is_the_authored_byte_128() {
        let n = vertex_color_neutral();
        assert_eq!(n, vertex_color_to_linear([128, 128, 128, 128]));
        // Measured over the user's retail install (zone DATs 100/116/200/202/209/230): the
        // per-channel median AND p90 of every MMB vertex colour is exactly 128, the D3DCOLOR
        // neutral. Under the D3DCOLOR divisor that is a half-scale RGB the stage-0 MODULATE2X
        // restores to 1.0, and a fully opaque alpha.
        assert!((n[0] - 0.5).abs() < 0.01, "neutral rgb was {}", n[0]);
        assert!(n[3] >= 1.0, "neutral alpha was {}", n[3]);
    }

    // West Ronfaure, whose weat/ tree carries the sun/moon glow domes the celestial billboards
    // link (`suns` = "sunsphere", `moon` = "moonsphere").
    const F_RO_ZONE_DAT: u32 = 201;
    // The decoded extents of those domes, in mesh-local units before the generator's authored
    // scale. Pinned because kuluu-fjd3 suspected the opposite — that these decode ~100x too
    // large through a wrong vertex stride — and the file itself settles it: every one of these
    // equals the MMB's own header AABB, so the layout is right and the size is authored.
    const CELESTIAL_MESH_EXTENTS: [(&str, [f32; 3]); 3] = [
        ("suns", [11.354_175, 49.949_73, 49.519_125]),
        ("suns", [16.354_174, 43.656_073, 43.279_718]),
        ("moon", [0.83078, 16.378_85, 16.378_85]),
    ];
    const CELESTIAL_EXTENT_TOLERANCE: f32 = 1e-3;

    fn celestial_mmbs() -> Option<Vec<(String, Vec<u8>)>> {
        let root = crate::archive::open_test_install()?;
        let loc = root.resolve(F_RO_ZONE_DAT).ok()?;
        let bytes = std::fs::read(loc.path_under(&root)).ok()?;
        let mut out = Vec::new();
        for c in crate::chunk::walk(&bytes).flatten() {
            if crate::kind::ChunkKind::from_u8(c.kind) != Some(crate::kind::ChunkKind::Mmb) {
                continue;
            }
            let name = String::from_utf8_lossy(&c.name).trim_end().to_string();
            if name != "suns" && name != "moon" {
                continue;
            }
            out.push((name, decrypt(c.data).ok()?));
        }
        Some(out)
    }

    fn decoded_extent(decrypted: &[u8]) -> Option<([f32; 3], [f32; 3])> {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        let mut any = false;
        for v in parse_models(decrypted)
            .iter()
            .flat_map(|m| m.vertices.iter())
        {
            any = true;
            for a in 0..3 {
                lo[a] = lo[a].min(v.pos[a]);
                hi[a] = hi[a].max(v.pos[a]);
            }
        }
        any.then_some((lo, hi))
    }

    #[test]
    fn real_dat_celestial_mmb_extent_matches_header_bounds() {
        let Some(mmbs) = celestial_mmbs() else {
            return;
        };
        assert_eq!(mmbs.len(), 4, "f_ro ships two suns and two moon domes");
        for (name, dec) in &mmbs {
            let header = MmbHeader::parse(dec).unwrap();
            let (lo, hi) = decoded_extent(dec).expect("celestial MMB has vertices");
            let (hlo, hhi) = header.local_bounds().expect("celestial MMB has an AABB");
            for a in 0..3 {
                assert!(
                    (lo[a] - hlo[a]).abs() < CELESTIAL_EXTENT_TOLERANCE
                        && (hi[a] - hhi[a]).abs() < CELESTIAL_EXTENT_TOLERANCE,
                    "{name} axis {a}: decoded [{}, {}] vs header [{}, {}]",
                    lo[a],
                    hi[a],
                    hlo[a],
                    hhi[a],
                );
            }
            let extent = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
            assert!(
                CELESTIAL_MESH_EXTENTS.iter().any(|(n, e)| n == name
                    && (0..3).all(|a| (e[a] - extent[a]).abs() < CELESTIAL_EXTENT_TOLERANCE)),
                "{name} decoded an unpinned extent {extent:?}",
            );
        }
    }

    #[test]
    fn real_dat_celestial_mmb_uses_the_plain_vertex_stride() {
        let Some(mmbs) = celestial_mmbs() else {
            return;
        };
        for (name, dec) in &mmbs {
            assert_ne!(
                dec[4], CONFIG_VERTEX_BLEND,
                "{name} carries no vertex-blend vec3, so its records are the plain stride",
            );
            assert_eq!(vertex_stride(dec[4]), VERTEX_STRIDE_PLAIN);
        }
    }

    #[test]
    fn vertex_stride_is_the_vertex_blend_config_bit() {
        assert_eq!(vertex_stride(0), VERTEX_STRIDE_PLAIN);
        assert_eq!(vertex_stride(1), VERTEX_STRIDE_PLAIN);
        assert_eq!(
            vertex_stride(CONFIG_VERTEX_BLEND),
            VERTEX_STRIDE_VERTEX_BLEND
        );
    }

    /// An authored D3DCOLOR lands in the file as B,G,R,A, and every consumer of `MmbVertex::rgba`
    /// indexes it as (r,g,b,a) -- `vertex_color_to_linear`, and through it kuluu-render's
    /// zone/cloud meshes. The fixture is deliberately asymmetric in every channel so a swapped
    /// pair cannot pass.
    const AUTHORED_ARGB: u32 = 0x6040_80C0;
    const EXPECTED_RGBA: [u8; 4] = [0x40, 0x80, 0xC0, 0x60];

    fn plain_vertex(pos: [f32; 3], argb: u32, uv: [f32; 2]) -> Vec<u8> {
        let mut v = Vec::with_capacity(VERTEX_STRIDE_PLAIN);
        for c in pos {
            v.extend_from_slice(&c.to_le_bytes());
        }
        for c in [0.0f32, 1.0, 0.0] {
            v.extend_from_slice(&c.to_le_bytes());
        }
        v.extend_from_slice(&argb.to_le_bytes());
        for c in uv {
            v.extend_from_slice(&c.to_le_bytes());
        }
        assert_eq!(v.len(), VERTEX_STRIDE_PLAIN);
        v
    }

    #[test]
    fn sub_record_vertex_colour_unpacks_the_d3dcolor_word_as_rgba() {
        let body = plain_vertex([1.0, 2.0, 3.0], AUTHORED_ARGB, [0.25, 0.75]);
        let rec = MmbSubRecord {
            offset: 0,
            tag: b"mmb\0\0\0\0\0",
            variant_name: b"tam3    ",
            count: 1,
            blending: 0,
            body: &body,
        };

        let v = rec.parse_vertices().expect("one plain-stride vertex");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].pos, [1.0, 2.0, 3.0]);
        assert_eq!(v[0].uv, [0.25, 0.75]);
        assert_eq!(v[0].rgba, EXPECTED_RGBA);
    }

    /// SMMB with one piece holding one model of three plain-stride vertices and a 3-index strip.
    fn smmb_one_triangle(argb: u32) -> Vec<u8> {
        const HEAD: usize = 16;
        const PIECE_OFF: usize = 64;
        const NUM_VERTS: u16 = 3;
        let mut b = vec![0u8; PIECE_OFF];
        b[0..4].copy_from_slice(b"SMMB");
        b[MESH_TYPE_OFFSET] = MESH_TYPE_STATIC_STRIP;
        b[HEAD + 16..HEAD + 20].copy_from_slice(&1u32.to_le_bytes());
        b[HEAD + 44..HEAD + 48].copy_from_slice(&(PIECE_OFF as u32).to_le_bytes());

        b.extend_from_slice(&1u32.to_le_bytes());
        b.extend_from_slice(&[0u8; 28]);

        b.extend_from_slice(&[0u8; 8]);
        b.extend_from_slice(b"stone   ");
        b.extend_from_slice(&NUM_VERTS.to_le_bytes());
        b.extend_from_slice(&0u16.to_le_bytes());
        for i in 0..NUM_VERTS {
            b.extend(plain_vertex([i as f32, 0.0, 0.0], argb, [0.0, 0.0]));
        }
        b.extend_from_slice(&NUM_VERTS.to_le_bytes());
        b.extend_from_slice(&[0u8; 2]);
        for i in 0..NUM_VERTS {
            b.extend_from_slice(&i.to_le_bytes());
        }
        b.extend_from_slice(&[0u8; 2]);
        b
    }

    #[test]
    fn model_vertex_colour_unpacks_the_d3dcolor_word_as_rgba() {
        let models = parse_models(&smmb_one_triangle(AUTHORED_ARGB));
        assert_eq!(models.len(), 1);
        assert_eq!(models[0].vertices.len(), 3);
        for v in &models[0].vertices {
            assert_eq!(v.rgba, EXPECTED_RGBA);
        }
    }

    // Cross-parser oracle: d3m.rs already unpacks the identical 36-byte
    // pos/normal/D3DCOLOR/uv record, so the two decoders must agree channel for channel on the
    // same four file bytes.
    #[test]
    fn mmb_and_d3m_agree_on_the_same_d3dcolor_bytes() {
        const D3M_VERTS_PER_TRI: usize = 3;
        let vertex = plain_vertex([0.0, 0.0, 0.0], AUTHORED_ARGB, [0.0, 0.0]);
        let mut d3m_body = vec![0u8; crate::d3m::D3M_VERTEX_OFFSET];
        d3m_body[0..4].copy_from_slice(&crate::d3m::D3M_MAGIC.to_le_bytes());
        d3m_body[0x04] = 1;
        d3m_body[0x06..0x08].copy_from_slice(&1u16.to_le_bytes());
        for _ in 0..D3M_VERTS_PER_TRI {
            d3m_body.extend_from_slice(&vertex);
        }
        let d3m = crate::d3m::D3m::parse(*b"d3m0", &d3m_body).unwrap();

        let rec = MmbSubRecord {
            offset: 0,
            tag: b"mmb\0\0\0\0\0",
            variant_name: b"tam3    ",
            count: 1,
            blending: 0,
            body: &vertex,
        };
        let mmb = rec.parse_vertices().unwrap();

        for ch in 0..4 {
            assert_eq!(
                mmb[0].rgba[ch] as f32 / crate::d3m::VERTEX_COLOR_DIVISOR,
                d3m.vertices[0].color[ch],
                "channel {ch}",
            );
        }
    }

    #[test]
    fn vertex_colour_alpha_carries_one_of_the_two_modulate4x_doublings() {
        assert_eq!(VERTEX_ALPHA_DIVISOR * 2.0, VERTEX_COLOR_DIVISOR);
        let full = vertex_color_to_linear([255, 255, 255, 255]);
        assert_eq!(full[0], 1.0);
        assert_eq!(full[3], 2.0);
    }
    const LEGACY_MMB_VERSION: u8 = 4;
    const LEGACY_FIXTURE_VERTICES: u16 = 8;
    const STATIC_BUMP_TYPE: u8 = 3;
    const JOINED_STRIP: [u16; 10] = [0, 1, 2, 3, 3, 4, 4, 5, 6, 7];
    const JOINED_TRIANGLES: [u16; 12] = [0, 1, 2, 2, 1, 3, 4, 5, 6, 6, 5, 7];
    const JOINED_ODD_TRIANGLES: [u16; 6] = [2, 1, 3, 6, 5, 7];

    fn legacy_mmb(mesh_type: u8, indices: &[u16]) -> Vec<u8> {
        const PIECE_OFFSET: usize = 64;
        const PIECE_COUNT_OFFSET: usize = 32;
        const PIECE_POINTER_OFFSET: usize = 60;
        const PIECE_HEADER_PADDING: usize = 28;
        let mut bytes = vec![0; PIECE_OFFSET];
        bytes[..3].copy_from_slice(b"MMB");
        bytes[3] = LEGACY_MMB_VERSION;
        bytes[MESH_TYPE_OFFSET] = mesh_type;
        bytes[PIECE_COUNT_OFFSET..PIECE_COUNT_OFFSET + 4].copy_from_slice(&1u32.to_le_bytes());
        bytes[PIECE_POINTER_OFFSET..PIECE_POINTER_OFFSET + 4]
            .copy_from_slice(&(PIECE_OFFSET as u32).to_le_bytes());
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&[0; PIECE_HEADER_PADDING]);
        bytes.extend_from_slice(b"cloud   canopy  ");
        bytes.extend_from_slice(&LEGACY_FIXTURE_VERTICES.to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        for index in 0..LEGACY_FIXTURE_VERTICES {
            let position = [f32::from(index / 2), 0.0, f32::from(index % 2)];
            let vertex = plain_vertex(position, AUTHORED_ARGB, [0.0, 0.0]);
            if mesh_type == CONFIG_VERTEX_BLEND {
                const POSITION_BYTES: usize = 12;
                bytes.extend_from_slice(&vertex[..POSITION_BYTES]);
                bytes.extend_from_slice(&[0; POSITION_BYTES]);
                bytes.extend_from_slice(&vertex[POSITION_BYTES..]);
            } else {
                bytes.extend(vertex);
            }
        }
        bytes.extend_from_slice(&(indices.len() as u16).to_le_bytes());
        bytes.extend_from_slice(&0u16.to_le_bytes());
        for index in indices {
            bytes.extend_from_slice(&index.to_le_bytes());
        }
        if !indices.len().is_multiple_of(2) {
            bytes.extend_from_slice(&0u16.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn legacy_mmb_static_canopy_preserves_strip_connectivity_and_winding() {
        let decoded = parse_models(&legacy_mmb(MESH_TYPE_STATIC_STRIP, &JOINED_STRIP));
        assert_eq!(decoded.len(), 1);
        assert_eq!(
            decoded[0].vertices.len(),
            usize::from(LEGACY_FIXTURE_VERTICES)
        );
        assert_eq!(decoded[0].indices, JOINED_TRIANGLES);
        assert_eq!(
            decoded[0].camera_indices.as_deref(),
            Some(&JOINED_ODD_TRIANGLES[..])
        );
        assert!(!decoded[0].vertex_blend_enabled);
        assert_eq!(decoded[0].vertices[0].rgba, EXPECTED_RGBA);
    }

    #[test]
    fn legacy_mmb_type_selects_list_topology_and_animated_stride() {
        const LIST: [u16; 6] = [0, 1, 2, 3, 4, 5];
        for mesh_type in [CONFIG_VERTEX_BLEND, STATIC_BUMP_TYPE] {
            let decoded = parse_models(&legacy_mmb(mesh_type, &LIST));
            assert_eq!(decoded.len(), 1);
            assert_eq!(decoded[0].indices, LIST);
            assert_eq!(decoded[0].camera_indices, None);
            assert_eq!(
                decoded[0].vertices.len(),
                usize::from(LEGACY_FIXTURE_VERTICES)
            );
            assert_eq!(decoded[0].vertices[7].pos, [3.0, 0.0, 1.0]);
            assert_eq!(decoded[0].vertices[7].normal, [0.0, 1.0, 0.0]);
            assert_eq!(decoded[0].vertices[7].rgba, EXPECTED_RGBA);
            assert_eq!(
                decoded[0].vertex_blend_enabled,
                mesh_type == CONFIG_VERTEX_BLEND
            );
        }
    }

    #[test]
    fn real_dat_ferry_sunny_canopy_has_complete_static_strips() {
        const FERRY_FILE: u32 = 328;
        const SUNNY_CANOPY_CHUNK: usize = 410;
        const EXPECTED_TRIANGLES: [usize; 2] = [116, 552];
        const EXPECTED_VERTEX_COUNTS: [usize; 2] = [117, 493];
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let location = root.resolve(FERRY_FILE).unwrap();
        let bytes = std::fs::read(location.path_under(&root)).unwrap();
        let chunk = crate::chunk::walk(&bytes)
            .nth(SUNNY_CANOPY_CHUNK)
            .unwrap()
            .unwrap();
        assert_eq!(chunk.name, *b"suny");
        assert_eq!(chunk.kind, crate::kind::ChunkKind::Mmb as u8);
        let bytes = decrypt(chunk.data).unwrap();
        assert_eq!(&bytes[..3], b"MMB");
        assert_eq!(bytes[MESH_TYPE_OFFSET], MESH_TYPE_STATIC_STRIP);
        let models = parse_models(&bytes);
        assert_eq!(models.len(), EXPECTED_TRIANGLES.len());
        for (index, model) in models.iter().enumerate() {
            assert_eq!(model.indices.len(), EXPECTED_TRIANGLES[index] * 3);
            assert_eq!(model.vertices.len(), EXPECTED_VERTEX_COUNTS[index]);
            let used: std::collections::BTreeSet<_> = model.indices.iter().copied().collect();
            assert_eq!(used.len(), model.vertices.len());
            assert!(model
                .indices
                .as_chunks::<3>()
                .0
                .iter()
                .all(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]));
        }
        assert_eq!(&models[0].indices[..6], &[0, 1, 2, 2, 1, 3]);
    }

    #[test]
    fn real_dat_padded_block_swapped_sun_dome_decodes() {
        const BIBIKI_BAY_FILE: u32 = 104;
        const DECLARED_LEN: usize = 4004;
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let location = root.resolve(BIBIKI_BAY_FILE).unwrap();
        let bytes = std::fs::read(location.path_under(&root)).unwrap();
        let chunk = crate::chunk::walk(&bytes)
            .filter_map(|c| c.ok())
            .find(|c| c.kind == crate::kind::ChunkKind::Mmb as u8 && c.name == *b"suns")
            .unwrap();
        assert_eq!(chunk.data[6..8], [BLOCK_SWAP_MARKER, BLOCK_SWAP_MARKER]);
        let declared = u32::from_le_bytes([chunk.data[0], chunk.data[1], chunk.data[2], 0]);
        assert_eq!(declared as usize, DECLARED_LEN);
        assert!(chunk.data.len() > DECLARED_LEN);
        let bytes = decrypt(chunk.data).unwrap();
        assert_eq!(&bytes[16..25], b"sunsphere");
        assert!(!parse_models(&bytes).is_empty());
    }

    #[test]
    fn real_dat_docked_ferry_reaches_its_authored_triangle_count() {
        const DOCK_FILE: u32 = 31008;
        const FERRY_CHUNK: usize = 16;
        const PIECE_POINTER_OFFSET: usize = 60;
        const PIECE_TRIANGLE_COUNT_OFFSET: usize = 28;
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        let location = root.resolve(DOCK_FILE).unwrap();
        let bytes = std::fs::read(location.path_under(&root)).unwrap();
        let chunk = crate::chunk::walk(&bytes)
            .nth(FERRY_CHUNK)
            .unwrap()
            .unwrap();
        assert_eq!(chunk.name, *b"fune");
        let bytes = decrypt(chunk.data).unwrap();
        assert_eq!(&bytes[..3], b"MMB");
        assert_eq!(bytes[MESH_TYPE_OFFSET], MESH_TYPE_STATIC_STRIP);
        let piece = u32::from_le_bytes(
            bytes[PIECE_POINTER_OFFSET..PIECE_POINTER_OFFSET + 4]
                .try_into()
                .unwrap(),
        ) as usize;
        let count_offset = piece + PIECE_TRIANGLE_COUNT_OFFSET;
        let authored =
            u32::from_le_bytes(bytes[count_offset..count_offset + 4].try_into().unwrap()) as usize;
        let models = parse_models(&bytes);
        assert!(authored > 0);
        assert_eq!(
            models.iter().map(|m| m.indices.len() / 3).sum::<usize>(),
            authored
        );
        assert!(models
            .iter()
            .flat_map(|m| m.indices.as_chunks::<3>().0.iter())
            .all(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]));
    }
}
