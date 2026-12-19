//! Lists the weather sky sheets that have no colour track, with their initial colour.
//!
//! A sky sheet is a `weat/<type>` generator named `cld1` or `cld2`, or one that follows
//! the camera, runs automatically, never expires and is not a sun or moon billboard.
//! Subdirectories named `lf*`, `lens`, `star` and `moon` are skipped. These are the sheets
//! whose tint comes from the generator's initial colour alone. Read-only.
//!
//! Usage: `zone-sky-sheet-scan [FIRST_ZONE LAST_ZONE]`, default 0 to 300.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::generator::Generator;
use ffxi_dat::particle_gen::{AttachType, ParticleGeneratorDef};
use ffxi_dat::{zone_dat, ChunkKind, DatRoot};

fn name(id: [u8; 4]) -> String {
    String::from_utf8_lossy(&id).into_owned()
}

fn skipped(dir: [u8; 4]) -> bool {
    dir.starts_with(b"lf") || [*b"lens", *b"star", *b"moon"].contains(&dir)
}

fn sheets(node: &ChunkNode, path: &str, out: &mut Vec<String>) {
    for c in &node.children {
        if c.chunk.kind == ChunkKind::Rmp as u8 || !c.children.is_empty() {
            if !skipped(c.chunk.name) {
                sheets(c, &format!("{path}/{}", name(c.chunk.name)), out);
            }
            continue;
        }
        if c.chunk.kind != ChunkKind::Generator as u8 {
            continue;
        }
        let Ok(Some(st)) = ParticleGeneratorDef::parse(c.chunk.data) else {
            continue;
        };
        let canopy = [*b"cld1", *b"cld2"].contains(&c.chunk.name);
        let sheet = canopy
            || (st.follow_camera
                && st.auto_run
                && st.max_life_frames == 0.0
                && !matches!(st.attach_type, AttachType::Sun | AttachType::Moon));
        if !sheet {
            continue;
        }
        let Ok(Some(def)) = Generator::parse_cloud_generator(c.chunk.name, c.chunk.data) else {
            continue;
        };
        let tracks = [def.color_r_track, def.color_g_track, def.color_b_track];
        if tracks.iter().all(Option::is_some) {
            continue;
        }
        let rgb: Vec<u32> = st.init_color[..3]
            .iter()
            .map(|v| (v * 255.0).round() as u32)
            .collect();
        out.push(format!(
            "{path}/{} init {:?} a {} tracks r{} g{} b{} alpha {} blend {:?} fog {}",
            name(c.chunk.name),
            rgb,
            (st.init_color[3] * 255.0).round(),
            u8::from(tracks[0].is_some()),
            u8::from(tracks[1].is_some()),
            u8::from(tracks[2].is_some()),
            def.alpha_mult_track.map(name).unwrap_or_else(|| "-".into()),
            st.blend,
            def.fog_enabled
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
            for set in &weat.children {
                if set.chunk.kind == ChunkKind::Rmp as u8 {
                    sheets(set, &name(set.chunk.name), &mut out);
                }
            }
        }
        for line in out {
            println!("zone {zone} file {file_id} {line}");
        }
    }
    Ok(())
}
