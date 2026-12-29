//! Test layout for the list windows under a row budget: the HUD grid at a
//! window size and UI Scale, over a chat log.

use bevy::ecs::query::QueryFilter;
use bevy::prelude::*;
use bevy::ui::UiGlobalTransform;
use kuluu_render_ui::row_budget::{BudgetSlot, RowBudget};

use crate::hud::icon_cell::tests::{finish_plugins, open_layout_app};
use crate::hud::layout::{HudLayoutPlugin, HudPlace, HudRegion};

/// A chat log of about eight lines and its tabs, in points.
const LOG_HEIGHT_PX: f32 = 140.0;

/// Every window size and UI Scale a list window is checked at.
pub fn cases() -> impl Iterator<Item = (UVec2, f32)> {
    [UVec2::new(1280, 720), UVec2::new(1920, 1080)]
        .into_iter()
        .flat_map(|window| [1.0, 1.5, 2.0].map(|scale| (window, scale)))
}

/// The app takes further plugins until [`settle`].
pub fn app(window: UVec2, scale: f32) -> App {
    let mut app = open_layout_app(window);
    app.insert_resource(UiScale(scale))
        .add_plugins(HudLayoutPlugin::new(Startup))
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn((
                crate::hud::BottomLeftStack,
                HudPlace::at(HudRegion::LowerLeft),
                Node {
                    height: crate::hud::style::pt(LOG_HEIGHT_PX),
                    width: Val::Percent(50.0),
                    ..default()
                },
            ));
        });
    app
}

/// Updates until the budget and the layout agree.
pub fn settle(app: &mut App) {
    finish_plugins(app);
    for _ in 0..6 {
        app.update();
    }
}

/// The rectangles of the drawn nodes that pass `F`, in target pixels, from
/// the top.
pub fn rects<F: QueryFilter>(app: &mut App) -> Vec<Rect> {
    let world = app.world_mut();
    let mut nodes = world.query_filtered::<(&Node, &ComputedNode, &UiGlobalTransform), F>();
    let mut rects: Vec<Rect> = nodes
        .iter(world)
        .filter(|(node, computed, _)| node.display != Display::None && !computed.is_empty())
        .map(|(_, computed, at)| Rect::from_center_size(at.translation, computed.size()))
        .collect();
    rects.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
    rects
}

/// `window` stands clear of the log, and its `rows` are whole rows of
/// `height` pixels inside it.
pub fn assert_rows_clear(app: &mut App, window: Rect, rows: &[Rect], height: f32, case: &str) {
    let log = rects::<With<crate::hud::BottomLeftStack>>(app)[0];
    assert!(
        window.max.y <= log.min.y + 0.5,
        "{case}: {window:?} {log:?}"
    );
    for row in rows {
        assert!((row.height() - height).abs() <= 1.0, "{case}: {row:?}");
        assert!(
            row.max.y <= window.max.y + 0.5,
            "{case}: {row:?} {window:?}"
        );
    }
}

/// Settles, then checks the budgeted window `W`: it stands clear of the log,
/// it draws as many whole rows as its budget, and at scale 1 a full page.
/// Returns the rows its budget allows.
pub fn assert_budgeted<W: Component>(
    app: &mut App,
    scale: f32,
    full: usize,
    pitch: f32,
    case: &str,
) -> usize {
    settle(app);
    let frame = rects::<With<W>>(app)[0];
    let rows = rects::<With<BudgetSlot>>(app);
    assert_rows_clear(app, frame, &rows, pitch * scale, case);
    let visible = app
        .world_mut()
        .query_filtered::<&RowBudget, With<W>>()
        .single(app.world())
        .unwrap()
        .visible();
    assert_eq!(rows.len(), visible, "{case}");
    if scale == 1.0 {
        assert_eq!(visible, full, "{case}");
    }
    visible
}

/// Settles, then checks the fixed window `W`: it stays inside the target and
/// stands clear of the log. It may cover the log from UI Scale `cover_from` up
/// on the 720-line window, if that is given.
pub fn assert_fixed<W: Component>(
    app: &mut App,
    window: UVec2,
    scale: f32,
    cover_from: Option<f32>,
    case: &str,
) {
    settle(app);
    let frame = rects::<With<W>>(app)[0];
    let target = window.as_vec2();
    assert!(
        frame.min.cmpge(Vec2::splat(-0.5)).all() && frame.max.cmple(target + 0.5).all(),
        "{case}: {frame:?}"
    );
    let may_cover = window.y == 720 && cover_from.is_some_and(|from| scale >= from);
    if !may_cover {
        assert_rows_clear(app, frame, &[], 0.0, case);
    }
}
