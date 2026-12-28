//! The synthesis request, c2s 0x096.

use super::codec::build_subpacket_header;

/// Material slots of c2s 0x096.
pub(crate) const COMBINE_SLOTS: usize = 8;

/// Fire Crystal, the first of the eight elemental crystals.
const FIRST_CRYSTAL: u16 = 0x1000;
/// The first ids of the two other crystal runs, in the same element order.
const OTHER_CRYSTAL_RUNS: [u16; 2] = [0x196A, 0x108E];
const CRYSTAL_RUN_LEN: u16 = 8;
/// What the c2s 0x096 hash adds to each of its factors, and its modulus.
const COMBINE_HASH_COUNT_ADD: u64 = 5;
const COMBINE_HASH_ITEM_ADD: u64 = 7;
const COMBINE_HASH_CRYSTAL_ADD: u64 = 3;
const COMBINE_HASH_MODULUS: u64 = 127;

/// HashNo of c2s 0x096, over the materials in wire order. Read statically from
/// the reference request builder and equal to the two requests
/// in docs/synthesis-order-impl-syn-w25-20261205.json. The two other crystal id
/// runs are folded onto the eight elemental ids before the product.
fn combine_hash(crystal: u16, materials: &[(u16, u8)]) -> u8 {
    let crystal = OTHER_CRYSTAL_RUNS
        .into_iter()
        .find(|first| (*first..*first + CRYSTAL_RUN_LEN).contains(&crystal))
        .map_or(crystal, |first| crystal - first + FIRST_CRYSTAL);
    let first = materials.first().map_or(0, |&(item_no, _)| item_no);
    let product = (materials.len() as u64 + COMBINE_HASH_COUNT_ADD)
        * (u64::from(first) + COMBINE_HASH_ITEM_ADD)
        * (u64::from(crystal) + COMBINE_HASH_CRYSTAL_ADD);
    (product % COMBINE_HASH_MODULUS) as u8
}

// GP_CLI_COMMAND_COMBINE_ASK (docs/synthesis-observations.md "Wire formats"):
// HashNo u8, padding u8, Crystal u16, CrystalIdx u8, Items u8,
// ItemNo u16[8], TableNo u8[8], padding u16. Materials past eight are dropped.
pub(crate) fn build_subpacket_combine_ask(
    sync: u16,
    crystal: u16,
    crystal_index: u8,
    materials: &[(u16, u8)],
) -> Vec<u8> {
    let mut buf = vec![0u8; 36];
    buf[0..4].copy_from_slice(&build_subpacket_header(
        ffxi_proto::map::c2s::COMBINE_ASK,
        9,
        sync,
    ));
    buf[6..8].copy_from_slice(&crystal.to_le_bytes());
    buf[8] = crystal_index;
    let materials = &materials[..materials.len().min(COMBINE_SLOTS)];
    buf[4] = combine_hash(crystal, materials);
    buf[9] = materials.len() as u8;
    for (slot, &(item_no, index)) in materials.iter().enumerate() {
        buf[0x0A + 2 * slot..0x0C + 2 * slot].copy_from_slice(&item_no.to_le_bytes());
        buf[0x1A + slot] = index;
    }
    buf
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_crystal_runs_hash_as_the_elemental_crystals() {
        let materials = [(688, 8)];
        for element in 0..CRYSTAL_RUN_LEN {
            let elemental = combine_hash(FIRST_CRYSTAL + element, &materials);
            for first in OTHER_CRYSTAL_RUNS {
                assert_eq!(combine_hash(first + element, &materials), elemental);
            }
        }
        let past_the_run = OTHER_CRYSTAL_RUNS[0] + CRYSTAL_RUN_LEN;
        assert_ne!(
            combine_hash(past_the_run, &materials),
            combine_hash(FIRST_CRYSTAL + CRYSTAL_RUN_LEN, &materials)
        );
    }
}
