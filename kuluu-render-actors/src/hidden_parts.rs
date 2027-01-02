//! Which parts of an actor's meshes its equipment hides.
//!
//! The occlude byte of each mesh hides part classes on the whole actor, whichever file the mesh is
//! from. See docs/charts/world-render-parts-hidden-by-equipment.md.

use ffxi_dat::skel_mesh::{MeshBuffer, SkelMesh};

/// The part classes that one occlude byte hides. A byte outside the table hides nothing.
const fn classes_hidden_by(occlude_type: u8) -> &'static [u8] {
    match occlude_type {
        0x02 => &[1],
        0x03 => &[1, 2],
        0x04 => &[1, 2, 3],
        0x05 => &[1, 2, 3, 4, 8],
        0x06 => &[1, 2, 3, 8],
        0x12 => &[5],
        0x22 => &[7],
        0x32 => &[6],
        _ => &[],
    }
}

/// The part classes that the meshes of one actor hide together, one bit per class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HiddenParts(u16);

impl HiddenParts {
    pub(crate) fn of(meshes: &[SkelMesh]) -> Self {
        Self::from_occlude_types(meshes.iter().map(|mesh| mesh.occlude_type))
    }

    fn from_occlude_types(types: impl IntoIterator<Item = u8>) -> Self {
        Self(
            types
                .into_iter()
                .flat_map(classes_hidden_by)
                .fold(0u16, |hidden, class| hidden | (1u16 << class)),
        )
    }

    pub(crate) fn hides(self, buffer: &MeshBuffer) -> bool {
        self.hides_class(buffer.render_properties.display_type_flag)
    }

    fn hides_class(self, class: u8) -> bool {
        self.0.checked_shr(u32::from(class)).unwrap_or(0) & 1 != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hidden_classes(types: &[u8]) -> Vec<u8> {
        let hidden = HiddenParts::from_occlude_types(types.iter().copied());
        (0..=u8::MAX).filter(|&c| hidden.hides_class(c)).collect()
    }

    #[test]
    fn each_occlude_byte_hides_its_classes() {
        let table: [(u8, &[u8]); 8] = [
            (0x02, &[1]),
            (0x03, &[1, 2]),
            (0x04, &[1, 2, 3]),
            (0x05, &[1, 2, 3, 4, 8]),
            (0x06, &[1, 2, 3, 8]),
            (0x12, &[5]),
            (0x22, &[7]),
            (0x32, &[6]),
        ];
        for (byte, classes) in table {
            assert_eq!(hidden_classes(&[byte]), classes, "{byte:#x}");
        }
    }

    #[test]
    fn other_occlude_bytes_hide_nothing() {
        // The unlisted bytes that shipped meshes carry.
        for byte in [
            0x00, 0x01, 0x0e, 0x11, 0x1e, 0x21, 0x2e, 0x31, 0x3c, 0x41, 0x49, 0x50, 0x51, 0x61,
            0xfe,
        ] {
            assert!(hidden_classes(&[byte]).is_empty(), "{byte:#x}");
        }
    }

    #[test]
    fn the_bytes_of_all_meshes_add_up() {
        assert_eq!(hidden_classes(&[0x02, 0x12, 0x00, 0x32]), [1, 5, 6]);
    }

    /// Model 172, file 1472: the knit hood, its hair and the rest of the body.
    #[test]
    fn a_knit_hood_hides_the_side_locks_and_keeps_the_fringe() {
        let hidden = HiddenParts::from_occlude_types([0x21, 0x00, 0x00, 0x11, 0x31, 0x03]);
        let hair = [2, 3, 1, 1, 4, 4];
        assert_eq!(
            hair.map(|class| hidden.hides_class(class)),
            [true, false, true, true, false, false]
        );
    }

    #[test]
    fn the_installed_knit_hood_hides_the_side_locks() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let loaded = crate::ffxi_actor_render::load_npc(&root, 1472).expect("load NPC model 172");
        let hidden = HiddenParts::of(&loaded.skel_meshes);
        let mut classes: Vec<(u8, bool)> = loaded
            .skel_meshes
            .iter()
            .flat_map(|mesh| &mesh.meshes)
            .map(|part| (part.render_properties.display_type_flag, hidden.hides(part)))
            .collect();
        classes.sort_unstable();
        classes.dedup();
        assert_eq!(
            classes,
            [(0, false), (1, true), (2, true), (3, false), (4, false)]
        );
    }
}
