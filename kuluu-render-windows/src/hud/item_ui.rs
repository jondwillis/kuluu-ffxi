//! Shared building blocks for the Equipment and Items HUD windows:
//! transparent icon placeholder and item-detail composition. Window chrome
//! and colors live in `hud::style`.

use bevy::prelude::*;

use crate::hud::detail_badges::BadgeInput;
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::{item_detail, item_meta};
pub use item_meta::ItemInstance;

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
pub fn set_icon(image: &mut Mut<ImageNode>, handle: Option<Handle<Image>>) {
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
pub const NO_ITEM_PROMPT: &str = kuluu_snapshot::prompt_text::SELECT_AN_ITEM;

/// The name + detail rows for a focused item, shared by both windows so the
/// item card reads identically wherever it appears. `None` yields the reference
/// [`NO_ITEM_PROMPT`].
pub fn focus_detail(
    item_no: Option<u16>,
    instance: ItemInstance,
    snap: &kuluu_snapshot::SceneSnapshot,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> (String, Vec<String>) {
    let (name, rows, _) = focus_detail_with_footer(item_no, instance, snap, dat_root, icon_cache);
    (name, rows)
}

/// The name and the rows of the page that `turn` shows, for a window with a compact card. A slot
/// item has its own rows and pages, such as its augments. Without `turn` the first page shows.
pub(crate) fn focus_detail_page(
    item_no: Option<u16>,
    instance: ItemInstance,
    snap: &kuluu_snapshot::SceneSnapshot,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
    turn: Option<&mut item_detail::ItemDetailPage>,
) -> (String, Vec<String>) {
    let slot = match instance {
        ItemInstance::Slot { container, index } => Some((container, index)),
        _ => None,
    };
    let (name, card, _) = focus_card(item_no, instance, snap, dat_root, icon_cache);
    let focus = item_no.map(|item_no| {
        let (container, index) = slot.unwrap_or((u8::MAX, u8::MAX));
        (container, index, item_no)
    });
    let detail = instance_detail(snap, focus.filter(|_| slot.is_some()), dat_root, icon_cache);
    let mut first = item_detail::ItemDetailPage::default();
    let turn = turn.unwrap_or(&mut first);
    let page = card.instance_page(turn, focus, super::style::DETAIL_ROWS_COMPACT, detail);
    (name, page.rows_with_arrow())
}

pub(crate) fn focus_detail_with_footer(
    item_no: Option<u16>,
    instance: ItemInstance,
    snap: &kuluu_snapshot::SceneSnapshot,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> (String, Vec<String>, Option<usize>) {
    let (name, card, furnishing) = focus_card(item_no, instance, snap, dat_root, icon_cache);
    let footer = card.rows.len().checked_sub(1).filter(|_| furnishing);
    (name, card.rows, footer)
}

/// The name and paged card text for a focused item, for the windows that
/// page a long card. The flag is true for a furnishing.
pub(crate) fn focus_card(
    item_no: Option<u16>,
    instance: ItemInstance,
    snap: &kuluu_snapshot::SceneSnapshot,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> (String, item_detail::DetailCard, bool) {
    let Some(item_no) = item_no else {
        return (NO_ITEM_PROMPT.to_string(), Default::default(), false);
    };
    let table = icon_cache.table(dat_root);
    let dat = table
        .as_deref()
        .and_then(|table| item_detail::lookup_static(table, item_no));
    let detail = item_meta::compose_item_detail(item_no, instance, snap, dat.clone());
    let name = item_meta::ItemDisplayName::detail(table.as_deref(), item_no);
    let furnishing = dat.as_ref().is_some_and(|s| s.furnishing.is_some());
    (name, item_detail::detail_card(&detail), furnishing)
}

/// The name and paged card text for an item shown without an inventory
/// instance, such as an event preview.
pub(crate) fn focus_event_card(
    item_no: u16,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> (String, item_detail::DetailCard, bool) {
    let table = icon_cache.table(dat_root);
    let dat = table
        .as_deref()
        .and_then(|table| item_detail::lookup_static(table, item_no));
    let detail = item_meta::compose_event_item_detail(dat.clone());
    let name = item_meta::ItemDisplayName::detail(table.as_deref(), item_no);
    let furnishing = dat.as_ref().is_some_and(|s| s.furnishing.is_some());
    (name, item_detail::detail_card(&detail), furnishing)
}

/// The focused item's DAT flags; 0 without an item.
pub fn focus_flags(
    item_no: Option<u16>,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> u16 {
    item_no
        .and_then(|item_no| {
            icon_cache
                .table(dat_root)
                .and_then(|table| item_detail::static_badge_fields(&table, item_no))
        })
        .map_or(0, |(flags, _)| flags)
}

/// The DAT badge inputs of an item; an instance adds its augment and bag.
pub fn badge_input(
    item_no: Option<u16>,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> BadgeInput {
    let Some(item_no) = item_no else {
        return BadgeInput::default();
    };
    let (flags, item_type) = icon_cache
        .table(dat_root)
        .and_then(|table| item_detail::static_badge_fields(&table, item_no))
        .unwrap_or((0, 0));
    BadgeInput {
        item_no,
        item_type,
        flags,
        ..Default::default()
    }
}

/// Fills an item's instance badge inputs from the focused bag slot.
pub fn with_slot(
    mut input: BadgeInput,
    slot: Option<(u8, u8)>,
    snap: &kuluu_snapshot::SceneSnapshot,
) -> BadgeInput {
    if let Some((container, index)) = slot {
        input.augment = augment_header(snap, container, index, input.item_no).unwrap_or_default();
        input.temporary = container == ffxi_proto::map::container::LOC_TEMPITEMS;
    }
    input
}

/// The leading extdata bytes of the exact instance at `(container, index)`.
pub fn detail_extdata(
    snap: &kuluu_snapshot::SceneSnapshot,
    container: u8,
    index: u8,
    item_no: u16,
) -> Option<[u8; 12]> {
    snap.item_augment_headers
        .iter()
        .find(|h| h.container == container && h.slot == index && h.item == item_no)
        .map(|h| h.extdata)
}

/// The augment kind and sub-kind of the exact instance at `(container, index)`.
pub fn augment_header(
    snap: &kuluu_snapshot::SceneSnapshot,
    container: u8,
    index: u8,
    item_no: u16,
) -> Option<[u8; 2]> {
    snap.item_augment_headers
        .iter()
        .find(|h| h.container == container && h.slot == index && h.item == item_no)
        .map(|h| [h.kind, h.sub_kind])
}

/// The augment description lines for the focused instance, from the
/// installed client's format table. An item with no table emits no lines.
fn augment_description_lines(
    snap: &kuluu_snapshot::SceneSnapshot,
    instance: Option<(u8, u8, u16)>,
    augments: Option<&kuluu_snapshot::ItemAugments>,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> Vec<String> {
    let (Some((container, index, item_no)), Some(augment)) = (instance, augments) else {
        return Vec::new();
    };
    let sub_kind = augment_header(snap, container, index, item_no)
        .map(|header| header[1])
        .unwrap_or(0);
    augment_word_lines(&augment.words, item_no, sub_kind, dat_root, icon_cache)
}

fn augment_word_lines(
    words: &[u16; 5],
    item_no: u16,
    sub_kind: u8,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> Vec<String> {
    icon_cache
        .augment_text(dat_root)
        .map(|formats| {
            ffxi_vocab::augments::description_lines(words, item_no, sub_kind, |id| {
                formats.format(id)
            })
        })
        .map(drawable_lines)
        .unwrap_or_default()
}

/// Instance lines as the card draws them, each element icon as its cell.
fn drawable_lines(lines: Vec<String>) -> Vec<String> {
    lines
        .iter()
        .map(|line| kuluu_render_ui::ui_font::drawable_text(line).into_owned())
        .collect()
}

/// What the focused instance adds to its card: the summary field and the
/// description-page lines, from its escutcheon progress, its extdata builder
/// or its augment words, in that order.
pub(crate) fn instance_detail(
    snap: &kuluu_snapshot::SceneSnapshot,
    instance: Option<(u8, u8, u16)>,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> item_detail::InstanceDetail {
    let escutcheon = instance.and_then(|key| {
        snap.item_escutcheons
            .iter()
            .find(|entry| (entry.container, entry.slot, entry.item) == key)
    });
    if let Some((entry, text)) =
        escutcheon.and_then(|entry| icon_cache.escutcheon(dat_root).map(|text| (entry, text)))
    {
        let progress = entry.progress;
        return item_detail::InstanceDetail {
            summary: text.summary(progress.hundredths),
            summary_capped: false,
            page: text.objective_lines(progress.penalty, progress.objective),
        };
    }
    if let Some(detail) = extdata_detail(snap, instance, dat_root, icon_cache) {
        return built_detail(detail);
    }
    let augments = instance.and_then(|(container, index, item_no)| {
        item_meta::find_augments(snap, container, index, item_no)
    });
    item_detail::InstanceDetail {
        page: augment_description_lines(snap, instance, augments, dat_root, icon_cache),
        ..Default::default()
    }
}

/// What the item data of an event query row adds to the row's card, as [`instance_detail`] does
/// for a held item.
pub(crate) fn event_item_detail(
    item_no: u16,
    data: &[u8; 12],
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> item_detail::InstanceDetail {
    let mut extdata = [0u8; 24];
    extdata[..data.len()].copy_from_slice(data);
    let built = ffxi_proto::decode::detail_extdata(item_no, &extdata)
        .and_then(|leading| extdata_text(item_no, &leading, dat_root, icon_cache));
    if let Some(detail) = built {
        return built_detail(detail);
    }
    let page = ffxi_proto::decode::AugmentExtdata::decode(&extdata)
        .map(|augment| augment_word_lines(&augment.words, item_no, data[1], dat_root, icon_cache))
        .unwrap_or_default();
    item_detail::InstanceDetail {
        page,
        ..Default::default()
    }
}

fn built_detail(detail: ffxi_dat::extdata_detail::DetailText) -> item_detail::InstanceDetail {
    item_detail::InstanceDetail {
        summary: detail.summary,
        summary_capped: detail.summary_capped,
        page: drawable_lines(detail.page),
    }
}

/// The text of the focused instance's own extdata builder, if it has one.
fn extdata_detail(
    snap: &kuluu_snapshot::SceneSnapshot,
    instance: Option<(u8, u8, u16)>,
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> Option<ffxi_dat::extdata_detail::DetailText> {
    let (container, index, item_no) = instance?;
    let extdata = detail_extdata(snap, container, index, item_no)?;
    extdata_text(item_no, &extdata, dat_root, icon_cache)
}

fn extdata_text(
    item_no: u16,
    extdata: &[u8; 12],
    dat_root: &ItemDatRoot,
    icon_cache: &mut ItemIconCache,
) -> Option<ffxi_dat::extdata_detail::DetailText> {
    let table = icon_cache.table(dat_root)?;
    let (_, item_type) = item_detail::static_badge_fields(&table, item_no)?;
    icon_cache
        .detail_data(dat_root)?
        .detail(item_no, item_type, extdata, &|element| {
            kuluu_render_ui::ui_font::ElementIcon::from_index(element)
                .map(kuluu_render_ui::ui_font::ElementIcon::cell)
                .unwrap_or_default()
        })
}

/// Equipped items' list rows and detail titles (glyph core).
pub const EQUIPPED: Color = Color::srgb_u8(150, 245, 170);

/// A "(Remove All)" row (docs/stage41-check-implement-d433-w250-20261227.json).
pub const REMOVE_ALL: Color = Color::srgb_u8(255, 255, 177);

/// Temporary items' list rows: a light salmon glyph core, about
/// (255, 205, 172) in the reference Items window (docs/items-window-observations.md).
pub const TEMPORARY: Color = Color::srgb_u8(255, 205, 172);

/// Usable items' list rows (food, medicine, crystals, toolbags): a yellow
/// glyph core. The reference gradient runs from about (255, 255, 170) at the
/// top of a glyph to (255, 255, 200) at the bottom (docs/items-window-observations.md).
pub const USABLE: Color = Color::Srgba(bevy::color::Srgba::new(1.0, 1.0, 185.0 / 255.0, 1.0));

/// An inventory-first Equipment candidate awaiting its destination slot.
pub const PENDING_EQUIPMENT: Color = Color::srgb_u8(255, 157, 117);

/// The colour of an item name in a list row or detail title: worn items are
/// green, items the character cannot use are dim, usable items are yellow,
/// and the rest take `plain`.
pub fn item_name_color(equipped: bool, usable: bool, unusable: bool, plain: Color) -> Color {
    if equipped {
        EQUIPPED
    } else if unusable {
        theme::MUTED
    } else if usable {
        USABLE
    } else {
        plain
    }
}

pub use crate::hud::item_meta::{detail_title, is_equipped};

/// Whether an inventory item is the Linkshell, Pearlsack or Linkpearl in
/// linkshell slot 1 or 2. The reference dims that row in the Items list and
/// in a storage window's inventory pane (docs/items-auto-sort-observations.md,
/// docs/moogle-storage-observations.md). `equipped` has no linkshell slots, so
/// this joins the slot receipts in `self_chat_sources` to the item by slot.
pub fn is_equipped_linkshell(
    item: &kuluu_snapshot::InventoryItem,
    snap: &kuluu_snapshot::SceneSnapshot,
) -> bool {
    let Some(chat) = snap.self_chat_sources.as_ref() else {
        return false;
    };
    (513..=515).contains(&item.item_no)
        && item.index != 0
        && snap.self_char_id == Some(chat.self_id)
        && chat.linkshells.iter().any(|slot| {
            slot.reference.value.container == item.container
                && slot.reference.value.index == item.index
        })
}

/// Whether an item list draws the item dim and opens nothing on it
/// (docs/charts/audio-system-sound-triggers.md, "Dim item rows"). `items_window` is the Items
/// window, which keeps a spent or recharging item bright. The other lists draw it dim.
pub fn item_row_dim(
    items_window: bool,
    item: &kuluu_snapshot::InventoryItem,
    snap: &kuluu_snapshot::SceneSnapshot,
    now_vana: u32,
) -> bool {
    use ffxi_proto::decode::lock_flg;
    let held = item.unselectable
        || !matches!(item.lock_flg, 0 | lock_flg::NO_DROP | lock_flg::MANNEQUIN)
        || is_equipped_linkshell(item, snap);
    held || (!items_window && crate::hud::item_meta::item_unusable(item, now_vana))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reserved_item_is_dim_and_a_spent_one_only_where_items_are_used() {
        let snap = kuluu_snapshot::SceneSnapshot::default();
        let dim =
            |window, item: &kuluu_snapshot::InventoryItem| item_row_dim(window, item, &snap, 100);
        // Worn and mannequin items stay open. An item in use, a worn linkshell or a placed
        // furnishing, and an item on sale do not.
        for (lock_flg, want) in [
            (0, false),
            (0x05, false),
            (0x1B, false),
            (0x0F, true),
            (0x13, true),
            (0x19, true),
        ] {
            let held = kuluu_snapshot::InventoryItem {
                lock_flg,
                ..item(4112, lock_flg != 0)
            };
            assert_eq!(dim(true, &held), want, "lock flag {lock_flg}");
            assert_eq!(dim(false, &held), want, "lock flag {lock_flg}");
        }
        let spent = kuluu_snapshot::InventoryItem {
            charges_remaining: Some(0),
            ..item(4112, false)
        };
        assert!(!dim(true, &spent));
        assert!(dim(false, &spent));
    }

    fn item(item_no: u16, locked: bool) -> kuluu_snapshot::InventoryItem {
        kuluu_snapshot::InventoryItem {
            container: 0,
            index: 1,
            item_no,
            quantity: 1,
            locked,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        }
    }

    #[test]
    fn an_element_icon_in_an_instance_line_draws_as_its_cell() {
        let earth = char::from_u32(u32::from(ffxi_dat::dmsg::ELEMENT_ICON_BASE) + 3).unwrap();
        assert_eq!(
            drawable_lines(vec![format!("{earth}+2 ")]),
            [format!(
                "{}+2 ",
                kuluu_render_ui::ui_font::ElementIcon::Earth.cell()
            )]
        );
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

    fn chat_sources(self_id: u32, slots: [(u8, u8); 2]) -> kuluu_snapshot::SelfChatSources {
        use kuluu_snapshot::{
            ChatLinkshellItem, ChatLinkshellReference, ChatLinkshellSource, ChatSourceValue,
        };
        kuluu_snapshot::SelfChatSources {
            self_id,
            zone_generation: 0,
            epoch: 1,
            revision: 1,
            linkshells: slots.map(|(container, index)| ChatLinkshellSource {
                reference: ChatSourceValue::received(ChatLinkshellReference { container, index }),
                item: ChatSourceValue::initialized(ChatLinkshellItem::default()),
            }),
            linkshell_bypass: ChatSourceValue::initialized(0),
            unity_affiliation: ChatSourceValue::initialized(0),
            unity_ready: ChatSourceValue::initialized(false),
            unity_chat_preference: ChatSourceValue::initialized(0),
        }
    }

    #[test]
    fn the_shell_or_pearl_in_either_linkshell_slot_reads_as_equipped() {
        let mut snap = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(12),
            ..Default::default()
        };
        let at = |index, item_no| kuluu_snapshot::InventoryItem {
            index,
            ..item(item_no, true)
        };
        assert!(!is_equipped_linkshell(&at(9, 513), &snap), "no receipts");
        snap.self_chat_sources = Some(chat_sources(12, [(0, 9), (0, 14)]));
        assert!(is_equipped_linkshell(&at(9, 513), &snap), "slot 1 shell");
        assert!(is_equipped_linkshell(&at(14, 515), &snap), "slot 2 pearl");
        assert!(
            !is_equipped_linkshell(&at(10, 513), &snap),
            "a spare shell stays bright"
        );
        assert!(
            !is_equipped_linkshell(&at(9, 4413), &snap),
            "another item moved into the referenced slot"
        );
        snap.self_chat_sources = Some(chat_sources(12, [(0, 0), (0, 0)]));
        assert!(!is_equipped_linkshell(&at(0, 513), &snap), "empty slots");
        snap.self_chat_sources = Some(chat_sources(11, [(0, 9), (0, 0)]));
        assert!(
            !is_equipped_linkshell(&at(9, 513), &snap),
            "another character's receipts"
        );
    }
}
