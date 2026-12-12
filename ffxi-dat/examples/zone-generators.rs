//! Prints one zone DAT's generator chunks with their setup block fields, one
//! tab-separated line each, for `scripts/emitter_poses.py`. Read-only; game data
//! stays in the install.
//!
//! Usage: `zone-generators ZONE_ID [INSTALL_ROOT]`.
//!
//! Output starts with `#FILE <file_id> <path> <sha256>`, then per generator
//! `path name mesh_id kind_hex x y z flags_hex`. Positions are zone (MZB)
//! coordinates, the same space as `collision-triangles`.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::{ChunkKind, DatRoot};
use sha2::{Digest, Sha256};

const OPCODE_STANDARD_SETUP: u8 = 0x01;
const OPCODE_END: u8 = 0x00;

fn f32_le(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn name(n: &[u8; 4]) -> String {
    String::from_utf8_lossy(n)
        .trim_end_matches('\0')
        .trim_end()
        .to_string()
}

fn setup(body: &[u8]) -> Option<([u8; 4], u8, [f32; 3], u32)> {
    if body.len() < 0x80 {
        return None;
    }
    let u32_at =
        |o: usize| u32::from_le_bytes([body[o], body[o + 1], body[o + 2], body[o + 3]]) as usize;
    let start = u32_at(0x74);
    let tick = u32_at(0x78);
    if start < 16 || start - 16 >= body.len() {
        return None;
    }
    let mut cur = start - 16;
    let end = if tick >= 16 && tick - 16 <= body.len() {
        tick - 16
    } else {
        body.len()
    };
    while cur + 4 <= end {
        let ty = body[cur];
        let adv = (body[cur + 1] & 0x1F) as usize * 4;
        if ty == OPCODE_END {
            break;
        }
        if ty == OPCODE_STANDARD_SETUP && adv >= 32 && cur + 36 <= body.len() {
            let p = cur + 4;
            let id = [body[p + 8], body[p + 9], body[p + 10], body[p + 11]];
            let pos = [
                f32_le(body, p + 16),
                f32_le(body, p + 20),
                f32_le(body, p + 24),
            ];
            let flags = u32::from_le_bytes([body[p + 4], body[p + 5], body[p + 6], body[p + 7]]);
            return Some((id, body[p + 29], pos, flags));
        }
        if adv == 0 {
            break;
        }
        cur += adv;
    }
    None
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
        if let Some((id, kind, pos, flags)) = setup(c.data) {
            out.push(format!(
                "{here}\t{}\t{}\t0x{kind:02X}\t{:.3}\t{:.3}\t{:.3}\t0x{flags:08X}",
                name(&c.name),
                name(&id),
                pos[0],
                pos[1],
                pos[2]
            ));
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let zone: u16 = args
        .next()
        .and_then(|a| a.parse().ok())
        .expect("usage: zone-generators ZONE_ID [INSTALL_ROOT]");
    let root_path = match args.next() {
        Some(p) => p.into(),
        None => ffxi_dat::install::resolve().expect("no FFXI install").path,
    };
    let root = DatRoot::open(&root_path).expect("open install");
    let file_id = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone).expect("unknown zone");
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
    let tree = walk_tree(&bytes);
    let mut out = Vec::new();
    walk(&tree, "", &mut out);
    for l in out {
        println!("{l}");
    }
}
