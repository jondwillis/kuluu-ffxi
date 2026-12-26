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

fn zoned_in_snapshot() -> SceneSnapshot {
    SceneSnapshot {
        stage: Stage::InZone,
        self_char_id: Some(7),
        received_self_login_form: Some(0),
        ..default()
    }
}

#[test]
fn magic_lists_publish_before_the_job_report_and_spell_list_arrive() {
    let mut snapshot = zoned_in_snapshot();
    assert!(magic_lists_publishable(&snapshot));
    snapshot.received_clistatus_main_job = Some(1);
    snapshot.spells_known_received = true;
    assert!(magic_lists_publishable(&snapshot));
}

#[test]
fn magic_lists_wait_for_the_login_form_and_leave_the_monipulator_alone() {
    let mut snapshot = zoned_in_snapshot();
    snapshot.received_self_login_form = None;
    assert!(!magic_lists_publishable(&snapshot));
    snapshot.received_self_login_form = Some(1);
    assert!(magic_filtered(&snapshot) && !magic_lists_publishable(&snapshot));
    snapshot.received_self_login_form = Some(0);
    snapshot.received_clistatus_main_job = Some(MONSTROSITY_JOB);
    assert!(magic_filtered(&snapshot) && !magic_lists_publishable(&snapshot));
}

#[test]
fn magic_lists_hold_no_spell_until_the_list_arrives() {
    let mut snapshot = zoned_in_snapshot();
    let order = [551, 473];
    assert!(listed_spells(&snapshot, &order).is_empty());
    snapshot.spells_known_received = true;
    assert_eq!(listed_spells(&snapshot, &order), order);
}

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
