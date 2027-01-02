//! The comparison card over the Equipment window's item card
//! (docs/charts/ui-menus-equipment-comparison.md).

use bevy::prelude::*;
use kuluu_render_ui::hud_hide::HudHidden;

use crate::hud::event_item_card::{
    blank_item_card, show_item_card, spawn_item_card, CardText, ItemArt, ItemCardParts,
};

/// Whether the comparison card is up, and what it shows.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct EquipmentCompare {
    /// The worn item of an open card. The card stays up, empty, when there is
    /// none or when the list cursor has moved.
    card: Option<Option<u16>>,
    /// The next comparison takes the second slot of an item with two.
    second: bool,
}

impl EquipmentCompare {
    /// One press of the comparison button: it closes an open card, and else opens it on the item
    /// worn in a slot. The list that a slot opened gives that slot as the only one. In the other
    /// order `slots` are those of the highlighted item, and an ear or finger item takes the other
    /// one at the next comparison. Returns the slot compared.
    pub fn press(&mut self, slots: &[u8], worn: impl Fn(u8) -> Option<u16>) -> Option<u8> {
        if self.card.take().is_some() {
            return None;
        }
        let slot = match slots {
            [_, second, ..] if self.second => *second,
            [first, ..] => *first,
            [] => return None,
        };
        self.second = slots.len() > 1 && !self.second;
        self.card = Some(worn(slot));
        Some(slot)
    }

    /// The list cursor moved: an open card empties, and the next comparison takes the first slot.
    pub fn moved(&mut self) {
        self.card = self.card.map(|_| None);
        self.second = false;
    }

    /// The worn item of an open card, or `None` with the card closed.
    pub fn card(&self) -> Option<Option<u16>> {
        self.card
    }
}

#[derive(Component)]
struct CompareCard;

/// Spawns the hidden card on the top edge of the item card's frame.
pub(super) fn spawn(frame: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    frame
        .spawn(Node {
            position_type: PositionType::Absolute,
            left: Val::ZERO,
            right: Val::ZERO,
            bottom: Val::Percent(100.0),
            ..default()
        })
        .with_children(|over| spawn_item_card(over, placeholder, CompareCard));
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<EquipmentCompare>().add_systems(
        Update,
        draw.after(super::EquipmentListSet)
            .before(crate::hud::item_screen::yield_compass_and_clock),
    );
}

fn draw(
    compare: Res<EquipmentCompare>,
    hidden: Option<Res<HudHidden>>,
    mut art: ItemArt,
    mut cards: Query<(&mut Node, &ItemCardParts), With<CompareCard>>,
    mut text: CardText,
) {
    let shown = compare
        .card()
        .filter(|_| !hidden.is_some_and(|hidden| hidden.manual));
    for (mut node, parts) in &mut cards {
        match shown {
            Some(None) => blank_item_card(&mut node, parts, &mut text),
            item => show_item_card(item.flatten(), &mut node, parts, &mut art, &mut text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EARS: [u8; 2] = [11, 12];

    fn worn(slot: u8) -> Option<u16> {
        (slot != 12).then_some(100 + u16::from(slot))
    }

    #[test]
    fn a_press_opens_the_card_and_the_next_closes_it() {
        let mut compare = EquipmentCompare::default();
        assert_eq!(compare.press(&[4], worn), Some(4));
        assert_eq!(compare.card(), Some(Some(104)));
        assert_eq!(compare.press(&[4], worn), None);
        assert_eq!(compare.card(), None);
        assert_eq!(compare.press(&[], worn), None, "no item under the cursor");
        assert_eq!(compare.card(), None);
    }

    #[test]
    fn an_ear_item_takes_the_other_ear_at_the_next_comparison() {
        let mut compare = EquipmentCompare::default();
        assert_eq!(compare.press(&EARS, worn), Some(11));
        compare.press(&EARS, worn);
        assert_eq!(compare.press(&EARS, worn), Some(12));
        assert_eq!(compare.card(), Some(None), "nothing worn there");
        compare.press(&EARS, worn);
        assert_eq!(compare.press(&EARS, worn), Some(11));
    }

    #[test]
    fn a_cursor_move_empties_the_card_and_starts_at_the_first_slot() {
        let mut compare = EquipmentCompare::default();
        compare.press(&EARS, worn);
        compare.moved();
        assert_eq!(compare.card(), Some(None));
        compare.press(&EARS, worn);
        assert_eq!(compare.press(&EARS, worn), Some(11));
        compare.press(&EARS, worn);
        compare.moved();
        assert_eq!(compare.card(), None, "a closed card stays closed");
    }
}
