//! Lists scheduler routines of one zone DAT that carry a stop stage (0x2D), a
//! generator hand-off, or a negative (signed 16-bit) delay or duration. Read-only.
//!
//! Usage: `zone-scheduler-stages ZONE_ID [INSTALL_ROOT]`.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::scheduler::Scheduler;
use ffxi_dat::{ChunkKind, DatRoot};
use sha2::{Digest, Sha256};

fn name(n: &[u8; 4]) -> String {
    String::from_utf8_lossy(n)
        .trim_end_matches('\0')
        .trim_end()
        .to_string()
}

/// Opcode lists of the effect section (sec 2) and the trailer section (sec 3). Offsets sit at
/// +0x14 and +0x18 of the body and count from the chunk header, 0x10 bytes before the body.
fn section_ops(body: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let rd = |o: usize| -> usize {
        body.get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .unwrap_or(0)
    };
    let (s2, s3) = (rd(0x14).saturating_sub(0x10), rd(0x18).saturating_sub(0x10));
    let list = |from: usize, to: usize| {
        let mut v = Vec::new();
        let mut cur = from;
        while cur + 4 <= body.len() && cur < to {
            let w = (u16::from_le_bytes([body[cur + 1], body[cur + 2]]) & 0x1F) as usize * 4;
            v.push(body[cur]);
            if body[cur] == 0 || w < 4 {
                break;
            }
            cur += w;
        }
        v
    };
    (
        list(s2, if s3 > s2 { s3 } else { body.len() }),
        if s3 > 0 { list(s3, body.len()) } else { vec![] },
    )
}

fn walk(node: &ChunkNode<'_>, path: &str) {
    for child in &node.children {
        let c = &child.chunk;
        let here = format!("{path}/{}", name(&c.name));
        if !child.children.is_empty() {
            walk(child, &here);
            continue;
        }
        if ChunkKind::from_u8(c.kind) != Some(ChunkKind::Scheduler) {
            continue;
        }
        let Ok(s) = Scheduler::parse(c.name, c.data) else {
            continue;
        };
        let interesting = s.stages.iter().any(|t| {
            t.stage.raw_type == 0x2D
                || t.stage.delay_frames >= 0x8000
                || t.stage.duration_frames >= 0x8000
        });
        if !interesting && std::env::var_os("DUMP_ALL").is_none() {
            continue;
        }
        let (main_ops, final_ops) = section_ops(c.data);
        let auto =
            (final_ops.contains(&1) || main_ops.contains(&0x52)) && !main_ops.contains(&0xA2);
        println!(
            "ROUTINE\t{here}\tbody_len={}\tstages={}\tmain_ops={:?}\tfinal_ops={:?}\tauto_start={auto}",
            c.data.len(),
            s.stages.len(),
            main_ops,
            final_ops
        );
        for t in &s.stages {
            let neg = t.stage.delay_frames >= 0x8000 || t.stage.duration_frames >= 0x8000;
            println!(
                "  op=0x{:02X}\tframe={}\tdelay={}\tdur={}\tid={}\t{}{:?}",
                t.stage.raw_type,
                t.frame,
                t.stage.delay_frames as i16,
                t.stage.duration_frames as i16,
                name(&t.stage.id),
                if neg { "NEG " } else { "" },
                t.stage.kind
            );
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let zone: u16 = args
        .next()
        .and_then(|a| a.parse().ok())
        .expect("usage: zone-scheduler-stages ZONE_ID [INSTALL_ROOT]");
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
    walk(&walk_tree(&bytes), "");
    event_starts(&root, &root_path, zone);
}

/// Prints each event-DAT position where a MAPSCHEDULOR (0x2D) op names any four-byte key:
/// the key sits 9 bytes after the opcode byte. Reports block index and actor number.
fn event_starts(root: &DatRoot, root_path: &std::path::Path, zone: u16) {
    let id = if zone < 256 {
        5820 + zone as u32
    } else {
        84735 + zone as u32
    };
    let Ok(loc) = root.resolve(id) else { return };
    let path = loc.path_under(root);
    let Ok(b) = std::fs::read(&path) else { return };
    let sha: String = Sha256::digest(&b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect();
    println!(
        "#EVENTFILE\t{id}\t{}\t{sha}",
        path.strip_prefix(root_path).unwrap_or(&path).display()
    );
    let u32_at = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize;
    let count = u32_at(0);
    let mut pos = 4 + 4 * count;
    for blk in 0..count {
        let size = u32_at(4 + 4 * blk);
        let actor = u32_at(pos);
        let end = (pos + size).min(b.len());
        let mut i = pos;
        while i + 13 <= end {
            if b[i] == 0x2D && b[i + 9..i + 13].iter().all(|c| c.is_ascii_alphanumeric()) {
                println!(
                    "EVENTOP\tblock={blk}\tactor=0x{actor:08X}\toff=0x{:X}\tkey={}",
                    i - pos,
                    String::from_utf8_lossy(&b[i + 9..i + 13])
                );
            }
            i += 1;
        }
        pos += size;
    }
}
