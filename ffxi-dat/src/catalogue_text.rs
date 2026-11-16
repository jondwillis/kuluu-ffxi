//! English catalogue help and header literals from independently qualified text resources.

use crate::archive::DatRoot;
use crate::menu_text::{parse_menu_text, MenuTextTable};
pub use crate::qualified_text::QualifiedTextError as CatalogueTextError;
use crate::qualified_text::{digest, read_resource};

pub const CATALOGUE_HELP_FILE_ID: u32 = 55651;
pub const CATALOGUE_HEADERS_FILE_ID: u32 = 55652;
const HELP_SHA256: &[&str] = &[
    "9a9e84766a959ca2d5641d06f8b12aeeab8be7c8babf74bf31d958ad46139fec",
    "29de04d74f67ec7c6c2f041fc9e25925ce8f7f0497fed0abc59bfd51f87ad38b",
];
const HEADERS_SHA256: &[&str] = &[
    "ac0aa1aff5bf77e1d4bb8c84141b4e302616d9cf98c75a263ea9ba16a3e9aeb0",
    "ebd5bea49e55e89c74b19309c60f2835fad0f6fc089846838cc8fb9a57cc8217",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CatalogueCategoryHelp {
    WhiteMagic,
    BlackMagic,
    Songs,
    Ninjutsu,
    Summoning,
    BlueMagic,
    Geomancy,
    Trust,
    JobTraits,
    JobAbilities,
    WeaponSkills,
    RangedAttack,
    Mount,
    PetCommand,
}
impl CatalogueCategoryHelp {
    pub const ALL: [Self; 14] = [
        Self::WhiteMagic,
        Self::BlackMagic,
        Self::Songs,
        Self::Ninjutsu,
        Self::Summoning,
        Self::BlueMagic,
        Self::Geomancy,
        Self::Trust,
        Self::JobTraits,
        Self::JobAbilities,
        Self::WeaponSkills,
        Self::RangedAttack,
        Self::Mount,
        Self::PetCommand,
    ];
    fn index(self) -> u16 {
        match self {
            Self::WhiteMagic => 303,
            Self::BlackMagic => 304,
            Self::Songs => 305,
            Self::Ninjutsu => 306,
            Self::Summoning => 307,
            Self::BlueMagic => 637,
            Self::Geomancy => 698,
            Self::Trust => 718,
            Self::JobTraits => 279,
            Self::JobAbilities => 280,
            Self::WeaponSkills => 281,
            Self::RangedAttack => 282,
            Self::Mount => 996,
            Self::PetCommand => 505,
        }
    }
}

/// Help lines of the quick Commands list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WorldCommandsHelp {
    Chat,
    /// Chat with a player selected.
    ChatTell,
    Magic,
    Abilities,
    Trust,
    Items,
    Attack,
    /// Attack while riding.
    AttackMounted,
    SwitchTarget,
    Disengage,
    Trade,
    /// Check on a player.
    CheckEquipment,
    /// Check on an enemy.
    CheckStrength,
    Fish,
    Dig,
    Dismount,
    /// The row shown while the party's treasure pool holds items.
    Treasure,
}
impl WorldCommandsHelp {
    pub const ALL: [Self; 17] = [
        Self::Chat,
        Self::ChatTell,
        Self::Magic,
        Self::Abilities,
        Self::Trust,
        Self::Items,
        Self::Attack,
        Self::AttackMounted,
        Self::SwitchTarget,
        Self::Disengage,
        Self::Trade,
        Self::CheckEquipment,
        Self::CheckStrength,
        Self::Fish,
        Self::Dig,
        Self::Dismount,
        Self::Treasure,
    ];
    fn index(self) -> u16 {
        match self {
            Self::Chat => 105,
            Self::ChatTell => 23,
            Self::Magic => 360,
            // The reference shows this line on the row. The line at the row's
            // descriptor id, 359, is "Use an ability."
            Self::Abilities => 24,
            Self::Trust => 718,
            Self::Items => 26,
            Self::Attack => 31,
            Self::AttackMounted => 39,
            Self::SwitchTarget => 37,
            Self::Disengage => 32,
            Self::Trade => 38,
            Self::CheckEquipment => 29,
            Self::CheckStrength => 30,
            Self::Fish => 34,
            Self::Dig => 35,
            Self::Dismount => 36,
            Self::Treasure => 27,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CatalogueHeaderLiteral {
    Abilities,
    MagicList,
    /// The literal exists; no opened catalogue surface is assigned to it.
    Magic,
}
impl CatalogueHeaderLiteral {
    pub const ALL: [Self; 3] = [Self::Abilities, Self::MagicList, Self::Magic];
    fn index(self) -> u16 {
        match self {
            Self::Abilities => 68,
            Self::MagicList => 76,
            Self::Magic => 77,
        }
    }
}

#[derive(Debug)]
pub enum CatalogueTextLookupError<'a> {
    Resource(&'a CatalogueTextError),
    MissingEntry { file_id: u32, index: u16 },
}

/// A failed help resource does not invalidate the independently qualified headers, or the reverse.
#[derive(Debug)]
pub struct OriginalCatalogueTextResources {
    help: Result<MenuTextTable, CatalogueTextError>,
    headers: Result<MenuTextTable, CatalogueTextError>,
}
fn qualified(
    bytes: &[u8],
    file_id: u32,
    accepted: &[&str],
) -> Result<MenuTextTable, CatalogueTextError> {
    let sha256 = digest(bytes);
    if !accepted.contains(&sha256.as_str()) {
        return Err(CatalogueTextError::WrongResource { file_id, sha256 });
    }
    parse_menu_text(bytes).map_err(|source| CatalogueTextError::Parse { file_id, source })
}
fn lookup(
    table: &Result<MenuTextTable, CatalogueTextError>,
    file_id: u32,
    index: u16,
) -> Result<&str, CatalogueTextLookupError<'_>> {
    table
        .as_ref()
        .map_err(CatalogueTextLookupError::Resource)?
        .get(index)
        .ok_or(CatalogueTextLookupError::MissingEntry { file_id, index })
}
impl OriginalCatalogueTextResources {
    /// Resource hashes qualify only these assets, independent of the install's profile name.
    pub fn open(root: &DatRoot) -> Self {
        let help = read_resource(root, CATALOGUE_HELP_FILE_ID)
            .and_then(|bytes| qualified(&bytes, CATALOGUE_HELP_FILE_ID, HELP_SHA256));
        let headers = read_resource(root, CATALOGUE_HEADERS_FILE_ID)
            .and_then(|bytes| qualified(&bytes, CATALOGUE_HEADERS_FILE_ID, HEADERS_SHA256));
        Self { help, headers }
    }
    pub fn from_bytes(help: &[u8], headers: &[u8]) -> Self {
        Self {
            help: qualified(help, CATALOGUE_HELP_FILE_ID, HELP_SHA256),
            headers: qualified(headers, CATALOGUE_HEADERS_FILE_ID, HEADERS_SHA256),
        }
    }
    #[cfg(test)]
    fn with_hashes(help: &[u8], headers: &[u8], help_hash: &str, header_hash: &str) -> Self {
        Self {
            help: qualified(help, CATALOGUE_HELP_FILE_ID, &[help_hash]),
            headers: qualified(headers, CATALOGUE_HEADERS_FILE_ID, &[header_hash]),
        }
    }
    /// Empty literals remain present; missing indices and rejected resources remain distinct.
    pub fn help(
        &self,
        category: CatalogueCategoryHelp,
    ) -> Result<&str, CatalogueTextLookupError<'_>> {
        lookup(&self.help, CATALOGUE_HELP_FILE_ID, category.index())
    }
    pub fn world_commands_help(
        &self,
        row: WorldCommandsHelp,
    ) -> Result<&str, CatalogueTextLookupError<'_>> {
        lookup(&self.help, CATALOGUE_HELP_FILE_ID, row.index())
    }
    pub fn header(
        &self,
        header: CatalogueHeaderLiteral,
    ) -> Result<&str, CatalogueTextLookupError<'_>> {
        lookup(&self.headers, CATALOGUE_HEADERS_FILE_ID, header.index())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_item_text::{
        ENTRY_COUNT_OFFSET, ENTRY_SIZE_OFFSET, HEADER_SIZE_OFFSET, INDEX_SIZE_OFFSET, MAGIC,
    };

