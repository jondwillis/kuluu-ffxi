//! The order in which the reference world pass draws a zone's placements, and the flat
//! see-through placements that order paints over.
//!
//! Blended mesh sections write no depth. Without a visibility list, the reference walks the
//! quadtree (children 0 to 3, then each leaf's list) and draws each placement as it meets it,
//! except those carrying [`MmbPlacement::drawn_last`], which follow all the others. So a
//! see-through sheet lying on a floor that is drawn after it does not show
//! (`FFXiMain.dll` 30261102_0 VA 0x1017AA00, 0x1017DE80 and 0x1017D9B1).

use std::collections::HashMap;

use crate::le_read::read_u32_le_zero_fill;
use crate::mzb::{MmbPlacement, MzbHeader};

const NODE_LIST: usize = 0x60;
const NODE_COUNT: usize = 0x64;
const NODE_CHILDREN: usize = 0x68;
const NODE_CHILD_COUNT: usize = 4;
/// Deeper than any authored tree; stops a node that names one of its ancestors.
const MAX_DEPTH: usize = 16;

/// Widest vertical extent of a placement that counts as a flat sheet.
pub const DECAL_MAX_THICKNESS: f32 = 0.02;
/// Farthest a surface may lie under a sheet and still cover it from every view. A larger gap
/// makes what the sheet is painted over depend on the camera.
pub const DECAL_BASE_GAP: f32 = 0.05;
const DECAL_PLANE_SLACK: f32 = 0.001;
const BARYCENTRIC_SLACK: f32 = 1e-4;

/// Position of each placement in the quadtree walk, `None` for one no leaf names. Empty when
/// the file has no quadtree.
pub fn quadtree_draw_ranks(body: &[u8], header: &MzbHeader) -> Vec<Option<u32>> {
    let Some(root) = header.quadtree_offset().filter(|&o| o != 0) else {
        return Vec::new();
    };
    let mut ranks = vec![None; header.node_count as usize];
    let mut next = 0;
    walk(body, root as usize, 0, &mut next, &mut ranks);
    ranks
}

fn walk(body: &[u8], node: usize, depth: usize, next: &mut u32, ranks: &mut [Option<u32>]) {
    if depth > MAX_DEPTH || node.saturating_add(NODE_CHILDREN + 4 * NODE_CHILD_COUNT) > body.len() {
        return;
    }
    let list = read_u32_le_zero_fill(body, node + NODE_LIST) as usize;
    if list != 0 {
        let count = read_u32_le_zero_fill(body, node + NODE_COUNT) as usize;
        let Some(entries) = count
            .checked_mul(4)
            .and_then(|len| body.get(list..list.checked_add(len)?))
        else {
            return;
        };
        for &entry in entries.as_chunks::<4>().0 {
            if let Some(rank) = ranks.get_mut(u32::from_le_bytes(entry) as usize) {
                if rank.is_none() {
                    *rank = Some(*next);
                    *next += 1;
                }
            }
        }
        return;
    }
    for child in 0..NODE_CHILD_COUNT {
        let at = read_u32_le_zero_fill(body, node + NODE_CHILDREN + 4 * child) as usize;
        if at != 0 {
            walk(body, at, depth + 1, next, ranks);
        }
    }
}

/// Axis-aligned box in MZB space, where y grows downward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacementBounds {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

impl PlacementBounds {
    fn may_lie_under(&self, sheet: &Self) -> bool {
        self.min[0] <= sheet.max[0]
            && self.max[0] >= sheet.min[0]
            && self.min[2] <= sheet.max[2]
            && self.max[2] >= sheet.min[2]
            && self.min[1] <= sheet.max[1] + DECAL_BASE_GAP
            && self.max[1] >= sheet.min[1] - DECAL_PLANE_SLACK
    }
}

pub type Triangle = [[f32; 3]; 3];

/// One placement's triangles in MZB space, split by whether they write depth.
#[derive(Debug, Clone, Default)]
pub struct PlacementTriangles {
    pub opaque: Vec<Triangle>,
    pub blended: Vec<Triangle>,
}

/// The flat, wholly blended placements that opaque geometry drawn after them covers entirely.
/// `drawn` and `bounds` run parallel to `placements`; `triangles` is asked at most once per
/// placement, and only for flat sheets and what may lie under them.
pub fn overdrawn_decals(
    placements: &[MmbPlacement],
    ranks: &[Option<u32>],
    drawn: &[bool],
    bounds: &[Option<PlacementBounds>],
    mut triangles: impl FnMut(usize) -> PlacementTriangles,
) -> Vec<usize> {
    // `_`/`@` groups belong to a pass of their own, so a keyed block takes no part.
    let order = |i: usize| -> Option<(bool, u32)> {
        let p = &placements[i];
        (drawn.get(i) == Some(&true) && p.block_id == 0)
            .then(|| ranks.get(i).copied().flatten())
            .flatten()
            .map(|rank| (p.drawn_last(), rank))
    };
    let mut cache: HashMap<usize, PlacementTriangles> = HashMap::new();
    let mut hidden = Vec::new();
    for (i, p) in placements.iter().enumerate() {
        let (Some(at), Some(Some(sheet))) = (order(i), bounds.get(i)) else {
            continue;
        };
        if p.drawn_last() || sheet.max[1] - sheet.min[1] > DECAL_MAX_THICKNESS {
            continue;
        }
        let own = cache.entry(i).or_insert_with(|| triangles(i));
        if !own.opaque.is_empty() || own.blended.is_empty() {
            continue;
        }
        let mut uncovered: Vec<[f32; 3]> = own.blended.iter().map(centroid).collect();
        for (j, base) in bounds.iter().enumerate() {
            let later = order(j).is_some_and(|other| other > at);
            if !later || !base.is_some_and(|b| b.may_lie_under(sheet)) {
                continue;
            }
            let under = cache.entry(j).or_insert_with(|| triangles(j));
            uncovered.retain(|&point| !under.opaque.iter().any(|t| lies_under(t, point)));
            if uncovered.is_empty() {
                hidden.push(i);
                break;
            }
        }
    }
    hidden
}

