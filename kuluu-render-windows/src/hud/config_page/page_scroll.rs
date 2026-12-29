//! Scrolls a form page's rows when its row budget is shorter than the page,
//! so the focused field stays drawn. Rows have their own heights, so the page
//! measures them instead of counting a fixed pitch.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::ui::{ScrollPosition, UiGlobalTransform};
use kuluu_render_ui::input_mode::InputMode;
use kuluu_render_ui::row_budget::{top_of, RowBudget};

use super::presenter::{
    ConfigOptionCell, ConfigPageBody, ConfigPageWindow, ConfigSliderMark, ConfigSliderValue,
    PAGE_MIN_HEIGHT,
};
use super::{open_field_page, ConfigPageCursors, ConfigPageId};
use crate::hud::list_view;
use crate::hud::style::pt;

/// Slack for rounding between a row's foot and the room.
const FIT_SLACK: f32 = 0.5;

#[derive(Component)]
pub(super) struct PageScrollTrack;

#[derive(Component)]
pub(super) struct PageScrollThumb;

/// The first drawn row of the open page.
#[derive(Component, Default)]
pub(super) struct PageScroll {
    page: Option<ConfigPageId>,
    start: usize,
}

/// The rows a cut page draws.
#[derive(Debug, PartialEq)]
struct PageView {
    start: usize,
    rows: usize,
    scroll: f32,
    height: f32,
}

/// Moves `start` just far enough to draw rows `first..=last` of the `spans`
/// (top and foot in page points) within `room`. `None` when every row fits.
fn follow(
    spans: &[(f32, f32)],
    room: f32,
    start: usize,
    first: usize,
    last: usize,
) -> Option<PageView> {
    let end = spans.len().checked_sub(1)?;
    let scroll = |start: usize| if start == 0 { 0.0 } else { spans[start].0 };
    let fits = |start: usize, row: usize| spans[row].1 - scroll(start) <= room + FIT_SLACK;
    if fits(0, end) {
        return None;
    }
    let mut start = start.min(first);
    // A field taller than the room gives up its label rows first.
    while start < last && !fits(start, last) {
        start += 1;
    }
    while start > 0 && start <= first && fits(start - 1, end) {
        start -= 1;
    }
    let drawn = (start..=end)
        .take_while(|row| fits(start, *row))
        .last()
        .unwrap_or(start);
    Some(PageView {
        start,
        rows: drawn - start + 1,
        scroll: scroll(start),
        height: (spans[drawn].1 - scroll(start)).min(room.max(0.0)),
    })
}

type FieldTags = (
    Option<&'static ConfigOptionCell>,
    Option<&'static ConfigSliderMark>,
    Option<&'static ConfigSliderValue>,
);

/// The field whose control `row` or a node under it draws.
fn field_of(row: Entity, tags: &Query<FieldTags>, children: &Query<&Children>) -> Option<usize> {
    std::iter::once(row)
        .chain(children.iter_descendants(row))
        .filter_map(|entity| tags.get(entity).ok())
        .find_map(|(cell, mark, value)| {
            cell.map(|cell| cell.field)
                .or(mark.map(|mark| mark.field))
                .or(value.map(|value| value.field))
        })
}

type WindowParts = (
    &'static RowBudget,
    &'static mut Node,
    &'static ComputedNode,
    &'static UiGlobalTransform,
);
type BodyParts = (
    Entity,
    &'static mut PageScroll,
    &'static mut Node,
    &'static mut ScrollPosition,
    &'static ComputedNode,
    &'static UiGlobalTransform,
);
type BodyNode = (With<ConfigPageBody>, Without<ConfigPageWindow>);
type RowNodes = (
    Without<ConfigPageBody>,
    Without<ConfigPageWindow>,
    Without<PageScrollTrack>,
    Without<PageScrollThumb>,
);
type TrackNode = (
    With<PageScrollTrack>,
    Without<PageScrollThumb>,
    Without<ConfigPageBody>,
    Without<ConfigPageWindow>,
);
type ThumbNode = (
    With<PageScrollThumb>,
    Without<PageScrollTrack>,
    Without<ConfigPageBody>,
    Without<ConfigPageWindow>,
);

