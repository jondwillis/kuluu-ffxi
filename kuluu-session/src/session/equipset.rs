//! c2s 0x051, the request that wears a whole equipment set.

use super::codec::{build_subpacket_clistatus, build_subpacket_header};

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
