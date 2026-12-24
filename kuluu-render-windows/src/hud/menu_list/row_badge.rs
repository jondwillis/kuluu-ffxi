//! The round badge at the left end of a menu row: an owned sphere with a
//! pale glyph, in the focus colours on the cursor row. The side pointer of a
//! badge row stands left of the badge, as the reference's does.

use bevy::prelude::*;

use super::{set_display, slot_pill, MenuList, MenuListSlot, PILL_ROW_INDENT, ROW_HEIGHT};
use crate::hud::menu_cell_art::{self, ListMenuPointerAnchor, MenuCellCursor};
use crate::hud::pixel_shape::{self, Span};
use crate::hud::style::Length;

/// The badge's diameter. Glyph spans are on this point grid.
pub(in crate::hud) const BADGE_SIZE: Length = Length::points(15.0);

const FILL: Color = Color::srgb_u8(72, 132, 240);
const FOCUS_FILL: Color = Color::srgb_u8(150, 112, 62);
const GLYPH: Color = Color::srgb_u8(236, 242, 255);
const FOCUS_GLYPH: Color = Color::srgb_u8(255, 204, 128);

/// The badge node of a row slot, with what it last drew.
#[derive(Component, Default)]
pub(super) struct RowBadge(Option<(&'static [Span], bool)>);

/// Spawns a row's hidden badge.
pub(super) fn spawn(row: &mut ChildSpawnerCommands) {
    row.spawn((
        RowBadge::default(),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            left: Val::ZERO,
            top: ROW_HEIGHT.plus(-BADGE_SIZE).times(0.5).val(),
            width: BADGE_SIZE.val(),
            height: BADGE_SIZE.val(),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundGradient::default(),
    ));
}

/// Shows each row's badge, or hides it, and moves the row's pointer clear of it.
pub(super) fn draw(
    mut commands: Commands,
    lists: Query<(&MenuList, &Children), Changed<MenuList>>,
    slots: Query<(&MenuListSlot, &Children)>,
    mut badges: Query<
        (&mut RowBadge, &mut Node, &mut BackgroundGradient),
        Without<ListMenuPointerAnchor>,
    >,
    cells: Query<&Children, With<MenuCellCursor>>,
    mut anchors: Query<&mut Node, With<ListMenuPointerAnchor>>,
) {
    for (list, list_children) in &lists {
        for row_entity in list_children.iter() {
            let Ok((slot, parts)) = slots.get(row_entity) else {
                continue;
            };
            let want = list
                .rows
                .get(slot.0)
                .and_then(|row| row.badge)
                .map(|glyph| (glyph, list.cursor == Some(slot.0)));
            // The label cell starts past the row's indent, which holds the badge.
            let clearance = list
                .rows
                .get(slot.0)
                .filter(|row| row.badge.is_some())
                .map_or(Length::points(0.0), |row| {
                    row.indent.unwrap_or(PILL_ROW_INDENT)
                });
            let left = menu_cell_art::list_anchor_left(clearance);
            for part in parts.iter() {
                if let Ok(cell_children) = cells.get(part) {
                    let mut hung = anchors.iter_many_mut(cell_children);
                    while let Some(anchor) = hung.fetch_next() {
                        let Ok(mut anchor) = anchor else {
                            continue;
                        };
                        if anchor.left != left {
                            anchor.left = left;
                        }
                    }
                    continue;
                }
                let Ok((mut drawn, mut node, mut fill)) = badges.get_mut(part) else {
                    continue;
                };
                set_display(
                    &mut node,
                    if want.is_some() {
                        Display::Flex
                    } else {
                        Display::None
                    },
                );
                if drawn.0 == want {
                    continue;
                }
                drawn.0 = want;
                commands.entity(part).despawn_related::<Children>();
                let Some((glyph, focused)) = want else {
                    continue;
                };
                let (orb, ink) = if focused {
                    (FOCUS_FILL, FOCUS_GLYPH)
                } else {
                    (FILL, GLYPH)
                };
                *fill = slot_pill::icon_fill(orb);
                commands.entity(part).with_children(|badge| {
                    let size = BADGE_SIZE.pt();
                    pixel_shape::spawn_shape(badge, size, size, glyph, ink);
                });
            }
        }
    }
}
