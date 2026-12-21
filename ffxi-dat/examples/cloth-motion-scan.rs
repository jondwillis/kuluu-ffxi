//! Lists skinned-mesh resources whose third flag byte (`f3 & 0x7f`) is non-zero, which the old
//! baseline motion admission refused, and says which the cloth rule now admits. Read-only.
//!
//! Usage: `cloth-motion-scan [INSTALL_ROOT]` (default: the resolved test install).
//! Prints one `ADMITTED` or `REFUSED` line per resource, then counts by category.
use std::collections::BTreeMap;

use ffxi_dat::archive::open_test_install;
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::datid::DatId;
use ffxi_dat::{skel_mesh, DatRoot};

const KIND_SKEL_MESH: u8 = 0x2A;

/// File-id band of a model DAT, from the retail model-id to file-id bases.
fn category(file_id: u32) -> (&'static str, i64) {
    match file_id {
        0..=1299 => ("pc-equipment", i64::from(file_id)),
        1300..=2799 => ("npc", i64::from(file_id) - 1300),
        50295..=53294 => ("mob", i64::from(file_id) - 50295),
        96907..=100406 => ("mob-high", i64::from(file_id) - 96907),
        _ => ("other", i64::from(file_id)),
    }
}

fn visit(node: &ChunkNode<'_>, file_id: u32, out: &mut Vec<(u32, String, u8, bool)>) {
    for child in &node.children {
        let c = &child.chunk;
        if c.kind == KIND_SKEL_MESH && c.data.len() > 2 && c.data[2] & 0x7f != 0 {
            let f3 = c.data[2] & 0x7f;
            let name = String::from_utf8_lossy(&c.name).trim_end().to_string();
            let data = c.data;
            let id = DatId::from_name(&c.name);
            let parsed = std::panic::catch_unwind(|| skel_mesh::parse(id, data).motion_membership);
            let admitted = matches!(parsed, Ok(Some(_)));
            out.push((file_id, name, f3, admitted));
        }
        visit(child, file_id, out);
    }
}

fn main() {
    let root = match std::env::args().nth(1) {
        Some(path) => DatRoot::open(path).expect("install root"),
        None => open_test_install().expect("no install"),
    };
    std::panic::set_hook(Box::new(|_| {}));
    let mut hits = Vec::new();
    for file_id in 0..root.file_id_count() {
        let Ok(loc) = root.resolve(file_id) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(root.path_of(&loc)) else {
            continue;
        };
        let tree = walk_tree(&bytes);
        visit(&tree, file_id, &mut hits);
    }
    let mut counts: BTreeMap<(&str, bool), (u32, std::collections::BTreeSet<u32>)> =
        BTreeMap::new();
    let mut models: BTreeMap<&str, std::collections::BTreeSet<i64>> = BTreeMap::new();
    for (file_id, name, f3, admitted) in &hits {
        let (cat, model) = category(*file_id);
        println!(
            "{}\t{file_id}\t{cat}\tmodel={model}\t{name}\tf3={f3:#04x}",
            if *admitted { "ADMITTED" } else { "REFUSED" }
        );
        let entry = counts.entry((cat, *admitted)).or_default();
        entry.0 += 1;
        entry.1.insert(*file_id);
        if *admitted {
            models.entry(cat).or_default().insert(model);
        }
    }
    for ((cat, admitted), (resources, files)) in &counts {
        let state = if *admitted { "admitted" } else { "refused" };
        println!(
            "SUMMARY {cat} {state}: {resources} resources in {} DATs",
            files.len()
        );
    }
    for (cat, ids) in &models {
        println!("MODELS {cat}: {ids:?}");
    }
}
