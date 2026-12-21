use std::sync::Arc;

use bevy::prelude::*;
use ffxi_dat::menu_text::{MenuTextTable, OBJECTIVE_DESCRIPTION_BASE, OBJECTIVE_HELP_FILE_ID};
use ffxi_dat::DatRoot;

use crate::hud::item_dat_root::ItemDatRoot;
use kuluu_render_core::snapshot::SceneState;

/// The objective title and description for the top Help strip, resolved from
/// the install's objective table. The strip shows it when no other world
/// line does.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct ObjectiveHelpText(pub Option<(String, String)>);

/// The open objective table and the root it came from.
#[derive(Resource, Default)]
pub(super) struct ObjectiveHelpTable {
    root: Option<Arc<DatRoot>>,
    table: Option<MenuTextTable>,
}

pub(super) fn update_help(
    state: Option<Res<SceneState>>,
    root: Option<Res<ItemDatRoot>>,
    mut table: ResMut<ObjectiveHelpTable>,
    mut text: ResMut<ObjectiveHelpText>,
) {
    let root = root.and_then(|root| root.0.clone());
    let same_root = match (&root, &table.root) {
        (Some(now), Some(open)) => Arc::ptr_eq(now, open),
        (None, None) => true,
        _ => false,
    };
    if !same_root {
        table.table = root
            .as_deref()
            .map(|root| MenuTextTable::open_from_root(root, OBJECTIVE_HELP_FILE_ID));
        table.root = root;
    }
    let help = state.and_then(|state| state.snapshot.objective.help);
    let resolved = help.and_then(|help| {
        let table = table.table.as_ref()?;
        let title = table.get(help.title)?;
        let description = table.get(help.description.checked_add(OBJECTIVE_DESCRIPTION_BASE)?)?;
        Some((title.to_owned(), description.to_owned()))
    });
    if text.0 != resolved {
        text.0 = resolved;
    }
}