fn centroid(t: &Triangle) -> [f32; 3] {
    std::array::from_fn(|axis| (t[0][axis] + t[1][axis] + t[2][axis]) / 3.0)
}

fn lies_under([a, b, c]: &Triangle, point: [f32; 3]) -> bool {
    let den = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
    if den.abs() <= f32::EPSILON {
        return false;
    }
    let u = ((b[2] - c[2]) * (point[0] - c[0]) + (c[0] - b[0]) * (point[2] - c[2])) / den;
    let v = ((c[2] - a[2]) * (point[0] - c[0]) + (a[0] - c[0]) * (point[2] - c[2])) / den;
    let w = 1.0 - u - v;
    if u.min(v).min(w) < -BARYCENTRIC_SLACK {
        return false;
    }
    let gap = u * a[1] + v * b[1] + w * c[1] - point[1];
    (-DECAL_PLANE_SLACK..=DECAL_BASE_GAP).contains(&gap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn placement(special_effects: u8) -> MmbPlacement {
        MmbPlacement {
            id: [0; 16],
            trans: [0.0; 3],
            rot: [0.0; 3],
            scale: [1.0; 3],
            block_id: 0,
            lod_near: 0.0,
            lod_mid: 0.0,
            lod_far: 0.0,
            special_effects,
            area_resource_id: 0,
            sub_area_link: 0,
            light_references: [0; crate::mzb::LIGHT_REFERENCE_COUNT],
        }
    }

    fn square(y: f32, half: f32) -> Vec<Triangle> {
        let corner = |x: f32, z: f32| [x * half, y, z * half];
        vec![
            [corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0)],
            [corner(-1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)],
        ]
    }

    fn flat(y: f32, half: f32) -> Option<PlacementBounds> {
        Some(PlacementBounds {
            min: [-half, y, -half],
            max: [half, y, half],
        })
    }

    fn hidden(sheet: u8, ranks: [u32; 2], floor_y: f32) -> Vec<usize> {
        overdrawn_decals(
            &[placement(sheet), placement(0)],
            &ranks.map(Some),
            &[true; 2],
            &[flat(-0.05, 1.0), flat(floor_y, 4.0)],
            |i| match i {
                0 => PlacementTriangles {
                    blended: square(-0.05, 1.0),
                    ..Default::default()
                },
                _ => PlacementTriangles {
                    opaque: square(floor_y, 4.0),
                    ..Default::default()
                },
            },
        )
    }

    #[test]
    fn a_sheet_drawn_before_its_floor_is_painted_over() {
        assert_eq!(hidden(0, [0, 1], -0.04), [0]);
        assert!(hidden(0, [1, 0], -0.04).is_empty());
        assert!(hidden(0x04, [0, 1], -0.04).is_empty());
        assert!(hidden(0, [0, 1], 0.5).is_empty());
    }

    /// The two Bastok Mines houses (sub-areas 265 and 266) hold the same rugs: those of 265
    /// are drawn last, those of 266 are not.
    #[test]
    fn retail_mines_houses_differ_in_the_rugs_drawn_last() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        for (file, last) in [(365, true), (366, false)] {
            let bytes = std::fs::read(root.resolve(file).unwrap().path_under(&root)).unwrap();
            let chunk = crate::walk(&bytes)
                .filter_map(Result::ok)
                .find(|c| c.kind == crate::ChunkKind::Mzb as u8)
                .unwrap();
            let body = crate::mzb::decrypt(chunk.data).unwrap();
            let header = MzbHeader::parse(&body).unwrap();
            let placements = crate::mzb::parse_mmb_placements(&body, &header).unwrap();
            let ranks = quadtree_draw_ranks(&body, &header);
            let named = |name: &str| {
                placements
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.id_str().trim_end() == name)
                    .map(|(i, p)| (p.drawn_last(), ranks[i].unwrap()))
                    .collect::<Vec<_>>()
            };
            let floor = named("min_floor")[0].1;
            let rugs = [named("min_carpet1"), named("min_carpet2")].concat();
            assert_eq!(rugs.len(), 3);
            assert!(rugs.iter().all(|&(drawn_last, _)| drawn_last == last));
            assert_eq!(rugs.iter().filter(|&&(_, at)| at < floor).count(), 2);
        }
    }
}
