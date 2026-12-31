use crate::mmb::D3DCOLOR_CHANNEL_MASK;
use crate::{DatError, Result};

// research/XIClient/src/XIClient/source/Resource/Derived/CMoD3m.cpp CMoD3m::Open — the low nibble of
// the header word is the layout marker; 5 and 6 are the vertex-array layouts, 7 is what Open
// stamps on a resource whose first vertices fail its sanity check, and below 5 is a different
// resource shape.
pub const D3M_MAGIC: u32 = 6;
const D3M_MARKER_MASK: u16 = 0xF;
const D3M_VERTEX_ARRAY_MARKERS: std::ops::RangeInclusive<u16> = 5..=6;

// FFXiMain.dll reference-november 0x1003FD70 (vertex array) and 0x1003FCF0 (names): a marker
// below 5 keeps its material names at payload +0x10 and its vertices at payload +0x50, whatever
// the material count. Marker 3 is the only such shipped marker whose chunks hold the declared
// triangles: 234 of them, in zone, furnishing and ship DATs. The rest of the header matches the
// vertex-array layouts.
const D3M_FIXED_LAYOUT_MARKER: u16 = 3;
const D3M_FIXED_NAMES_OFFSET: usize = 0x10;
const D3M_FIXED_VERTEX_OFFSET: usize = 0x50;

pub const D3M_VERTEX_STRIDE: usize = 36;
const D3M_MATERIAL_LEN: usize = 16;
const D3M_MAT_COUNT_OFFSET: usize = 0x04;
const D3M_EXTRA_COUNT_OFFSET: usize = 0x05;
const D3M_TRI_COUNT_OFFSET: usize = 0x06;
const D3M_COUNT_TABLE_OFFSET: usize = 0x08;

/// Where the vertices of a mesh with one material and no untextured entry start: after the single
/// 16-byte name at `material_table_offset(1, 0)`. Most shipped effect meshes have this layout.
/// 990 of the 72254 in game 30261102_0 list more entries (docs/charts/effects-mesh-entry-textures.md),
/// so take the offset of a mesh from [`vertex_offset`].
pub const D3M_VERTEX_OFFSET: usize = 0x1E;

// research/XIClient/src/XIClient/source/Resource/Derived/CMoD3m.cpp CMoD3m::Open
// GetShortPointer — the per-entry triangle-count table is padded by rounding the ENTRY count
// down to a multiple of four and adding three, not by aligning the byte offset: n = 1..=3 all
// put the material table at byte 14, n = 4 at 16, n = 5..=7 at 22. A byte-aligned reader
// agrees for the shipped one-material meshes and reads two bytes into every vertex past that.
pub fn material_table_offset(mat_count: usize, extra_count: usize) -> usize {
    let n = mat_count + extra_count;
    let shorts = if n.is_multiple_of(4) {
        n
    } else {
        n - n % 4 + 3
    };
    D3M_COUNT_TABLE_OFFSET + 2 * shorts
}

pub fn vertex_offset(mat_count: usize, extra_count: usize) -> usize {
    material_table_offset(mat_count, extra_count) + D3M_MATERIAL_LEN * mat_count
}

// D3m vertex colour is normalised by 128 rather than 255, folding the D3m texture-stage-0
// MODULATE2X into the stored value. Distinct from `mmb::VERTEX_COLOR_DIVISOR`, which is the
// plain D3DCOLOR byte/255 because the zone shader models that MODULATE2X itself.
// research/XIClient/src/XIClient/source/Resource/Derived/CMoD3m.cpp ZeroOneTSS
// The reference doubles only meshes loaded during a zone load; see
// `D3m::keep_raw_vertex_colors` for the rest.
pub const VERTEX_COLOR_DIVISOR: f32 = 128.0;
/// The plain D3DCOLOR byte scale of a mesh the client never doubles (see
/// [`D3m::keep_raw_vertex_colors`]).
pub const RAW_VERTEX_COLOR_DIVISOR: f32 = 255.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct D3mVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],

    pub color: [f32; 4],
    pub uv: [f32; 2],
}

/// One draw of a mesh: the run of triangles that share a texture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct D3mEntry {
    /// The raw name of the material. `None` for the run of the untextured entries.
    pub texture_name: Option<[u8; 16]>,
    pub num_triangles: usize,
}

