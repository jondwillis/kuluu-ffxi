//! The item card of the player's own successful synthesis: the product's icon,
//! name and description at the lower left, over the chat log.
//!
//! The reference opens it when the s2c 0x06F success arrives and closes it
//! about 5 s later. A failed synthesis opens none, and a high-quality success
//! shows the same card
//! (docs/synthesis-result-card-implement-3417-w25-20261223.json). The card is
//! the event item card's layout ([`crate::hud::event_item_card`]); it closes
//! with the zone and the session.

use bevy::prelude::*;

use crate::hud::event_item_card::{
    show_item_card, spawn_item_card, CardText, ItemArt, ItemCardParts,
};
use kuluu_render_core::snapshot::SceneState;

/// How long the card stays after the result arrives, in seconds.
pub const CARD_SECONDS: f32 = 5.3;

/// The card's root, a child of the bottom-left stack.
#[derive(Component)]
pub struct SynthesisResultCard;

/// The card being shown and the last result receipt that was read.
#[derive(Resource, Debug, Default)]
pub struct SynthesisCardState {
    receipt: u64,
    zone_generation: u64,
    item: Option<u16>,
    seconds_left: f32,
}

impl SynthesisCardState {
    /// Steps the card by `dt` seconds against the latest result, and returns
    /// the item to show.
    fn step(
        &mut self,
        result: Option<&kuluu_snapshot::SynthesisResult>,
        zone_generation: u64,
        dt: f32,
    ) -> Option<u16> {
        let zone_changed = self.zone_generation != zone_generation;
        self.zone_generation = zone_generation;
        self.seconds_left -= dt;
        if zone_changed || result.is_none() || self.seconds_left <= 0.0 {
            self.item = None;
        }
        let receipt = result.map_or(0, |r| r.receipt);
        if receipt != self.receipt {
            self.receipt = receipt;
            self.item = result
                .filter(|r| kuluu_snapshot::synthesis_made_product(r.result) && r.item_no != 0)
                .map(|r| r.item_no);
            self.seconds_left = CARD_SECONDS;
        }
        self.item
    }
}

/// Spawns the hidden synthesis card in the bottom-left stack's compass column.
pub fn spawn_synthesis_result_card_as_child(
    col: &mut ChildSpawnerCommands,
    placeholder: Handle<Image>,
) {
    spawn_item_card(col, placeholder, SynthesisResultCard);
}

fn update_synthesis_result_card(
    state: Res<SceneState>,
    time: Res<Time>,
    hud_hidden: Option<Res<kuluu_render_ui::hud_hide::HudHidden>>,
    mut shown: ResMut<SynthesisCardState>,
    mut art: ItemArt,
    mut cards: Query<(&mut Node, &ItemCardParts), With<SynthesisResultCard>>,
    mut card: CardText,
) {
    let snap = &state.snapshot;
    let item = shown.step(
        snap.synthesis_result.as_ref(),
        snap.zone_generation,
        time.delta_secs(),
    );
    let item = item.filter(|_| !hud_hidden.is_some_and(|h| h.any()));
    for (mut node, parts) in &mut cards {
        show_item_card(item, &mut node, parts, &mut art, &mut card);
    }
}

/// The single owner of the synthesis result card.
pub struct SynthesisResultCardPlugin;

impl Plugin for SynthesisResultCardPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SynthesisCardState>().add_systems(
            Update,
            update_synthesis_result_card.before(crate::hud::item_screen::yield_compass_and_clock),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(receipt: u64, code: u8) -> kuluu_snapshot::SynthesisResult {
        kuluu_snapshot::SynthesisResult {
            result: code,
            grade: 0,
            count: 1,
            item_no: 660,
            crystal: 4096,
            materials: [0; 8],
            receipt,
        }
    }

    #[test]
    fn a_success_shows_its_product_for_the_card_time() {
        let mut shown = SynthesisCardState::default();
        let first = result(1, 0);
        assert_eq!(shown.step(Some(&first), 0, 0.1), Some(660));
        assert_eq!(shown.step(Some(&first), 0, CARD_SECONDS - 0.2), Some(660));
        assert_eq!(shown.step(Some(&first), 0, 0.3), None);
        assert_eq!(
            shown.step(Some(&first), 0, 0.1),
            None,
            "one card per result"
        );
    }

    #[test]
    fn a_failure_shows_no_card_and_replaces_an_open_one() {
        let mut shown = SynthesisCardState::default();
        assert_eq!(shown.step(Some(&result(1, 1)), 0, 0.1), None);
        assert_eq!(shown.step(Some(&result(2, 0x0C)), 0, 0.1), Some(660));
        assert_eq!(shown.step(Some(&result(3, 2)), 0, 0.1), None);
    }

    #[test]
    fn a_zone_change_or_session_reset_closes_the_card() {
        let mut shown = SynthesisCardState::default();
        let made = result(1, 0);
        assert_eq!(shown.step(Some(&made), 0, 0.1), Some(660));
        assert_eq!(shown.step(Some(&made), 1, 0.1), None);
        let again = result(2, 0);
        assert_eq!(shown.step(Some(&again), 1, 0.1), Some(660));
        assert_eq!(shown.step(None, 1, 0.1), None);
    }
}
