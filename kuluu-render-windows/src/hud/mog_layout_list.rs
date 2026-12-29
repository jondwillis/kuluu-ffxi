//! The Layout furnishing list and its detail card
//! (docs/mog-layout-reference-observations-20261216.json). The names of placed
//! furnishings are pale green
//! (docs/mog-layout-wall-outline-list-colour-reference-implement-084c-w315-20261224.json).
//!
//! Layout > Mog Safe drew the safe's furnishings in slot order, ten rows at a
//! time with their icons, at the upper left, and a detail card for the row
//! under the cursor at the lower left above the chat log. The compass was not
//! drawn. The rows reuse the Storage list's compact item row. The session
//! writes the rows into the frame; the dialog input owns the cursor; this
//! module only draws.

use crate::hud::detail_line_fit::FitDetailLines;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_snapshot::{MogHouseMenuLevel, SceneSnapshot};

use super::chrome::menu_frame;
use super::detail_badges::{spawn_title_row, DetailBadges, TitleInset};
use super::dialog::{mog_house_menu_frame, MogHouseMenuOwned};
use super::item_dat_root::{ItemDatRoot, ItemIconCache};
use super::item_screen::{
    detail_card_frame, detail_text_style, spawn_detail_icon, CoversCompassClock, DETAIL_ICON_GAP_PX,
};
use super::item_ui::{self, theme};
use super::layout::{HudPlace, HudRegion};
use super::list_view;
use super::style::{self, pt};
use super::tinted_text::TintedText;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHidden;
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::row_budget::{BudgetCard, RowBudget};

/// Rows the list draws at a time.
const ROWS: usize = list_view::LIST_ROWS;
const LIST_WIDTH: f32 = 182.0;
/// Lines the detail card can show under the item name.
const DETAIL_LINES: usize = 8;

/// The count beside the list's help title: the listed furnishings and the
/// safe's capacity, which the bar stacks as it does a bag's fill. The
/// reference showed "3/50" for three furnishings and a stack of Herb Seeds
/// (docs/mog-layout-reference-observations-20261216.json).
pub fn list_counter(
    container: u8,
    listed: usize,
    snapshot: &SceneSnapshot,
) -> Option<(usize, usize)> {
    let view = snapshot
        .containers
        .iter()
        .find(|view| view.id == container)?;
    Some((listed, usize::from(view.capacity)))
}

/// The name of the Mog Safe that `container` is, as list titles show it. The
/// reference shortens the second safe's to "Safe 2", which fits the title box
/// whole.
pub fn safe_name(container: u8) -> &'static str {
    if container == ffxi_proto::map::container::LOC_MOGSAFE2 {
        "Safe 2"
    } else {
        "Mog Safe"
    }
}

#[derive(Component)]
pub struct MogLayoutListWindow;

#[derive(Component)]
pub struct MogLayoutDetailCard;

#[derive(Component)]
pub(super) struct ListRow(usize);

#[derive(Component)]
struct ListBar(usize);

#[derive(Component)]
struct ListIcon(usize);

#[derive(Component)]
pub(super) struct ListCount(usize);

#[derive(Component)]
struct ListName(usize);

/// Line 0 is the item name; the card text follows.
#[derive(Component)]
pub(super) struct CardLine(usize);

#[derive(Component)]
struct CardIcon;

/// This card's item detail badge row.
#[derive(Component)]
struct CardBadges;

