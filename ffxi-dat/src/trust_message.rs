//! The per-trust speech table: the lines an alter ego says when it is called
//! forth or sent away. The server sends one battle-message number whose basic
//! message text is only the placeholder "Special lookup for various trust party
//! messages."; the client resolves the spoken line from this `d_msg` table
//! through the message's first parameter.
//!
//! Provenance: found by scanning the installed game 30261102_0 for the line the
//! reference prints on a Shantotto summon (kuluu-next-f6s0.22.1). The table is
//! `ROM/311/74.DAT`, file id [`TRUST_MESSAGE_FILE_ID`], an indexed, encrypted
//! `d_msg` table of 12201 single-string entries. Entry 1 is Shantotto's summon
//! line and entry 201 is Kupipi's, so each trust owns a block of
//! 100 entries. Entries that hold only "." are unused slots.
//!
//! The battle message's first data word is the absolute entry index: the server
//! sent 1 for Shantotto's summon, 11 for her farewell and 201 for Kupipi's
//! summon, and the reference printed the Shantotto and Kupipi summon lines. The
//! reference's farewell wording for entry 11 is not recorded. The line does not
//! depend on the speaker entity.

use crate::archive::DatRoot;
use crate::key_item_text::KeyItemTextError;
use crate::menu_text::{parse_menu_text, MenuTextTable};

/// VTABLE/FTABLE file id of the trust speech table (`ROM/311/74.DAT` on the
/// retail-2026-11 install).
pub const TRUST_MESSAGE_FILE_ID: u32 = 55693;

/// The full-width tilde, which the reference draws as "~".
const FULL_WIDTH_TILDE: char = '\u{FF5E}';

/// An unused slot holds a single full stop.
const UNUSED_SLOT: &str = ".";

#[derive(Debug, Default, Clone)]
pub struct TrustMessageTable {
    entries: MenuTextTable,
}

impl TrustMessageTable {
    pub fn parse(dat_bytes: &[u8]) -> Result<Self, KeyItemTextError> {
        Ok(Self {
            entries: parse_menu_text(dat_bytes)?,
        })
    }

    /// `None` when the install has no table or it fails to parse.
    pub fn open(root: &DatRoot) -> Option<Self> {
        let loc = root.resolve(TRUST_MESSAGE_FILE_ID).ok()?;
        let bytes = std::fs::read(loc.path_under(root)).ok()?;
        Self::parse(&bytes).ok()
    }

    /// The spoken line at `index`; `None` for an index past the table, an empty
    /// entry or an unused slot.
    pub fn line(&self, index: u32) -> Option<String> {
        let text = self.entries.get(u16::try_from(index).ok()?)?;
        let text = text.replace(FULL_WIDTH_TILDE, "~");
        (!text.is_empty() && text != UNUSED_SLOT).then_some(text)
    }
}
