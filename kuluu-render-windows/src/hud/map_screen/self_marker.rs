//! The player's own position on the Map screen: a blinking red bead with a
//! pale wedge on the facing side.
//!
//! The reference draws no crosshair on the player. Its only Map crosshair is
//! the Wide Scan list cursor.

use bevy::prelude::*;

use super::{map_open, set_overlay_marker, MapScreenState, MapView};
use crate::hud::event_map_preview::{EventMapPreview, PreviewSelfMarker};
use crate::minimap::overlay;
use kuluu_render_core::components::IsSelf;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::InputMode;

/// The player's own position on the Map is a small red bead with a pale
/// wedge on its facing side. Both blink. The reference draws no crosshair on
/// the player; the only crosshair is the Wide Scan list cursor.
const SELF_BEAD_PX: f32 = 12.0;
const SELF_BEAD_RIM_PX: f32 = 1.0;
const SELF_BEAD_RIM: Color = Color::srgb_u8(74, 15, 10);
const SELF_BEAD_TOP: Color = Color::srgb_u8(160, 38, 28);
const SELF_BEAD_BOTTOM: Color = Color::srgb_u8(240, 62, 50);
const SELF_BEAD_GLINT_PX: f32 = 2.0;
const SELF_BEAD_GLINT: Color = Color::srgb_u8(212, 117, 98);
/// How far the wedge reaches past the bead's edge, and its base width.
const SELF_WEDGE_REACH_PX: f32 = 8.0;
const SELF_WEDGE_BASE_PX: f32 = 6.0;
const SELF_WEDGE_COLOR: Color = Color::srgba_u8(220, 96, 82, 115);
/// One blink of the own-position marker.
const SELF_BLINK_PERIOD_SECS: f32 = 0.75;
/// The marker's opacity at the bottom of a blink.
const SELF_BLINK_FLOOR: f32 = 0.1;

/// The player's bead and facing wedge on the Map surface.
#[derive(Component)]
pub struct MapSelfMarker;

/// Turns the own-position wedge to the player's facing.
#[derive(Component)]
pub struct MapSelfFacing;

/// One painted part of the own-position marker. The blink rewrites its colour.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum MapSelfPaint {
    Wedge,
    Bead,
    Glint,
}

/// Spawns the player's bead and facing wedge, hidden until placed. The root's
/// margins centre the bead on the position the map view gives it.
///
/// The wedge is a square turned 45 degrees and squashed into a narrow rhombus
/// centred on the bead's edge. The bead covers its inner half, so the visible
/// half tapers to a point on the facing side.
pub(super) fn spawn_self_marker(layer: &mut ChildSpawnerCommands) {
    self_marker_entity(layer);
}

/// The same bead for the event map preview, which places it itself.
pub(crate) fn spawn_preview_self_marker(layer: &mut ChildSpawnerCommands) {
    self_marker_entity(layer).insert(PreviewSelfMarker);
}

fn self_marker_entity<'a>(layer: &'a mut ChildSpawnerCommands) -> EntityCommands<'a> {
    let rhombus_scale = Vec2::new(2.0 * SELF_WEDGE_REACH_PX, SELF_WEDGE_BASE_PX)
        / (SELF_BEAD_PX * std::f32::consts::SQRT_2);
    let mut marker = layer.spawn((
        MapSelfMarker,
        Node {
            position_type: PositionType::Absolute,
            width: px(SELF_BEAD_PX),
            height: px(SELF_BEAD_PX),
            margin: UiRect {
                left: px(-SELF_BEAD_PX * 0.5),
                top: px(-SELF_BEAD_PX * 0.5),
                ..default()
            },
            display: Display::None,
            ..default()
        },
    ));
    marker.with_children(|marker| {
        marker
            .spawn((
                MapSelfFacing,
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100.0),
                    height: percent(100.0),
                    ..default()
                },
            ))
            .with_children(|facing| {
                facing
                    .spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: percent(50.0),
                            width: percent(100.0),
                            height: percent(100.0),
                            ..default()
                        },
                        UiTransform::from_scale(rhombus_scale),
                    ))
                    .with_child((
                        Node {
                            width: percent(100.0),
                            height: percent(100.0),
                            ..default()
                        },
                        UiTransform::from_rotation(Rot2::degrees(45.0)),
                        MapSelfPaint::Wedge,
                        BackgroundColor(SELF_WEDGE_COLOR),
                    ));
            });
        marker.spawn((
            Node {
                position_type: PositionType::Absolute,
                width: percent(100.0),
                height: percent(100.0),
                border: UiRect::all(px(SELF_BEAD_RIM_PX)),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            MapSelfPaint::Bead,
            self_bead_body(1.0),
            BorderColor::all(SELF_BEAD_RIM),
        ));
        marker.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(50.0),
                top: percent(50.0),
                width: px(SELF_BEAD_GLINT_PX),
                height: px(SELF_BEAD_GLINT_PX),
                margin: UiRect {
                    left: px(-SELF_BEAD_GLINT_PX * 0.5),
                    top: px(-SELF_BEAD_GLINT_PX * 0.5),
                    ..default()
                },
                ..default()
            },
            MapSelfPaint::Glint,
            BackgroundColor(SELF_BEAD_GLINT),
        ));
    });
    marker
}

