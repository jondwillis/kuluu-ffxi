//! Item detail text that the client builds from an item's extdata
//! (docs/extdata-detail-builders-20261202.md): the page lines and the one-line
//! summary. Strings come from the installed client's tables.

use crate::{augment_text::AugmentText, menu_text::MenuTextTable, DatRoot};
use ffxi_proto::decode::{takes_augments, DETAIL_EXTDATA_LEN, EVOLITH_ITEM};

/// VTABLE/FTABLE file id of the rank summary formats (`ROM/187/69.DAT`).
pub const RANK_FORMAT_FILE_ID: u32 = 55688;
/// VTABLE/FTABLE file id of the world names (`ROM/333/34.DAT`).
pub const WORLD_NAME_FILE_ID: u32 = 55680;

/// What one item instance adds to its detail card.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DetailText {
    /// Lines of the description page.
    pub page: Vec<String>,
    /// The summary field, without the angle brackets the card puts round it.
    pub summary: Option<String>,
}

/// The client string tables the builders read.
pub trait DetailStrings {
    /// A token format of the augment table (DAT 55692).
    fn token(&self, id: u16) -> Option<&str>;
    /// A rank summary format (DAT 55688).
    fn rank_format(&self, id: u16) -> Option<&str>;
    /// A world name (DAT 55680).
    fn world(&self, index: u16) -> Option<&str>;
}

/// The installed client's string tables.
#[derive(Debug, Default)]
pub struct DetailData {
    augments: AugmentText,
    rank_formats: MenuTextTable,
    worlds: MenuTextTable,
}

impl DetailData {
    pub fn open(root: &DatRoot) -> Self {
        Self {
            augments: AugmentText::open(root),
            rank_formats: MenuTextTable::open_from_root(root, RANK_FORMAT_FILE_ID),
            worlds: MenuTextTable::open_from_root(root, WORLD_NAME_FILE_ID),
        }
    }

    /// The text for one instance, or `None` when its extdata has no builder of
    /// its own. `element` draws the element icon of an element index.
    pub fn detail(
        &self,
        item_no: u16,
        item_type: u8,
        extdata: &[u8; DETAIL_EXTDATA_LEN],
        element: &dyn Fn(u8) -> String,
    ) -> Option<DetailText> {
        detail_text(self, item_no, item_type, extdata, element)
    }
}

impl DetailStrings for DetailData {
    fn token(&self, id: u16) -> Option<&str> {
        self.augments.format(id)
    }

    fn rank_format(&self, id: u16) -> Option<&str> {
        self.rank_formats.get(id)
    }

    fn world(&self, index: u16) -> Option<&str> {
        self.worlds.get(index)
    }
}

/// The builder an item instance selects (section 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Builder {}

fn builder(item_no: u16, item_type: u8, extdata: &[u8; DETAIL_EXTDATA_LEN]) -> Option<Builder> {
    let _ = (
        item_no == EVOLITH_ITEM,
        takes_augments(item_no, item_type),
        extdata,
    );
    None
}

fn detail_text(
    _strings: &dyn DetailStrings,
    item_no: u16,
    item_type: u8,
    extdata: &[u8; DETAIL_EXTDATA_LEN],
    _element: &dyn Fn(u8) -> String,
) -> Option<DetailText> {
    match builder(item_no, item_type, extdata)? {}
}