pub(super) fn spawn_layout_list(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let placeholder = item_ui::transparent_placeholder(&mut images);
    let (mut list, fill, border) = menu_frame();
    list.width = pt(LIST_WIDTH);
    list.display = Display::None;
    list.flex_direction = FlexDirection::Column;
    list.row_gap = pt(0.0);
    list.padding = UiRect {
        left: pt(2.0),
        right: pt(2.0),
        top: pt(3.0),
        bottom: pt(5.0),
    };
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            MogLayoutListWindow,
            RowBudget::new(ROWS, list_view::ROW_HEIGHT_PX),
            CoversCompassClock,
            HudPlace::at(HudRegion::LeftStack),
            list,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|list| {
            for slot in 0..ROWS {
                list_view::spawn_compact_item_row(
                    list,
                    placeholder.clone(),
                    ListRow(slot),
                    ListBar(slot),
                    ListIcon(slot),
                    ListCount(slot),
                    ListName(slot),
                );
            }
        });
    let (mut card, fill, border) = detail_card_frame();
    card.flex_direction = FlexDirection::Row;
    card.column_gap = pt(DETAIL_ICON_GAP_PX);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            MogLayoutDetailCard,
            BudgetCard,
            CoversCompassClock,
            HudPlace::at(HudRegion::AboveChat),
            card,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|card| {
            spawn_detail_icon(card, (CardIcon, ImageNode::new(placeholder)));
            card.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: pt(0.0),
                min_width: pt(0.0),
                ..default()
            })
            .with_children(|text| {
                let row = |line| {
                    (
                        CardLine(line),
                        FitDetailLines,
                        TintedText::default(),
                        detail_text_style(),
                        TextLayout::default(),
                        TextColor(theme::LIST_TEXT),
                        Node {
                            width: Val::Percent(100.0),
                            min_width: pt(0.0),
                            display: Display::None,
                            ..default()
                        },
                    )
                };
                // Line 0 is the item name.
                spawn_title_row(text, TitleInset::CARD, CardBadges, |title| {
                    title.spawn(row(0));
                });
                for line in 1..=DETAIL_LINES {
                    text.spawn(row(line));
                }
            });
        });
}

/// The first drawn row of a page of `rows`: the page moves one row when the
/// cursor leaves it, as the Storage list does.
pub(super) fn page_top(top: usize, cursor: usize, total: usize, rows: usize) -> usize {
    let top = if cursor < top {
        cursor
    } else if cursor >= top + rows {
        cursor + 1 - rows
    } else {
        top
    };
    top.min(total.saturating_sub(rows))
}

fn set_display(node: &mut Mut<Node>, shown: bool) {
    let display = if shown { Display::Flex } else { Display::None };
    if node.display != display {
        node.display = display;
    }
}

/// The item table and the icon images the list and card read.
#[derive(SystemParam)]
pub(super) struct ItemArt<'w> {
    root: Res<'w, ItemDatRoot>,
    cache: ResMut<'w, ItemIconCache>,
    images: ResMut<'w, Assets<Image>>,
}

impl ItemArt<'_> {
    fn icon(&mut self, item: u16) -> Option<Handle<Image>> {
        self.cache.ensure(item, &self.root, &mut self.images)
    }

    fn name(&mut self, item: u16) -> String {
        self.cache
            .table(&self.root)
            .and_then(|table| table.lookup(item))
            .map(|metadata| metadata.name)
            .filter(|name| !name.is_empty())
            .or_else(|| ffxi_vocab::item_names::lookup(item).map(str::to_string))
            .unwrap_or_else(|| format!("Item #{item}"))
    }
}