/// The bead's body: darker at the top and brighter at the bottom.
fn self_bead_body(alpha: f32) -> BackgroundGradient {
    LinearGradient::to_bottom(vec![
        ColorStop::percent(SELF_BEAD_TOP.with_alpha(alpha), 0.0),
        ColorStop::percent(SELF_BEAD_BOTTOM.with_alpha(alpha), 100.0),
    ])
    .into()
}

/// The marker's opacity `secs` into its blink. It stays solid for most of the
/// period, fades nearly out, and fades back in.
pub fn self_marker_blink(secs: f32) -> f32 {
    let phase = secs.rem_euclid(SELF_BLINK_PERIOD_SECS) / SELF_BLINK_PERIOD_SECS;
    let low = SELF_BLINK_FLOOR;
    match phase {
        p if p < 0.6 => 1.0,
        p if p < 0.7 => 1.0 - (1.0 - low) * (p - 0.6) / 0.1,
        p if p < 0.9 => low,
        p => low + (1.0 - low) * (p - 0.9) / 0.1,
    }
}

/// Place the player's bead at their map position. A Change Map preview of
/// another zone has no live position, so the bead hides there.
pub(crate) fn update_map_self_marker(
    mode: Res<InputMode>,
    scene_state: Res<SceneState>,
    map_view: Res<MapView>,
    map_state: Res<MapScreenState>,
    q_self: Query<&Transform, With<IsSelf>>,
    mut marker_q: Query<&mut Node, (With<MapSelfMarker>, Without<PreviewSelfMarker>)>,
) {
    let uv = (map_open(&mode)
        && map_state
            .viewed_override(scene_state.snapshot.zone_id.unwrap_or(0))
            .is_none())
    .then(|| {
        let aabb = map_view.visible_aabb?;
        aabb.world_to_uv_or_offscreen(q_self.single().ok()?.translation)
    })
    .flatten();
    for mut node in &mut marker_q {
        set_overlay_marker(&mut node, uv);
    }
}

/// Turn the wedge to the player's facing and blink the marker while the Map
/// or an event map preview shows it.
pub(crate) fn animate_map_self_marker(
    mode: Res<InputMode>,
    preview: Option<Res<EventMapPreview>>,
    time: Res<Time>,
    q_self: Query<&Transform, With<IsSelf>>,
    mut facing_q: Query<&mut UiTransform, With<MapSelfFacing>>,
    mut paint_q: Query<(
        &MapSelfPaint,
        Option<&mut BackgroundColor>,
        Option<&mut BackgroundGradient>,
        Option<&mut BorderColor>,
    )>,
) {
    let preview_shown = preview.as_ref().is_some_and(|p| p.zone().is_some());
    if !map_open(&mode) && !preview_shown {
        return;
    }
    if let Ok(self_t) = q_self.single() {
        let facing = overlay::facing_xz(self_t.rotation);
        let rotation = Rot2::radians(facing.y.atan2(facing.x));
        for mut transform in &mut facing_q {
            if transform.rotation != rotation {
                transform.rotation = rotation;
            }
        }
    }
    let opacity = preview.as_ref().map_or(1.0, |p| p.opacity());
    let alpha = self_marker_blink(time.elapsed_secs()) * opacity;
    for (paint, fill, body, rim) in &mut paint_q {
        match paint {
            MapSelfPaint::Wedge => {
                if let Some(mut fill) = fill {
                    let base = SELF_WEDGE_COLOR.alpha();
                    fill.set_if_neq(BackgroundColor(SELF_WEDGE_COLOR.with_alpha(base * alpha)));
                }
            }
            MapSelfPaint::Glint => {
                if let Some(mut fill) = fill {
                    fill.set_if_neq(BackgroundColor(SELF_BEAD_GLINT.with_alpha(alpha)));
                }
            }
            MapSelfPaint::Bead => {
                if let Some(mut body) = body {
                    *body = self_bead_body(alpha);
                }
                if let Some(mut rim) = rim {
                    rim.set_if_neq(BorderColor::all(SELF_BEAD_RIM.with_alpha(alpha)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_own_marker_blinks_solid_then_nearly_out_once_per_period() {
        assert_eq!(self_marker_blink(0.0), 1.0);
        assert_eq!(self_marker_blink(0.4), 1.0);
        let low = self_marker_blink(0.6);
        assert!(low <= 0.11, "the marker fades nearly out, got {low}");
        assert_eq!(self_marker_blink(0.0 + 0.75), 1.0);
        let fading = self_marker_blink(0.49);
        assert!(fading > low && fading < 1.0);
    }
}