#[derive(Debug, Clone)]
pub struct D3m {
    pub name: [u8; 4],

    pub num_triangles: u16,

    /// The materials the chunk lists. Each names a texture, which may resolve to nothing. The
    /// reference picks the stage table from this count, not from the resolved texture
    /// (docs/missing-texture-stage-tables-implement-084c-w801-20261227.json).
    pub material_count: u8,
    /// The name of the first material; all zero when the chunk lists none.
    pub texture_name: [u8; 16],
    /// The runs of `vertices` in draw order: the materials as the chunk lists them, then one run
    /// for all untextured entries (docs/charts/effects-mesh-entry-textures.md). They add up to
    /// `num_triangles`. Empty only for a mesh that was not parsed from a chunk.
    pub entries: Vec<D3mEntry>,
    pub vertices: Vec<D3mVertex>,
}

/// The 16 raw bytes of the first material name of a D3m chunk body, the name a texture link
/// compares. All zero when the chunk lists no material. A marker below 5 keeps its name at
/// payload +0x10. `None` for an unknown marker or a short body.
pub fn raw_texture_name(body: &[u8]) -> Option<[u8; 16]> {
    if body.len() < D3M_COUNT_TABLE_OFFSET {
        return None;
    }
    let marker = u16::from_le_bytes([body[0], body[1]]) & D3M_MARKER_MASK;
    if marker < 5 {
        return body.get(0x10..0x20)?.try_into().ok();
    }
    if !D3M_VERTEX_ARRAY_MARKERS.contains(&marker) {
        return None;
    }
    let mat_count = body[D3M_MAT_COUNT_OFFSET] as usize;
    if mat_count == 0 {
        return Some([0; 16]);
    }
    let at = material_table_offset(mat_count, body[D3M_EXTRA_COUNT_OFFSET] as usize);
    body.get(at..at + D3M_MATERIAL_LEN)?.try_into().ok()
}

/// The raw names of the materials after the first, in list order: the other names that a texture
/// link compares. Empty for a chunk with fewer than two materials, an unknown marker or a short
/// body.
pub fn later_texture_names(body: &[u8]) -> Vec<[u8; 16]> {
    if raw_texture_name(body).is_none() {
        return Vec::new();
    }
    let mat_count = body[D3M_MAT_COUNT_OFFSET] as usize;
    let marker = u16::from_le_bytes([body[0], body[1]]) & D3M_MARKER_MASK;
    let names_at = if marker < 5 {
        D3M_FIXED_NAMES_OFFSET
    } else {
        material_table_offset(mat_count, body[D3M_EXTRA_COUNT_OFFSET] as usize)
    };
    (1..mat_count)
        .map_while(|index| material_name(body, names_at, index))
        .collect()
}

fn material_name(body: &[u8], names_at: usize, index: usize) -> Option<[u8; 16]> {
    let at = names_at + index * D3M_MATERIAL_LEN;
    body.get(at..at + D3M_MATERIAL_LEN)?.try_into().ok()
}

/// The [`D3m::entries`] of a chunk body whose header and names are in bounds.
///
/// The counts of the materials add up to the triangle total in every shipped mesh without an
/// untextured entry. In a mesh with one, the rest of the total equals its count. For any other
/// data, a run stops at the total, and the last run takes the triangles that no count covers.
fn entry_runs(
    body: &[u8],
    names_at: usize,
    mat_count: usize,
    extra_count: usize,
    num_triangles: usize,
) -> Vec<D3mEntry> {
    let mut rest = num_triangles;
    let mut entries = Vec::with_capacity(mat_count + 1);
    for index in 0..mat_count {
        let at = D3M_COUNT_TABLE_OFFSET + 2 * index;
        let (Some(name), Some(&[lo, hi])) =
            (material_name(body, names_at, index), body.get(at..at + 2))
        else {
            break;
        };
        let count = usize::from(u16::from_le_bytes([lo, hi])).min(rest);
        rest -= count;
        entries.push(D3mEntry {
            texture_name: Some(name),
            num_triangles: count,
        });
    }
    match entries.last_mut() {
        Some(last) if extra_count == 0 => last.num_triangles += rest,
        _ => entries.push(D3mEntry {
            texture_name: None,
            num_triangles: rest,
        }),
    }
    entries
}

