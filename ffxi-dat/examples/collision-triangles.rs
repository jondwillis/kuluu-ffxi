//! Prints one zone's static collision triangles in zone coordinates, one
//! `x1 y1 z1 x2 y2 z2 x3 y3 z3` line each, for `scripts/collision_obstacles.py`.
//! Read-only; game data stays in the install and is never written to disk.
//!
//! Usage: `collision-triangles ZONE_ID [INSTALL_ROOT]`.
use ffxi_dat::{mzb, ChunkKind, DatRoot};

fn main() {
    let mut args = std::env::args().skip(1);
    let zone: u16 = args
        .next()
        .and_then(|a| a.parse().ok())
        .expect("usage: collision-triangles ZONE_ID [INSTALL_ROOT]");
    let root_path = match args.next() {
        Some(p) => p.into(),
        None => ffxi_dat::install::resolve().expect("no FFXI install").path,
    };
    let root = DatRoot::open(&root_path).expect("open install");
    let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).expect("unknown zone");
    let loc = root.resolve(file_id).expect("zone DAT not in install");
    let bytes = std::fs::read(loc.path_under(&root)).expect("read zone DAT");
    let chunk = ffxi_dat::walk(&bytes)
        .filter_map(Result::ok)
        .find(|c| c.kind == ChunkKind::Mzb as u8)
        .expect("zone has no MZB chunk");
    let body = mzb::decrypt(chunk.data).expect("decrypt MZB");
    let header = mzb::MzbHeader::parse(&body).expect("MZB header");
    let placements = mzb::parse_placements(&body, &header).expect("placements");
    let mut meshes = std::collections::HashMap::new();
    let mut out = String::new();
    for p in placements.iter().filter(|p| p.collides_in(None)) {
        let mesh = meshes.entry(p.geometry_offset).or_insert_with(|| {
            mzb::parse_mesh_at(&body, p.geometry_offset as usize).expect("mesh")
        });
        for t in &mesh.triangles {
            for &i in t {
                let v = mzb::apply_placement(&p.transform, mesh.vertices[i as usize].pos);
                out.push_str(&format!("{:.3} {:.3} {:.3} ", v[0], v[1], v[2]));
            }
            out.pop();
            out.push('\n');
        }
    }
    print!("{out}");
}
