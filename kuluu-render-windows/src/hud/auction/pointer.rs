//! The pointer on the auction counter.

use bevy::picking::events::PointerRelease;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use kuluu_render_core::audio_state::MenuCue;
use kuluu_render_core::snapshot::SceneState;

use super::{apply_hover, AhHotRow, AuctionRowActivated, AuctionScreenState, AuctionSellInventory};
use crate::hud::list_hover::ListHover;

/// Hover moves the cursor of whichever region the row belongs to.
pub fn auction_mouse_hover_system(
    mut screen: ResMut<AuctionScreenState>,
    inv: Res<AuctionSellInventory>,
    state: Res<SceneState>,
    mut hover: ListHover,
    rows: Query<(Entity, &Hovered, &AhHotRow)>,
    cues: Option<ResMut<Messages<MenuCue>>>,
) {
    let pointed = hover.take(rows.iter().map(|(row, hovered, _)| (row, hovered.0)));
    if !screen.active {
        return;
    }
    if let Some((_, _, row)) = pointed.and_then(|row| rows.get(row).ok()) {
        let before = screen.screen.clone();
        apply_hover(
            &mut screen,
            &state.snapshot,
            inv.rows.len(),
            row.region,
            row.slot,
        );
        if screen.screen != before {
            if let Some(mut cues) = cues {
                cues.write(MenuCue::Move);
            }
        }
    }
}

/// Click activates a row (the client confirms it exactly like Enter).
pub fn auction_mouse_click_system(
    screen: Res<AuctionScreenState>,
    rows: Query<&AhHotRow>,
    mut out: MessageWriter<AuctionRowActivated>,
    mut releases: MessageReader<PointerRelease>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = crate::hud::primary_released_rows(&mut releases, &rows, &parents);
    if !screen.active {
        return;
    }
    for row in pressed_rows {
        {
            out.write(AuctionRowActivated {
                region: row.region,
                slot: row.slot,
            });
        }
    }
}