impl D3m {
    pub fn parse(name: [u8; 4], body: &[u8]) -> Result<Self> {
        if body.len() < D3M_COUNT_TABLE_OFFSET {
            return Err(DatError::TruncatedChunk {
                offset: 0,
                needed: D3M_COUNT_TABLE_OFFSET,
                available: body.len(),
            });
        }
        let marker = u16::from_le_bytes([body[0], body[1]]) & D3M_MARKER_MASK;
        let fixed_layout = marker == D3M_FIXED_LAYOUT_MARKER;
        if !fixed_layout && !D3M_VERTEX_ARRAY_MARKERS.contains(&marker) {
            return Err(DatError::TruncatedChunk {
                offset: 0,
                needed: D3M_MAGIC as usize,
                available: marker as usize,
            });
        }
        let mat_count = body[D3M_MAT_COUNT_OFFSET] as usize;
        let extra_count = body[D3M_EXTRA_COUNT_OFFSET] as usize;
        let num_triangles =
            u16::from_le_bytes([body[D3M_TRI_COUNT_OFFSET], body[D3M_TRI_COUNT_OFFSET + 1]]);
        let (materials_at, vertices_at) = if fixed_layout {
            (D3M_FIXED_NAMES_OFFSET, D3M_FIXED_VERTEX_OFFSET)
        } else {
            (
                material_table_offset(mat_count, extra_count),
                vertex_offset(mat_count, extra_count),
            )
        };
        if body.len() < vertices_at {
            return Err(DatError::TruncatedChunk {
                offset: materials_at,
                needed: vertices_at,
                available: body.len(),
            });
        }
        let mut texture_name = [0u8; 16];
        if mat_count > 0 {
            texture_name.copy_from_slice(&body[materials_at..materials_at + D3M_MATERIAL_LEN]);
        }

        let vertex_count = num_triangles as usize * 3;
        let needed = vertices_at + vertex_count * D3M_VERTEX_STRIDE;
        if body.len() < needed {
            return Err(DatError::TruncatedChunk {
                offset: vertices_at,
                needed,
                available: body.len(),
            });
        }

        let mut vertices = Vec::with_capacity(vertex_count);
        for i in 0..vertex_count {
            let off = vertices_at + i * D3M_VERTEX_STRIDE;
            let pos = [
                f32_le(body, off),
                f32_le(body, off + 4),
                f32_le(body, off + 8),
            ];
            let normal = [
                f32_le(body, off + 12),
                f32_le(body, off + 16),
                f32_le(body, off + 20),
            ];

            let raw = u32::from_le_bytes([
                body[off + 24],
                body[off + 25],
                body[off + 26],
                body[off + 27],
            ]);
            let color = [
                ((raw >> 16) & D3DCOLOR_CHANNEL_MASK) as f32 / VERTEX_COLOR_DIVISOR,
                ((raw >> 8) & D3DCOLOR_CHANNEL_MASK) as f32 / VERTEX_COLOR_DIVISOR,
                (raw & D3DCOLOR_CHANNEL_MASK) as f32 / VERTEX_COLOR_DIVISOR,
                ((raw >> 24) & D3DCOLOR_CHANNEL_MASK) as f32 / VERTEX_COLOR_DIVISOR,
            ];
            let uv = [f32_le(body, off + 28), f32_le(body, off + 32)];
            vertices.push(D3mVertex {
                pos,
                normal,
                color,
                uv,
            });
        }

        Ok(Self {
            name,
            num_triangles,
            material_count: body[D3M_MAT_COUNT_OFFSET],
            texture_name,
            entries: entry_runs(
                body,
                materials_at,
                mat_count,
                extra_count,
                num_triangles as usize,
            ),
            vertices,
        })
    }

    /// Rescales the vertex colours from the doubled `/128` form to the raw D3DCOLOR `/255`
    /// form. Use it for a mesh whose resource the client loads outside a zone load.
    ///
    /// FFXiMain.dll (reference-november) doubles D3m vertex colour bytes in place, clamped
    /// at 0xFF, only while the zone loader's in-progress flag is set. A mesh loaded at any
    /// other time keeps its authored bytes. Read back from guest memory: the resident
    /// ROM/0/0.DAT `ei31` mesh holds `80808080`, not `ffffffff`.
    pub fn keep_raw_vertex_colors(&mut self) {
        let scale = VERTEX_COLOR_DIVISOR / RAW_VERTEX_COLOR_DIVISOR;
        for v in &mut self.vertices {
            for c in &mut v.color {
                *c *= scale;
            }
        }
    }

