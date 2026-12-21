//! Pins which cloth models (`f3 & 0x7f == 1`) the baseline motion queue can admit.
//! Found by `examples/cloth-motion-scan.rs` over the whole install. Self-skips without one.

use ffxi_dat::archive::open_test_install;
use ffxi_dat::chunk::walk_tree;
use ffxi_dat::datid::DatId;
use ffxi_dat::skel_mesh;

const KIND_SKEL_MESH: u8 = 0x2A;

/// DATs whose every cloth resource carries a motion membership.
const ADMITTED: [u32; 23] = [
    1366, 1367, 1370, 1371, 1373, 1378, 1571, 1574, 1575, 1688, 1689, 2008, 2010, 2020, 2114, 2115,
    2116, 2117, 51795, 53005, 53108, 53171, 53174,
];
/// DATs whose cloth block does not parse (a list runs past the body or names a missing vertex),
/// so the actor stays refused.
const UNPARSED: [u32; 5] = [1368, 1943, 2009, 2011, 101879];

fn cloth_memberships(file_id: u32) -> Option<Vec<Option<Vec<u16>>>> {
    let root = open_test_install()?;
    let loc = root.resolve(file_id).expect("DAT resolves");
    let bytes = std::fs::read(root.path_of(&loc)).expect("DAT reads");
    let tree = walk_tree(&bytes);
    let mut found = Vec::new();
    let mut stack: Vec<_> = tree.children.iter().collect();
    while let Some(node) = stack.pop() {
        let c = &node.chunk;
        if c.kind == KIND_SKEL_MESH && c.data.len() > 2 && c.data[2] & 0x7f == 1 {
            found.push(skel_mesh::parse(DatId::from_name(&c.name), c.data).motion_membership);
        }
        stack.extend(node.children.iter());
    }
    Some(found)
}

#[test]
fn cloth_models_are_admitted_through_their_skin_joints() {
    for file_id in ADMITTED {
        let Some(found) = cloth_memberships(file_id) else {
            return;
        };
        assert!(!found.is_empty(), "DAT {file_id} has a cloth mesh");
        assert!(
            found
                .iter()
                .all(|m| m.as_ref().is_some_and(|joints| !joints.is_empty())),
            "DAT {file_id}: every cloth mesh has a membership"
        );
    }
}

#[test]
fn unparsed_cloth_blocks_stay_unadmitted() {
    for file_id in UNPARSED {
        let Some(found) = cloth_memberships(file_id) else {
            return;
        };
        assert!(
            found.iter().all(Option::is_none),
            "DAT {file_id}: a cloth block that parses is now admitted; move it to ADMITTED"
        );
    }
}
