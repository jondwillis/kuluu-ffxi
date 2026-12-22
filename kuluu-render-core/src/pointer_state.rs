//! Pointer state read across layers: the mouse sample, the hovered entity, the synthetic picking
//! pointer, the minimap pan flag and the primary-button hold test.

use bevy::picking::{events::PointerState, pointer::PointerButton, pointer::PointerId};
use bevy::prelude::*;

#[derive(Resource, Debug, Default, Clone)]
pub struct MousePointer {
    pub cursor_pos: Option<Vec2>,

    pub left: bool,
    pub right: bool,
    pub middle: bool,

    pub delta: Vec2,

    pub wheel: f32,

    pub left_dragged: bool,

    /// Suppresses release clicks in Update after PreUpdate ends the active camera drag.
    pub left_released_after_drag: bool,

    pub right_dragged: bool,

    /// True for the one frame in which a right press ended without becoming a drag. This is the
    /// single owner of the right click versus drag classification; menu cancel reads it and
    /// the camera keeps reading `right_dragged`.
    pub right_clicked: bool,

    /// Per-button anchor and arm state behind those two flags.
    pub left_track: DragTrack,

    pub right_track: DragTrack,

    /// Middle drag engagement, by the same arms as the other two buttons.
    pub middle_dragged: bool,

    /// True for the one frame in which a held middle button came up.
    pub middle_released: bool,

    pub middle_track: DragTrack,
}

/// Where a held button measures from, and how long retail's two engagement arms have been running.
#[derive(Debug, Default, Clone, Copy)]
pub struct DragTrack {
    /// Press anchor (`[obj + slot*8 + 0x1C/+0x20]`). None while no cursor sample has been seen at
    /// all for this hold; the first sample observed while held becomes the anchor.
    pub press_pos: Option<Vec2>,
    /// Sum of `MouseMotion` deltas since the press, used only while there is no anchor to measure
    /// against — a platform that reports motion but never a cursor position still gets displacement.
    pub travel_since_press: Vec2,
    /// Seconds held and not yet engaged (retail's countdown slot `[obj+0x78]` / `[obj+0x74]`).
    pub held_secs: f32,
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct HoveredEntity {
    pub id: Option<u32>,
}

/// The synthetic picking pointer that `graphics::render_scale` drives over the
/// off-screen 3D target while render scale is active. `None` at native scale
/// (and always on wasm). Hover/target systems treat its hits like the mouse's.
#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct PickBridgePointer(pub Option<PointerId>);

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct MinimapDrag {
    generation: Option<u64>,
}

impl MinimapDrag {
    pub fn active(&self) -> bool {
        self.generation.is_some()
    }

    /// The zone generation the active pan began in, or `None` while no pan is active.
    pub fn generation(&self) -> Option<u64> {
        self.generation
    }

    pub fn begin(&mut self, generation: u64) {
        self.generation = Some(generation);
    }

    pub fn end(&mut self) {
        self.generation = None;
    }
}

pub fn primary_pointer_is_held(
    entity: Entity,
    pointers: &PointerState,
    parents: &Query<&ChildOf>,
) -> bool {
    pointers.pointer_buttons.iter().any(|((_, button), state)| {
        *button == PointerButton::Primary
            && state.pressing.keys().any(|pressed| {
                *pressed == entity
                    || parents
                        .iter_ancestors(*pressed)
                        .any(|parent| parent == entity)
            })
    })
}
