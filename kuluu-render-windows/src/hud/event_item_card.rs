//! The event item-information card (event opcode 0x93 and 0xCC cases 0, 1
//! and 3), from the pinned reference
//! (docs/event-vm-opcodes-paired-survey-67d9-p105-20261206.json).
//!
//! An event opens one item card with a nonzero item id and closes it with 0
//! or at event end. The reference draws it at the lower left, in the same
//! slot as the Items detail card, with the item's icon, name, description
//! and flag badges.
//!
//! [`crate::hud::event_query::BaselineEventDialogPlugin`] owns the card's
//! update. The card is a child of the bottom-left stack, so it closes with
//! the event, the zone and the session.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::LineHeight;

use crate::hud::detail_badges::DetailBadges;
use crate::hud::item_dat_root::{ItemDatRoot, ItemIconCache};
use crate::hud::item_screen::{
    set_display, DETAIL_FONT_PX, DETAIL_ICON_GAP_PX, DETAIL_ICON_PX, DETAIL_INSET_X,
    DETAIL_LINE_PX, DETAIL_WIDTH_PX,
};
use crate::hud::item_ui::{self, set_icon};
use crate::hud::style::{self, theme};
use kuluu_render_core::snapshot::SceneState;

/// The first page's rows, the same capacity the Items detail card shows.
const CARD_ROWS: usize = style::DETAIL_ROWS;

/// The card's root, a child of the bottom-left stack.
#[derive(Component)]
pub struct EventItemCard;

#[derive(Component)]
pub struct EventItemCardBadges;

#[derive(Component)]
pub struct EventItemCardIcon;

#[derive(Component)]
pub struct EventItemCardName;

#[derive(Component)]
pub struct EventItemCardRow(usize);

/// The item tables and image store that fill the card.
#[derive(SystemParam)]
pub(super) struct ItemArt<'w> {
    dat_root: Option<Res<'w, ItemDatRoot>>,
    cache: Option<ResMut<'w, ItemIconCache>>,
    images: ResMut<'w, Assets<Image>>,
}

/// The card's parts that the update writes.
#[derive(SystemParam)]
pub(super) struct CardParts<'w, 's> {
    cards: Query<'w, 's, &'static mut Node, With<EventItemCard>>,
    names: Query<'w, 's, &'static mut Text, (With<EventItemCardName>, Without<EventItemCardRow>)>,
    rows: Query<
        'w,
        's,
        (
            &'static EventItemCardRow,
            &'static mut crate::hud::tinted_text::TintedText,
            &'static mut Node,
            &'static mut TextColor,
            &'static mut TextLayout,
        ),
        (Without<EventItemCardName>, Without<EventItemCard>),
    >,
    icons: Query<'w, 's, &'static mut ImageNode, With<EventItemCardIcon>>,
    badges: Query<'w, 's, &'static mut DetailBadges, With<EventItemCardBadges>>,
}

/// Spawns the hidden item card inside the bottom-left stack's compass column.
pub fn spawn_event_item_card_as_child(col: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    let (mut n, bg, bd) = crate::hud::chrome::menu_frame();
    n.width = style::Length::points(DETAIL_WIDTH_PX).val();
    n.max_width = Val::Percent(100.0);
    n.min_height = style::Length::points(56.0).val();
    n.padding = UiRect::axes(
        style::Length::points(DETAIL_INSET_X).val(),
        style::Length::points(3.0).val(),
    );
    n.row_gap = style::Length::points(0.0).val();
    // Offset the card toward the log without changing its parent's intrinsic height.
    n.top = style::Length::points(2.0).val();
    n.display = Display::None;
    col.spawn((
        EventItemCard,
        crate::hud::item_screen::CoversCompassClock,
        n,
        bg,
        bd,
    ))
    .with_children(|p| {
        p.spawn((EventItemCardBadges, DetailBadges::node()));
        p.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::FlexStart,
            column_gap: style::Length::points(DETAIL_ICON_GAP_PX).val(),
            min_width: style::Length::points(0.0).val(),
            ..default()
        })
        .with_children(|h| {
            h.spawn((
                EventItemCardIcon,
                Node {
                    width: style::Length::points(DETAIL_ICON_PX).val(),
                    height: style::Length::points(DETAIL_ICON_PX).val(),
                    margin: UiRect::top(style::Length::points(8.0).val()),
                    flex_shrink: 0.0,
                    ..default()
                },
                ImageNode::new(placeholder),
            ));
            h.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                flex_basis: style::Length::points(0.0).val(),
                min_width: style::Length::points(0.0).val(),
                ..default()
            })
            .with_children(|c| {
                c.spawn((
                    EventItemCardName,
                    Text::new(String::new()),
                    style::text_font(DETAIL_FONT_PX),
                    LineHeight::Px(DETAIL_LINE_PX),
                    TextLayout::no_wrap(),
                    TextColor(theme::TITLE),
                    Node {
                        overflow: Overflow::clip(),
                        max_width: Val::Percent(100.0),
                        ..default()
                    },
                ));
                for i in 0..CARD_ROWS {
                    c.spawn((
                        EventItemCardRow(i),
                        crate::hud::tinted_text::TintedText::default(),
                        style::text_font(DETAIL_FONT_PX),
                        LineHeight::Px(DETAIL_LINE_PX),
                        TextColor(theme::TEXT),
                        Node {
                            width: Val::Percent(100.0),
                            min_width: style::Length::points(0.0).val(),
                            display: Display::None,
                            ..default()
                        },
                    ));
                }
            });
        });
    });
}

