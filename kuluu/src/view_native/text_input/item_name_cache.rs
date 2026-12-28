//! The item names the client has seen: the source of the auto-translate Items
//! category. A 200-entry first-in, first-out cache with one entry per id, kept
//! in memory for the life of the process, so it survives a logout.
//! Observation: docs/auto-translate-items-research-20261202.md and
//! docs/charts/chat-auto-translate-items.md.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;

use bevy::prelude::*;

use ffxi_dat::item_dat::ItemTable;
use kuluu_render::hud::auction::{drawn_catalog_items, AuctionScreenState};
use kuluu_render::hud::item_screen::ItemListViewport;
use kuluu_render::hud::treasure_window::drawn_pool_items;
use kuluu_render::input_mode::InputMode;
use kuluu_render::snapshot::{EventLog, SceneState};
use kuluu_snapshot::{SceneSnapshot, ViewerEvent};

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

/// Fills [`ItemNameCache`] from the items the client draws or names: bags,
/// shop, delivery box, bazaar, trade, the drawn Bid and Treasure Pool rows,
/// and the lookups the session reports for item tokens and message item
/// macros. Without it the Items category lists nothing.
pub struct ItemNameCachePlugin;

impl Plugin for ItemNameCachePlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.add_message::<ItemNameResolved>()
            .init_resource::<ItemNameCache>()
            .init_resource::<ItemSources>()
            .add_systems(
                Update,
                (
                    open_item_table,
                    watch_shown_items,
                    watch_drawn_rows,
                    watch_looked_up_items,
                    cache_resolved_items,
                )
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
    /// The ids of the list rows drawn last frame.
    drawn: HashSet<u16>,
    event_cursor: u64,
}

fn open_item_table(root: Option<Res<DatRootRes>>, mut sources: ResMut<ItemSources>) {
    let Some(root) = root.filter(|root| root.is_changed() || sources.table.is_none()) else {
        return;
    };
    sources.table = root
        .0
        .as_deref()
        .map(|root| Arc::new(ItemTable::open_from_root(root)));
}

/// Every item id on show outside the lists that draw their own rows.
fn shown_items(snapshot: &SceneSnapshot) -> Vec<u16> {
    let bags = snapshot.containers.iter().flat_map(|c| &c.items);
    let mut ids: Vec<u16> = bags.map(|item| item.item_no).collect();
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
    if snapshot.player_trade.partner.is_some() {
        ids.extend(snapshot.player_trade.theirs.iter().map(|slot| slot.item_no));
    }
    ids.retain(|id| *id != 0);
    ids
}

/// Sends the ids of `ids` that `before` does not hold, and keeps `ids` there.
fn resolve_new(
    ids: Vec<u16>,
    before: &mut HashSet<u16>,
    resolved: &mut MessageWriter<ItemNameResolved>,
) {
    let now: HashSet<u16> = ids.iter().copied().filter(|id| *id != 0).collect();
    for id in ids {
        if now.contains(&id) && !before.contains(&id) {
            resolved.write(ItemNameResolved(id));
        }
    }
    *before = now;
}

fn watch_shown_items(
    state: Res<SceneState>,
    mut sources: ResMut<ItemSources>,
    mut resolved: MessageWriter<ItemNameResolved>,
) {
    if !state.is_changed() {
        return;
    }
    let ids = shown_items(&state.snapshot);
    resolve_new(ids, &mut sources.shown, &mut resolved);
}

/// The Bid list and the Treasure Pool window look an item up when they draw
/// its row, and never for a row off the page.
fn watch_drawn_rows(
    state: Res<SceneState>,
    auction: Option<Res<AuctionScreenState>>,
    mode: Option<Res<InputMode>>,
    viewport: Option<Res<ItemListViewport>>,
    mut sources: ResMut<ItemSources>,
    mut resolved: MessageWriter<ItemNameResolved>,
) {
    let mut ids = auction.map_or_else(Vec::new, |auction| {
        drawn_catalog_items(&auction, &state.snapshot)
    });
    if let Some(InputMode::Menu(stack)) = mode.as_deref() {
        let start = viewport.map_or(0, |viewport| viewport.start);
        ids.extend(drawn_pool_items(stack, start, &state.snapshot));
    }
    resolve_new(ids, &mut sources.drawn, &mut resolved);
}

