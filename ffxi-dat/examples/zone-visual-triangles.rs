//! Prints the drawn MMB triangles of one zone in zone coordinates, one
//! `x1 y1 z1 x2 y2 z2 x3 y3 z3` line each, for `scripts/emitter_sightlines.py`.
//! It is the visible counterpart of `collision-triangles`: foliage and props that
//! block the view but not the player are included. Blended (translucent) models
//! are left out. Read-only; game data stays in the install.
//!
//! Usage: `zone-visual-triangles ZONE_ID|file:FILE_ID [INSTALL_ROOT] [X Z RADIUS]`. A Mog House
//! interior has a model file and no zone id, so name it by its file (`file:389`).
//!
//! Each placement uses its high LOD mesh. The world matrix is scale, then
//! rotate X, Y, Z, then translate (the order `placement_bevy_transform` in
//! kuluu-render documents), without the Bevy axis flip.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::{mmb, mzb, ChunkKind, DatRoot};

fn collect_mmbs<'a>(node: &ChunkNode<'a>, out: &mut Vec<(String, &'a [u8])>) {
    for child in &node.children {
        let c = &child.chunk;
        if c.kind == ChunkKind::Mmb as u8 {
            if let Some(n) = mmb::decrypted_model_name(c.data) {
                let end = n.iter().position(|&b| b == 0).unwrap_or(n.len());
                let name = String::from_utf8_lossy(&n[..end]).trim_end().to_string();
                out.push((name, c.data));
            }
        }
        collect_mmbs(child, out);
    }
}

fn place(scale: [f32; 3], rot: [f32; 3], trans: [f32; 3], v: [f32; 3]) -> [f32; 3] {
    let [x, y, z] = [v[0] * scale[0], v[1] * scale[1], v[2] * scale[2]];
    let (s, c) = rot[0].sin_cos();
    let (y, z) = (c * y - s * z, s * y + c * z);
    let (s, c) = rot[1].sin_cos();
    let (x, z) = (c * x + s * z, -s * x + c * z);
    let (s, c) = rot[2].sin_cos();
    let (x, y) = (c * x - s * y, s * x + c * y);
    [x + trans[0], y + trans[1], z + trans[2]]
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let model = args
        .first()
        .expect("usage: zone-visual-triangles ZONE_ID|file:FILE_ID [INSTALL_ROOT] [X Z RADIUS]");
    let file_id: u32 = match model.strip_prefix("file:") {
        Some(id) => id.parse().expect("FILE_ID is a number"),
        None => {
            ffxi_dat::zone_dat::zone_id_to_mzb_file_id(model.parse().expect("ZONE_ID is a number"))
                .expect("unknown zone")
        }
    };
    let root_path = match args.get(1) {
        Some(p) => p.into(),
        None => ffxi_dat::install::resolve().expect("no FFXI install").path,
    };
    let around: Option<[f32; 3]> = (args.len() >= 5).then(|| {
        let f = |i: usize| args[i].parse::<f32>().expect("X Z RADIUS are numbers");
        [f(2), f(3), f(4)]
    });
    let root = DatRoot::open(&root_path).expect("open install");
    let loc = root.resolve(file_id).expect("zone DAT not in install");
    let bytes = std::fs::read(loc.path_under(&root)).expect("read zone DAT");
    let mut mmbs = Vec::new();
    collect_mmbs(&walk_tree(&bytes), &mut mmbs);
    let chunk = ffxi_dat::walk(&bytes)
        .filter_map(Result::ok)
        .find(|c| c.kind == ChunkKind::Mzb as u8)
        .expect("zone has no MZB chunk");
    let body = mzb::decrypt(chunk.data).expect("decrypt MZB");
    let header = mzb::MzbHeader::parse(&body).expect("MZB header");
    let placements = mzb::parse_mmb_placements(&body, &header).expect("placements");
    let drawn = mzb::drawn_placements(&placements, None);
    let mut models: std::collections::HashMap<usize, Vec<mmb::MmbModel>> = Default::default();
    let mut out = String::new();
    for (p, _) in placements.iter().zip(&drawn).filter(|(_, d)| **d) {
        if let Some([x, z, r]) = around {
            let (dx, dz) = (p.trans[0] - x, p.trans[2] - z);
            // Placements are blocks of at most a few tens of yalms; keep a generous margin.
            if dx * dx + dz * dz > (r + 64.0) * (r + 64.0) {
                continue;
            }
        }
        let set = mzb::resolve_mmb_lod_set_with(p.id_str(), |n| mmbs.iter().position(|m| m.0 == n));
        let Some(index) = set.high.or_else(|| set.distinct_indices().first().copied()) else {
            continue;
        };
        let meshes = models.entry(index).or_insert_with(|| {
            mmb::decrypt(mmbs[index].1)
                .map(|b| mmb::parse_models(&b))
                .unwrap_or_default()
        });
        for m in meshes.iter().filter(|m| !m.render_state.blend_enabled) {
            for t in m.indices.as_chunks::<3>().0 {
                if t.iter().any(|&i| i as usize >= m.vertices.len()) {
                    continue;
                }
                for &i in t {
                    let w = place(p.scale, p.rot, p.trans, m.vertices[i as usize].pos);
                    out.push_str(&format!("{:.4} {:.4} {:.4} ", w[0], w[1], w[2]));
                }
                out.pop();
                out.push('\n');
            }
        }
    }
    print!("{out}");
}
