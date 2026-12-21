//! Augment description format strings from the client's augment `d_msg`
//! table (`ROM/220/58.DAT`, file id 55692 on game 30261102_0).
//!
//! docs/augment-text-client-data-20261202.md section 1 records the table:
//! 2048 entries, each a format with its own sign, unit and trailing space.
//! Entry 0 is a line break, 0x7FF is `[Trial %d]`, and 0x67F..0x68E name
//! equipment slots.

use crate::{menu_text::MenuTextTable, DatRoot};

/// VTABLE/FTABLE file id of the augment format table (`ROM/220/58.DAT`).
pub const AUGMENT_TEXT_FILE_ID: u32 = 55692;

/// Format strings indexed by the string id an augment token carries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AugmentText {
    formats: MenuTextTable,
}

impl AugmentText {
    pub fn open(root: &DatRoot) -> Self {
        Self {
            formats: MenuTextTable::open_from_root(root, AUGMENT_TEXT_FILE_ID),
        }
    }

    /// The format at `string_id`, such as `HP%+d ` or `[Trial %d]`.
    pub fn format(&self, string_id: u16) -> Option<&str> {
        self.formats.get(string_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn augment_text_reads_the_installed_format_table() {
        let Some(root) = crate::archive::open_test_install() else {
            return;
        };
        // MenuTextTable only opens clients whose d_msg entry indices are
        // observed (menu_text::MENU_TEXT_CLIENTS).
        if !crate::archive::is_retail_test_install(&root) {
            return;
        }
        let table = AugmentText::open(&root);
        assert_eq!(table.format(0x009), Some("HP%+d "));
        assert_eq!(table.format(0x00A), Some("MP%+d "));
        assert_eq!(table.format(0x012), Some("Accuracy%+d "));
        assert_eq!(table.format(0x014), Some("Rng. Acc.%+d "));
        assert_eq!(table.format(0x01A), Some("Critical hit rate %+d%% "));
        assert_eq!(table.format(0x01D), Some("Enmity%+d"));
        assert_eq!(table.format(0x02F), Some("DMG:%+d%% "));
        assert_eq!(table.format(0x67F), Some("Main Wpn:"));
        assert_eq!(table.format(0x28B), Some("Savage Blade: "));
        assert_eq!(table.format(0x7FE), Some("???"));
        assert_eq!(table.format(0x7FF), Some("[Trial %d]"));
    }
}
