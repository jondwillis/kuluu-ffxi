//! Prints every MMB placement of one zone DAT, one
//! tab-separated line each, for static LOD route research. Read-only; game data
//! stays in the install.
//!
//! Usage: `zone-lod-placements ZONE_ID [INSTALL_ROOT]`, or
//! `zone-lod-placements --file FILE_ID [INSTALL_ROOT]` for a DAT with no zone
//! id, such as a sub-area interior.
//!
//! Output starts with `#FILE <file_id> <path> <sha256>`, then per placement
//! `name lod x y z near mid far flags levels block_id sx sy sz`. `lod` is 1 when the placement uses LOD rendering. `size` is the high mesh bounding box times the placement scale. `levels` counts the distinct
//! meshes behind the h, m and l slots. Positions are zone coordinates, the same
//! space as `!pos` and `collision-triangles`.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::{mzb, ChunkKind, DatRoot};
use sha2::{Digest, Sha256};

fn collect_mmb_names<'a>(node: &ChunkNode<'a>, out: &mut Vec<(String, &'a [u8])>) {
    for child in &node.children {
        let c = &child.chunk;
        if c.kind == ChunkKind::Mmb as u8 {
            if let Some(n) = ffxi_dat::mmb::decrypted_model_name(c.data) {
                let end = n.iter().position(|&b| b == 0).unwrap_or(n.len());
                out.push((
                    String::from_utf8_lossy(&n[..end]).trim_end().to_string(),
                    c.data,
                ));
            }
        }
        collect_mmb_names(child, out);
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    const USAGE: &str = "usage: zone-lod-placements (ZONE_ID | --file FILE_ID) [INSTALL_ROOT]";
    let first = args.next().expect(USAGE);
    let file_id = if first == "--file" {
        args.next().and_then(|a| a.parse().ok()).expect(USAGE)
    } else {
        let zone: u16 = first.parse().expect(USAGE);
        ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).expect("unknown zone")
    };
    let root_path = match args.next() {
        Some(p) => p.into(),
        None => ffxi_dat::install::resolve().expect("no FFXI install").path,
    };
    let root = DatRoot::open(&root_path).expect("open install");
    let loc = root.resolve(file_id).expect("zone DAT not in install");
    let path = loc.path_under(&root);
    let bytes = std::fs::read(&path).expect("read zone DAT");
    let sha: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!(
        "#FILE\t{file_id}\t{}\t{sha}",
        path.strip_prefix(&root_path).unwrap_or(&path).display()
    );
    let chunks: Vec<_> = ffxi_dat::walk(&bytes).filter_map(Result::ok).collect();
    let mut mmb_names: Vec<(String, &[u8])> = Vec::new();
    collect_mmb_names(&walk_tree(&bytes), &mut mmb_names);
    let Some(chunk) = chunks.iter().find(|c| c.kind == ChunkKind::Mzb as u8) else {
        return;
    };
    let body = mzb::decrypt(chunk.data).expect("decrypt MZB");
    let header = mzb::MzbHeader::parse(&body).expect("MZB header");
    let placements = mzb::parse_mmb_placements(&body, &header).expect("placements");
    for p in placements.iter() {
        let set =
            mzb::resolve_mmb_lod_set_with(p.id_str(), |n| mmb_names.iter().position(|m| m.0 == n));
        let size = set
            .high
            .and_then(|i| {
                let body = ffxi_dat::mmb::decrypt(mmb_names[i].1).ok()?;
                let h = ffxi_dat::mmb::MmbHeader::parse(&body).ok()?;
                let (lo, hi) = h.local_bounds()?;
                Some([
                    (hi[0] - lo[0]) * p.scale[0].abs(),
                    (hi[1] - lo[1]) * p.scale[1].abs(),
                    (hi[2] - lo[2]) * p.scale[2].abs(),
                ])
            })
            .unwrap_or([f32::NAN; 3]);
        println!(
            "{}\t{}\t{:.2}\t{:.2}\t{:.2}\t{:.1}\t{:.1}\t{:.1}\t0x{:02X}\t{}\t0x{:08X}\t{:.1}\t{:.1}\t{:.1}",
            p.id_str(),
            u8::from(p.uses_lod_rendering()),
            p.trans[0],
            p.trans[1],
            p.trans[2],
            p.lod_near,
            p.lod_mid,
            p.lod_far,
            p.special_effects,
            set.distinct_indices().len(),
            p.block_id,
            size[0],
            size[1],
            size[2]
        );
    }
}
