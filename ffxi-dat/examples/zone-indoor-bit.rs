//! Lists, for every zone DAT in the install, the environment records whose
//! indoor word (record offset 0) equals 1. Read-only; game data stays in the
//! install.
//!
//! Usage: `zone-indoor-bit [MAX_ZONE_ID] [INSTALL_ROOT]`.
//!
//! Per zone with any weather record: `zone file_id total indoor outdoor
//! distinct_words weather_dir_path_of_first_indoor`. `distinct_words` lists the
//! values seen at offset 0, so values other than 0 and 1 stay visible.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::{ChunkKind, DatRoot};

fn name(n: &[u8; 4]) -> String {
    String::from_utf8_lossy(n)
        .trim_end_matches('\0')
        .trim_end()
        .to_string()
}

fn walk(node: &ChunkNode<'_>, path: &str, words: &mut Vec<(u32, String)>) {
    for child in &node.children {
        let c = &child.chunk;
        let here = format!("{path}/{}", name(&c.name));
        if ChunkKind::from_u8(c.kind) == Some(ChunkKind::Weather) && c.data.len() >= 4 {
            let w = u32::from_le_bytes([c.data[0], c.data[1], c.data[2], c.data[3]]);
            words.push((w, here));
        } else if !child.children.is_empty() {
            walk(child, &here, words);
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let max: u16 = args.next().and_then(|a| a.parse().ok()).unwrap_or(400);
    let root_path = match args.next() {
        Some(p) => p.into(),
        None => ffxi_dat::install::resolve().expect("no FFXI install").path,
    };
    let root = DatRoot::open(&root_path).expect("open install");
    for zone in 0..=max {
        let Some(file_id) = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone) else {
            continue;
        };
        let Ok(loc) = root.resolve(file_id) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            continue;
        };
        let mut words = Vec::new();
        walk(&walk_tree(&bytes), "", &mut words);
        if words.is_empty() {
            continue;
        }
        if std::env::var_os("ZONE_INDOOR_BIT_VERBOSE").is_some() {
            for (w, p) in &words {
                println!("  {w}\t{p}");
            }
        }
        let indoor: Vec<_> = words.iter().filter(|(w, _)| *w == 1).collect();
        let mut distinct: Vec<u32> = words.iter().map(|(w, _)| *w).collect();
        distinct.sort();
        distinct.dedup();
        println!(
            "{zone}\t{file_id}\t{}\t{}\t{}\t{:?}\t{}",
            words.len(),
            indoor.len(),
            words.len() - indoor.len(),
            distinct,
            indoor.first().map(|(_, p)| p.as_str()).unwrap_or("-")
        );
    }
}
