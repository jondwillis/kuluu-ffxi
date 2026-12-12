//! Lists generator chunks that carry a rumble track (sec2 0x82 + sec3 0x5F). Read-only.
//! Usage: `rumble-scan INSTALL_ROOT`.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::particle_gen::ParticleGeneratorDef;
use ffxi_dat::ChunkKind;

fn name(n: &[u8; 4]) -> String {
    String::from_utf8_lossy(n)
        .trim_end_matches('\0')
        .trim_end()
        .to_string()
}

fn walk(node: &ChunkNode<'_>, path: &str, out: &mut Vec<String>) {
    for child in &node.children {
        let c = &child.chunk;
        let here = format!("{path}/{}", name(&c.name));
        if !child.children.is_empty() {
            walk(child, &here, out);
            continue;
        }
        if ChunkKind::from_u8(c.kind) != Some(ChunkKind::Generator) {
            continue;
        }
        if let Ok(Some(d)) = ParticleGeneratorDef::parse_detailed(c.data, &mut |_, _, _, _, _| {}) {
            if let Some(t) = d.rumble_track {
                out.push(format!(
                    "{here}\ttrack={}\tfalloff={:?}\tlife={:.1}",
                    name(&t),
                    d.rumble_falloff,
                    d.max_life_frames
                ));
            }
        }
    }
}

fn visit(dir: &std::path::Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            visit(&p);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dat")) {
            let Ok(bytes) = std::fs::read(&p) else {
                continue;
            };
            let tree = walk_tree(&bytes);
            let mut out = Vec::new();
            walk(&tree, "", &mut out);
            for l in out {
                println!("{}\t{l}", p.display());
            }
        }
    }
}

fn main() {
    let root = std::env::args()
        .nth(1)
        .expect("usage: rumble-scan INSTALL_ROOT [ids]");
    if std::env::args().nth(2).as_deref() == Some("ids") {
        let dat = ffxi_dat::DatRoot::open(std::path::Path::new(&root)).expect("open install");
        for id in 0..0x20000u32 {
            if let Ok(loc) = dat.resolve(id) {
                println!("{id}\t{}", loc.path_under(&dat).display());
            }
        }
        return;
    }
    for r in [
        "ROM", "ROM2", "ROM3", "ROM4", "ROM5", "ROM6", "ROM7", "ROM8", "ROM9",
    ] {
        visit(&std::path::Path::new(&root).join(r));
    }
}