type WindowFilter = (
    Or<(With<MogLayoutListWindow>, With<MogLayoutDetailCard>)>,
    Without<CardLine>,
);
type NameParts = (&'static ListName, &'static mut Text, &'static mut TextColor);
type NameFilter = (Without<CardLine>, Without<ListCount>);
type CountFilter = (
    With<ListCount>,
    Without<CardLine>,
    Without<ListName>,
    Without<MogLayoutListWindow>,
    Without<MogLayoutDetailCard>,
);

/// The list's parts.
#[derive(SystemParam)]
pub(super) struct ListParts<'w, 's> {
    windows: Query<'w, 's, &'static mut Node, WindowFilter>,
    bars: Query<'w, 's, (&'static ListBar, &'static mut Visibility)>,
    icons: Query<'w, 's, (&'static ListIcon, &'static mut ImageNode), Without<CardIcon>>,
    names: Query<'w, 's, NameParts, NameFilter>,
    counts: Query<'w, 's, (&'static ListCount, &'static mut Text, &'static mut Node), CountFilter>,
}

type DrawnRow = (
    With<ListRow>,
    Without<MogLayoutListWindow>,
    Without<MogLayoutDetailCard>,
    Without<ListCount>,
    Without<CardLine>,
);

/// The detail card's parts.
#[derive(SystemParam)]
pub(super) struct CardParts<'w, 's> {
    lines: Query<
        'w,
        's,
        (
            &'static CardLine,
            &'static mut TintedText,
            &'static mut Node,
            &'static mut TextLayout,
        ),
        Without<ListName>,
    >,
    icon: Query<'w, 's, &'static mut ImageNode, With<CardIcon>>,
    badges: Query<'w, 's, &'static mut DetailBadges, With<CardBadges>>,
}

/// The colour of a row's name.
fn name_colour(placed: bool, under_cursor: bool) -> Color {
    match (placed, under_cursor) {
        (false, _) => theme::LIST_TEXT,
        (true, false) => theme::PLACED_FURNISHING_TEXT,
        (true, true) => theme::PLACED_FURNISHING_CURSOR_TEXT,
    }
}

/// One row of an open list: the item, the count its icon shows, and whether it
/// is a furnishing that stands in the room.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ListedItem {
    item: u16,
    count: String,
    placed: bool,
}

/// The rows of the open list frame, or `None` when no list is open. The
/// Layout list and the Gardening pot list show no count. The seed list
/// shows the stack size, as the reference drew "3" on its Herb Seeds
/// (docs/mog-gardening-reference-observations-implement-ad37-w39-20261216.json).
fn listed_items(
    snap: &SceneSnapshot,
    owned: &MogHouseMenuOwned,
    hidden: bool,
) -> Option<Vec<ListedItem>> {
    let dialog = snap.dialog.as_ref().filter(|dialog| {
        snap.delivery_box.is_none() && mog_house_menu_frame(dialog, Some(owned), hidden)
    })?;
    let level = dialog.mog_house_menu_level()?;
    let counted = match level {
        MogHouseMenuLevel::LayoutList | MogHouseMenuLevel::GardeningPotList => None,
        MogHouseMenuLevel::GardeningSeedList | MogHouseMenuLevel::GardeningCrystalList => {
            dialog.gardening_list()
        }
        _ => return None,
    };
    let count = |row: usize| {
        let list = counted.as_ref()?;
        let slot = *list.slots.get(row)?;
        let stack = snap
            .containers
            .iter()
            .find(|view| view.id == list.container)?
            .items
            .iter()
            .find(|item| item.index == slot)?;
        crate::hud::item_screen::stack_count_label(stack.item_no, stack.quantity)
    };
    // The session lists no furnishing that stands on the other floor.
    let placed = |row: usize| {
        dialog
            .layout_list_slot(row)
            .is_some_and(|(container, slot)| {
                snap.furnishings
                    .iter()
                    .any(|placed| (placed.container, placed.slot) == (container, slot))
            })
    };
    Some(
        dialog
            .item_rows
            .iter()
            .flatten()
            .enumerate()
            .map(|(row, &item)| ListedItem {
                item,
                count: count(row).unwrap_or_default(),
                placed: placed(row),
            })
            .collect(),
    )
}

/// The frame and cursor the list draws.
#[derive(SystemParam)]
pub(super) struct ListFrame<'w> {
    state: Res<'w, SceneState>,
    mode: Res<'w, InputMode>,
    owned: Res<'w, MogHouseMenuOwned>,
    hud_hidden: Option<Res<'w, HudHidden>>,
}

