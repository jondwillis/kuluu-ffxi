//! The item names the client has seen: the source of the auto-translate Items
//! category. A 200-entry first-in, first-out cache with one entry per id, kept
//! in memory for the life of the process, so it survives a logout.
//! Observation: docs/auto-translate-items-research-20261202.md and
//! kuluu-next-kg6z.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{block_on, poll_once, AsyncComputeTaskPool, Task};

use ffxi_dat::item_dat::ItemTable;
use ffxi_proto::autotranslate::{split_phrases, PHRASE_CLOSE, PHRASE_OPEN};
use kuluu_render::snapshot::SceneState;
use kuluu_snapshot::SceneSnapshot;

use crate::view_native::DatRootRes;

const CACHE_CAPACITY: usize = 200;
/// Names the Items list leaves out, and the ids it leaves out of it.
const HIDDEN_NAME_PREFIX: char = '.';
const HIDDEN_IDS: std::ops::RangeInclusive<u16> = 0x7400..=0xFFFE;

/// An item whose name the client looked up.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemNameResolved(pub u16);

#[derive(Resource, Debug, Default)]
pub struct ItemNameCache {
    entries: VecDeque<(u16, String)>,
}

impl ItemNameCache {
    fn contains(&self, item_id: u16) -> bool {
        self.entries.iter().any(|(id, _)| *id == item_id)
    }

    /// A cached id keeps its place: a second look does not refresh it.
    pub fn insert(&mut self, item_id: u16, name: String) {
        if self.contains(item_id) {
            return;
        }
        if self.entries.len() == CACHE_CAPACITY {
            self.entries.pop_front();
        }
        self.entries.push_back((item_id, name));
    }

    /// The rows of the Items category: the listable entries in name order,
    /// ignoring case.
    pub fn listed(&self) -> Vec<(u16, String)> {
        let mut rows: Vec<(u16, String)> = self
            .entries
            .iter()
            .filter(|(id, name)| !HIDDEN_IDS.contains(id) && !name.starts_with(HIDDEN_NAME_PREFIX))
            .cloned()
            .collect();
        rows.sort_by_cached_key(|(_, name)| name.to_ascii_lowercase());
        rows
    }
}

/// Fills [`ItemNameCache`] from the items the client shows: bags, treasure
/// pool, shop, delivery box, bazaar, auction category, trade and received item
/// tokens. Without it the Items category lists nothing.
pub struct ItemNameCachePlugin;

impl Plugin for ItemNameCachePlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.add_message::<ItemNameResolved>()
            .init_resource::<ItemNameCache>()
            .init_resource::<ItemSources>()
            .add_systems(
                Update,
                (open_item_table, watch_shown_items, cache_resolved_items)
                    .chain()
                    .run_if(in_state(AppPhase::InGame)),
            );
    }
}

#[derive(Resource, Default)]
struct ItemSources {
    table: Option<Arc<ItemTable>>,
    /// The ids on show last frame: an id is looked up when it appears.
    shown: HashSet<u16>,
    next_chat_seq: u64,
    /// Ids by name, built the first time a received phrase needs one.
    ids_by_name: Option<HashMap<String, u16>>,
    indexing: Option<Task<HashMap<String, u16>>>,
    unresolved: Vec<String>,
}

fn open_item_table(root: Option<Res<DatRootRes>>, mut sources: ResMut<ItemSources>) {
    let Some(root) = root.filter(|root| root.is_changed() || sources.table.is_none()) else {
        return;
    };
    sources.table = root
        .0
        .as_deref()
        .map(|root| Arc::new(ItemTable::open_from_root(root)));
    sources.ids_by_name = None;
    sources.indexing = None;
}

/// Every item id on show, in the order the client would read them.
fn shown_items(snapshot: &SceneSnapshot) -> Vec<u16> {
    let bags = snapshot.containers.iter().flat_map(|c| &c.items);
    let mut ids: Vec<u16> = bags.map(|item| item.item_no).collect();
    ids.extend(snapshot.treasure_pool.iter().map(|slot| slot.item_id));
    if let Some(shop) = &snapshot.shop {
        ids.extend(shop.items.iter().map(|item| item.item_no));
        if let Some(guild) = &shop.guild {
            let wares = guild.stock.iter().chain(&guild.sell);
            ids.extend(wares.map(|ware| ware.item_no));
        }
    }
    if let Some(delivery) = &snapshot.delivery_box {
        ids.extend(delivery.slots.iter().flatten().map(|slot| slot.item_no));
    }
    if let Some(bazaar) = &snapshot.bazaar {
        ids.extend(bazaar.items.iter().map(|entry| entry.item_no));
    }
    if let Some(catalog) = &snapshot.auction.browse {
        ids.extend(catalog.listings.iter().map(|listing| listing.item_id));
    }
    if snapshot.player_trade.partner.is_some() {
        ids.extend(snapshot.player_trade.theirs.iter().map(|slot| slot.item_no));
    }
    ids.retain(|id| *id != 0);
    ids
}

