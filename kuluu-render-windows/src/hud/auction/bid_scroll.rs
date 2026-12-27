//! The Bid list's scroll bar. The reference draws it on the frame's right edge while the list
//! outgrows its page (docs/unowned-rows-kuluu-check-implement-d433-w249-20261227.json). The Sell
//! list shares the frame and shows no bar, because its reference is unobserved.

use bevy::prelude::*;
use kuluu_render_core::pointer_state::MousePointer;
use kuluu_render_core::snapshot::SceneState;

use super::{catalog_rows, update_auction_screen, AhScreen, AuctionScreenState, CATALOG_ROWS};
use crate::hud::list_view::{self, ScrollGripDrag};

#[derive(Component)]
struct BidScrollTrack;

#[derive(Component)]
struct BidScrollThumb;

pub(super) fn add_bid_scroll(app: &mut App) {
    list_view::add_scroll_grip(app);
    app.add_systems(
        Update,
        (
            drag_bid_grip
                .run_if(|pointer: Option<Res<MousePointer>>| pointer.is_some_and(|p| p.left)),
            update_bid_scrollbar,
        )
            .chain()
            .before(update_auction_screen),
    );
}

pub(super) fn spawn_bid_scrollbar(list_frame: &mut ChildSpawnerCommands) {
    list_frame
        .spawn((list_view::scrollbar_dock(), ZIndex(1)))
        .with_children(|dock| {
            list_view::spawn_scrollbar(dock, BidScrollTrack, BidScrollThumb);
        });
}

/// The first drawn row, the cursor and the row count of an open Bid list.
fn bid_page(screen: &AuctionScreenState, state: &SceneState) -> Option<(usize, usize, usize)> {
    let AhScreen::Catalog { cursor, .. } = screen.screen else {
        return None;
    };
    if !screen.active {
        return None;
    }
    let total = catalog_rows(screen, &state.snapshot).len();
    Some((screen.catalog_top(cursor, total), cursor, total))
}

/// Pages the list while its scroll grip is held.
fn drag_bid_grip(
    state: Res<SceneState>,
    mut screen: ResMut<AuctionScreenState>,
    mut drag: ResMut<ScrollGripDrag>,
    thumbs: Query<Entity, With<BidScrollThumb>>,
) {
    let (Some((start, cursor, total)), Ok(thumb)) = (bid_page(&screen, &state), thumbs.single())
    else {
        return;
    };
    let Some((start, row)) = drag.page_for(thumb, start, cursor, total, CATALOG_ROWS) else {
        return;
    };
    screen.catalog_view.start = start;
    if let AhScreen::Catalog { cursor, .. } = &mut screen.screen {
        *cursor = row;
    }
}

fn update_bid_scrollbar(
    state: Res<SceneState>,
    screen: Res<AuctionScreenState>,
    mut tracks: Query<&mut Node, (With<BidScrollTrack>, Without<BidScrollThumb>)>,
    mut thumbs: Query<&mut Node, (With<BidScrollThumb>, Without<BidScrollTrack>)>,
) {
    let (Ok(mut track), Ok(mut thumb)) = (tracks.single_mut(), thumbs.single_mut()) else {
        return;
    };
    let (start, _, total) = bid_page(&screen, &state).unwrap_or_default();
    list_view::apply_scrollbar_page(&mut track, &mut thumb, start, total, CATALOG_ROWS);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn the_bid_list_shows_a_bar_only_while_it_outgrows_its_page() {
        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.init_resource::<SceneState>();
        world.init_resource::<AuctionScreenState>();
        world
            .run_system_once(super::super::spawn_auction_screen)
            .unwrap();
        world.flush();
        let list = |world: &mut World, rows: u16, cursor: usize| {
            world.resource_mut::<SceneState>().snapshot.auction.browse =
                Some(kuluu_snapshot::AhCatalogView {
                    listings: (0..rows)
                        .map(|row| kuluu_snapshot::AhListingView {
                            item_id: 13700 + row,
                            singles_for_sale: 0,
                            stacks_for_sale: None,
                        })
                        .collect(),
                    ..Default::default()
                });
            let mut screen = world.resource_mut::<AuctionScreenState>();
            screen.active = true;
            screen.screen = AhScreen::Catalog {
                cursor,
                overlay: None,
            };
            world.run_system_once(update_bid_scrollbar).unwrap();
            let shown = world
                .query_filtered::<&Node, With<BidScrollTrack>>()
                .single(world)
                .unwrap()
                .display;
            let thumb = world
                .query_filtered::<&Node, With<BidScrollThumb>>()
                .single(world)
                .unwrap();
            (shown, thumb.top, thumb.height)
        };
        assert_eq!(list(&mut world, 10, 0).0, Display::None);
        assert_eq!(
            list(&mut world, 40, 0),
            (Display::Flex, Val::Percent(0.0), Val::Percent(25.0))
        );
        assert_eq!(
            list(&mut world, 40, 39),
            (Display::Flex, Val::Percent(75.0), Val::Percent(25.0))
        );

        world.resource_mut::<AuctionScreenState>().screen = AhScreen::SellList { cursor: 0 };
        world.run_system_once(update_bid_scrollbar).unwrap();
        let track = world
            .query_filtered::<&Node, With<BidScrollTrack>>()
            .single(&world)
            .unwrap();
        assert_eq!(track.display, Display::None);
    }
}
