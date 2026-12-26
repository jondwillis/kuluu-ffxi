//! Item use presentation: the ready pose of a category 9 start and the effect DAT of a category 5
//! finish. The shared action overlay and scheduler run both. Without this plugin they skip item
//! actions; their pending-load and actor cleanup stays with them.

use bevy::prelude::*;
use ffxi_proto::melee::{CATEGORY_ITEM_FINISH, CATEGORY_ITEM_START};

/// Present while [`ItemUsePresentationPlugin`] owns item actions.
#[derive(Resource, Debug, Clone, Copy)]
pub struct ItemUsePresentation;

impl ItemUsePresentation {
    /// Whether a shared dispatcher presents an action of `action_kind`: an item action only while
    /// the plugin is composed, every other action always.
    pub fn admits(presentation: Option<&Self>, action_kind: u8) -> bool {
        presentation.is_some() || !matches!(action_kind, CATEGORY_ITEM_START | CATEGORY_ITEM_FINISH)
    }

    /// The effect DAT of an item finish, keyed by the received result animation and never by the
    /// item id: selectors below 100 sit on one file-table base and the rest on a second one
    /// (docs/item-use-motion-observations.json). That DAT's `main` links the caster's own finish
    /// routine, the drink or eat motion.
    pub fn effect_file_id(animation: u16) -> u32 {
        const LOW_BANK: u32 = 0x1330;
        const HIGH_BANK: u32 = 0xDCA5;
        let animation = u32::from(animation);
        let bank = if animation >= 100 {
            HIGH_BANK
        } else {
            LOW_BANK
        };
        bank + animation
    }
}

pub struct ItemUsePresentationPlugin;

impl Plugin for ItemUsePresentationPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(ItemUsePresentation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omission_withholds_only_the_item_categories() {
        for kind in 0..=u8::MAX {
            let item = matches!(kind, CATEGORY_ITEM_START | CATEGORY_ITEM_FINISH);
            assert_eq!(ItemUsePresentation::admits(None, kind), !item, "{kind}");
            assert!(ItemUsePresentation::admits(
                Some(&ItemUsePresentation),
                kind
            ));
        }
    }

    #[test]
    #[should_panic]
    fn a_second_item_owner_is_rejected() {
        App::new().add_plugins((ItemUsePresentationPlugin, ItemUsePresentationPlugin));
    }
}
