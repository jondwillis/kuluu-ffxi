use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use ffxi_dat::menu_text::MENU_LABEL_FILE_ID;
use ffxi_dat::roe_category::{RoeCategoryTree, ROE_ROOT_KEY};
use ffxi_dat::MenuTextTable;
use kuluu_render::hud::menu_navigation::MenuNavigationSet;
use kuluu_render::hud::vanabout_detail::QuestsDetailOverlay;
use kuluu_render::hud::vanabout_list::QuestsListPages;
use kuluu_render::keybinds::Bindings;

use super::input::{apply_actions, send_requests, turn_detail_page, validate, OpenDetail};
use super::model::{
    category_page, EminenceEntry, EminenceRequest, EmptyCategoryText, RoeCategories, CURRENT_PAGE,
    EMPTY_CATEGORY_ENTRY,
};
use super::publish::{publish_detail, publish_pages, EminencePages};
use crate::view_native::gamepad_input::PadKeyEvent;
use crate::view_native::input::handle_input_system;
use crate::view_native::text_input::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use crate::view_native::text_input::{text_input_system, WorldKeyClaims};
use crate::view_native::{AppPhase, DatRootRes};

/// The stages of the branch in one frame.
///
/// `Publish` runs in [`MenuNavigationSet::Providers`]: it rebuilds the pages
/// when the snapshot's RoE state changed and describes the open detail.
/// `Actions` runs in [`NativeProviderMenuSet::Effects`], after navigation
/// resolved the frame's keys: it answers Enter, Yes and No, sends the
/// confirmed requests, then checks the detail against the menu stack. A
/// request changes no row by itself; the rows follow the server's next
/// s2c 0x111 in the next `Publish`.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EminenceSet {
    Publish,
    Actions,
}

/// The Records of Eminence branch of the Quests window: the Current list,
/// the Objective List levels, the objective detail and its Yes | No prompt.
/// Without this plugin the Quests root keeps its rows and they open nothing.
pub struct EminencePlugin;

impl Plugin for EminencePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(EminenceEntry {
            current: CURRENT_PAGE,
            objective_list: category_page(ROE_ROOT_KEY),
        })
        .init_resource::<RoeCategories>()
        .init_resource::<EmptyCategoryText>()
        .init_resource::<EminencePages>()
        .init_resource::<OpenDetail>()
        .init_resource::<QuestsListPages>()
        .init_resource::<QuestsDetailOverlay>()
        .add_message::<ProviderMenuAction>()
        .add_message::<EminenceRequest>()
        .add_message::<KeyboardInput>()
        .add_message::<PadKeyEvent>()
        .init_resource::<WorldKeyClaims>()
        .init_resource::<Bindings>()
        .configure_sets(
            Update,
            EminenceSet::Publish.in_set(MenuNavigationSet::Providers),
        )
        .configure_sets(
            Update,
            EminenceSet::Actions.in_set(NativeProviderMenuSet::Effects),
        )
        .add_systems(
            Update,
            load_categories.run_if(resource_exists_and_changed::<DatRootRes>),
        )
        .add_systems(
            Update,
            (
                (publish_pages, publish_detail)
                    .chain()
                    .in_set(EminenceSet::Publish),
                (apply_actions, send_requests, validate)
                    .chain()
                    .in_set(EminenceSet::Actions),
            )
                .run_if(in_state(AppPhase::InGame)),
        )
        // Ahead of the menu keys, which would otherwise read numpad minus.
        .add_systems(
            Update,
            turn_detail_page
                .after(handle_input_system)
                .before(text_input_system)
                .run_if(in_state(AppPhase::InGame)),
        )
        .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn load_categories(
    root: Res<DatRootRes>,
    mut categories: ResMut<RoeCategories>,
    mut empty: ResMut<EmptyCategoryText>,
) {
    categories.0 = root
        .get()
        .map(|root| RoeCategoryTree::open_from_root(root))
        .unwrap_or_default();
    let line = root.get().and_then(|root| {
        MenuTextTable::open_from_root(root, MENU_LABEL_FILE_ID)
            .get(EMPTY_CATEGORY_ENTRY)
            .filter(|line| !line.is_empty())
            .map(str::to_owned)
    });
    empty.set_if_neq(line.map_or_else(EmptyCategoryText::default, EmptyCategoryText));
}

/// Clears the branch when play ends: disconnect, logout or character
/// switch. A zone change clears it through `publish_pages` and `validate`.
fn reset(
    mut open: ResMut<OpenDetail>,
    mut pages: ResMut<EminencePages>,
    mut lists: ResMut<QuestsListPages>,
    mut overlay: ResMut<QuestsDetailOverlay>,
) {
    *open = OpenDetail::default();
    *pages = EminencePages::default();
    lists.0.clear();
    overlay.0 = None;
}