    pub fn texture_name_str(&self) -> String {
        self.texture_name
            .iter()
            .copied()
            .take_while(|&b| b != 0)
            .map(|b| b as char)
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    // research/xim ParticleMeshSection.kt read textureName — a mesh links its texture by the raw 16-byte
    // qualified name, resolved as (namespace, local) then local-only.
    pub fn texture_name_tokens(&self) -> (String, String) {
        crate::texture::split_qualified_name(&self.texture_name)
    }

    // The legacy texture key: the raw padded bytes at NAMESPACE_LEN..+4, correct only when they
    // happen to equal the backing Img chunk's 4-byte DatId. `pou` yields `pou ` and never
    // matches chunk `pou1`; `kumori` yields `kumo` and matches only by truncation.
    pub fn texture_dat_id(&self) -> [u8; 4] {
        let local = &self.texture_name[crate::texture::NAMESPACE_LEN..];
        let mut id = [0u8; 4];
        let n = id.len().min(local.len());
        id[..n].copy_from_slice(&local[..n]);
        id
    }
}

#[inline]
fn f32_le(b: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_body(num_triangles: u16, texture_name: &[u8; 16]) -> Vec<u8> {
        build_body_with_counts(num_triangles, 1, 0, texture_name)
    }

    fn build_body_with_counts(
        num_triangles: u16,
        mat_count: u8,
        extra_count: u8,
        texture_name: &[u8; 16],
    ) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(&D3M_MAGIC.to_le_bytes());
        body.push(mat_count);
        body.push(extra_count);
        body.extend_from_slice(&num_triangles.to_le_bytes());
        body.resize(
            material_table_offset(mat_count as usize, extra_count as usize),
            0,
        );
        for _ in 0..mat_count {
            body.extend_from_slice(texture_name);
        }
        assert_eq!(
            body.len(),
            vertex_offset(mat_count as usize, extra_count as usize)
        );
        body
    }

    fn append_vertex(body: &mut Vec<u8>, pos: [f32; 3], rgba_u8: [u8; 4], uv: [f32; 2]) {
        for c in pos {
            body.extend_from_slice(&c.to_le_bytes());
        }

        for c in [0.0f32, 1.0, 0.0] {
            body.extend_from_slice(&c.to_le_bytes());
        }

        body.push(rgba_u8[2]);
        body.push(rgba_u8[1]);
        body.push(rgba_u8[0]);
        body.push(rgba_u8[3]);
        for c in uv {
            body.extend_from_slice(&c.to_le_bytes());
        }
    }

    #[test]
    fn parses_single_triangle() {
        let mut body = build_body(1, b"flame_a\0\0\0\0\0\0\0\0\0");
        append_vertex(&mut body, [0.0, 0.0, 0.0], [128, 64, 32, 255], [0.0, 0.0]);
        append_vertex(&mut body, [1.0, 0.0, 0.0], [128, 64, 32, 255], [1.0, 0.0]);
        append_vertex(&mut body, [0.5, 1.0, 0.0], [128, 64, 32, 255], [0.5, 1.0]);

        let d = D3m::parse(*b"d3m0", &body).unwrap();
        assert_eq!(d.num_triangles, 1);
        assert_eq!(d.material_count, 1);
        assert_eq!(d.texture_name_str(), "flame_a");
        assert_eq!(d.vertices.len(), 3);

        let v0 = d.vertices[0];
        assert_eq!(v0.pos, [0.0, 0.0, 0.0]);
        assert!((v0.color[0] - 1.0).abs() < 1e-5);
        assert!((v0.color[1] - 0.5).abs() < 1e-5);
        assert!((v0.color[2] - 0.25).abs() < 1e-5);
        assert!((v0.color[3] - 255.0 / 128.0).abs() < 1e-5);
    }

