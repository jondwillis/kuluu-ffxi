//! Shared building blocks for the Equipment and Items HUD windows:
//! transparent icon placeholder and item-detail composition. Window chrome
//! and colors live in `hud::style`.

use bevy::prelude::*;

use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::{item_detail, item_meta};

pub use crate::hud::style::{
    cursor_prefix, text_font, theme, window_frame as framed_box, WINDOW_Z,
};

pub fn transparent_placeholder(images: &mut Assets<Image>) -> Handle<Image> {
    use bevy::asset::RenderAssetUsages;
    use bevy::image::ImageSampler;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let mut image = Image::new(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        vec![0u8, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    images.add(image)
}

/// Swap the art on an icon plate spawned over a [`transparent_placeholder`]. An
/// empty row or slot keeps its plate but shows no art, so a list holds its
/// height instead of collapsing.
pub fn set_icon(image: &mut ImageNode, handle: Option<Handle<Image>>) {
    let want_alpha = if handle.is_some() { 1.0 } else { 0.0 };
    if let Some(h) = handle {
        if image.image != h {
            image.image = h;
        }
    }
    if image.color.alpha() != want_alpha {
        image.color.set_alpha(want_alpha);
    }
}

/// What [`focus_detail`] returns as the item name when nothing is focused;
/// exported so a window that wants its own empty-slot wording can tell the
/// prompt apart from a real item name.
pub const NO_ITEM_PROMPT: &str = "Select an item.";

/// The name + detail rows for a focused item, shared by both windows so the
/// item card reads identically wherever it appears. `None` yields the retail
/// [`NO_ITEM_PROMPT`].
pub fn focus_detail(
    item_no: Option<u16>,
    focused_slot: Option<(u8, u8)>,
    snap: &kuluu_snapshot::SceneSnapshot,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> (String, Vec<String>) {
    let (name, rows, _) =
        focus_detail_with_footer(item_no, focused_slot, snap, dat_root, icon_cache);
    (name, rows)
}

pub(crate) fn focus_detail_with_footer(
    item_no: Option<u16>,
    focused_slot: Option<(u8, u8)>,
    snap: &kuluu_snapshot::SceneSnapshot,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> (String, Vec<String>, Option<usize>) {
    let Some(item_no) = item_no else {
        return (NO_ITEM_PROMPT.to_string(), Vec::new(), None);
    };
    let dat = icon_cache
        .table(dat_root)
        .and_then(|table| item_detail::lookup_static(&table, item_no));
    let detail = item_meta::compose_item_detail(item_no, focused_slot, snap, dat.clone());
    // The detail box titles an item by its log name, which the DAT reader fills
    // from the menu name when absent (zdd15 frames 04-09).
    let name = dat
        .as_ref()
        .map(|s| detail_title(&s.log_name))
        .filter(|n| !n.is_empty())
        .or_else(|| ffxi_vocab::item_names::lookup(item_no).map(|s| s.to_string()))
        .unwrap_or_else(|| format!("Item #{item_no}"));
    let rows = item_detail::detail_rows(&detail);
    let footer = dat
        .as_ref()
        .and_then(|s| s.furnishing)
        .and_then(|_| rows.len().checked_sub(1));
    (name, rows, footer)
}

/// The focused item's DAT flags for its detail badges; 0 without an item.
pub fn focus_flags(
    item_no: Option<u16>,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> u16 {
    item_no
        .and_then(|item_no| {
            icon_cache
                .table(dat_root)
                .and_then(|table| item_detail::lookup_static(&table, item_no))
        })
        .map_or(0, |s| s.flags)
}

/// Equipped items' list rows and detail titles (zdd15 frames 06 and 16, glyph
/// core; kuluu-next-o5e).
pub const EQUIPPED: Color = Color::srgb(150.0 / 255.0, 245.0 / 255.0, 170.0 / 255.0);

/// An inventory-first Equipment candidate awaiting its destination slot.
pub const PENDING_EQUIPMENT: Color = Color::srgb(1.0, 157.0 / 255.0, 117.0 / 255.0);

/// Whether an inventory item is worn. The snapshot names worn items by number
/// only, so a locked copy of a worn item number counts; linkshells are locked
/// but never in `equipped`.
pub fn is_equipped(
    item: &kuluu_snapshot::InventoryItem,
    snap: &kuluu_snapshot::SceneSnapshot,
) -> bool {
    item.locked && snap.equipped.contains(&Some(item.item_no))
}

/// A log name with a capital first letter: "onion sword" reads "Onion sword"
/// (17f frame 68, zdd15 frames 04-09).
pub fn detail_title(log_name: &str) -> String {
    let mut chars = log_name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(item_no: u16, locked: bool) -> kuluu_snapshot::InventoryItem {
        kuluu_snapshot::InventoryItem {
            container: 0,
            index: 1,
            item_no,
            quantity: 1,
            locked,
            unselectable: false,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        }
    }

    #[test]
    fn only_locked_copies_of_worn_items_read_as_equipped() {
        let mut snap = kuluu_snapshot::SceneSnapshot::default();
        snap.equipped[8] = Some(12_505);
        assert!(is_equipped(&item(12_505, true), &snap));
        assert!(!is_equipped(&item(12_505, false), &snap), "a spare pair");
        assert!(
            !is_equipped(&item(513, true), &snap),
            "a linkshell is locked, not worn"
        );
    }
}
