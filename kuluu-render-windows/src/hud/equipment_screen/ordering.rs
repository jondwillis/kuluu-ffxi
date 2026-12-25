use std::cmp::Ordering;
use std::collections::HashMap;

use bevy::prelude::*;

use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::menu::DynamicMenuRow;
use kuluu_render_core::snapshot::SceneState;

/// Prepare Equipment metadata after snapshot ingestion and before menu input.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EquipmentOrderSet;

/// Cached DAT sort values. Missing metadata uses an approximate category fallback.
#[derive(Resource, Default)]
pub struct EquipmentItemOrder {
    values: HashMap<u16, Option<u16>>,
    names: HashMap<u16, String>,
}

impl EquipmentItemOrder {
    /// The item DAT's short name, once the item's metadata is prepared.
    pub(crate) fn name(&self, item: u16) -> Option<&str> {
        self.names.get(&item).map(String::as_str)
    }

    #[cfg(test)]
    pub(crate) fn insert(&mut self, item: u16, sort_value: u16, name: &str) {
        self.values.insert(item, Some(sort_value));
        self.names.insert(item, name.to_owned());
    }

    pub(crate) fn key(&self, item: u16) -> (u16, u16) {
        let value = self
            .values
            .get(&item)
            .copied()
            .flatten()
            .unwrap_or_else(|| match super::super::menu::item_auto_sort_key(item).0 {
                super::super::menu::SORT_GROUP_WEAPON => 0,
                super::super::menu::SORT_GROUP_ARMOR => 50000,
                _ => 65000,
            });
        (value, item)
    }

    pub(crate) fn sort(&self, rows: &mut [DynamicMenuRow]) {
        // Each filtered list starts from physical slot order before tie permutation.
        rows.sort_by_key(|row| row.action.item_slot());
        sort_by(rows, &|a, b| {
            self.key(a.action.item_no().unwrap_or(u16::MAX))
                .cmp(&self.key(b.action.item_no().unwrap_or(u16::MAX)))
        });
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<EquipmentItemOrder>().add_systems(
        Update,
        prepare_sort_values
            .in_set(EquipmentOrderSet)
            .before(super::EquipmentInputSet)
            .before(super::super::menu::refresh_dynamic_menu_rows)
            .before(super::EquipmentListSet),
    );
}

fn prepare_sort_values(
    scene: Res<SceneState>,
    root: Res<ItemDatRoot>,
    mut cache: ResMut<ItemIconCache>,
    mut order: ResMut<EquipmentItemOrder>,
) {
    let mut missing = scene
        .snapshot
        .containers
        .iter()
        .flat_map(|bag| &bag.items)
        .filter(|item| ffxi_vocab::equip_info::lookup(item.item_no).is_some())
        .map(|item| item.item_no)
        .filter(|id| !order.values.contains_key(id))
        .collect::<Vec<_>>();
    if missing.is_empty() {
        return;
    }
    let Some(table) = cache.table(&root) else {
        return;
    };
    missing.sort_unstable();
    missing.dedup();
    for id in missing {
        order.values.insert(id, table.sort_value(id));
        if let Some(name) = table.name(id).filter(|name| !name.is_empty()) {
            order.names.insert(id, name);
        }
    }
}

/// Deterministic tie permutation measured from the pinned Equipment list sorter.
fn sort_by<T>(rows: &mut [T], compare: &impl Fn(&T, &T) -> Ordering) {
    if rows.len() <= 8 {
        for end in (1..rows.len()).rev() {
            let mut greatest = 0;
            for index in 1..=end {
                if compare(&rows[index], &rows[greatest]).is_gt() {
                    greatest = index;
                }
            }
            rows.swap(greatest, end);
        }
        return;
    }
    rows.swap(0, rows.len() / 2);
    let mut lower = 0;
    let mut upper = rows.len();
    loop {
        lower += 1;
        while lower < rows.len() && !compare(&rows[lower], &rows[0]).is_gt() {
            lower += 1;
        }
        upper -= 1;
        while upper > 0 && !compare(&rows[upper], &rows[0]).is_lt() {
            upper -= 1;
        }
        if upper < lower {
            break;
        }
        rows.swap(lower, upper);
    }
    rows.swap(0, upper);
    sort_by(&mut rows[..upper], compare);
    sort_by(&mut rows[lower..], compare);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(serde::Deserialize)]
    struct Case {
        mode: String,
        len: usize,
        expected: Vec<usize>,
    }

