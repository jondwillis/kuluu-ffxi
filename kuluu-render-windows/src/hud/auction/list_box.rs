//! The item list of the auction window: the shared item list box with its ten slot rows and its
//! scroll bar, as the reference draws the Bid list.

use super::*;

#[derive(Component)]
pub(super) struct AhScrollTrack;

#[derive(Component)]
pub(super) struct AhScrollThumb;

/// The first drawn row of the item list and the number of rows it holds.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(super) struct AhListPage {
    pub(super) start: usize,
    pub(super) total: usize,
}

/// The ten slot rows of the list box and its scroll bar.
pub(super) fn spawn_rows(frame: &mut ChildSpawnerCommands, placeholder: Handle<Image>) {
    list_view::spawn_scrolled_rows(frame, AhScrollTrack, AhScrollThumb, |rows| {
        for i in 0..CATALOG_ROWS {
            spawn_row(rows, i, placeholder.clone());
        }
    });
}

/// One row of the item list. The list draws every row; a row without an
/// item shows an empty slot.
fn spawn_row(p: &mut ChildSpawnerCommands, i: usize, placeholder: Handle<Image>) {
    list_view::spawn_compact_item_row(
        p,
        placeholder,
        AhHotRow {
            region: AhRegion::List,
            slot: i,
        },
        AhRowBar(i),
        AhIcon(IconId::ListRow(i)),
        (AhText(Role::ListRowMark(i)), BackgroundColor(Color::NONE)),
        AhText(Role::ListRowText(i)),
    )
    .with_children(|row| {
        row.spawn(list_view::row_value(AhText(Role::ListRowCount(i))));
    });
}

pub(super) fn update_scrollbar(
    page: Res<AhListPage>,
    mut tracks: Query<&mut Node, (With<AhScrollTrack>, Without<AhScrollThumb>)>,
    mut thumbs: Query<&mut Node, (With<AhScrollThumb>, Without<AhScrollTrack>)>,
) {
    if let (Ok(mut track), Ok(mut thumb)) = (tracks.single_mut(), thumbs.single_mut()) {
        list_view::apply_scrollbar_page(
            &mut track,
            &mut thumb,
            page.start,
            page.total,
            CATALOG_ROWS,
        );
    }
}