fn watch_looked_up_items(
    events: Option<Res<EventLog>>,
    mut sources: ResMut<ItemSources>,
    mut resolved: MessageWriter<ItemNameResolved>,
) {
    let Some(events) = events else {
        return;
    };
    let first = events
        .pushed_total
        .saturating_sub(events.recent.len() as u64);
    let start = sources.event_cursor.max(first);
    for event in events.recent.iter().skip((start - first) as usize) {
        if let ViewerEvent::ItemNamesLookedUp { ids } = event {
            for &id in ids {
                resolved.write(ItemNameResolved(id));
            }
        }
    }
    sources.event_cursor = events.pushed_total;
}

fn cache_resolved_items(
    sources: Res<ItemSources>,
    mut resolved: MessageReader<ItemNameResolved>,
    mut cache: ResMut<ItemNameCache>,
) {
    let wanted: Vec<u16> = resolved.read().map(|message| message.0).collect();
    let Some(table) = sources.table.as_ref() else {
        return;
    };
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
    use kuluu_render::hud::auction::{AhScreen, CATALOG_ROWS};
    use kuluu_render::input_mode::{MenuKind, MenuStack};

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

    /// The ids the plugin's producers send in one frame.
    fn resolved_ids(app: &mut App) -> Vec<u16> {
        app.update();
        app.world_mut()
            .resource_mut::<Messages<ItemNameResolved>>()
            .drain()
            .map(|message| message.0)
            .collect()
    }

    fn producers() -> App {
        let mut app = App::new();
        app.add_message::<ItemNameResolved>()
            .init_resource::<ItemSources>()
            .init_resource::<SceneState>()
            .init_resource::<EventLog>()
            .add_systems(
                Update,
                (watch_shown_items, watch_drawn_rows, watch_looked_up_items).chain(),
            );
        app
    }

    #[test]
    fn a_bid_list_row_off_the_page_and_an_arriving_pool_entry_resolve_nothing() {
        let mut app = producers();
        let listings = (1000..1000 + CATALOG_ROWS as u16 * 2)
            .map(|item_id| kuluu_snapshot::AhListingView {
                item_id,
                singles_for_sale: 1,
                stacks_for_sale: None,
            })
            .collect();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            scene.snapshot.auction.browse = Some(kuluu_snapshot::AhCatalogView {
                listings,
                ..Default::default()
            });
            scene
                .snapshot
                .treasure_pool
                .push(kuluu_snapshot::TreasurePoolSlot {
                    slot: 0,
                    item_id: 4096,
                    ..Default::default()
                });
        }
        assert!(resolved_ids(&mut app).is_empty());
        app.insert_resource(AuctionScreenState {
            active: true,
            screen: AhScreen::Catalog {
                cursor: 0,
                overlay: None,
            },
            ..Default::default()
        });
        assert_eq!(
            resolved_ids(&mut app),
            (1000..1000 + CATALOG_ROWS as u16).collect::<Vec<_>>()
        );
        app.insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::TreasurePool)));
        assert_eq!(resolved_ids(&mut app), [4096]);
    }

    #[test]
    fn a_reported_lookup_resolves_its_id_once() {
        let mut app = producers();
        app.world_mut()
            .resource_mut::<EventLog>()
            .push(ViewerEvent::ItemNamesLookedUp { ids: vec![16535] });
        assert_eq!(resolved_ids(&mut app), [16535]);
        assert!(resolved_ids(&mut app).is_empty());
    }
}