    #[test]
    fn raw_vertex_colors_are_the_authored_byte_over_255() {
        let mut body = build_body(1, b"flame_a\0\0\0\0\0\0\0\0\0");
        for _ in 0..3 {
            append_vertex(&mut body, [0.0; 3], [0x80, 0x40, 0, 0x80], [0.0, 0.0]);
        }
        let mut d = D3m::parse(*b"d3m0", &body).unwrap();
        d.keep_raw_vertex_colors();
        let c = d.vertices[0].color;
        assert!((c[0] - 128.0 / 255.0).abs() < 1e-6);
        assert!((c[1] - 64.0 / 255.0).abs() < 1e-6);
        assert_eq!(c[2], 0.0);
        assert!((c[3] - 128.0 / 255.0).abs() < 1e-6);
    }

    #[test]
    fn rejects_wrong_magic() {
        let mut body = vec![0u8; D3M_VERTEX_OFFSET];
        body[0..4].copy_from_slice(&7u32.to_le_bytes());
        assert!(D3m::parse(*b"badm", &body).is_err());
    }

    #[test]
    fn rejects_truncated_vertex_array() {
        let body = build_body(5, &[0u8; 16]);
        assert!(D3m::parse(*b"trun", &body).is_err());
    }

    #[test]
    fn material_table_follows_the_entry_count_padding_rule() {
        assert_eq!(material_table_offset(0, 0), 8);
        assert_eq!(material_table_offset(1, 0), 14);
        assert_eq!(material_table_offset(0, 1), 14);
        assert_eq!(material_table_offset(1, 2), 14);
        assert_eq!(material_table_offset(1, 3), 16);
        assert_eq!(material_table_offset(2, 3), 22);
        assert_eq!(vertex_offset(1, 0), D3M_VERTEX_OFFSET);
        assert_eq!(vertex_offset(0, 1), 14);
        assert_eq!(vertex_offset(2, 3), 22 + 32);
    }

    /// ROM/0/0's `coll` and `hi14` ship matCount 0 / extraCount 1: no material, vertices at 14.
    #[test]
    fn material_less_mesh_reads_vertices_at_the_table_end() {
        let mut body = build_body_with_counts(1, 0, 1, &[0u8; 16]);
        append_vertex(&mut body, [1.0, 2.0, 3.0], [128, 128, 128, 255], [0.5, 0.5]);
        append_vertex(&mut body, [4.0, 5.0, 6.0], [128, 128, 128, 255], [0.5, 0.5]);
        append_vertex(&mut body, [7.0, 8.0, 9.0], [128, 128, 128, 255], [0.5, 0.5]);
        let d = D3m::parse(*b"coll", &body).unwrap();
        assert_eq!(d.texture_name_str(), "");
        assert_eq!(d.vertices[0].pos, [1.0, 2.0, 3.0]);
        assert_eq!(d.vertices[2].pos, [7.0, 8.0, 9.0]);
    }

    /// The triangle count and the texture name of each entry of a mesh with these `counts`, the
    /// materials first.
    fn runs(mats: u8, counts: &[u16], total: u16) -> Vec<(usize, String)> {
        let extra = counts.len() as u8 - mats;
        let mut body = build_body_with_counts(total, mats, extra, &[b' '; 16]);
        for (index, count) in counts.iter().enumerate() {
            let at = D3M_COUNT_TABLE_OFFSET + 2 * index;
            body[at..at + 2].copy_from_slice(&count.to_le_bytes());
        }
        let names_at = material_table_offset(mats as usize, extra as usize);
        for index in 0..mats {
            body[names_at + usize::from(index) * D3M_MATERIAL_LEN] = b'a' + index;
        }
        for _ in 0..total * 3 {
            append_vertex(&mut body, [0.0; 3], [128; 4], [0.0; 2]);
        }
        let d = D3m::parse(*b"runs", &body).unwrap();
        let sum: usize = d.entries.iter().map(|entry| entry.num_triangles).sum();
        assert_eq!(sum, usize::from(total));
        let later: Vec<_> = d
            .entries
            .iter()
            .skip(1)
            .filter_map(|e| e.texture_name)
            .collect();
        assert_eq!(later_texture_names(&body), later);
        let name = |name: [u8; 16]| String::from_utf8_lossy(&name).trim_end().to_string();
        d.entries
            .iter()
            .map(|e| {
                (
                    e.num_triangles,
                    e.texture_name.map(name).unwrap_or_default(),
                )
            })
            .collect()
    }

