//! The page of one key item: its name after a bead, then its description, wrapped to the window.
//!
//! The Key Items window shows it after Examine, and an event script shows it alone. Older
//! descriptions come as short lines. Newer ones are one line for a whole paragraph
//! (docs/charts/key-item-page.md).

use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineHeight};

use super::KeyItemDescriptions;
use crate::hud::key_item_detail::{key_item_description, key_item_display_name};
use crate::hud::menu_list::{self, LeadingArt, MenuList, MenuListRow, RowText};
use crate::hud::style::{self, theme, Length};
use crate::hud::typography::ProportionalFace;

/// The width of the window, which the description wraps to.
pub(super) const WIDTH: Length = style::space::PANEL_WIDTH.times(3.25);
/// Room over the name, and the left edges of the name's row and of the description.
const TOP: Length = Length::points(18.0);
const NAME_INDENT: Length = Length::points(15.0);
const DESCRIPTION_INDENT: Length = Length::points(40.0);
const RIGHT: Length = Length::points(8.0);

/// The key item that the page under this node shows. `None` hides it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct KeyItemPage(pub(super) Option<u16>);

#[derive(Component)]
pub(super) struct PageName;

#[derive(Component)]
pub(super) struct PageDescription;

pub(super) fn spawn(window: &mut ChildSpawnerCommands) {
    window
        .spawn((
            KeyItemPage::default(),
            Node {
                display: Display::None,
                flex_direction: FlexDirection::Column,
                width: WIDTH.val(),
                padding: UiRect::top(TOP.val()),
                ..default()
            },
        ))
        .with_children(|page| {
            page.spawn((
                PageName,
                MenuList::default(),
                RowText::List,
                Node {
                    flex_direction: FlexDirection::Column,
                    margin: UiRect::left(NAME_INDENT.val()),
                    ..default()
                },
            ))
            .with_children(|name| {
                menu_list::spawn_slots_in(name, RowText::List, 1, |row, _| {
                    row.entry::<Node>()
                        .and_modify(|mut node| node.height = menu_list::ROW_HEIGHT.val());
                });
            });
            page.spawn((
                PageDescription,
                Node {
                    // One blank line stands between the name and the description.
                    margin: UiRect::new(
                        DESCRIPTION_INDENT.val(),
                        RIGHT.val(),
                        menu_list::ROW_HEIGHT.val(),
                        Val::ZERO,
                    ),
                    ..default()
                },
                Text::new(""),
                style::text_font(style::text_size::LIST),
                ProportionalFace,
                LetterSpacing::Px(style::text_size::LIST_ROW_TRACKING_PX),
                LineHeight::Px(menu_list::ROW_HEIGHT.pt()),
                TextColor(theme::LIST_TEXT),
                style::text_outline(),
            ));
        });
}

pub(super) fn draw(
    texts: Option<Res<KeyItemDescriptions>>,
    mut pages: Query<(Ref<KeyItemPage>, &mut Node, &Children)>,
    mut names: Query<&mut MenuList, With<PageName>>,
    mut descriptions: Query<&mut Text, With<PageDescription>>,
) {
    let texts_changed = texts.as_ref().is_some_and(|texts| texts.is_changed());
    for (page, mut node, children) in &mut pages {
        if !page.is_changed() && !texts_changed {
            continue;
        }
        node.display = if page.0.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        for child in children.iter() {
            if let Ok(mut name) = names.get_mut(child) {
                let rows = page.0.map(|id| MenuListRow {
                    leading_art: Some(LeadingArt::Bead),
                    ..MenuListRow::new(key_item_display_name(id, texts.as_deref()))
                });
                name.set_if_neq(MenuList {
                    rows: rows.into_iter().collect(),
                    ..default()
                });
            }
            if let Ok(mut text) = descriptions.get_mut(child) {
                let shown = page.0.map(|id| key_item_description(id, texts.as_deref()));
                text.0 = shown.unwrap_or_default();
            }
        }
    }
}