/// The page's rows and its scroll bar.
#[derive(SystemParam)]
pub(super) struct PageRows<'w, 's> {
    rows: Query<
        'w,
        's,
        (
            &'static mut Node,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
        RowNodes,
    >,
    tags: Query<'w, 's, FieldTags>,
    children: Query<'w, 's, &'static Children>,
    tracks: Query<'w, 's, &'static mut Node, TrackNode>,
    thumbs: Query<'w, 's, &'static mut Node, ThumbNode>,
}

pub(super) fn scroll_config_page(
    mode: Res<InputMode>,
    cursors: Res<ConfigPageCursors>,
    mut windows: Query<WindowParts, With<ConfigPageWindow>>,
    mut bodies: Query<BodyParts, BodyNode>,
    parts: PageRows,
    mut full_min_height: Local<Option<Val>>,
) {
    let PageRows {
        mut rows,
        tags,
        children,
        mut tracks,
        mut thumbs,
    } = parts;
    let Some(page) = open_field_page(&mode) else {
        return;
    };
    let (Ok((budget, mut window, window_node, window_at)), Ok(body)) =
        (windows.single_mut(), bodies.single_mut())
    else {
        return;
    };
    let (body, mut state, mut body_node, mut position, body_computed, body_at) = body;
    let full = *full_min_height.get_or_insert(window.min_height);
    let Some(room) = budget.room() else {
        return;
    };
    if window_node.is_empty() || body_computed.is_empty() {
        return;
    }
    // The window's set height yields to the room.
    let want = if room < PAGE_MIN_HEIGHT.pt() {
        pt(room)
    } else {
        full
    };
    if window.min_height != want {
        window.min_height = want;
    }
    if window.max_height != budget.max_height() {
        window.max_height = budget.max_height();
    }
    let Ok(list) = children.get(body) else {
        return;
    };
    let scrolled = if body_node.overflow == Overflow::scroll_y() {
        position.y
    } else {
        0.0
    };
    let body_top = top_of(body_computed, body_at);
    let mut spans = Vec::with_capacity(list.len());
    for row in list.iter() {
        let Ok((_, computed, at)) = rows.get(row) else {
            return;
        };
        if computed.is_empty() {
            return;
        }
        let top = top_of(computed, at) - body_top + scrolled;
        spans.push((
            top,
            top + computed.size().y * computed.inverse_scale_factor(),
        ));
    }
    // A row with no control heads the field under it.
    let mut owners: Vec<Option<usize>> = list
        .iter()
        .map(|row| field_of(row, &tags, &children))
        .collect();
    for row in (1..owners.len()).rev() {
        owners[row - 1] = owners[row - 1].or(owners[row]);
    }
    let field = cursors.get(page).field;
    let first = owners
        .iter()
        .position(|owner| *owner == Some(field))
        .unwrap_or(0);
    let last = owners
        .iter()
        .rposition(|owner| *owner == Some(field))
        .unwrap_or(first);
    if state.page != Some(page) {
        state.page = Some(page);
        state.start = 0;
    }
    let foot = (window_node.padding.max_inset.y + window_node.border.max_inset.y)
        * window_node.inverse_scale_factor();
    let view = follow(
        &spans,
        room - (body_top - top_of(window_node, window_at)) - foot,
        state.start,
        first,
        last,
    );
    let (max_height, overflow, scroll) = match &view {
        Some(view) => (pt(view.height), Overflow::scroll_y(), view.scroll),
        None => (Val::Auto, Overflow::visible(), 0.0),
    };
    if view.is_some() {
        for row in list.iter() {
            if let Ok((mut node, ..)) = rows.get_mut(row) {
                if node.flex_shrink != 0.0 {
                    node.flex_shrink = 0.0;
                }
            }
        }
    }
    if body_node.max_height != max_height {
        body_node.max_height = max_height;
    }
    if body_node.overflow != overflow {
        body_node.overflow = overflow;
    }
    if position.y != scroll {
        position.y = scroll;
    }
    state.start = view.as_ref().map_or(0, |view| view.start);
    let drawn = view.map_or(spans.len(), |view| view.rows);
    if let (Ok(mut track), Ok(mut thumb)) = (tracks.single_mut(), thumbs.single_mut()) {
        list_view::apply_scrollbar_page(&mut track, &mut thumb, state.start, spans.len(), drawn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::config_page::{ConfigPageIdExt, ConfigPagePresenterPlugin};
    use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

    const ROWS: [(f32, f32); 6] = [
        (0.0, 10.0),
        (10.0, 20.0),
        (20.0, 30.0),
        (30.0, 40.0),
        (40.0, 50.0),
        (50.0, 60.0),
    ];

    #[test]
    fn the_page_moves_only_to_keep_the_focused_rows() {
        assert_eq!(follow(&ROWS, 60.0, 0, 5, 5), None);
        let view = follow(&ROWS, 30.0, 0, 4, 4).unwrap();
        assert_eq!((view.start, view.rows, view.scroll), (2, 3, 20.0));
        assert_eq!(follow(&ROWS, 30.0, 2, 3, 3).unwrap().start, 2);
        assert_eq!(follow(&ROWS, 30.0, 2, 0, 0).unwrap().start, 0);
        assert_eq!(follow(&ROWS, 5.0, 0, 1, 2).unwrap().start, 2);
    }

    /// Each form page stays clear of the log and draws the focused field's
    /// controls; at scale 1 no page is cut.
    #[test]
    fn a_form_page_keeps_the_focused_field_clear_of_the_log() {
        use crate::hud::row_budget_probe::{app, cases, rects, settle};
        for (window, scale) in cases() {
            for page in [ConfigPageId::Gameplay, ConfigPageId::Global] {
                let mut laid = app(window, scale);
                laid.add_plugins(ConfigPagePresenterPlugin::new(Startup));
                let mut stack = MenuStack::direct(MenuKind::ConfigCategories);
                stack.push(MenuKind::ConfigPage(page));
                laid.insert_resource(InputMode::Menu(stack));
                let count = page.page().fields().count();
                for field in (0..count).chain([0]) {
                    laid.world_mut()
                        .resource_mut::<ConfigPageCursors>()
                        .get_mut(page)
                        .field = field;
                    settle(&mut laid);
                    let case = format!("{window} x{scale} {page:?} field {field}");
                    let frame = rects::<With<ConfigPageWindow>>(&mut laid)[0];
                    let body = rects::<With<ConfigPageBody>>(&mut laid)[0];
                    let log = rects::<With<crate::hud::BottomLeftStack>>(&mut laid)[0];
                    assert!(frame.max.y <= log.min.y + 0.5, "{case}: {frame:?} {log:?}");
                    let world = laid.world_mut();
                    let mut cells = world.query::<(
                        AnyOf<(&ConfigOptionCell, &ConfigSliderMark)>,
                        &ComputedNode,
                        &UiGlobalTransform,
                    )>();
                    for ((cell, mark), computed, at) in cells.iter(world) {
                        let own = cell.map(|c| c.field).or(mark.map(|m| m.field));
                        if own != Some(field) {
                            continue;
                        }
                        let drawn = Rect::from_center_size(at.translation, computed.size());
                        assert!(
                            drawn.min.y >= body.min.y - 1.0 && drawn.max.y <= body.max.y + 1.0,
                            "{case}: {drawn:?} {body:?}"
                        );
                    }
                    if scale == 1.0 {
                        let mut bodies = world.query_filtered::<&Node, With<ConfigPageBody>>();
                        let node = bodies.single(world).unwrap();
                        assert_eq!(node.max_height, Val::Auto, "{case}");
                    }
                }
            }
        }
    }
}