    #[test]
    fn equipment_sort_matches_all_executable_reference_permutations() {
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../testdata/equipment_sort_order.json")).unwrap();
        assert_eq!(cases.len(), 150);
        for case in cases {
            let mut rows = (1..=case.len)
                .map(|id| {
                    let key = match case.mode.as_str() {
                        "equal" => (1, 13454),
                        "ascending" => (1, id),
                        "descending" => (1, case.len + 1 - id),
                        "alternating" => (1, id % 2 + 1),
                        "mixed" => ((id * 17) % 4, (id * 7) % 5),
                        _ => panic!("unknown oracle mode"),
                    };
                    (key, id)
                })
                .collect::<Vec<_>>();
            sort_by(&mut rows, &|a, b| a.0.cmp(&b.0));
            assert_eq!(
                rows.iter().map(|row| row.1).collect::<Vec<_>>(),
                case.expected,
                "{}-{}",
                case.mode,
                case.len
            );
            assert!(rows.windows(2).all(|pair| pair[0].0 <= pair[1].0));
        }
    }

    #[test]
    fn dat_sort_value_precedes_item_id_and_missing_values_keep_category_fallback() {
        let order = EquipmentItemOrder {
            values: [(16534, Some(200)), (16535, Some(100))].into(),
            ..Default::default()
        };
        assert!(order.key(16535) < order.key(16534));
        assert!(order.key(16448) < order.key(12631));
        assert!(order.key(12631) < order.key(536));
    }

    #[test]
    fn equipment_metadata_retries_root_arrival_and_prepares_new_snapshot_items() {
        use std::sync::Arc;
        use std::time::{SystemTime, UNIX_EPOCH};

        let path = std::env::temp_dir().join(format!(
            "kuluu-equipment-order-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(path.join("ROM/118")).unwrap();
        let mut vt = vec![0u8; 77];
        let mut ft = vec![0u8; 154];
        vt[76] = 1;
        ft[152..154].copy_from_slice(&(118u16 * 128 + 109).to_le_bytes());
        std::fs::write(path.join("VTABLE.DAT"), vt).unwrap();
        std::fs::write(path.join("FTABLE.DAT"), ft).unwrap();
        let mut dat = Vec::new();
        for (item, value) in [(13454u32, 54321u16), (13455, 12345)] {
            let mut block = vec![0u8; 0x1400];
            block[..4].copy_from_slice(&item.to_le_bytes());
            block[12..14].copy_from_slice(&value.to_le_bytes());
            block[0x13ff] = 0xff;
            dat.extend(block.into_iter().map(|byte| byte.rotate_left(5)));
        }
        std::fs::write(path.join("ROM/118/109.DAT"), dat).unwrap();
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .init_resource::<EquipmentItemOrder>()
            .add_systems(Update, prepare_sort_values);
        let item = |index, item_no| {
            serde_json::from_value(serde_json::json!({
                "container": 0, "index": index, "item_no": item_no, "quantity": 1
            }))
            .unwrap()
        };
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers = vec![kuluu_snapshot::ContainerView {
            id: 0,
            capacity: 30,
            items: vec![item(1, 13454)],
        }];
        app.update();
        app.update();
        assert!(app
            .world()
            .resource::<EquipmentItemOrder>()
            .values
            .is_empty());
        app.insert_resource(ItemDatRoot(Some(Arc::new(
            ffxi_dat::DatRoot::open(&path).unwrap(),
        ))));
        app.update();
        assert_eq!(
            app.world().resource::<EquipmentItemOrder>().values[&13454],
            Some(54321)
        );
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .containers[0]
            .items = vec![item(3, 13454), item(2, 13455), item(1, 13454)];
        app.update();
        let scene = app.world().resource::<SceneState>();
        let order = app.world().resource::<EquipmentItemOrder>();
        assert_eq!(order.values[&13455], Some(12345));
        let rows = crate::hud::menu::equipment_item_rows(&scene.snapshot, 0, None, Some(order));
        assert_eq!(
            rows.iter()
                .map(|row| row.action.item_slot().unwrap().1)
                .collect::<Vec<_>>(),
            [2, 3, 1]
        );
        drop(app);
        std::fs::remove_dir_all(path).unwrap();
    }
}
