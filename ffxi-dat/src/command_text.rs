//! Paired command text from the exact English resources identified by the A2 observations.

use std::path::PathBuf;

use sha2::{Digest, Sha256};

use crate::archive::DatRoot;
use crate::key_item_text::{
    read_u32_le, KeyItemTextError, ENTRY_COUNT_OFFSET, ENTRY_SIZE_OFFSET, HEADER_SIZE_OFFSET,
    INDEX_SIZE_OFFSET,
};
use crate::menu_text::{parse_menu_text, MenuTextTable};

pub const COMMAND_NAMES_FILE_ID: u32 = 55701;
pub const COMMAND_HELP_FILE_ID: u32 = 55733;
pub const COMMAND_TEXT_ENTRY_COUNT: usize = 5888;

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

#[derive(Debug, thiserror::Error)]
pub enum CommandTextError {
    #[error("cannot resolve command text file ID {file_id}: {source}")]
    Resolve {
        file_id: u32,
        #[source]
        source: crate::DatError,
    },
    #[error("cannot read command text file ID {file_id} at {}: {source}", path.display())]
    Read {
        file_id: u32,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("command text file ID {file_id} has unqualified SHA256 {sha256}")]
    WrongResource { file_id: u32, sha256: String },
    #[error("command text file ID {file_id} has an unsupported fixed-row shape")]
    Shape { file_id: u32 },
    #[error("cannot decode command text file ID {file_id}: {source}")]
    Parse {
        file_id: u32,
        #[source]
        source: KeyItemTextError,
    },
}

#[derive(Clone, Copy)]
struct ResourceSpec<'a> {
    file_id: u32,
    sha256: &'a str,
    stride: usize,
    count: usize,
}

// Resource identity qualifies only these assets, independent of the install's profile name.
const RESOURCES: [ResourceSpec<'static>; 2] = [
    ResourceSpec {
        file_id: COMMAND_NAMES_FILE_ID,
        sha256: "8cdddf5a38b7393b9fc5e02672a10bca5f1eedec1a15764d18c80be811732e3c",
        stride: 80,
        count: COMMAND_TEXT_ENTRY_COUNT,
    },
    ResourceSpec {
        file_id: COMMAND_HELP_FILE_ID,
        sha256: "9acff14604595107645c72975685f8de724d7295ee00af21dafbc3672b7f7d39",
        stride: 256,
        count: COMMAND_TEXT_ENTRY_COUNT,
    },
];

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn qualified_table(
    bytes: &[u8],
    spec: ResourceSpec<'_>,
) -> Result<MenuTextTable, CommandTextError> {
    let sha256 = digest(bytes);
    if sha256 != spec.sha256 {
        return Err(CommandTextError::WrongResource {
            file_id: spec.file_id,
            sha256,
        });
    }
    let header = read_u32_le(bytes, HEADER_SIZE_OFFSET).map(|v| v as usize);
    let fixed_size = spec
        .count
        .checked_mul(spec.stride)
        .and_then(|size| header.and_then(|header| header.checked_add(size)));
    if header != Some(0x40)
        || read_u32_le(bytes, INDEX_SIZE_OFFSET) != Some(0)
        || read_u32_le(bytes, ENTRY_SIZE_OFFSET).map(|v| v as usize) != Some(spec.stride)
        || read_u32_le(bytes, ENTRY_COUNT_OFFSET).map(|v| v as usize) != Some(spec.count)
        || fixed_size != Some(bytes.len())
    {
        return Err(CommandTextError::Shape {
            file_id: spec.file_id,
        });
    }
    parse_menu_text(bytes).map_err(|source| CommandTextError::Parse {
        file_id: spec.file_id,
        source,
    })
}

