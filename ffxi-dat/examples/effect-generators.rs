//! Prints the parsed generator definitions under one named directory of the spell-effect DATs.
//! Read-only; game data stays in the install.
//!
//! Usage: `effect-generators DIRECTORY FIRST_FILE_ID LAST_FILE_ID [INSTALL_ROOT]`.
//! Prints `#FILE <file_id> <path>` for each file holding the directory. Under it, each mesh
//! gives a `#MESH` line (vertex count, bounds, texture name) and one `#VERT` line per vertex
//! (position, colour, uv). Each texture gives a `#TEX` line (size, format, mean RGBA, and
//! centre, corner and mid-edge texels) and a `#TEXROW` line (red/alpha along the middle row).
//! Each generator gives `#GEN <path> <id>` and the parsed definition's debug form. The
//! detailed parse also shows the resource-less ring and null kinds that routines start.
//! A generator that the particle parser declines is tried as a lens flare, element and
//! distortion generator, and its first 0x80 bytes are printed in hex.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::particle_gen::ParticleGeneratorDef;
use ffxi_dat::{ChunkKind, DatRoot};

fn name(n: &[u8; 4]) -> String {
    String::from_utf8_lossy(n)
        .trim_end_matches('\0')
        .trim_end()
        .to_string()
}

fn print_generators(node: &ChunkNode<'_>, path: &str) {
    for child in &node.children {
        let c = &child.chunk;
        let here = format!("{path}/{}", name(&c.name));
        if !child.children.is_empty() {
            print_generators(child, &here);
            continue;
        }
        if ChunkKind::from_u8(c.kind) == Some(ChunkKind::D3m) {
            if let Ok(m) = ffxi_dat::d3m::D3m::parse(c.name, c.data) {
                let mut lo = [f32::MAX; 3];
                let mut hi = [f32::MIN; 3];
                for v in &m.vertices {
                    for a in 0..3 {
                        lo[a] = lo[a].min(v.pos[a]);
                        hi[a] = hi[a].max(v.pos[a]);
                    }
                }
                println!(
                    "#MESH\t{here}\tverts {}\tlo {lo:?}\thi {hi:?}\ttex {}",
                    m.vertices.len(),
                    m.texture_name_str()
                );
                for v in &m.vertices {
                    println!(
                        "#VERT\t{here}\tpos {:?}\tcolour {:?}\tuv {:?}",
                        v.pos, v.color, v.uv
                    );
                }
            }
            continue;
        }
        if ChunkKind::from_u8(c.kind) == Some(ChunkKind::Img) {
            let tex = ffxi_dat::texture::extract_texture_name(c.data).unwrap_or_default();
            match ffxi_dat::texture::decode_texture(c.data) {
                Ok(t) => {
                    let n = (t.width * t.height) as usize;
                    let mut sum = [0u64; 4];
                    for p in t.rgba.as_chunks::<4>().0 {
                        for (total, &byte) in sum.iter_mut().zip(p) {
                            *total += u64::from(byte);
                        }
                    }
                    let mean: Vec<u64> = sum.iter().map(|s| s / n.max(1) as u64).collect();
                    let px = |x: u32, y: u32| {
                        let i = ((y * t.width + x) * 4) as usize;
                        t.rgba[i..i + 4].to_vec()
                    };
                    println!(
                        "#TEX\t{here}\t{tex}\t{}x{}\t{:?}\tmean rgba {mean:?}\tcentre {:?}\tcorner {:?}\tmid-edge {:?}",
                        t.width,
                        t.height,
                        t.format_tag,
                        px(t.width / 2, t.height / 2),
                        px(0, 0),
                        px(t.width / 2, t.height / 8),
                    );
                    let row: Vec<String> = (0..t.width)
                        .map(|x| {
                            let p = px(x, t.height / 2);
                            format!("{}/{}", p[0], p[3])
                        })
                        .collect();
                    println!("#TEXROW\t{here}\t{tex}\tred/alpha {}", row.join(" "));
                }
                Err(e) => println!("#TEX\t{here}\t{tex}\tdecode error {e:?}"),
            }
            continue;
        }
        if ChunkKind::from_u8(c.kind) != Some(ChunkKind::Generator) {
            continue;
        }
        println!("#GEN\t{here}\t{}", name(&c.name));
        match ParticleGeneratorDef::parse_detailed(c.data, &mut |_, _, _, _, _| {}) {
            Ok(Some(def)) => println!("{def:#?}"),
            other => {
                use ffxi_dat::particle_gen::{
                    DistortionGeneratorDef, ElementGeneratorDef, LensFlareGeneratorDef,
                };
                println!("not a particle: {other:?}");
                println!("lens flare: {:#?}", LensFlareGeneratorDef::parse(c.data));
                println!("element: {:#?}", ElementGeneratorDef::parse(c.data));
                println!("distortion: {:#?}", DistortionGeneratorDef::parse(c.data));
                let head: Vec<String> = c
                    .data
                    .iter()
                    .take(0x80)
                    .map(|b| format!("{b:02x}"))
                    .collect();
                println!("head: {}", head.join(""));
            }
        }
    }
}

fn find<'a, 'b>(
    node: &'b ChunkNode<'a>,
    dir: &str,
    path: &str,
    hits: &mut Vec<(String, &'b ChunkNode<'a>)>,
) {
    for child in &node.children {
        let here = format!("{path}/{}", name(&child.chunk.name));
        if name(&child.chunk.name) == dir && !child.children.is_empty() {
            hits.push((here.clone(), child));
        }
        find(child, dir, &here, hits);
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let usage = "usage: effect-generators DIRECTORY FIRST_FILE_ID LAST_FILE_ID [INSTALL_ROOT]";
    let dir = args.next().expect(usage);
    let first: u32 = args.next().and_then(|a| a.parse().ok()).expect(usage);
    let last: u32 = args.next().and_then(|a| a.parse().ok()).expect(usage);
    let root_path = match args.next() {
        Some(p) => p.into(),
        None => ffxi_dat::install::resolve().expect("no FFXI install").path,
    };
    let root = DatRoot::open(&root_path).expect("open install");
    for file_id in first..=last {
        let Ok(loc) = root.resolve(file_id) else {
            continue;
        };
        let path = loc.path_under(&root);
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let tree = walk_tree(&bytes);
        let mut hits = Vec::new();
        find(&tree, &dir, "", &mut hits);
        for (here, node) in hits {
            println!("#FILE\t{file_id}\t{}\t{here}", path.display());
            print_generators(node, &here);
        }
    }
}
