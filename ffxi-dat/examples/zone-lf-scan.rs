//! Lists the generators below `weat/<type>/lf*` directories with the flags that decide who draws them.
//!
//! Usage: `zone-lf-scan [FIRST_ZONE LAST_ZONE]`, default 0 to 300. Read-only.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::generator::Generator;
use ffxi_dat::particle_gen::ParticleGeneratorDef;
use ffxi_dat::{zone_dat, ChunkKind, DatRoot};

fn name(id: [u8; 4]) -> String {
    String::from_utf8_lossy(&id).into_owned()
}

fn gens(node: &ChunkNode, path: &str, in_lf: bool, out: &mut Vec<String>) {
    for c in &node.children {
        if c.chunk.kind == ChunkKind::Rmp as u8 || !c.children.is_empty() {
            let lf = in_lf || c.chunk.name.starts_with(b"lf");
            gens(c, &format!("{path}/{}", name(c.chunk.name)), lf, out);
            continue;
        }
        if !in_lf || c.chunk.kind != ChunkKind::Generator as u8 {
            continue;
        }
        let Ok(Some(st)) = ParticleGeneratorDef::parse(c.chunk.data) else {
            continue;
        };
        let link = Generator::parse_cloud_generator(c.chunk.name, c.chunk.data)
            .ok()
            .flatten()
            .map(|d| name(d.linked_id))
            .unwrap_or_else(|| "-".into());
        out.push(format!(
            "{path}/{} attach {:?} follow {} auto {} life {} mesh {:?} blend {:?} link {link}",
            name(c.chunk.name),
            st.attach_type,
            st.follow_camera,
            st.auto_run,
            st.max_life_frames,
            st.mesh_kind,
            st.blend
        ));
    }
}

fn find_weat<'a>(node: &'a ChunkNode<'a>, out: &mut Vec<&'a ChunkNode<'a>>) {
    for c in &node.children {
        if c.chunk.kind != ChunkKind::Rmp as u8 {
            continue;
        }
        if c.chunk.name == *b"weat" {
            out.push(c);
        } else {
            find_weat(c, out);
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<u16> = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse().ok())
        .collect();
    let (first, last) = (
        args.first().copied().unwrap_or(0),
        args.get(1).copied().unwrap_or(300),
    );
    let root = DatRoot::from_env_or_default()?;
    for zone in first..=last {
        let Some(file_id) = zone_dat::zone_id_to_mzb_file_id(zone) else {
            continue;
        };
        let Ok(location) = root.resolve(file_id) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(location.path_under(&root)) else {
            continue;
        };
        let tree = walk_tree(&bytes);
        let mut weats = Vec::new();
        find_weat(&tree, &mut weats);
        let mut out = Vec::new();
        for weat in weats {
            gens(weat, "weat", false, &mut out);
        }
        for line in out {
            println!("zone {zone} file {file_id} {line}");
        }
    }
    Ok(())
}
