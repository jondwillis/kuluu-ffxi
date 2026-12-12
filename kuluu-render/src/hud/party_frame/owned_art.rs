//! Owned scalable art for the party row pointer and the pending-invitation
//! sign. Both replace client sprites under `HudCursorArt::Owned`.

use bevy::prelude::*;

use super::{INVITE_ICON_PX, ROW_POINTER_SIZE};
use crate::hud::style::{theme, Length};
use crate::hud::HudCursorArt;
use crate::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

/// The selected art provider and the installed art the comparison provider reads.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct PartyArtSources<'w> {
    selection: Option<Res<'w, HudCursorArt>>,
    pub atlas: Option<ResMut<'w, UiElementAtlas>>,
    pub dat_root: Option<Res<'w, UiElementDatRoot>>,
    pub images: Option<ResMut<'w, Assets<Image>>>,
}

impl PartyArtSources<'_> {
    pub fn selection(&self) -> HudCursorArt {
        self.selection.as_deref().copied().unwrap_or_default()
    }
}

/// The size of the shared side-pointer geometry, in points.
const SIDE_POINTER: Vec2 = Vec2::new(24.0, 14.0);

/// Draws the shared side pointer inside a row pointer box at party scale `scale`.
/// The reference marker is a half-size arrow cell, so the shared geometry
/// shrinks to the box height and stays centred on it.
pub(super) fn spawn_row_pointer(pointer: &mut ChildSpawnerCommands, scale: f32) {
    let size = ROW_POINTER_SIZE * scale;
    let fit = (size.x / SIDE_POINTER.x).min(size.y / SIDE_POINTER.y);
    let offset = (size - SIDE_POINTER) / 2.0;
    pointer
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: Length::points(offset.x).val(),
                top: Length::points(offset.y).val(),
                width: Length::points(SIDE_POINTER.x).val(),
                height: Length::points(SIDE_POINTER.y).val(),
                ..default()
            },
            UiTransform::from_scale(Vec2::splat(fit)),
            Pickable::IGNORE,
        ))
        .with_children(crate::hud::menu_cell_art::spawn_owned_pointer_graphic);
}

/// Draws the invitation sign: a dark round plate with a light rim and a
/// green goblet, the content of the reference icon.
pub(super) fn spawn_invite_sign(icon: &mut ChildSpawnerCommands) {
    let px = Length::points;
    let at = |left: f32, top: f32, width: f32, height: f32| Node {
        position_type: PositionType::Absolute,
        left: px(left).val(),
        top: px(top).val(),
        width: px(width).val(),
        height: px(height).val(),
        ..default()
    };
    let edge = INVITE_ICON_PX;
    icon.spawn((
        Node {
            border: UiRect::all(px(1.0).val()),
            border_radius: BorderRadius::MAX,
            ..at(0.0, 0.0, edge, edge)
        },
        BackgroundColor(theme::OPAQUE_FRAME_BG),
        BorderColor::all(theme::FRAME_EDGE),
        Pickable::IGNORE,
    ));
    let bowl_radius = BorderRadius::bottom(Val::Percent(50.0));
    for (node, border_radius) in [
        (at(3.5, 3.0, 5.0, 3.0), bowl_radius),
        (at(5.5, 6.0, 1.0, 2.0), BorderRadius::ZERO),
        (at(4.0, 8.0, 4.0, 1.0), BorderRadius::ZERO),
    ] {
        icon.spawn((
            Node {
                border_radius,
                ..node
            },
            BackgroundColor(theme::GOOD),
            Pickable::IGNORE,
        ));
    }
}
