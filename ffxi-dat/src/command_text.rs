//! Paired command text from the English resources identified by the A2 observations.

use crate::archive::DatRoot;
use crate::menu_text::MenuTextTable;
pub use crate::qualified_text::QualifiedTextError as CommandTextError;
use crate::qualified_text::{qualified_table, read_resource, ResourceSpec};

pub const COMMAND_NAMES_FILE_ID: u32 = 55701;
pub const COMMAND_HELP_FILE_ID: u32 = 55733;
pub const COMMAND_TEXT_ENTRY_COUNT: usize = 5888;

/// Weapon skill ids in the shared table, where an id is its own ordinal. Id 0
/// names no skill.
pub const WEAPON_SKILL_IDS: std::ops::Range<u16> = 1..256;

/// Original shared command ordinal, without a family or eligibility interpretation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandOrdinal(pub u16);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandTextEntry<'a> {
    pub name: &'a str,
    pub help: &'a str,
}

/// Both resources are validated before any paired entry becomes available.
#[derive(Debug, Clone)]
pub struct OriginalCommandTextTable {
    names: MenuTextTable,
    help: MenuTextTable,
}

// The fixed-row shape qualifies these assets. Installs may change entry text,
// as HorizonXI help does, without changing the ordinals.
const RESOURCES: [ResourceSpec; 2] = [
    ResourceSpec {
        file_id: COMMAND_NAMES_FILE_ID,
        stride: Some(80),
        count: COMMAND_TEXT_ENTRY_COUNT,
    },
    ResourceSpec {
        file_id: COMMAND_HELP_FILE_ID,
        stride: Some(256),
        count: COMMAND_TEXT_ENTRY_COUNT,
    },
];

impl OriginalCommandTextTable {
    pub fn open(root: &DatRoot) -> Result<Self, CommandTextError> {
        let names = read_resource(root, COMMAND_NAMES_FILE_ID)?;
        let help = read_resource(root, COMMAND_HELP_FILE_ID)?;
        Self::from_bytes(&names, &help)
    }

    /// Qualifies the resource pair by shape, without validating unrelated install files or behavior.
    pub fn from_bytes(names: &[u8], help: &[u8]) -> Result<Self, CommandTextError> {
        Self::with_specs(names, help, RESOURCES)
    }

    fn with_specs(
        names: &[u8],
        help: &[u8],
        specs: [ResourceSpec; 2],
    ) -> Result<Self, CommandTextError> {
        let names = qualified_table(names, specs[0])?;
        let help = qualified_table(help, specs[1])?;
        if names.len() != help.len() {
            return Err(CommandTextError::Shape {
                file_id: specs[1].file_id,
            });
        }
        Ok(Self { names, help })
    }

