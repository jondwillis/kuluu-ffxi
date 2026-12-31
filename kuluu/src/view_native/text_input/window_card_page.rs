//! The page key of the item card in the Auction House, Delivery Box and Check windows
//! (docs/charts/input-window-gamepad.md, "Item card"). The menu windows with a card take the key
//! in [`super::inventory_menu`].

use bevy::input::ButtonState;
use bevy::prelude::*;
use kuluu_render::hud::delivery::DeliveryScreenState;
use kuluu_render::hud::item_detail::WindowCardPage;
use kuluu_render::{Bindings, InputMode};

use super::inventory_menu::is_card_page_key;
use super::{KeyEventStreams, WorldKeyClaims};
use crate::view_native::input::handle_input_system;
use crate::view_native::AppPhase;

/// Turns the card. Without this plugin the first page stays.
pub struct WindowCardPagePlugin;

impl Plugin for WindowCardPagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WindowCardPage>().add_systems(
            Update,
            turn_card
                .after(handle_input_system)
                .before(super::text_input_system)
                .run_if(in_state(AppPhase::InGame)),
        );
    }
}

/// Whether `mode` is a window whose card this page belongs to.
pub(in crate::view_native) fn shows_card(mode: &InputMode, types_recipient: bool) -> bool {
    match mode {
        InputMode::Auction | InputMode::Check => true,
        InputMode::DeliveryBox => !types_recipient,
        _ => false,
    }
}

fn turn_card(
    mut events: KeyEventStreams,
    mode: Res<InputMode>,
    bindings: Res<Bindings>,
    delivery: Option<Res<DeliveryScreenState>>,
    mut card: ResMut<WindowCardPage>,
    mut claims: ResMut<WorldKeyClaims>,
) {
    let pad: Vec<_> = events.pad.read().map(|event| event.0.clone()).collect();
    let types_recipient = delivery.is_some_and(|screen| screen.recipient_buf.is_some());
    if !shows_card(&mode, types_recipient) {
        events.keyboard.clear();
        if mode.is_changed() {
            card.0.reset();
        }
        return;
    }
    for event in events.keyboard.read().chain(&pad) {
        if event.state == ButtonState::Pressed
            && is_card_page_key(event, events.held.as_deref(), &bindings)
        {
            card.0.request_turn();
            claims.claim(&event.logical_key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_recipient_keeps_the_page_key() {
        assert!(shows_card(&InputMode::DeliveryBox, false));
        assert!(!shows_card(&InputMode::DeliveryBox, true));
        assert!(shows_card(&InputMode::Auction, false));
        assert!(!shows_card(&InputMode::World, false));
    }
}
