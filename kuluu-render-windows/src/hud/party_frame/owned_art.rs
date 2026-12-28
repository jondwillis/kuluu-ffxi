//! Owned scalable art for the party row pointer and the pending-invitation
//! sign. Both replace client sprites under `HudCursorArt::Owned`.

use bevy::prelude::*;

use super::{INVITE_ICON_PX, ROW_POINTER_SIZE};
use crate::hud::menu_cell_art::OWNED_POINTER_SIZE as SIDE_POINTER;
use crate::hud::style::{theme, Length};
use crate::hud::HudCursorArt;
use kuluu_render_ui::ui_element_atlas::{UiElementAtlas, UiElementDatRoot};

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

/// Draws the shared side pointer inside a row pointer box.
/// The reference marker is a half-size arrow cell, so the shared geometry
/// shrinks to fit the box and stays centred on it. `light` colours its light parts.
pub(super) fn spawn_row_pointer(pointer: &mut ChildSpawnerCommands, light: Color) {
    let size = ROW_POINTER_SIZE;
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
        .with_children(|graphic| {
            crate::hud::menu_cell_art::spawn_tinted_pointer_graphic(graphic, light);
        });
}

/// Draws the mark of Rearrange's first pick: a red wedge in the row pointer
/// box.
pub(super) fn spawn_row_mark(mark: &mut ChildSpawnerCommands) {
    let size = ROW_POINTER_SIZE;
    mark.spawn((
        Node {
            width: Val::ZERO,
            height: Val::ZERO,
            border: UiRect {
                left: Length::points(size.x).val(),
                right: Val::ZERO,
                top: Length::points(size.y / 2.0).val(),
                bottom: Length::points(size.y / 2.0).val(),
            },
            ..default()
        },
        BorderColor {
            left: theme::PICK_MARK,
            right: Color::NONE,
            top: Color::NONE,
            bottom: Color::NONE,
        },
        Pickable::IGNORE,
    ));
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
        crate::hud::chrome::opaque_plate(),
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