    fn indexed(count: usize, values: &[(usize, &str)]) -> Vec<u8> {
        let mut bytes = vec![0; 0x40];
        bytes[..8].copy_from_slice(MAGIC);
        for (offset, value) in [
            (HEADER_SIZE_OFFSET, 0x40),
            (INDEX_SIZE_OFFSET, count * 8),
            (ENTRY_SIZE_OFFSET, 0),
            (ENTRY_COUNT_OFFSET, count),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&(value as u32).to_le_bytes());
        }
        let mut index = Vec::new();
        let mut body = Vec::new();
        for id in 0..count {
            let text = values
                .iter()
                .find_map(|&(index, text)| (index == id).then_some(text))
                .unwrap_or("");
            let mut entry = vec![0; 40];
            entry[..4].copy_from_slice(&1u32.to_le_bytes());
            entry[4..8].copy_from_slice(&12u32.to_le_bytes());
            entry.extend_from_slice(text.as_bytes());
            entry.push(0);
            while !entry.len().is_multiple_of(4) {
                entry.push(0);
            }
            index.extend_from_slice(&(body.len() as u32).to_le_bytes());
            index.extend_from_slice(&(entry.len() as u32).to_le_bytes());
            body.extend_from_slice(&entry);
        }
        bytes.extend_from_slice(&index);
        bytes.extend_from_slice(&body);
        bytes
    }
    #[test]
    fn world_commands_help_reads_its_own_rows_without_changing_category_lookup() {
        let help = indexed(
            719,
            &[
                (105, "Chat"),
                (360, "Magic"),
                (24, "Abilities"),
                (718, "Trust"),
                (26, "Items"),
                (303, "White"),
            ],
        );
        let headers = indexed(78, &[(76, "Magic List")]);
        let resources = OriginalCatalogueTextResources::with_hashes(
            &help,
            &headers,
            &digest(&help),
            &digest(&headers),
        );
        for (row, expected) in [
            (WorldCommandsHelp::Chat, "Chat"),
            (WorldCommandsHelp::Magic, "Magic"),
            (WorldCommandsHelp::Abilities, "Abilities"),
            (WorldCommandsHelp::Trust, "Trust"),
            (WorldCommandsHelp::Items, "Items"),
        ] {
            assert_eq!(resources.world_commands_help(row).unwrap(), expected);
        }
        assert_eq!(
            resources.help(CatalogueCategoryHelp::WhiteMagic).unwrap(),
            "White"
        );
        assert_eq!(
            resources.header(CatalogueHeaderLiteral::MagicList).unwrap(),
            "Magic List"
        );
    }

    #[test]
    fn indexed_resources_fail_independently_and_do_not_require_fixed_rows() {
        let help = indexed(
            997,
            &[(303, "White help"), (637, "A long blue help literal.")],
        );
        let headers = indexed(78, &[(68, "Abilities"), (76, "Magic List"), (77, "Magic")]);
        let help_hash = digest(&help);
        let header_hash = digest(&headers);
        let good =
            OriginalCatalogueTextResources::with_hashes(&help, &headers, &help_hash, &header_hash);
        assert_eq!(
            good.help(CatalogueCategoryHelp::WhiteMagic).unwrap(),
            "White help"
        );
        assert_eq!(
            good.help(CatalogueCategoryHelp::BlueMagic).unwrap(),
            "A long blue help literal."
        );
        assert_eq!(
            good.header(CatalogueHeaderLiteral::MagicList).unwrap(),
            "Magic List"
        );
        let bad_header =
            OriginalCatalogueTextResources::with_hashes(&help, b"wrong", &help_hash, &header_hash);
        assert_eq!(
            bad_header.help(CatalogueCategoryHelp::WhiteMagic).unwrap(),
            "White help"
        );
        assert!(matches!(
            bad_header.header(CatalogueHeaderLiteral::MagicList),
            Err(CatalogueTextLookupError::Resource(
                CatalogueTextError::WrongResource {
                    file_id: CATALOGUE_HEADERS_FILE_ID,
                    ..
                }
            ))
        ));
        let bad_help = OriginalCatalogueTextResources::with_hashes(
            b"wrong",
            &headers,
            &help_hash,
            &header_hash,
        );
        assert!(matches!(
            bad_help.help(CatalogueCategoryHelp::WhiteMagic),
            Err(CatalogueTextLookupError::Resource(
                CatalogueTextError::WrongResource {
                    file_id: CATALOGUE_HELP_FILE_ID,
                    ..
                }
            ))
        ));
        assert_eq!(
            bad_help.header(CatalogueHeaderLiteral::Abilities).unwrap(),
            "Abilities"
        );
    }
    #[test]
    fn missing_index_empty_literal_and_parse_error_are_separate() {
        let help = indexed(304, &[(303, "")]);
        let headers = indexed(77, &[(76, "")]);
        let table = OriginalCatalogueTextResources::with_hashes(
            &help,
            &headers,
            &digest(&help),
            &digest(&headers),
        );
        assert_eq!(table.help(CatalogueCategoryHelp::WhiteMagic).unwrap(), "");
        assert!(matches!(
            table.help(CatalogueCategoryHelp::BlackMagic),
            Err(CatalogueTextLookupError::MissingEntry {
                file_id: CATALOGUE_HELP_FILE_ID,
                index: 304
            })
        ));
        assert_eq!(table.header(CatalogueHeaderLiteral::MagicList).unwrap(), "");
        assert!(matches!(
            table.header(CatalogueHeaderLiteral::Magic),
            Err(CatalogueTextLookupError::MissingEntry {
                file_id: CATALOGUE_HEADERS_FILE_ID,
                index: 77
            })
        ));
        let mut malformed = help.clone();
        malformed.truncate(64 + 304 * 8);
        let rejected = OriginalCatalogueTextResources::with_hashes(
            &malformed,
            &headers,
            &digest(&malformed),
            &digest(&headers),
        );
        assert!(matches!(
            rejected.help(CatalogueCategoryHelp::WhiteMagic),
            Err(CatalogueTextLookupError::Resource(
                CatalogueTextError::Parse {
                    file_id: CATALOGUE_HELP_FILE_ID,
                    ..
                }
            ))
        ));
        assert_eq!(
            rejected.header(CatalogueHeaderLiteral::MagicList).unwrap(),
            ""
        );
    }
    #[test]
    fn public_resource_identity_rejects_unqualified_bytes_before_parsing() {
        let resources = OriginalCatalogueTextResources::from_bytes(b"not help", b"not headers");
        for key in CatalogueCategoryHelp::ALL {
            assert!(matches!(
                resources.help(key),
                Err(CatalogueTextLookupError::Resource(
                    CatalogueTextError::WrongResource {
                        file_id: CATALOGUE_HELP_FILE_ID,
                        ..
                    }
                ))
            ));
        }
        for key in CatalogueHeaderLiteral::ALL {
            assert!(matches!(
                resources.header(key),
                Err(CatalogueTextLookupError::Resource(
                    CatalogueTextError::WrongResource {
                        file_id: CATALOGUE_HEADERS_FILE_ID,
                        ..
                    }
                ))
            ));
        }
    }
    #[test]
    #[ignore = "requires explicit FFXI_DAT_PATH with the qualified catalogue text assets"]
    fn canonical_catalogue_text_has_all_fourteen_hints_and_three_distinct_headers() {
        let root = DatRoot::open(std::env::var_os("FFXI_DAT_PATH").expect("set FFXI_DAT_PATH"))
            .unwrap()
            .with_overlays(Vec::new());
        let resources = OriginalCatalogueTextResources::open(&root);
        for (key,literal) in [
            (CatalogueCategoryHelp::WhiteMagic,"View list of white magic."),
            (CatalogueCategoryHelp::BlackMagic,"View list of black magic."),
            (CatalogueCategoryHelp::Songs,"View list of bard songs."),
            (CatalogueCategoryHelp::Ninjutsu,"View list of ninjutsu."),
            (CatalogueCategoryHelp::Summoning,"View list of summoning magic."),
            (CatalogueCategoryHelp::BlueMagic,"View list of blue magic. Exceeding certain values (8/16/24) allows the bestowal of Job Trait effects."),
            (CatalogueCategoryHelp::Geomancy,"View list of geomancy."),
            (CatalogueCategoryHelp::Trust,"Display a list of Trust magic."),
            (CatalogueCategoryHelp::JobTraits,"View bonuses and other traits of current jobs."),
            (CatalogueCategoryHelp::JobAbilities,"Activate special abilities of current jobs."),
            (CatalogueCategoryHelp::WeaponSkills,"Use TP to perform special attacks associated with equipped weapon type."),
            (CatalogueCategoryHelp::RangedAttack,"Attack current target with ranged weapon."),
            (CatalogueCategoryHelp::Mount,"Call forth your mount."),
            (CatalogueCategoryHelp::PetCommand,"Issue command to pet monster."),
        ] {assert_eq!(resources.help(key).unwrap(),literal,"{key:?}");}
        for (key, literal) in [
            (CatalogueHeaderLiteral::Abilities, "Abilities"),
            (CatalogueHeaderLiteral::MagicList, "Magic List"),
            (CatalogueHeaderLiteral::Magic, "Magic"),
        ] {
            assert_eq!(resources.header(key).unwrap(), literal, "{key:?}");
        }
    }
}
