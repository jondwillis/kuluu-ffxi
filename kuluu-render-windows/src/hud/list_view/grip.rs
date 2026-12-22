//! Dragging a list scroll-bar grip. While the left button holds a thumb, its travel along the track
//! pages the list, and the cursor keeps its drawn row, as in the reference
//! (docs/pointer-groundtargetst-paired-observations-20261202.json case P8). Each list applies
//! [`ScrollGripDrag::page_for`] to its own thumb; without [`ScrollGripPlugin`] grips are inert.

use bevy::prelude::*;
use kuluu_render_core::pointer_state::MousePointer;
use kuluu_render_core::schedule_sets::PointerSet;
use kuluu_render_ui::pointer_marks::{over_scroll_grip, ScrollGrip};

#[derive(Resource, Debug, Default)]
pub(crate) struct ScrollGripDrag {
    held: Option<GripHold>,
}

#[derive(Debug, Clone, Copy)]
struct GripHold {
    thumb: Entity,
    press_y: f32,
    track_height: f32,
    /// Pointer travel since the press, as a fraction of the track.
    travel: f32,
    /// The list's first row when its owner first saw the hold.
    origin: Option<usize>,
}

impl ScrollGripDrag {
    /// The first row and cursor the held `thumb` asks for, when they differ from `start`.
    pub(crate) fn page_for(
        &mut self,
        thumb: Entity,
        start: usize,
        cursor: usize,
        total: usize,
        page: usize,
    ) -> Option<(usize, usize)> {
        let hold = self.held.as_mut().filter(|hold| hold.thumb == thumb)?;
        let origin = *hold.origin.get_or_insert(start);
        let rows = (hold.travel * total as f32).round() as isize;
        let next = origin
            .saturating_add_signed(rows)
            .min(total.saturating_sub(page));
        (next != start).then(|| {
            let cursor = (cursor + next).saturating_sub(start);
            (next, cursor.min(total.saturating_sub(1)))
        })
    }
}

pub(crate) struct ScrollGripPlugin;

impl Plugin for ScrollGripPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ScrollGripDrag>().add_systems(
            PreUpdate,
            track_scroll_grip_system.after(PointerSet::Collect),
        );
    }
}

/// Adds [`ScrollGripPlugin`] once; every list window that owns a scrollbar calls this.
pub(crate) fn add_scroll_grip(app: &mut App) {
    if !app.is_plugin_added::<ScrollGripPlugin>() {
        app.add_plugins(ScrollGripPlugin);
    }
}

fn track_scroll_grip_system(
    pointer: Option<Res<MousePointer>>,
    grips: Query<
        (
            Entity,
            &ChildOf,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
        ),
        With<ScrollGrip>,
    >,
    tracks: Query<&ComputedNode>,
    mut drag: ResMut<ScrollGripDrag>,
    mut was_down: Local<bool>,
) {
    let Some(pointer) = pointer else {
        return;
    };
    let pressed = pointer.left && !std::mem::replace(&mut *was_down, pointer.left);
    if !pointer.left {
        *was_down = false;
        if drag.held.is_some() {
            drag.held = None;
        }
        return;
    }
    if pressed {
        drag.held = pointer.left_track.press_pos.and_then(|at| {
            grips
                .iter()
                .find(|(_, _, node, place, visible)| over_scroll_grip(at, node, place, visible))
                .and_then(|(thumb, parent, ..)| {
                    let track = tracks.get(parent.parent()).ok()?;
                    let track_height = track.size().y * track.inverse_scale_factor();
                    (track_height > 0.0).then_some(GripHold {
                        thumb,
                        press_y: at.y,
                        track_height,
                        travel: 0.0,
                        origin: None,
                    })
                })
        });
    }
    if let (Some(at), Some(hold)) = (pointer.cursor_pos, drag.held.as_mut()) {
        hold.travel = (at.y - hold.press_y) / hold.track_height;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holding(travel: f32) -> ScrollGripDrag {
        ScrollGripDrag {
            held: Some(GripHold {
                thumb: Entity::PLACEHOLDER,
                press_y: 0.0,
                track_height: 100.0,
                travel,
                origin: None,
            }),
        }
    }

    #[test]
    fn a_held_grip_pages_the_list_and_keeps_the_cursor_row() {
        let mut drag = holding(0.5);
        let thumb = Entity::PLACEHOLDER;
        // 33 rows, ten per page: half the track is seventeen rows down.
        assert_eq!(drag.page_for(thumb, 0, 2, 33, 10), Some((17, 19)));
        assert_eq!(drag.page_for(thumb, 17, 19, 33, 10), None);
        drag.held.as_mut().unwrap().travel = 2.0;
        assert_eq!(drag.page_for(thumb, 17, 19, 33, 10), Some((23, 25)));
        drag.held.as_mut().unwrap().travel = -2.0;
        assert_eq!(drag.page_for(thumb, 23, 25, 33, 10), Some((0, 2)));
    }

    #[test]
    fn an_unheld_thumb_moves_nothing() {
        let mut drag = ScrollGripDrag::default();
        assert_eq!(drag.page_for(Entity::PLACEHOLDER, 0, 0, 33, 10), None);
    }
}