    #[test]
    fn each_entry_takes_its_own_run_of_triangles() {
        let entry = |count: usize, name: &str| (count, name.to_string());
        assert_eq!(runs(1, &[5], 5), [entry(5, "a")]);
        assert_eq!(runs(2, &[8, 16], 24), [entry(8, "a"), entry(16, "b")]);
        // The counts of file 4678's `c1  `.
        assert_eq!(
            runs(3, &[16, 16, 8], 40),
            [entry(16, "a"), entry(16, "b"), entry(8, "c")]
        );
        assert_eq!(runs(1, &[10, 2], 12), [entry(10, "a"), entry(2, "")]);
        assert_eq!(runs(0, &[4], 4), [entry(4, "")]);
        assert_eq!(runs(0, &[], 4), [entry(4, "")]);
    }

    #[test]
    fn entry_runs_add_up_when_the_counts_do_not() {
        let entry = |count: usize, name: &str| (count, name.to_string());
        assert_eq!(runs(2, &[8, 16], 10), [entry(8, "a"), entry(2, "b")]);
        assert_eq!(runs(2, &[2, 3], 10), [entry(2, "a"), entry(8, "b")]);
        // The reference sizes the untextured run by the rest of the total, not by its count.
        assert_eq!(runs(1, &[2, 3], 10), [entry(2, "a"), entry(8, "")]);
    }

    #[test]
    fn multi_entry_mesh_takes_its_texture_from_the_first_material() {
        for (mats, extra) in [(1u8, 3u8), (2, 3), (3, 2)] {
            let mut body = build_body_with_counts(1, mats, extra, b"kori\0\0\0\0\0\0\0\0\0\0\0\0");
            append_vertex(&mut body, [1.0, 0.0, 0.0], [128, 0, 0, 255], [0.0, 0.0]);
            append_vertex(&mut body, [0.0, 1.0, 0.0], [128, 0, 0, 255], [0.0, 0.0]);
            append_vertex(&mut body, [0.0, 0.0, 1.0], [128, 0, 0, 255], [0.0, 0.0]);
            let d = D3m::parse(*b"mult", &body).unwrap();
            assert_eq!(d.texture_name_str(), "kori", "mats={mats} extra={extra}");
            assert_eq!(
                d.vertices[1].pos,
                [0.0, 1.0, 0.0],
                "mats={mats} extra={extra}"
            );
        }
    }

    #[test]
    fn accepts_marker_5_and_rejects_the_rewritten_marker_7() {
        let mut body = build_body(0, &[0u8; 16]);
        body[0] = 5;
        assert!(D3m::parse(*b"mk5 ", &body).is_ok());
        body[0] = 7;
        assert!(D3m::parse(*b"mk7 ", &body).is_err());
    }

    /// The layout of Port Bastok's `effe/ligh/lita` and `lihe`: vertices at +0x50 and, with a
    /// material count, the name at +0x10.
    #[test]
    fn marker_3_reads_names_at_0x10_and_vertices_at_0x50() {
        for (mats, name) in [(0u8, ""), (1, "lt")] {
            let mut body = vec![0u8; 0x50];
            body[0] = 3;
            body[4] = mats;
            body[6] = 1;
            body[0x10..0x12].copy_from_slice(b"lt");
            for x in [1.0f32, 2.0, 3.0] {
                append_vertex(&mut body, [x, 0.0, 0.0], [128, 64, 0, 64], [0.0, 0.0]);
            }
            let d = D3m::parse(*b"lita", &body).unwrap();
            assert_eq!(d.texture_name_str(), name, "mats={mats}");
            assert_eq!(d.vertices.len(), 3);
            assert_eq!(d.vertices[2].pos, [3.0, 0.0, 0.0]);
            assert_eq!(d.vertices[0].color, [1.0, 0.5, 0.0, 0.5]);
        }
    }

    #[test]
    fn texture_name_trims_padding() {
        let mut body = build_body(0, b"abc\0\0\0\0\0\0\0\0\0\0\0\0\0");

        assert_eq!(body.len(), D3M_VERTEX_OFFSET);
        let d = D3m::parse(*b"name", &body).unwrap();
        assert_eq!(d.texture_name_str(), "abc");
        body.clear();
    }
}
