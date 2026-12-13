//! Lists the zone-interaction (RID) boxes of one zone DAT: position, size, rotation,
//! source id and class. Read-only; prints coordinates only, no DAT bytes.
//!
//! Usage: `zone-rid-rects ZONE_ID [INSTALL_ROOT]`.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::{ChunkKind, DatRoot};

fn walk(node: &ChunkNode<'_>) {
    for child in &node.children {
        let c = &child.chunk;
        if !child.children.is_empty() {
            walk(child);
            continue;
        }
        if ChunkKind::from_u8(c.kind) != Some(ChunkKind::Rid) {
            continue;
        }
        let Ok(rects) = ffxi_dat::zone_interaction::parse(c.data) else {
            continue;
        };
        for r in rects {
            println!(
                "RID\tsrc={:?}\tpos={:?}\tsize={:?}\torient={:?}\tclass={}\tparam={}\tdoor={}",
                r.source_id,
                r.position,
                r.size,
                r.orientation,
                r.rect_class,
                r.param,
                r.is_door()
            );
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let zone: u16 = args
        .next()
        .and_then(|a| a.parse().ok())
        .expect("usage: zone-rid-rects ZONE_ID [INSTALL_ROOT]");
    let root_path = match args.next() {
        Some(p) => p.into(),
        None => ffxi_dat::install::resolve().expect("no FFXI install").path,
    };
    let root = DatRoot::open(&root_path).expect("open install");
    let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).expect("unknown zone");
    let loc = root.resolve(file_id).expect("zone DAT not in install");
    let bytes = std::fs::read(loc.path_under(&root)).expect("read zone DAT");
    walk(&walk_tree(&bytes));
}