impl OriginalCommandTextTable {
    pub fn open(root: &DatRoot) -> Result<Self, CommandTextError> {
        let read = |file_id| {
            let location = root
                .resolve(file_id)
                .map_err(|source| CommandTextError::Resolve { file_id, source })?;
            let path = location.path_under(root);
            std::fs::read(&path).map_err(|source| CommandTextError::Read {
                file_id,
                path,
                source,
            })
        };
        let names = read(COMMAND_NAMES_FILE_ID)?;
        let help = read(COMMAND_HELP_FILE_ID)?;
        Self::from_bytes(&names, &help)
    }

    /// Qualifies the exact resource pair, without validating unrelated install files or behavior.
    pub fn from_bytes(names: &[u8], help: &[u8]) -> Result<Self, CommandTextError> {
        Self::with_specs(names, help, RESOURCES)
    }

    fn with_specs(
        names: &[u8],
        help: &[u8],
        specs: [ResourceSpec<'_>; 2],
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
    use crate::key_item_text::MAGIC;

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

    fn spec(
        bytes: &[u8],
        count: usize,
        stride: usize,
        file_id: u32,
    ) -> (String, usize, usize, u32) {
        (digest(bytes), count, stride, file_id)
    }

    fn expected(spec: &(String, usize, usize, u32)) -> ResourceSpec<'_> {
        ResourceSpec {
            sha256: &spec.0,
            count: spec.1,
            stride: spec.2,
            file_id: spec.3,
        }
    }

    #[test]
    fn qualified_pair_preserves_ordinals_duplicate_names_and_literal_markers() {
        let names = fixed_table(&["Twin", "Twin", ".", "#23", ""], 80);
        let help = fixed_table(&["First", "Second", ".", "#23", ""], 96);
        let a = spec(&names, 5, 80, COMMAND_NAMES_FILE_ID);
        let b = spec(&help, 5, 96, COMMAND_HELP_FILE_ID);
        let table =
            OriginalCommandTextTable::with_specs(&names, &help, [expected(&a), expected(&b)])
                .unwrap();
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
    fn resource_hash_shape_and_pair_failures_are_explicit() {
        let names = fixed_table(&["Name"], 80);
        let help = fixed_table(&["Help"], 96);
        let a = spec(&names, 1, 80, COMMAND_NAMES_FILE_ID);
        let b = spec(&help, 1, 96, COMMAND_HELP_FILE_ID);
        assert!(matches!(
            OriginalCommandTextTable::from_bytes(&names, &help),
            Err(CommandTextError::WrongResource {
                file_id: COMMAND_NAMES_FILE_ID,
                ..
            })
        ));
        let mut changed = help.clone();
        changed[40] ^= 1;
        assert!(matches!(
            OriginalCommandTextTable::with_specs(&names, &changed, [expected(&a), expected(&b)]),
            Err(CommandTextError::WrongResource {
                file_id: COMMAND_HELP_FILE_ID,
                ..
            })
        ));
        assert!(matches!(
            OriginalCommandTextTable::with_specs(&names, &[], [expected(&a), expected(&b)]),
            Err(CommandTextError::WrongResource {
                file_id: COMMAND_HELP_FILE_ID,
                ..
            })
        ));
        for malformed in [names[..names.len() - 1].to_vec(), vec![0; names.len()]] {
            let a = spec(&malformed, 1, 80, COMMAND_NAMES_FILE_ID);
            assert!(matches!(
                qualified_table(&malformed, expected(&a)),
                Err(CommandTextError::Shape { .. })
            ));
        }
        let mut malformed = names.clone();
        malformed[0] ^= 1;
        let a = spec(&malformed, 1, 80, COMMAND_NAMES_FILE_ID);
        assert!(matches!(
            qualified_table(&malformed, expected(&a)),
            Err(CommandTextError::Parse { .. })
        ));
        let names2 = fixed_table(&["One", "Two"], 80);
        let a2 = spec(&names2, 2, 80, COMMAND_NAMES_FILE_ID);
        assert!(matches!(
            OriginalCommandTextTable::with_specs(&names2, &help, [expected(&a2), expected(&b)]),
            Err(CommandTextError::Shape {
                file_id: COMMAND_HELP_FILE_ID
            })
        ));
    }

    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified A2 assets"]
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
