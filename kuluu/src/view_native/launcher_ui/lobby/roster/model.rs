//! Roster state: the 16-slot grid cursor, the info block and the count lines.

use bevy::prelude::*;
use kuluu_session::lobby_client::CharSlot;

use super::super::input::LobbyKey;
use super::super::text::{race_label, RosterNames};

/// Content ID slots on the reference roster.
pub(crate) const SLOT_COUNT: usize = 16;
/// The grid has two columns of eight. Slots fill the left column first.
/// Unverified lead: only slot 1 was occupied in the observed roster, so the
/// fill order of the right column is not yet confirmed.
pub(crate) const SLOTS_PER_COLUMN: usize = 8;

/// The highlighted grid slot, by roster index.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RosterCursor(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RosterAction {
    /// Enter on the cursor slot.
    Choose,
    /// Escape: back to the title menu.
    Back,
}

impl RosterCursor {
    /// The slot of the character named `name`, else the first occupied slot,
    /// else slot 1.
    pub(crate) fn initial(chars: &[CharSlot], name: Option<&str>) -> Self {
        let named = name.and_then(|want| chars.iter().find(|c| c.name == want));
        let first = chars
            .iter()
            .filter(|c| c.roster_index < SLOT_COUNT)
            .min_by_key(|c| c.roster_index);
        Self(named.or(first).map_or(0, |c| c.roster_index))
    }

    /// Up and Down move within a column and wrap; Left and Right change
    /// column on the same row. Unverified lead: the reference wrap rule.
    pub(crate) fn apply(&mut self, key: LobbyKey) -> Option<RosterAction> {
        let column = self.0 / SLOTS_PER_COLUMN;
        let row = self.0 % SLOTS_PER_COLUMN;
        let columns = SLOT_COUNT / SLOTS_PER_COLUMN;
        let (column, row) = match key {
            LobbyKey::Up => (column, (row + SLOTS_PER_COLUMN - 1) % SLOTS_PER_COLUMN),
            LobbyKey::Down => (column, (row + 1) % SLOTS_PER_COLUMN),
            LobbyKey::Left => ((column + columns - 1) % columns, row),
            LobbyKey::Right => ((column + 1) % columns, row),
            LobbyKey::Confirm => return Some(RosterAction::Choose),
            LobbyKey::Cancel => return Some(RosterAction::Back),
        };
        self.0 = column * SLOTS_PER_COLUMN + row;
        None
    }
}

/// The index in `chars` of the character in roster slot `slot`.
pub(crate) fn character_at(chars: &[CharSlot], slot: usize) -> Option<usize> {
    chars.iter().position(|c| c.roster_index == slot)
}

/// The character list cursor the backdrop and Settings Management read: the
/// index in `chars`, or one past the end for an empty slot.
pub(crate) fn list_cursor(chars: &[CharSlot], slot: usize) -> usize {
    character_at(chars, slot).unwrap_or(chars.len())
}

/// The info block beside the grid, as label and value rows under the name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct InfoBlock {
    pub name: String,
    pub rows: [(&'static str, String); 5],
}

impl InfoBlock {
    pub(crate) fn of(slot: &CharSlot, names: &RosterNames) -> Self {
        let level = if slot.main_job_level == 0 {
            String::new()
        } else {
            slot.main_job_level.to_string()
        };
        Self {
            name: slot.name.clone(),
            rows: [
                ("World", slot.world_name.clone()),
                ("Race", race_label(slot.race).to_owned()),
                ("Job", names.job(slot.main_job)),
                ("Level", level),
                ("Area", names.area(slot.zone_id)),
            ],
        }
    }
}

/// The three count lines above the Options box. The lobby text table words
/// the first line "obtained"; the observed reference shows "purchased", so
/// the observed lines are kept here.
pub(crate) fn count_lines(content_ids: usize, registered: usize) -> [String; 3] {
    [
        format!("No. of content IDs purchased: {content_ids}"),
        format!("No. of characters registered: {registered}"),
        format!(
            "({} more characters can be made.)",
            content_ids.saturating_sub(registered)
        ),
    ]
}
