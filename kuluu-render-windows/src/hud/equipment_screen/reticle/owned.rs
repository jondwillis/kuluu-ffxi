//! The owned selected-cell reticle: a glowing frame with corner brackets and
//! the shared side pointer turned toward the cell.

use bevy::picking::Pickable;
use bevy::prelude::*;

use crate::hud::style::{theme, Length};

/// The frame's top-left corner and outer edge in the overlay. They match the
/// installed glow frame, which reaches one point beyond the cell plate.
const FRAME_AT: f32 = -1.0;
const FRAME: f32 = 34.0;
/// Length and thickness of each corner bracket.
const BRACKET: Vec2 = Vec2::new(9.0, 2.0);
/// The size of the shared side-pointer geometry.
const POINTER: Vec2 = Vec2::new(24.0, 14.0);
/// Centre of the installed arrow in the overlay. It sits past the bottom-right
/// corner and points up-left at the cell.
const ARROW_CENTRE: Vec2 = Vec2::new(36.0, 36.0);
/// The installed arrow is about 15.6 by 9.9 points, two thirds of the shared pointer.
const ARROW_SCALE: f32 = 0.66;

fn at(left: f32, top: f32, width: f32, height: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Length::points(left).val(),
        top: Length::points(top).val(),
        width: Length::points(width).val(),
        height: Length::points(height).val(),
        ..default()
    }
}

/// The overlay root. Cell content excludes its border; the frame includes it.
pub(super) fn root_node() -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: Length::points(-1.0).val(),
        top: Length::points(-1.0).val(),
        width: Val::Percent(100.0),
        height: Val::Percent(100.0),
        ..default()
    }
}

pub(super) fn spawn(reticle: &mut ChildSpawnerCommands) {
    reticle.spawn((
        Node {
            border: UiRect::all(Length::points(1.0).val()),
            ..at(FRAME_AT, FRAME_AT, FRAME, FRAME)
        },
        BackgroundColor(theme::EQUIP_CURSOR.with_alpha(0.14)),
        BorderColor::all(theme::EQUIP_CURSOR.with_alpha(0.55)),
        Pickable::IGNORE,
    ));
    let far = FRAME - BRACKET.x;
    let edge = FRAME - BRACKET.y;
    for (left, top, horizontal) in [
        (0.0, 0.0, true),
        (0.0, 0.0, false),
        (far, 0.0, true),
        (edge, 0.0, false),
        (0.0, edge, true),
        (0.0, far, false),
        (far, edge, true),
        (edge, far, false),
    ] {
        let size = if horizontal { BRACKET } else { BRACKET.yx() };
        reticle.spawn((
            at(FRAME_AT + left, FRAME_AT + top, size.x, size.y),
            BackgroundColor(theme::EQUIP_CURSOR),
            Pickable::IGNORE,
        ));
    }
    let corner = ARROW_CENTRE - POINTER / 2.0;
    reticle
        .spawn((
            at(corner.x, corner.y, POINTER.x, POINTER.y),
            UiTransform {
                scale: Vec2::splat(ARROW_SCALE),
                rotation: Rot2::radians(-3.0 * std::f32::consts::FRAC_PI_4),
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(crate::hud::menu_cell_art::spawn_owned_pointer_graphic);
}