/// Shows the card for the item the event requests, and hides it when the
/// event closes the card or ends.
pub(super) fn update_event_item_card(
    state: Res<SceneState>,
    hud_hidden: Option<Res<kuluu_render_ui::hud_hide::HudHidden>>,
    house_menu: Option<Res<crate::hud::dialog::MogHouseMenuOwned>>,
    mut art: ItemArt,
    mut parts: CardParts,
) {
    let item =
        crate::hud::event_query::presented(&state, hud_hidden.as_deref(), house_menu.as_deref())
            .and_then(|dialog| dialog.item_card);
    let want = if item.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut parts.cards {
        if node.display != want {
            node.display = want;
        }
    }
    let Some(item) = item else {
        return;
    };

    let (name, rows, charge_row, footer_row, badge_input, icon) =
        match (art.dat_root.as_deref(), art.cache.as_deref_mut()) {
            (Some(root), Some(cache)) => {
                let (name, card, _) = item_ui::focus_event_card(item, root, cache);
                let page = card.page(0, CARD_ROWS, Vec::new());
                let rows = page.rows_with_arrow();
                let badge_input = item_ui::badge_input(Some(item), root, cache);
                (
                    name,
                    rows,
                    page.charge,
                    page.right_aligned_with_arrow(),
                    badge_input,
                    cache.ensure(item, root, &mut art.images),
                )
            }
            _ => (
                ffxi_vocab::item_names::lookup(item)
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("Item #{item}")),
                Vec::new(),
                None,
                None,
                Default::default(),
                None,
            ),
        };
    let name = kuluu_render_ui::ui_font::drawable_text(&name).into_owned();
    for mut text in &mut parts.names {
        if text.0 != name {
            text.0.clone_from(&name);
        }
    }
    for (slot, mut text, mut node, mut color, mut layout) in &mut parts.rows {
        let line = rows.get(slot.0).cloned().unwrap_or_default();
        if text.0 != line {
            text.0.clone_from(&line);
        }
        set_display(&mut node, rows.get(slot.0).is_some());
        let is_charge = charge_row == Some(slot.0);
        let want_color = if is_charge { theme::TIMER } else { theme::TEXT };
        if color.0 != want_color {
            color.0 = want_color;
        }
        let want_justify = if is_charge || footer_row == Some(slot.0) {
            Justify::Right
        } else {
            Justify::Left
        };
        if layout.justify != want_justify {
            layout.justify = want_justify;
        }
    }
    for mut image in &mut parts.icons {
        set_icon(&mut image, icon.clone());
    }
    for mut row in &mut parts.badges {
        if row.input != badge_input {
            row.input = badge_input;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::DialogState;

    fn app_with_card() -> App {
        fn spawn(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
            let placeholder = item_ui::transparent_placeholder(&mut images);
            commands.spawn_empty().with_children(|col| {
                spawn_event_item_card_as_child(col, placeholder);
            });
        }
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<Assets<Image>>()
            .init_resource::<SceneState>()
            .init_resource::<ItemDatRoot>()
            .init_resource::<ItemIconCache>()
            .add_systems(Startup, spawn)
            .add_systems(Update, update_event_item_card);
        app
    }

    fn card_display(app: &mut App) -> Display {
        app.update();
        let mut cards = app
            .world_mut()
            .query_filtered::<&Node, With<EventItemCard>>();
        cards.single(app.world()).expect("one card").display
    }

    #[test]
    fn the_card_shows_for_the_event_item_and_clears_when_closed_or_ended() {
        let mut app = app_with_card();
        assert_eq!(card_display(&mut app), Display::None);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            prompt: Some("Able to create alabaster core.".into()),
            item_card: Some(10022),
            ..default()
        });
        assert_eq!(card_display(&mut app), Display::Flex);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            prompt: Some("What will you do?".into()),
            choices: vec!["Yes.".into(), "No.".into()],
            item_card: None,
            ..default()
        });
        assert_eq!(card_display(&mut app), Display::None, "0 closes the card");
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            prompt: Some("Able to create alabaster core.".into()),
            item_card: Some(10022),
            ..default()
        });
        assert_eq!(card_display(&mut app), Display::Flex);
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        assert_eq!(card_display(&mut app), Display::None, "the event ended");
    }

    #[test]
    fn the_card_fills_the_item_name_and_rows_from_the_dat() {
        let Some(root) = ffxi_dat::archive::open_retail_test_install() else {
            return;
        };
        let mut app = app_with_card();
        app.insert_resource(ItemDatRoot(Some(std::sync::Arc::new(root))));
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            prompt: Some("Able to create alabaster core.".into()),
            item_card: Some(10022),
            ..default()
        });
        app.update();
        let name = app
            .world_mut()
            .query_filtered::<&Text, With<EventItemCardName>>()
            .single(app.world())
            .expect("one name");
        assert_eq!(name.0, "Alabaster core");
        let rows: Vec<String> = {
            let mut q = app
                .world_mut()
                .query_filtered::<(&EventItemCardRow, &crate::hud::tinted_text::TintedText), Without<EventItemCardName>>();
            let mut rows: Vec<_> = q
                .iter(app.world())
                .map(|(slot, text)| (slot.0, text.0.clone()))
                .collect();
            rows.sort_by_key(|(slot, _)| *slot);
            rows.into_iter()
                .map(|(_, text)| text)
                .filter(|t| !t.is_empty())
                .collect()
        };
        assert!(
            rows.iter().any(|row| row.contains("Temenos")),
            "the description rows show: {rows:?}"
        );
    }

    #[test]
    fn the_charge_line_is_right_aligned_in_the_timer_colour() {
        let Some(root) = ffxi_dat::archive::open_retail_test_install() else {
            return;
        };
        let mut app = app_with_card();
        app.insert_resource(ItemDatRoot(Some(std::sync::Arc::new(root))));
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = Some(DialogState {
            prompt: Some("Purchase which? (100 pt.)".into()),
            item_card: Some(21951),
            ..default()
        });
        app.update();
        let mut q = app.world_mut().query_filtered::<(
            &EventItemCardRow,
            &crate::hud::tinted_text::TintedText,
            &TextColor,
            &TextLayout,
        ), Without<EventItemCardName>>();
        let rows: Vec<_> = q
            .iter(app.world())
            .filter(|(_, text, _, _)| text.0.starts_with("<1/1 "))
            .collect();
        assert_eq!(rows.len(), 1, "one usage line row");
        let (slot, text, color, layout) = rows[0];
        assert!(
            text.0.ends_with('>') && slot.0 >= 4,
            "the usage line follows the stat rows: {:?}",
            text.0
        );
        assert_eq!(color.0, theme::TIMER);
        assert_eq!(layout.justify, Justify::Right);
    }

    #[test]
    fn the_furnishing_storage_line_is_right_aligned() {
        let Some(root) = ffxi_dat::archive::open_retail_test_install() else {
            return;
        };
        let root = ItemDatRoot(Some(std::sync::Arc::new(root)));
        let mut cache = ItemIconCache::default();
        let (name, card, furnishing) = item_ui::focus_event_card(3585, &root, &mut cache);
        assert_eq!(name, "Galley kitchen");
        assert!(furnishing);
        let footer = card.footer.expect("furnishing footer");
        assert!(card.rows[footer].contains("STG:"));
        let page = card.page(0, CARD_ROWS, Vec::new());
        assert_eq!(page.right_aligned_with_arrow(), Some(footer));
    }
}