/// The phrase texts of one chat line, without their delimiters.
fn phrase_texts(line: &str) -> impl Iterator<Item = String> + '_ {
    split_phrases(line)
        .into_iter()
        .filter(|span| span.is_phrase)
        .map(|span| {
            span.text
                .trim_start_matches(PHRASE_OPEN)
                .trim_end_matches(PHRASE_CLOSE)
                .to_owned()
        })
}

fn watch_shown_items(
    state: Res<SceneState>,
    mut sources: ResMut<ItemSources>,
    mut resolved: MessageWriter<ItemNameResolved>,
) {
    if !state.is_changed() {
        return;
    }
    let snapshot = &state.snapshot;
    let ids = shown_items(snapshot);
    let shown: HashSet<u16> = ids.iter().copied().collect();
    for id in ids {
        if !sources.shown.contains(&id) {
            resolved.write(ItemNameResolved(id));
        }
    }
    sources.shown = shown;

    let end = snapshot.chat_base_seq + snapshot.chat.len() as u64;
    let first = sources
        .next_chat_seq
        .saturating_sub(snapshot.chat_base_seq)
        .min(snapshot.chat.len() as u64) as usize;
    let phrases: Vec<String> = snapshot.chat[first..]
        .iter()
        .flat_map(|line| phrase_texts(&line.text))
        .collect();
    sources.unresolved.extend(phrases);
    sources.next_chat_seq = end;
}

fn cache_resolved_items(
    mut sources: ResMut<ItemSources>,
    mut resolved: MessageReader<ItemNameResolved>,
    mut cache: ResMut<ItemNameCache>,
) {
    let mut wanted: Vec<u16> = resolved.read().map(|message| message.0).collect();
    let Some(table) = sources.table.clone() else {
        return;
    };
    if let Some(map) = sources
        .indexing
        .as_mut()
        .and_then(|task| block_on(poll_once(task)))
    {
        sources.ids_by_name = Some(map);
        sources.indexing = None;
    }
    if !sources.unresolved.is_empty() {
        if let Some(map) = &sources.ids_by_name {
            wanted.extend(sources.unresolved.iter().filter_map(|name| map.get(name)));
            sources.unresolved.clear();
        } else if sources.indexing.is_none() {
            let table = table.clone();
            sources.indexing = Some(AsyncComputeTaskPool::get().spawn(async move {
                let mut map = HashMap::new();
                for (id, name) in table.names() {
                    map.entry(name).or_insert(id);
                }
                map
            }));
        }
    }
    for id in wanted {
        if !cache.contains(id) {
            if let Some(name) = table.name(id) {
                cache.insert(id, name);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cached(ids: impl IntoIterator<Item = u16>) -> ItemNameCache {
        let mut cache = ItemNameCache::default();
        for id in ids {
            cache.insert(id, format!("Item {id:05}"));
        }
        cache
    }

    #[test]
    fn the_first_entry_leaves_at_201_and_a_second_look_does_not_save_it() {
        let mut cache = cached(1..=CACHE_CAPACITY as u16);
        cache.insert(1, "Item 00001".into());
        assert_eq!(cache.listed().len(), CACHE_CAPACITY);
        cache.insert(201, "Item 00201".into());
        assert_eq!(cache.listed().len(), CACHE_CAPACITY);
        assert!(!cache.contains(1));
        assert!(cache.contains(2) && cache.contains(201));
    }

    #[test]
    fn rows_sort_by_name_and_hide_dot_names_and_the_high_ids() {
        let mut cache = ItemNameCache::default();
        for (id, name) in [
            (10, "Wind crystal"),
            (11, "win. Tea"),
            (12, ".unused"),
            (0x7400, "Hidden"),
            (0xFFFE, "Hidden too"),
            (0xFFFF, "Gil"),
        ] {
            cache.insert(id, name.into());
        }
        let names: Vec<String> = cache.listed().into_iter().map(|row| row.1).collect();
        assert_eq!(names, ["Gil", "win. Tea", "Wind crystal"]);
    }

    #[test]
    fn a_translate_answer_offers_its_item_to_the_cache() {
        let mut body = vec![0u8; 4 + ffxi_proto::translate::TERM_LEN * 2];
        body[0] = 1;
        body[2] = 1;
        body[3] = 1;
        let reply = ffxi_proto::translate::TranslateReply::decode(&body).unwrap();
        let found: Vec<String> = phrase_texts(&reply.line(Some("Excalibur"))).collect();
        assert_eq!(found, ["Excalibur"]);
    }

    #[test]
    fn a_received_line_offers_its_phrases_without_delimiters() {
        let line = format!("Bob : {{typed}} {PHRASE_OPEN}Bronze Sword{PHRASE_CLOSE} ok");
        let found: Vec<String> = phrase_texts(&line).collect();
        assert_eq!(found, ["Bronze Sword"], "typed braces are plain text");
    }
}
