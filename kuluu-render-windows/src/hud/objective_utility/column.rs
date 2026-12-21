use bevy::prelude::*;
use kuluu_snapshot::{ObjectiveProgressView, ObjectiveView};

use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::space;
use kuluu_render_core::snapshot::SceneState;

/// The column at the start of the status icon row that holds the box and the
/// rows. It exists only while it has something to show, so the icons start
/// at the left margin otherwise.
#[derive(Component)]
pub(super) struct ObjectiveColumn;

/// The members installed, so the column never stands empty for a part that
/// no member draws.
#[derive(Resource, Default)]
pub(super) struct ObjectivePresenters {
    pub countdown: bool,
    pub progress: bool,
}

pub(super) fn has_progress(progress: &ObjectiveProgressView) -> bool {
    match progress {
        ObjectiveProgressView::None => false,
        ObjectiveProgressView::Rows(rows) => !rows.is_empty(),
        ObjectiveProgressView::Scoreboard(_) => true,
    }
}

pub(super) fn wanted(view: &ObjectiveView, presenters: &ObjectivePresenters) -> bool {
    (presenters.countdown && view.countdown.is_some())
        || (presenters.progress && has_progress(&view.progress))
}

pub(super) fn sync_column(
    mut commands: Commands,
    state: Option<Res<SceneState>>,
    presenters: Res<ObjectivePresenters>,
    columns: Query<Entity, With<ObjectiveColumn>>,
) {
    let want = state.is_some_and(|state| wanted(&state.snapshot.objective, &presenters));
    match (want, columns.single()) {
        (true, Err(_)) => {
            commands.spawn((
                kuluu_render_core::components::InGameEntity,
                ObjectiveColumn,
                HudPlace::at(HudRegion::StatusIcons).order(HudRegion::OBJECTIVE_ORDER),
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::FlexStart,
                    row_gap: space::GUTTER.val(),
                    ..default()
                },
                Pickable::IGNORE,
            ));
        }
        (false, Ok(column)) => {
            commands.entity(column).despawn();
        }
        _ => {}
    }
}
