use super::super::provider_menu::{NativeProviderMenuInputPlugin, ProviderMenuBridge};
use super::*;
use bevy::state::app::StatesPlugin;
use kuluu_render::hud::catalogue_layout::CatalogueChatGeometry;
use kuluu_render::hud::menu_navigation::MenuNavigationPlugin;

mod actions;
mod contextual;
mod sort;

use contextual::*;
use sort::*;

/// The relog rule of the reference: load the saved order, append newly learned spells,
/// and keep an Auto sort.
#[test]
fn spell_order_loads_appends_and_keeps_an_auto_sort() {
    use crate::spell_order_store::SpellOrderStoreRes;
    let path = order_file("relog");
    let mut first = SpellOrderStoreRes::new(Some(path.clone()));
    let mut order = first.load(7);
    reconcile_order(&mut order, &[895, 473, 551]);
    first.save_if_changed(7, &order);
    reconcile_order(&mut order, &[473, 551, 577, 895]);
    first.save_if_changed(7, &order);
    assert_eq!(order, [473, 551, 895, 577]);

    let mut relog = SpellOrderStoreRes::new(Some(path.clone()));
    let mut order = relog.load(7);
    assert_eq!(order, [473, 551, 895, 577]);
    reconcile_order(&mut order, &[473, 577, 895]);
    assert_eq!(order, [473, 895, 577], "an unreported spell is dropped");
    assert!(auto_magic_category(
        &mut order,
        &[(473, 2), (895, 3), (577, 1)]
    ));
    relog.save_if_changed(7, &order);
    assert_eq!(
        SpellOrderStoreRes::new(Some(path.clone())).load(7),
        [577, 473, 895]
    );
    assert!(SpellOrderStoreRes::new(Some(path.clone()))
        .load(8)
        .is_empty());
    std::fs::remove_file(path).ok();
}

#[test]
fn a_failed_spell_order_load_never_overwrites_the_file() {
    use crate::spell_order_store::SpellOrderStoreRes;
    let path = order_file("damaged");
    std::fs::write(&path, b"damaged").unwrap();
    let mut store = SpellOrderStoreRes::new(Some(path.clone()));
    let mut order = store.load(7);
    reconcile_order(&mut order, &[895, 473]);
    assert_eq!(order, [473, 895]);
    store.save_if_changed(7, &order);
    assert_eq!(std::fs::read(&path).unwrap(), b"damaged");
    std::fs::remove_file(path).ok();
}

fn order_file(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "kuluu-spell-order-{name}-{}.json",
        std::process::id()
    ));
    std::fs::remove_file(&path).ok();
    path
}
