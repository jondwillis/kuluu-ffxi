//! Prints every particle generator in one or more DAT files with its blend fields, one
//! tab-separated line each, then every texture's size. Read-only; game data stays in the
//! install.
//!
//! Usage: `zone-particle-blends FILE_ID [FILE_ID ...]`, or `zone-particle-blends zone ZONE_ID`
//! for the zone's MZB file. `ONLY=subtract` keeps only the reverse-subtract generators, and
//! `OPS=NAME` also prints the opcode blocks of the generators named NAME (`*` for all).
//!
//! Generator lines: `#GEN path blend byte mesh camera_relative follow_camera attach colour
//! scale life var continuous particles_per_emission fog billboard`.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::particle_gen::{ParticleBlend, ParticleGeneratorDef};
use ffxi_dat::{zone_dat, ChunkKind, DatRoot};

fn name(n: &[u8; 4]) -> String {
    String::from_utf8_lossy(n)
        .trim_end_matches('\0')
        .trim_end()
        .to_string()
}

fn walk(node: &ChunkNode<'_>, path: &str, only_subtract: bool) {
    for child in &node.children {
        let c = &child.chunk;
        let here = format!("{path}/{}:{:02x}", name(&c.name), c.kind);
        match ChunkKind::from_u8(c.kind) {
            Some(ChunkKind::Generator) => {
                if let Ok(Some(def)) = ParticleGeneratorDef::parse(c.data) {
                    if std::env::var("OPS").is_ok_and(|v| v == "*" || v == name(&c.name)) {
                        let _ = ParticleGeneratorDef::parse_detailed(
                            c.data,
                            &mut |section, opcode, _words, args, _| {
                                let hex: Vec<String> =
                                    args.iter().map(|b| format!("{b:02x}")).collect();
                                println!(
                                    "#OP\t{here}\t{section:?}\t{opcode:#04x}\t{}",
                                    hex.join("")
                                );
                            },
                        );
                    }
                    if !only_subtract || def.blend == ParticleBlend::Subtract {
                        println!(
                            "#GEN\t{here}\t{:?}\t{:#04x}\t{}\tcamrel {}\tfollow {}\tattach {:?}\tcolour {:?}\tscale {:?}\tlife {} var {}\tcontinuous {}\tper {}\tfog {}\tbillboard {:?} camera_billboard {}",
                            def.blend,
                            def.blend_byte,
                            name(&def.mesh_id),
                            def.camera_relative,
                            def.follow_camera,
                            def.attach_type,
                            def.init_color,
                            def.init_scale,
                            def.max_life_frames,
                            def.life_variance_frames,
                            def.continuous,
                            def.particles_per_emission,
                            def.fog_enabled,
                            def.billboard,
                            def.camera_billboard,
                        );
                    }
                }
            }
            Some(ChunkKind::Img) if !only_subtract => {
                let tex = ffxi_dat::texture::extract_texture_name(c.data).unwrap_or_default();
                if let Ok(t) = ffxi_dat::texture::decode_texture(c.data) {
                    println!("#TEX\t{here}\t{tex}\t{}x{}", t.width, t.height);
                }
            }
            _ => {}
        }
        walk(child, &here, only_subtract);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = DatRoot::from_env_or_default()?;
    let ids: Vec<u32> = if args.first().map(String::as_str) == Some("zone") {
        let zone: u16 = args.get(1).ok_or("zone id")?.parse()?;
        vec![zone_dat::zone_id_to_mzb_file_id(zone).ok_or("no MZB file id")?]
    } else {
        args.iter().map(|a| a.parse()).collect::<Result<_, _>>()?
    };
    let only_subtract = std::env::var("ONLY").is_ok_and(|v| v == "subtract");
    for file_id in ids {
        let path = root.resolve(file_id)?.path_under(&root);
        let bytes = std::fs::read(&path)?;
        println!("#FILE\t{file_id}\t{}", path.display());
        walk(&walk_tree(&bytes), "", only_subtract);
    }
    Ok(())
}