pub(super) fn update_layout_list(
    frame: ListFrame,
    mut art: ItemArt,
    mut top: Local<usize>,
    mut list: ListParts,
    mut card: CardParts,
    budgets: Query<&RowBudget, With<MogLayoutListWindow>>,
    mut rows: Query<(&ListRow, &mut Node), DrawnRow>,
) {
    let snap = &frame.state.snapshot;
    let hidden = frame.hud_hidden.as_deref().is_some_and(HudHidden::any);
    let items = listed_items(snap, &frame.owned, hidden);
    // The reference rests the cursor on the first slot of an empty Layout list.
    let empty_layout = items.as_ref().is_some_and(Vec::is_empty)
        && snap
            .dialog
            .as_ref()
            .and_then(|dialog| dialog.mog_house_menu_level())
            == Some(MogHouseMenuLevel::LayoutList);
    let cursor = match &*frame.mode {
        InputMode::Dialog(cursor) => cursor.cursor as usize,
        _ => 0,
    };
    for mut node in &mut list.windows {
        set_display(&mut node, items.is_some());
    }
    let items = items.unwrap_or_default();
    let visible = budgets.single().map_or(ROWS, RowBudget::visible);
    *top = page_top(*top, cursor, items.len(), visible);
    for (&ListRow(slot), mut node) in &mut rows {
        set_display(&mut node, slot < visible);
    }
    let row_item = |slot: usize| items.get(*top + slot).map(|row| row.item);
    for (ListBar(slot), mut visibility) in &mut list.bars {
        let under_cursor = row_item(*slot).is_some() && *top + slot == cursor;
        let want = if under_cursor || (empty_layout && *slot == 0) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != want {
            *visibility = want;
        }
    }
    for (ListIcon(slot), mut image) in &mut list.icons {
        let handle = row_item(*slot).and_then(|item| art.icon(item));
        item_ui::set_icon(&mut image, handle);
    }
    for (ListName(slot), mut text, mut colour) in &mut list.names {
        let name = row_item(*slot).map(|item| art.name(item));
        text.set_if_neq(Text(name.unwrap_or_default()));
        let placed = items.get(*top + slot).is_some_and(|row| row.placed);
        colour.set_if_neq(TextColor(name_colour(placed, *top + slot == cursor)));
    }
    for (ListCount(slot), mut text, mut node) in &mut list.counts {
        let count = items
            .get(*top + slot)
            .map(|row| row.count.clone())
            .unwrap_or_default();
        // The plate's count is hidden until its owner shows it.
        let display = if count.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != display {
            node.display = display;
        }
        text.set_if_neq(Text(count));
    }
    let focused = items.get(cursor).map(|row| row.item);
    let (name, lines, footer) = match focused {
        Some(item) => item_ui::focus_detail_with_footer(
            Some(item),
            item_ui::ItemInstance::InventoryItem,
            snap,
            &art.root,
            &mut art.cache,
        ),
        None => (String::new(), Vec::new(), None),
    };
    for (CardLine(line), mut text, mut node, mut layout) in &mut card.lines {
        let value = if *line == 0 {
            Some(name.as_str()).filter(|name| !name.is_empty())
        } else {
            lines.get(line - 1).map(String::as_str)
        };
        text.set_if_neq(TintedText(value.unwrap_or_default().to_string()));
        let justify = if *line > 0 && footer == Some(line - 1) {
            Justify::Right
        } else {
            Justify::Left
        };
        if layout.justify != justify {
            layout.justify = justify;
        }
        set_display(&mut node, value.is_some());
    }
    let badge_input = item_ui::badge_input(focused, &art.root, &mut art.cache);
    for mut badges in &mut card.badges {
        if badges.input != badge_input {
            badges.input = badge_input;
        }
    }
    let handle = focused.and_then(|item| art.icon(item));
    for mut image in &mut card.icon {
        item_ui::set_icon(&mut image, handle.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::item_ui::text_font;
    use kuluu_snapshot::{ContainerView, InventoryItem};

    /// Bevy refuses a system whose queries could reach one component twice.
    #[test]
    fn the_update_system_has_disjoint_queries() {
        let mut world = World::new();
        let mut system = IntoSystem::into_system(update_layout_list);
        system.initialize(&mut world);
    }

    /// The list and its card take the compass and clock's place while shown.
    #[test]
    fn the_list_and_its_card_cover_the_compass_and_clock() {
        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default())
            .add_systems(Update, spawn_layout_list);
        app.update();
        let world = app.world_mut();
        let mut covers = world.query_filtered::<(), (
            With<CoversCompassClock>,
            Or<(With<MogLayoutListWindow>, With<MogLayoutDetailCard>)>,
        )>();
        assert_eq!(covers.iter(world).count(), 2);
    }

    /// The reference lists its furnishings at the item lists' row pitch, so the
    /// rows touch, and draws the card in the proportional face at the item
    /// card's size.
    #[test]
    fn the_rows_keep_the_item_list_pitch_and_the_card_its_face() {
        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default())
            .add_systems(Startup, spawn_layout_list);
        app.update();
        let world = app.world_mut();
        let mut windows = world.query_filtered::<&Node, With<MogLayoutListWindow>>();
        assert_eq!(windows.single(world).unwrap().row_gap, pt(0.0));
        let mut lines = world.query::<(
            &CardLine,
            &TextFont,
            Has<crate::hud::typography::ProportionalFace>,
        )>();
        let size = text_font(style::text_size::LIST).font_size;
        let mut seen = 0;
        for (_, font, proportional) in lines.iter(world) {
            assert_eq!(font.font_size, size);
            assert!(proportional);
            seen += 1;
        }
        assert_eq!(seen, DETAIL_LINES + 1);
    }

    /// The reference card draws the item's badges at its top right, a green Ex on the
    /// Vana'clock.
    #[test]
    fn the_card_carries_the_shared_badge_row() {
        use crate::hud::detail_badges::DetailBadges;
        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default())
            .add_systems(Startup, spawn_layout_list);
        app.update();
        let world = app.world_mut();
        let rows: Vec<Entity> = world
            .query_filtered::<Entity, With<DetailBadges>>()
            .iter(world)
            .collect();
        let cards: Vec<bool> = rows
            .into_iter()
            .map(|row| {
                let card = crate::hud::item_screen::card_checks::card_of(world, row);
                world.get::<MogLayoutDetailCard>(card).is_some()
            })
            .collect();
        assert_eq!(cards, [true]);
    }

    /// Skips without a retail install, which holds the Vana'clock's flags.
    #[test]
    fn the_focused_furnishing_fills_the_badge_row() {
        use crate::hud::detail_badges::{badge_row, Badge, DetailBadges};
        use kuluu_render_ui::input_mode::DialogCursor;
        use kuluu_snapshot::{DialogState, MOG_MENU_NPC_ID};
        const VANA_CLOCK: u16 = 3706;
        let Some(root) = ffxi_dat::archive::open_retail_test_install() else {
            return;
        };
        let level = MogHouseMenuLevel::LayoutList;
        let snapshot = SceneSnapshot {
            dialog: Some(DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                nums: vec![1, 1],
                item_rows: vec![Some(VANA_CLOCK)],
                ..Default::default()
            }),
            ..SceneSnapshot::default()
        };
        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default())
            .insert_resource(ItemDatRoot(Some(std::sync::Arc::new(root))))
            .init_resource::<ItemIconCache>()
            .insert_resource(SceneState {
                snapshot,
                ..Default::default()
            })
            .insert_resource(InputMode::Dialog(DialogCursor::default()))
            .insert_resource(MogHouseMenuOwned)
            .add_systems(Startup, spawn_layout_list)
            .add_systems(Update, update_layout_list);
        app.update();
        app.update();
        let world = app.world_mut();
        let drawn: Vec<Badge> = world
            .query::<&DetailBadges>()
            .iter(world)
            .flat_map(|row| badge_row(&row.input).badges().collect::<Vec<_>>())
            .collect();
        assert_eq!(drawn, [Badge::Ex]);
    }

    /// The reference draws the storage mark as the furnishing's element icon,
    /// a water drop on the Simple Bed. Skips without a retail install, which holds the furnishing's
    /// element.
    #[test]
    fn the_storage_line_draws_the_element_icon() {
        use crate::hud::icon_cell::IconCell;
        use kuluu_render_ui::input_mode::DialogCursor;
        use kuluu_render_ui::ui_font::ElementIcon;
        use kuluu_snapshot::{DialogState, MOG_MENU_NPC_ID};
        let Some(root) = ffxi_dat::archive::open_retail_test_install() else {
            return;
        };
        let level = MogHouseMenuLevel::LayoutList;
        let snapshot = SceneSnapshot {
            dialog: Some(DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                nums: vec![1, 1],
                item_rows: vec![Some(2)],
                ..Default::default()
            }),
            ..SceneSnapshot::default()
        };
        let mut app = App::new();
        crate::hud::tinted_text::add_tinted_text(&mut app);
        app.insert_resource(Assets::<Image>::default())
            .insert_resource(ItemDatRoot(Some(std::sync::Arc::new(root))))
            .init_resource::<ItemIconCache>()
            .insert_resource(SceneState {
                snapshot,
                ..Default::default()
            })
            .insert_resource(InputMode::Dialog(DialogCursor::default()))
            .insert_resource(MogHouseMenuOwned)
            .add_systems(Startup, spawn_layout_list)
            .add_systems(Update, update_layout_list);
        app.update();
        app.update();
        let world = app.world_mut();
        let mut icons = world.query::<(&IconCell, &ChildOf)>();
        let drawn: Vec<ElementIcon> = icons
            .iter(world)
            .filter(|(_, parent)| world.get::<CardLine>(parent.parent()).is_some())
            .map(|(icon, _)| icon.0)
            .collect();
        assert_eq!(drawn, [ElementIcon::Water]);
    }

    /// An empty Layout list still rests the cursor on its first slot.
    #[test]
    fn an_empty_layout_list_shows_the_cursor_on_its_first_slot() {
        use kuluu_render_ui::input_mode::DialogCursor;
        use kuluu_snapshot::{DialogState, MOG_MENU_NPC_ID};
        let level = MogHouseMenuLevel::LayoutList;
        let snapshot = SceneSnapshot {
            dialog: Some(DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                nums: vec![2],
                ..Default::default()
            }),
            ..SceneSnapshot::default()
        };
        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default())
            .insert_resource(ItemDatRoot::default())
            .init_resource::<ItemIconCache>()
            .insert_resource(SceneState {
                snapshot,
                ..Default::default()
            })
            .insert_resource(InputMode::Dialog(DialogCursor::default()))
            .insert_resource(MogHouseMenuOwned)
            .add_systems(Startup, spawn_layout_list)
            .add_systems(Update, update_layout_list);
        app.update();
        let world = app.world_mut();
        let mut bars = world.query::<(&ListBar, &Visibility)>();
        let shown: Vec<usize> = bars
            .iter(world)
            .filter(|(_, visibility)| **visibility != Visibility::Hidden)
            .map(|(ListBar(slot), _)| *slot)
            .collect();
        assert_eq!(shown, [0]);
    }

    #[test]
    fn the_page_follows_the_cursor_one_row_at_a_time() {
        assert_eq!(page_top(0, 3, 3, ROWS), 0);
        assert_eq!(page_top(0, 9, 20, ROWS), 0);
        assert_eq!(page_top(0, 10, 20, ROWS), 1);
        assert_eq!(page_top(5, 4, 20, ROWS), 4);
        assert_eq!(page_top(15, 19, 12, ROWS), 2);
    }

    #[test]
    fn the_counter_is_the_listed_furnishings_against_the_capacity() {
        let item = |index, item_no| InventoryItem {
            container: 1,
            index,
            item_no,
            quantity: 1,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        };
        let snapshot = SceneSnapshot {
            containers: vec![ContainerView {
                id: 1,
                capacity: 50,
                items: vec![item(1, 2), item(2, 23), item(4, 572)],
            }],
            ..SceneSnapshot::default()
        };
        assert_eq!(list_counter(1, 2, &snapshot), Some((2, 50)));
        assert_eq!(list_counter(9, 0, &snapshot), None);
        assert_eq!(safe_name(1), "Mog Safe");
    }

    /// The reference titles the second safe's list "Safe 2", while its chooser
    /// row reads "Mog Safe 2"
    /// (docs/fence-mogsafe-question-reference-frames-implement-084c-w412-20261225.json).
    #[test]
    fn the_second_safe_list_title_is_the_short_one() {
        use ffxi_proto::map::container::{LOC_MOGSAFE, LOC_MOGSAFE2};
        assert_eq!(safe_name(LOC_MOGSAFE), "Mog Safe");
        assert_eq!(safe_name(LOC_MOGSAFE2), "Safe 2");
    }

    /// Placed furnishings read in pale green, paler still under the cursor, and
    /// the rest in the body colour
    /// (docs/mog-layout-wall-outline-list-colour-reference-implement-084c-w315-20261224.json).
    #[test]
    fn placed_furnishings_read_apart_from_unplaced_ones() {
        use kuluu_render_ui::input_mode::DialogCursor;
        use kuluu_snapshot::{DialogState, FurnishingPlacement, MOG_MENU_NPC_ID};
        let placed = |slot, item| FurnishingPlacement {
            container: 1,
            slot,
            item,
            floor: 0,
            column: 0,
            level: 0,
            row: 0,
            rotation: 0,
            growth: 0,
            seed: 0,
            mannequin: None,
        };
        let level = MogHouseMenuLevel::LayoutList;
        // Rows: a placed bed, an unplaced table, a placed flowerpot.
        let snapshot = SceneSnapshot {
            dialog: Some(DialogState {
                npc_id: MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                nums: vec![1, 1, 2, 4],
                item_rows: vec![Some(2), Some(23), Some(217)],
                ..Default::default()
            }),
            furnishings: vec![placed(1, 2), placed(4, 217)],
            ..SceneSnapshot::default()
        };
        let mut app = App::new();
        app.insert_resource(Assets::<Image>::default())
            .insert_resource(ItemDatRoot::default())
            .init_resource::<ItemIconCache>()
            .insert_resource(SceneState {
                snapshot,
                ..Default::default()
            })
            .insert_resource(InputMode::Dialog(DialogCursor::default()))
            .insert_resource(MogHouseMenuOwned)
            .add_systems(Startup, spawn_layout_list)
            .add_systems(Update, update_layout_list);
        let colours = |app: &mut App| {
            app.update();
            let world = app.world_mut();
            let mut names = world.query::<(&ListName, &TextColor)>();
            let mut rows: Vec<(usize, Color)> = names
                .iter(world)
                .map(|(ListName(row), colour)| (*row, colour.0))
                .collect();
            rows.sort_by_key(|(row, _)| *row);
            rows.into_iter()
                .take(3)
                .map(|(_, colour)| colour)
                .collect::<Vec<_>>()
        };
        let on_bed = colours(&mut app);
        assert_eq!(on_bed[1], theme::LIST_TEXT);
        assert_ne!(on_bed[2], theme::LIST_TEXT);
        assert_ne!(on_bed[0], theme::LIST_TEXT);
        assert_ne!(on_bed[0], on_bed[2], "the cursor row is paler");

        app.insert_resource(InputMode::Dialog(DialogCursor {
            cursor: 1,
            ..Default::default()
        }));
        let on_table = colours(&mut app);
        assert_eq!(on_table[0], on_table[2]);
        assert_eq!(on_table[1], theme::LIST_TEXT);
    }

    /// The seed list badges each stack with its size; the pot list does not
    /// (frames 06 and 10 of the Gardening record).
    #[test]
    fn the_seed_list_shows_the_stack_size_and_the_pot_list_none() {
        use kuluu_snapshot::{DialogState, MogHouseMenuLevel, MOG_MENU_NPC_ID};
        let item = |index, item_no, quantity| InventoryItem {
            container: 1,
            index,
            item_no,
            quantity,
            locked: false,
            unselectable: false,
            lock_flg: 0,
            charges_remaining: None,
            next_use_vana_ts: None,
            use_delay_end_vana_ts: None,
            ready: None,
            bazaar_price: 0,
        };
        let frame = |level: MogHouseMenuLevel, nums: Vec<i32>, item: u16| DialogState {
            npc_id: MOG_MENU_NPC_ID,
            prompt: Some(level.prompt().into()),
            nums,
            item_rows: vec![Some(item)],
            ..Default::default()
        };
        let mut snapshot = SceneSnapshot {
            containers: vec![ContainerView {
                id: 1,
                capacity: 50,
                items: vec![item(1, 217, 1), item(2, 572, 3)],
            }],
            ..SceneSnapshot::default()
        };
        let listed = |snapshot: &SceneSnapshot| {
            listed_items(snapshot, &MogHouseMenuOwned, false)
                .unwrap()
                .into_iter()
                .map(|row| (row.item, row.count))
                .collect::<Vec<_>>()
        };
        snapshot.dialog = Some(frame(
            MogHouseMenuLevel::GardeningSeedList,
            vec![1, 1, 217, 1, 2],
            572,
        ));
        assert_eq!(listed(&snapshot), [(572, "3".to_string())]);
        snapshot.dialog = Some(frame(MogHouseMenuLevel::GardeningPotList, vec![1, 1], 217));
        assert_eq!(listed(&snapshot), [(217, String::new())]);
    }

    /// The list draws whole rows clear of its card and the log and keeps the
    /// cursor's row drawn; at scale 1 it draws its full page.
    #[test]
    fn the_list_stays_clear_of_the_card_and_the_log() {
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
        use kuluu_render_ui::input_mode::DialogCursor;
        use kuluu_snapshot::{DialogState, MOG_MENU_NPC_ID};
        const LISTED: u32 = 30;
        let level = MogHouseMenuLevel::LayoutList;
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.insert_resource(ItemDatRoot::default())
                .init_resource::<ItemIconCache>()
                .insert_resource(SceneState {
                    snapshot: SceneSnapshot {
                        dialog: Some(DialogState {
                            npc_id: MOG_MENU_NPC_ID,
                            prompt: Some(level.prompt().into()),
                            nums: vec![1, 1],
                            item_rows: vec![Some(2); LISTED as usize],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .insert_resource(MogHouseMenuOwned)
                .add_systems(Startup, spawn_layout_list)
                .add_systems(Update, update_layout_list);
            for cursor in [0, LISTED - 1, 0] {
                laid.insert_resource(InputMode::Dialog(DialogCursor {
                    cursor,
                    ..Default::default()
                }));
                settle(&mut laid);
                let case = format!("{window} x{scale} cursor {cursor}");
                let frame = rects::<With<MogLayoutListWindow>>(&mut laid)[0];
                let card = rects::<With<MogLayoutDetailCard>>(&mut laid)[0];
                let rows = rects::<With<ListRow>>(&mut laid);
                let height = list_view::ROW_HEIGHT_PX * scale;
                assert_rows_clear(&mut laid, frame, &rows, height, &case);
                assert!(
                    frame.max.y <= card.min.y + 0.5,
                    "{case}: {frame:?} {card:?}"
                );
                let visible = laid
                    .world_mut()
                    .query::<&RowBudget>()
                    .single(laid.world())
                    .unwrap()
                    .visible();
                assert_eq!(rows.len(), visible, "{case}");
                let barred = laid
                    .world_mut()
                    .query::<(&ListBar, &Visibility)>()
                    .iter(laid.world())
                    .filter(|(_, visibility)| **visibility != Visibility::Hidden)
                    .map(|(bar, _)| bar.0)
                    .collect::<Vec<_>>();
                assert!(
                    barred.len() == 1 && barred[0] < visible,
                    "{case}: {barred:?}"
                );
                if scale == 1.0 {
                    assert_eq!(visible, ROWS, "{case}");
                }
            }
        }
    }
}
