//! The "Downloading data" indicator that stands in the help box, in place of
//! the help line, while the Search Results window waits for its answer
//! (docs/search-results-open-burst-paired-implement-084c-w697-20261226.json).

use bevy::picking::Pickable;
use bevy::prelude::*;

use crate::hud::downloading_indicator::spawn_downloading_indicator;
use crate::hud::style::{self, theme};
use kuluu_render_ui::input_mode::InputMode;

/// The help line's slot, which the indicator takes over.
#[derive(Component)]
pub(super) struct HintSlot;

#[derive(Component)]
pub(super) struct DownloadingSlot;

pub(super) fn spawn_slot(body: &mut ChildSpawnerCommands) {
    body.spawn((
        DownloadingSlot,
        Node {
            flex_grow: 1.0,
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            display: Display::None,
            ..default()
        },
        Pickable::IGNORE,
    ))
    .with_children(|slot| {
        spawn_downloading_indicator(slot, style::text_font(12.0), theme::TEXT);
    });
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Update, show_downloading);
}

pub(super) fn show_downloading(
    mode: Res<InputMode>,
    mut hints: Query<&mut Node, (With<HintSlot>, Without<DownloadingSlot>)>,
    mut slots: Query<&mut Node, (With<DownloadingSlot>, Without<HintSlot>)>,
) {
    let pending = crate::hud::player_search::results_pending(mode.menu_presentation());
    let (hint, slot) = if pending {
        (Display::None, Display::Flex)
    } else {
        (Display::Flex, Display::None)
    };
    for mut node in &mut hints {
        if node.display != hint {
            node.display = hint;
        }
    }
    for mut node in &mut slots {
        if node.display != slot {
            node.display = slot;
        }
    }
}
