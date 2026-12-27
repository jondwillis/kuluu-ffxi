//! The list order a player chose for each auction category. The game kept it
//! per character and category, restored it on every entry to the category, and
//! dropped it on Reset. Job and Race were not kept
//! (docs/auction-sort-and-tell-name-files-implement-084c-w680-20261226.md).

use std::collections::BTreeMap;

use ffxi_proto::search as s;

use super::{ClientSort, SortChoice};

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
            Self::Delay => s::SORT_DELAY_DESC as u8,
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
            SortChoice::Client(ClientSort::Defense) => Some(Self::Defense),
            SortChoice::Client(ClientSort::Resistance) => Some(Self::Resistance),
            SortChoice::Reset | SortChoice::JobFilter | SortChoice::RaceFilter => None,
        }
    }

    fn client(self) -> Option<ClientSort> {
        match self {
            Self::Defense => Some(ClientSort::Defense),
            Self::Resistance => Some(ClientSort::Resistance),
            Self::Level | Self::Damage | Self::Delay | Self::Name => None,
        }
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
    keys: BTreeMap<u8, Vec<SortKey>>,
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
    pub fn loaded(char_id: u32, keys: BTreeMap<u8, Vec<SortKey>>) -> Self {
        Self {
            owner: Some(char_id),
            stale: false,
            dirty: false,
            unsaved: false,
            keys,
        }
    }

    pub fn categories(&self) -> impl Iterator<Item = (u8, &[SortKey])> {
        self.keys.iter().map(|(id, keys)| (*id, keys.as_slice()))
    }

    /// Keeps `key` as the category's order, in place of any other.
    pub fn choose(&mut self, category: u8, key: SortKey) {
        if self.keys.get(&category).map(Vec::as_slice) != Some(&[key][..]) {
            self.keys.insert(category, vec![key]);
            self.dirty = true;
        }
    }

    pub fn clear(&mut self, category: u8) {
        if self.keys.remove(&category).is_some() {
            self.dirty = true;
        }
    }

    /// The search parameters and the client-side order to enter `category`
    /// with. A file the game wrote can hold several keys: the search server
    /// gets the ones it orders by, and a last key it does not know orders the
    /// received list.
    pub fn request(&self, category: u8) -> (Vec<u32>, Option<ClientSort>) {
        let keys: &[SortKey] = self.keys.get(&category).map_or(&[], |keys| keys.as_slice());
        let mut params: Vec<u32> = Vec::new();
        for key in keys.iter().filter(|key| key.client().is_none()) {
            let param = u32::from(key.id());
            if !params.contains(&param) {
                params.push(param);
            }
        }
        (params, keys.last().and_then(|key| key.client()))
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
        memory.choose(BODY, SortKey::Resistance);
        memory.choose(DAGGER, SortKey::Delay);
        assert_eq!(
            memory.request(BODY),
            (Vec::new(), Some(ClientSort::Resistance))
        );
        assert_eq!(memory.request(DAGGER), (vec![s::SORT_DELAY_DESC], None));
        assert_eq!(memory.request(FOOD), (Vec::new(), None));

        memory.choose(DAGGER, SortKey::Damage);
        assert_eq!(memory.request(DAGGER), (vec![s::SORT_DAMAGE_DESC], None));
        memory.clear(DAGGER);
        assert_eq!(memory.request(DAGGER), (Vec::new(), None));
        assert_eq!(memory.request(BODY).1, Some(ClientSort::Resistance));
    }

    #[test]
    fn only_a_change_needs_a_write() {
        let mut memory = AuctionSortMemory::loaded(26, BTreeMap::new());
        memory.clear(BODY);
        assert!(!memory.dirty);
        memory.choose(BODY, SortKey::Level);
        assert!(std::mem::take(&mut memory.dirty));
        memory.choose(BODY, SortKey::Level);
        assert!(!memory.dirty);
        memory.clear(BODY);
        assert!(memory.dirty);
    }

    #[test]
    fn several_stored_keys_all_reach_the_request() {
        let keys = vec![SortKey::Damage, SortKey::Level, SortKey::Damage];
        let memory = AuctionSortMemory::loaded(26, BTreeMap::from([(DAGGER, keys)]));
        assert_eq!(
            memory.request(DAGGER),
            (vec![s::SORT_DAMAGE_DESC, s::SORT_LEVEL_DESC], None)
        );
    }
}
