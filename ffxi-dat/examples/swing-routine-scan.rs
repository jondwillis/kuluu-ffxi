//! Scans DAT file ids for directories whose path contains NAME and prints the stages of their
//! swing routines (`at??`/`bt??`/`atk?`) plus the frame count and speed of each `at??` clip.
//! Read-only research aid.
//!
//! Usage: `swing-routine-scan NAME FIRST_ID LAST_ID [INSTALL_ROOT]`.
use ffxi_dat::chunk::{walk_tree, ChunkNode};
use ffxi_dat::scheduler::Scheduler;
use ffxi_dat::{ChunkKind, DatRoot};

fn name(n: &[u8; 4]) -> String {
    String::from_utf8_lossy(n)
        .trim_end_matches('\0')
        .trim_end()
        .to_string()
}

fn swingish(n: &str) -> bool {
    if let Ok(only) = std::env::var("ONLY") {
        return only.split(',').any(|o| o == n);
    }
    n.starts_with("at") || n.starts_with("bt") || n.starts_with("ati") || n.starts_with("bti")
}

fn walk(node: &ChunkNode<'_>, path: &str, want: &str, file_id: u32) {
    for child in &node.children {
        let c = &child.chunk;
        let here = format!("{path}/{}", name(&c.name));
        if !child.children.is_empty() {
            walk(child, &here, want, file_id);
            continue;
        }
        if !here.contains(want) || !swingish(&name(&c.name)) {
            continue;
        }
        match ChunkKind::from_u8(c.kind) {
            Some(ChunkKind::Scheduler) => {
                let Ok(s) = Scheduler::parse(c.name, c.data) else {
                    continue;
                };
                println!("ROUTINE\t{file_id}\t{here}\tstages={}", s.stages.len());
                for t in &s.stages {
                    println!(
                        "  op=0x{:02X}\tframe={}\tdelay={}\tdur={}\tid={}\ttin={}\ttout={}\t{:?}",
                        t.stage.raw_type,
                        t.frame,
                        t.stage.delay_frames,
                        t.stage.duration_frames,
                        name(&t.stage.id),
                        t.stage.transition_in,
                        t.stage.transition_out,
                        t.stage.kind
                    );
                }
            }
            Some(kind) => {
                let head: Vec<String> =
                    c.data.iter().take(16).map(|b| format!("{b:02x}")).collect();
                println!(
                    "CHUNK\t{file_id}\t{here}\tkind={kind:?}\tlen={}\thead={}",
                    c.data.len(),
                    head.join(" ")
                );
            }
            None => {}
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let want = args.next().expect("NAME");
    let first: u32 = args.next().and_then(|a| a.parse().ok()).expect("FIRST_ID");
    let last: u32 = args.next().and_then(|a| a.parse().ok()).expect("LAST_ID");
    let root_path = match args.next() {
        Some(p) => p.into(),
        None => ffxi_dat::install::resolve().expect("no FFXI install").path,
    };
    let root = DatRoot::open(&root_path).expect("open install");
    for file_id in first..=last {
        let Ok(loc) = root.resolve(file_id) else {
            continue;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            continue;
        };
        walk(&walk_tree(&bytes), "", &want, file_id);
    }
}
