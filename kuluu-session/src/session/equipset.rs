//! The equipment set packets: c2s 0x051 wears a whole set, and c2s 0x052 with
//! its answer s2c 0x116 checks a piece chosen in the set editor.

use super::codec::{build_subpacket_clistatus, build_subpacket_header};
use kuluu_snapshot::{EquipSetPiece, EQUIP_SET_SLOTS};

/// Entries one `GP_CLI_COMMAND_EQUIPSET_SET` holds, one per equipment slot.
pub(crate) const EQUIPSET_ENTRIES: usize = 16;

/// Layout (docs/equipment-set-file-static-research-implement-ad37-w49-r-20261216.md):
/// the entry count at +4, then 16 entries of container index, equip slot,
/// container and a pad byte from +8, 0x48 bytes in all. Entries past the 16th
/// are dropped.
pub(crate) fn build_subpacket_equipset(
    sync: u16,
    entries: &[crate::state::EquipSetEntry],
) -> Vec<u8> {
    const SIZE: usize = 8 + EQUIPSET_ENTRIES * 4;
    let entries = &entries[..entries.len().min(EQUIPSET_ENTRIES)];
    let mut buf = vec![0u8; SIZE];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::EQUIPSET_SET,
        (SIZE / 4) as u16,
        sync,
    ));
    buf[4] = entries.len() as u8;
    for (slot, entry) in buf[8..].as_chunks_mut::<4>().0.iter_mut().zip(entries) {
        slot[0] = entry.container_index;
        slot[1] = entry.equip_slot;
        slot[2] = entry.container;
    }
    buf
}

/// The set request with a stats query after it, as a single equip change sends.
pub(crate) fn build_equipset_and_status_request(
    sync: u16,
    entries: &[crate::state::EquipSetEntry],
) -> (Vec<u8>, u16) {
    let mut payload = build_subpacket_equipset(sync, entries);
    payload.extend(build_subpacket_clistatus(sync.wrapping_add(1)));
    (payload, sync.wrapping_add(2))
}

/// Bits 0 and 1 of the first byte of a checked piece; the container takes the
/// other six.
const PIECE_ITEM: u8 = 1;
const PIECE_REMOVE: u8 = 2;
const PIECE_KIND: u8 = 3;
const PIECE_SIZE: usize = 4;

/// Four bytes of a set piece: the kind and container, the container index and
/// the item number. A kept slot is all zero.
fn piece_bytes(piece: EquipSetPiece) -> [u8; PIECE_SIZE] {
    match piece {
        EquipSetPiece::Keep => [0; PIECE_SIZE],
        EquipSetPiece::Remove => [PIECE_REMOVE, 0, 0, 0],
        EquipSetPiece::Item {
            item_no,
            container,
            index,
        } => {
            let [low, high] = item_no.to_le_bytes();
            [container << 2 | PIECE_ITEM, index, low, high]
        }
    }
}

fn piece_from_bytes([kind, index, low, high]: [u8; PIECE_SIZE]) -> EquipSetPiece {
    match kind & PIECE_KIND {
        PIECE_ITEM => EquipSetPiece::Item {
            item_no: u16::from_le_bytes([low, high]),
            container: kind >> 2,
            index,
        },
        PIECE_REMOVE => EquipSetPiece::Remove,
        _ => EquipSetPiece::Keep,
    }
}

/// Layout (docs/charts/ui-menus-equipment-set-editor.md, "Choosing a piece"):
/// the equipment slot at +4, the chosen piece at +8, then the 16 pieces of the
/// set from +0x0C, 0x4C bytes in all.
pub(crate) fn build_subpacket_equipset_check(
    sync: u16,
    equip_slot: u8,
    piece: EquipSetPiece,
    pieces: &[EquipSetPiece; EQUIP_SET_SLOTS],
) -> Vec<u8> {
    const SIZE: usize = 0x0C + EQUIP_SET_SLOTS * PIECE_SIZE;
    let mut buf = Vec::with_capacity(SIZE);
    buf.extend(build_subpacket_header(
        ffxi_proto::map::c2s::EQUIPSET_CHECK,
        (SIZE / 4) as u16,
        sync,
    ));
    buf.extend([equip_slot, 0, 0, 0]);
    buf.extend(piece_bytes(piece));
    for &held in pieces {
        buf.extend(piece_bytes(held));
    }
    buf
}

/// The 16 pieces of an s2c 0x116 body. The server's struct has a 17th that
/// nothing reads.
pub(crate) fn decode_equipset_valid(body: &[u8]) -> Option<[EquipSetPiece; EQUIP_SET_SLOTS]> {
    let (entries, _) = body.as_chunks::<PIECE_SIZE>();
    let entries = entries.first_chunk::<EQUIP_SET_SLOTS>()?;
    Some(entries.map(piece_from_bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAGGER: EquipSetPiece = EquipSetPiece::Item {
        item_no: 0x4041,
        container: 8,
        index: 5,
    };

    #[test]
    fn the_check_holds_the_slot_the_piece_and_the_set() {
        let mut pieces = [EquipSetPiece::Keep; EQUIP_SET_SLOTS];
        pieces[1] = EquipSetPiece::Remove;
        pieces[15] = EquipSetPiece::Item {
            item_no: 0x0102,
            container: 0,
            index: 80,
        };
        let sent = build_subpacket_equipset_check(0x1234, 3, DAGGER, &pieces);
        assert_eq!(sent.len(), 0x4C);
        assert_eq!(sent[..4], [0x52, 0x26, 0x34, 0x12]);
        assert_eq!(sent[4..8], [3, 0, 0, 0]);
        assert_eq!(sent[8..0x0C], [0x21, 5, 0x41, 0x40]);
        assert_eq!(sent[0x0C..0x10], [0; 4]);
        assert_eq!(sent[0x10..0x14], [2, 0, 0, 0]);
        assert_eq!(sent[0x14..0x48], [0; 0x34]);
        assert_eq!(sent[0x48..], [1, 80, 0x02, 0x01]);
    }

    #[test]
    fn the_answer_gives_every_piece() {
        let mut body = [0u8; 17 * PIECE_SIZE];
        body[..4].copy_from_slice(&[0x21, 5, 0x41, 0x40]);
        body[4..8].copy_from_slice(&[2, 0, 0, 0]);
        let pieces = decode_equipset_valid(&body).expect("a whole answer");
        assert_eq!(pieces[0], DAGGER);
        assert_eq!(pieces[1], EquipSetPiece::Remove);
        assert_eq!(pieces[2..], [EquipSetPiece::Keep; 14]);
        assert_eq!(decode_equipset_valid(&body[..63]), None);
    }
}
