//! Prints the model triangles of one placed Mog House furnishing in room coordinates, one
//! `INDEX x1 y1 z1 x2 y2 z2 x3 y3 z3` line each, for an offline camera-ray replay. Header lines
//! start with `#`. Read-only; game data stays in the install.
//!
//! Usage: `furnishing-triangles ITEM COLUMN ROW [ROTATION] [FLOOR] [LEVEL]`.
use ffxi_dat::furnishing::{FurnishingCell, FurnishingTable, FURNISHING_DATA_FILE_ID};
use ffxi_dat::{mmb, vehicle::static_model_file_id, ChunkKind, DatRoot};

fn main() {
    let args: Vec<u32> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("arguments are numbers"))
        .collect();
    let [item, column, row, rest @ ..] = args.as_slice() else {
        panic!("usage: furnishing-triangles ITEM COLUMN ROW [ROTATION] [FLOOR] [LEVEL]");
    };
    let extra = |i: usize| rest.get(i).copied().unwrap_or(0) as u8;
    let install = ffxi_dat::install::resolve().expect("no FFXI install").path;
    let root = DatRoot::open(&install).expect("open install");
    let read = |file_id: u32| {
        let location = root.resolve(file_id).expect("file not in install");
        std::fs::read(location.path_under(&root)).expect("read DAT")
    };
    let table = FurnishingTable::parse(&read(FURNISHING_DATA_FILE_ID)).expect("furnishing table");
    let record = table.record(*item as u16).expect("item has no record");
    let (position, yaw) = record
        .floor_pose(FurnishingCell {
            floor: extra(1),
            column: *column as i8,
            level: extra(2) as i8,
            row: *row as i8,
            rotation: extra(0) as i8,
        })
        .expect("item has no floor pose");
    let file_id = static_model_file_id(*item).expect("item has no model");
    println!("# item {item} file {file_id} position {position:?} yaw {yaw}");
    let bytes = read(file_id);
    let (s, c) = yaw.sin_cos();
    for chunk in ffxi_dat::walk(&bytes).filter_map(Result::ok) {
        if ChunkKind::from_u8(chunk.kind) != Some(ChunkKind::Mmb) {
            continue;
        }
        let data = mmb::decrypt(chunk.data).expect("decrypt model");
        for model in mmb::parse_models(&data) {
            println!(
                "# model {:?} type {} vertices {} indices {}",
                model.texture_name,
                data[4],
                model.vertices.len(),
                model.indices.len()
            );
            for (index, corners) in model.indices.as_chunks::<3>().0.iter().enumerate() {
                print!("{index}");
                for &corner in corners {
                    let [x, y, z] = model.vertices[usize::from(corner)].pos;
                    print!(
                        " {} {} {}",
                        c * x + s * z + position[0],
                        y + position[1],
                        c * z - s * x + position[2]
                    );
                }
                println!();
            }
        }
    }
}
