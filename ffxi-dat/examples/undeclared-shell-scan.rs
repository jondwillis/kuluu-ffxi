//! Lists the sub-area links that zone placements name but no sub-area trigger declares.
//! Read-only; prints ids, names and coordinates only, no DAT bytes.
//!
//! Usage: `undeclared-shell-scan [INSTALL_ROOT]`. Scans the model file of every zone id and
//! every Mog House model. `ZONE` lines give the coverage of each file, `LINK` lines give one
//! undeclared link, and `SHELL` lines give its placements in `!pos` coordinates. `COLL` lines
//! give the count and the world extent of the collision placements that carry the link.
use ffxi_dat::zone_dat::{moghouse_model_to_mzb_file_id, zone_id_to_mzb_file_id};
use ffxi_dat::{mzb, sub_area, zone_interaction, ChunkKind, DatRoot};

const MAX_MODEL_ID: u16 = 1023;

fn scan(root: &DatRoot, label: &str, file_id: u32) {
    let Ok(loc) = root.resolve(file_id) else {
        println!("ZONE\t{label}\tfile={file_id}\tabsent");
        return;
    };
    let bytes = match std::fs::read(loc.path_under(root)) {
        Ok(b) => b,
        Err(e) => {
            println!("ZONE\t{label}\tfile={file_id}\tunreadable: {e}");
            return;
        }
    };
    let rects = match zone_interaction::from_dat(&bytes) {
        Ok(r) => r,
        Err(e) => {
            println!("ZONE\t{label}\tfile={file_id}\trects failed: {e}");
            return;
        }
    };
    let declared = sub_area::from_interactions(&rects);
    let mut placements = Vec::new();
    let mut collision = Vec::new();
    let mut extents: std::collections::BTreeMap<u32, ([f32; 3], [f32; 3])> = Default::default();
    let mut mzb_count = 0;
    for chunk in ffxi_dat::walk(&bytes).filter_map(Result::ok) {
        if chunk.kind != ChunkKind::Mzb as u8 {
            continue;
        }
        mzb_count += 1;
        let parsed = mzb::decrypt(chunk.data).and_then(|body| {
            let header = mzb::MzbHeader::parse(&body)?;
            let contacts = mzb::parse_placements(&body, &header)?;
            for c in contacts
                .iter()
                .filter(|c| c.sub_area_link != mzb::NO_SUB_AREA_LINK)
            {
                let mesh = mzb::parse_mesh_at(&body, c.geometry_offset as usize)?;
                let (lo, hi) = extents
                    .entry(c.sub_area_link)
                    .or_insert(([f32::MAX; 3], [f32::MIN; 3]));
                for v in &mesh.vertices {
                    let v = mzb::apply_placement(&c.transform, v.pos);
                    for axis in 0..3 {
                        lo[axis] = lo[axis].min(v[axis]);
                        hi[axis] = hi[axis].max(v[axis]);
                    }
                }
            }
            Ok((mzb::parse_mmb_placements(&body, &header)?, contacts))
        });
        match parsed {
            Ok((p, c)) => {
                placements.extend(p);
                collision.extend(c);
            }
            Err(e) => println!("ZONE\t{label}\tfile={file_id}\tplacements failed: {e}"),
        }
    }
    let linked = placements
        .iter()
        .filter(|p| p.sub_area_link != mzb::NO_SUB_AREA_LINK)
        .count();
    let undeclared = sub_area::undeclared_placeholder_links(&declared, &placements);
    println!(
        "ZONE\t{label}\tfile={file_id}\tmzb={mzb_count}\tplacements={}\tlinked={linked}\tdeclared={}\tundeclared={}",
        placements.len(),
        declared.len(),
        undeclared.len()
    );
    for link in undeclared {
        let interior = sub_area::sub_area_file_id(link);
        println!(
            "LINK\t{label}\tlink={link}\tinterior_file={interior}\tinstalled={}",
            root.resolve(interior).is_ok()
        );
        for p in placements.iter().filter(|p| p.sub_area_link == link) {
            println!(
                "SHELL\t{label}\tlink={link}\tname={}\tpos={:?}\tblock_id={:#x}",
                p.id_str(),
                p.trans,
                p.block_id
            );
        }
        let contacts = collision.iter().filter(|c| c.sub_area_link == link).count();
        println!(
            "COLL\t{label}\tlink={link}\tplacements={contacts}\textent={:?}",
            extents.get(&link)
        );
    }
}

fn main() {
    let root_path = match std::env::args().nth(1) {
        Some(p) => p.into(),
        None => ffxi_dat::install::resolve().expect("no FFXI install").path,
    };
    let root = DatRoot::open(&root_path).expect("open install");
    for id in 0..=MAX_MODEL_ID {
        if let Some(file) = zone_id_to_mzb_file_id(id) {
            scan(&root, &format!("zone {id}"), file);
        }
        if let Some(file) = moghouse_model_to_mzb_file_id(id) {
            scan(&root, &format!("moghouse {id}"), file);
        }
    }
}
