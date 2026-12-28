//! The list order a player chose for each auction category. The game kept it
//! per character and category, restored it on every entry to the category, and
//! dropped it on Reset. A later choice ordered within the earlier ones. Job and
//! Race were not kept
//! (docs/auction-sort-and-tell-name-files-implement-084c-w680-20261226.md).

use std::collections::BTreeMap;

use ffxi_proto::search as s;

use super::SortChoice;

/// The most keys one category holds, in the file and in one search request.
pub const MAX_KEYS: usize = 20;

/// An order that is kept. The number is the one the search request and the
/// character's file both use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Level,
    Damage,
    Delay,
    Defense,
    Resistance,
    Name,
}

impl SortKey {
    const ALL: [Self; 6] = [
        Self::Level,
        Self::Damage,
        Self::Delay,
        Self::Defense,
        Self::Resistance,
        Self::Name,
    ];

    pub fn id(self) -> u8 {
        match self {
            Self::Level => s::SORT_LEVEL_DESC as u8,
            Self::Damage => s::SORT_DAMAGE_DESC as u8,
            Self::Delay => s::SORT_DELAY as u8,
            Self::Defense => s::SORT_DEFENSE_DESC as u8,
            Self::Resistance => s::SORT_RESISTANCE_DESC as u8,
            Self::Name => s::SORT_NAME as u8,
        }
    }

    pub fn from_id(id: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|key| key.id() == id)
    }

    /// The kept order behind a Sort menu row, if the row has one.
    pub fn of(choice: SortChoice) -> Option<Self> {
        match choice {
            SortChoice::Param(param) => Self::from_id(u8::try_from(param).ok()?),
            SortChoice::Reset | SortChoice::JobFilter | SortChoice::RaceFilter => None,
        }
    }
}

/// One stored order: its key and the parameter beside it in the file. What the
/// parameter means is not known, so Kuluu keeps a stored one and gives a new
/// order 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeptOrder {
    pub key: SortKey,
    pub parameter: u8,
}

impl From<SortKey> for KeptOrder {
    fn from(key: SortKey) -> Self {
        Self { key, parameter: 0 }
    }
}

/// One character's kept orders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuctionSortMemory {
    /// Whose orders these are. `None` until the store has read them.
    pub owner: Option<u32>,
    /// The store must read the owner's file again. Set each time the auction
    /// window opens or closes.
    pub stale: bool,
    /// The store must write the owner's file.
    pub dirty: bool,
    /// The last write failed. The store tries again at the next open.
    pub unsaved: bool,
    keys: BTreeMap<u8, Vec<KeptOrder>>,
}

impl Default for AuctionSortMemory {
    fn default() -> Self {
        Self {
            owner: None,
            stale: true,
            dirty: false,
            unsaved: false,
            keys: BTreeMap::new(),
        }
    }
}

impl AuctionSortMemory {
    /// What the store read for `char_id`: each category's keys in order.
    pub fn loaded(char_id: u32, keys: BTreeMap<u8, Vec<KeptOrder>>) -> Self {
        Self {
            owner: Some(char_id),
            stale: false,
            dirty: false,
            unsaved: false,
            keys,
        }
    }

    pub fn categories(&self) -> impl Iterator<Item = (u8, &[KeptOrder])> {
        self.keys.iter().map(|(id, keys)| (*id, keys.as_slice()))
    }

    /// Adds `key` after the category's other keys. A key chosen again stays
    /// where it first came.
    pub fn choose(&mut self, category: u8, key: SortKey) {
        let keys = self.keys.entry(category).or_default();
        if keys.len() < MAX_KEYS {
            keys.push(key.into());
            self.dirty = true;
        }
    }

    pub fn clear(&mut self, category: u8) {
        if self.keys.remove(&category).is_some() {
            self.dirty = true;
        }
    }

    pub fn has_order(&self, category: u8) -> bool {
        self.keys.contains_key(&category)
    }

    /// The search parameters to enter `category` with: each key once, the main
    /// order first.
    pub fn request(&self, category: u8) -> Vec<u32> {
        let mut params: Vec<u32> = Vec::new();
        for order in self.keys.get(&category).into_iter().flatten() {
            let param = u32::from(order.key.id());
            if !params.contains(&param) {
                params.push(param);
            }
        }
        params
    }
}

#[cfg(test)]
mod tests {
    use super::super::sort_rows;
    use super::*;

    const DAGGER: u8 = 2;
    const BODY: u8 = 18;
    const FOOD: u8 = 51;

    #[test]
    fn every_order_row_is_kept_and_job_race_and_reset_are_not() {
        for category in [DAGGER, BODY, FOOD] {
            for (label, choice, _) in sort_rows(category) {
                let kept = !matches!(
                    choice,
                    SortChoice::Reset | SortChoice::JobFilter | SortChoice::RaceFilter
                );
                assert_eq!(SortKey::of(choice).is_some(), kept, "{category} {label}");
            }
        }
        for key in SortKey::ALL {
            assert_eq!(SortKey::from_id(key.id()), Some(key));
        }
    }

    #[test]
    fn each_category_has_its_own_order() {
        let mut memory = AuctionSortMemory::loaded(26, BTreeMap::new());
        memory.choose(BODY, SortKey::Defense);
        memory.choose(DAGGER, SortKey::Delay);
        assert_eq!(memory.request(BODY), [s::SORT_DEFENSE_DESC]);
        assert_eq!(memory.request(DAGGER), [s::SORT_DELAY]);
        assert!(memory.request(FOOD).is_empty());
        assert!(!memory.has_order(FOOD));

        memory.clear(DAGGER);
        assert!(memory.request(DAGGER).is_empty());
        assert_eq!(memory.request(BODY), [s::SORT_DEFENSE_DESC]);
    }

    #[test]
    fn a_second_order_goes_after_the_first_and_reset_clears_both() {
        let mut memory = AuctionSortMemory::loaded(26, BTreeMap::new());
        memory.choose(BODY, SortKey::Defense);
        memory.choose(BODY, SortKey::Resistance);
        memory.choose(BODY, SortKey::Defense);
        assert_eq!(
            memory.request(BODY),
            [s::SORT_DEFENSE_DESC, s::SORT_RESISTANCE_DESC]
        );
        memory.clear(BODY);
        assert!(memory.request(BODY).is_empty());
    }

    #[test]
    fn only_a_change_needs_a_write() {
        let mut memory = AuctionSortMemory::loaded(26, BTreeMap::new());
        memory.clear(BODY);
        assert!(!memory.dirty);
        memory.choose(BODY, SortKey::Level);
        assert!(std::mem::take(&mut memory.dirty));
        memory.clear(BODY);
        assert!(memory.dirty);
    }

    #[test]
    fn a_category_holds_no_more_keys_than_the_file_does() {
        let mut memory = AuctionSortMemory::loaded(26, BTreeMap::new());
        for _ in 0..MAX_KEYS {
            memory.choose(BODY, SortKey::Level);
        }
        memory.dirty = false;
        memory.choose(BODY, SortKey::Defense);
        assert!(!memory.dirty);
        assert_eq!(memory.request(BODY), [s::SORT_LEVEL_DESC]);
    }

    #[test]
    fn several_stored_keys_all_reach_the_request() {
        let keys = [SortKey::Damage, SortKey::Level, SortKey::Damage].map(KeptOrder::from);
        let memory = AuctionSortMemory::loaded(26, BTreeMap::from([(DAGGER, keys.to_vec())]));
        assert_eq!(
            memory.request(DAGGER),
            [s::SORT_DAMAGE_DESC, s::SORT_LEVEL_DESC]
        );
    }
}
