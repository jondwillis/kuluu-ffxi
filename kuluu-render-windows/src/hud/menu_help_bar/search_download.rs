//! The "Downloading data" indicator that stands in the help box, in place of
//! the help line, until the Search Results window shows its answer
//! (docs/search-results-open-burst-paired-implement-084c-w697-20261226.json).

use bevy::picking::Pickable;
use bevy::prelude::*;

use super::marquee::{MenuHelpBusy, MenuHelpScrollSet};
use crate::hud::downloading_indicator::spawn_downloading_indicator;
use crate::hud::player_search::{results_focus, results_pending, ResultsWindow};
use crate::hud::style::{self, theme};
use crate::hud::window_effect::{WindowEffectSet, WindowHeldBack};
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
    app.init_resource::<MenuHelpBusy>().add_systems(
        PostUpdate,
        show_downloading
            .after(WindowEffectSet)
            .before(MenuHelpScrollSet)
            .before(bevy::ui::UiSystems::Layout),
    );
}

/// An answer that arrives during the window's open transition changes the help box only when the
/// transition ends, together with the title and the rows
/// (docs/search-results-help-box-transition-implement-084c-w736-20261226.json).
pub(super) fn show_downloading(
    mode: Res<InputMode>,
    mut downloading: Local<bool>,
    busy: Option<ResMut<MenuHelpBusy>>,
    held_back: Query<(), (With<ResultsWindow>, With<WindowHeldBack>)>,
    mut hints: Query<&mut Node, (With<HintSlot>, Without<DownloadingSlot>)>,
    mut slots: Query<&mut Node, (With<DownloadingSlot>, Without<HintSlot>)>,
) {
    let mode = mode.menu_presentation();
    let held = results_focus(mode).is_some() && !held_back.is_empty();
    *downloading = results_pending(mode) || (*downloading && held);
    if let Some(mut busy) = busy {
        busy.0 = *downloading;
    }
    let (hint, slot) = if *downloading {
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