    /// Literal markers and empty strings remain entries; only absent ordinals return None.
    pub fn entry(&self, ordinal: CommandOrdinal) -> Option<CommandTextEntry<'_>> {
        Some(CommandTextEntry {
            name: self.names.get(ordinal.0)?,
            help: self.help.get(ordinal.0)?,
        })
    }

    /// The named weapon skills by id, in id order. A nameless slot holds "."
    /// or nothing and is left out.
    pub fn weapon_skill_names(&self) -> impl Iterator<Item = (u16, &str)> {
        WEAPON_SKILL_IDS.filter_map(|id| {
            let name = self.names.get(id)?;
            (!name.is_empty() && name != ".").then_some((id, name))
        })
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_item_text::{ENTRY_COUNT_OFFSET, ENTRY_SIZE_OFFSET, HEADER_SIZE_OFFSET, MAGIC};

    fn fixed_table(texts: &[&str], stride: usize) -> Vec<u8> {
        let mut bytes = vec![0; 0x40];
        bytes[..8].copy_from_slice(MAGIC);
        for (offset, value) in [
            (HEADER_SIZE_OFFSET, 0x40),
            (ENTRY_SIZE_OFFSET, stride),
            (ENTRY_COUNT_OFFSET, texts.len()),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes());
        }
        for text in texts {
            let mut entry = vec![0; stride];
            entry[..4].copy_from_slice(&1u32.to_le_bytes());
            entry[4..8].copy_from_slice(&12u32.to_le_bytes());
            entry[40..40 + text.len()].copy_from_slice(text.as_bytes());
            bytes.extend(entry);
        }
        bytes
    }

    fn spec(count: usize, stride: usize, file_id: u32) -> ResourceSpec {
        ResourceSpec {
            count,
            stride: Some(stride),
            file_id,
        }
    }

    #[test]
    fn qualified_pair_preserves_ordinals_duplicate_names_and_literal_markers() {
        let names = fixed_table(&["Twin", "Twin", ".", "#23", ""], 80);
        let help = fixed_table(&["First", "Second", ".", "#23", ""], 96);
        let a = spec(5, 80, COMMAND_NAMES_FILE_ID);
        let b = spec(5, 96, COMMAND_HELP_FILE_ID);
        let table = OriginalCommandTextTable::with_specs(&names, &help, [a, b]).unwrap();
        assert_eq!(table.len(), 5);
        assert!(!table.is_empty());
        for (ordinal, name, help) in [
            (0, "Twin", "First"),
            (1, "Twin", "Second"),
            (2, ".", "."),
            (3, "#23", "#23"),
            (4, "", ""),
        ] {
            assert_eq!(
                table.entry(CommandOrdinal(ordinal)),
                Some(CommandTextEntry { name, help })
            );
        }
        assert_eq!(table.entry(CommandOrdinal(5)), None);
        assert_eq!(table.entry(CommandOrdinal(u16::MAX)), None);
    }

    #[test]
    fn shape_and_pair_failures_are_explicit_and_changed_text_is_admitted() {
        let names = fixed_table(&["Name"], 80);
        let help = fixed_table(&["Help"], 96);
        let a = spec(1, 80, COMMAND_NAMES_FILE_ID);
        let b = spec(1, 96, COMMAND_HELP_FILE_ID);
        assert!(matches!(
            OriginalCommandTextTable::from_bytes(&names, &help),
            Err(CommandTextError::Shape {
                file_id: COMMAND_NAMES_FILE_ID
            })
        ));
        let changed = fixed_table(&["Changed help"], 96);
        let table = OriginalCommandTextTable::with_specs(&names, &changed, [a, b]).unwrap();
        assert_eq!(
            table.entry(CommandOrdinal(0)),
            Some(CommandTextEntry {
                name: "Name",
                help: "Changed help"
            })
        );
        assert!(matches!(
            OriginalCommandTextTable::with_specs(&names, &[], [a, b]),
            Err(CommandTextError::Shape {
                file_id: COMMAND_HELP_FILE_ID
            })
        ));
        for malformed in [names[..names.len() - 1].to_vec(), vec![0; names.len()]] {
            assert!(matches!(
                qualified_table(&malformed, a),
                Err(CommandTextError::Shape { .. })
            ));
        }
        let mut malformed = names.clone();
        malformed[0] ^= 1;
        assert!(matches!(
            qualified_table(&malformed, a),
            Err(CommandTextError::Parse { .. })
        ));
        let names2 = fixed_table(&["One", "Two"], 80);
        let a2 = spec(2, 80, COMMAND_NAMES_FILE_ID);
        assert!(matches!(
            OriginalCommandTextTable::with_specs(&names2, &help, [a2, b]),
            Err(CommandTextError::Shape {
                file_id: COMMAND_HELP_FILE_ID
            })
        ));
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with an install's command text pair"]
    fn canonical_command_text_pair_has_observed_names_and_help() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let table = OriginalCommandTextTable::open(&root).unwrap();
        assert_eq!(table.len(), COMMAND_TEXT_ENTRY_COUNT);
        for (ordinal, name, help) in [
            (
                528,
                "Mighty Strikes",
                "Turns all melee attacks into critical hits.",
            ),
            (
                32,
                "Fast Blade",
                "Delivers a twofold attack. Damage varies with TP. Skillchain attribute: Scission",
            ),
            (
                1559,
                "Martial Arts",
                "Increases speed of hand-to-hand attacks.",
            ),
        ] {
            assert_eq!(
                table.entry(CommandOrdinal(ordinal)),
                Some(CommandTextEntry { name, help })
            );
        }
    }
}
