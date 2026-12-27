//! The baseline Casting Time pane in Kuluu-owned chrome.
//!
//! The reference shows a small titled pane at the upper left while the local
//! player prepares a spell or an item: the caption "Casting Time", a filling
//! track and the whole percent (docs/casting-time-geometry-observations.json).
//! This pane reads only [`PreparationGauge`]; it spawns when an action
//! becomes active and despawns when the action ends, so no stale pane
//! survives a refusal, an interruption or a zone change.

use bevy::prelude::*;

use super::gauge::{Gauge, GaugeKind, GaugePaint};
use super::layout::{HudPlace, HudRegion};
use super::preparation_gauge::{PreparationGauge, PreparationGaugeSet, PreparationSample};
use super::style::{self, space, theme};

/// The pane's caption.
const CAPTION: &str = "Casting Time";

/// The reference pane body, 128 by 24 at the 720-line design size (docs/casting-time-geometry-observations.json).
const PANE_WIDTH: style::Length = style::Length::points(128.0);
const PANE_HEIGHT: style::Length = style::Length::points(24.0);

/// Owned presentation for [`PreparationGauge`].
pub struct CastingTimePanePlugin;

impl Plugin for CastingTimePanePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, update_pane.in_set(PreparationGaugeSet::Present));
    }
}

#[derive(Component)]
pub struct CastingTimePane;

#[derive(Component)]
struct CastingTimeFill;

#[derive(Component)]
struct CastingTimePercent;

/// The fill share and percent label of an active sample.
fn readout(sample: PreparationSample) -> Option<(f32, String)> {
    sample.action?;
    let percent = sample.percent().min(100);
    Some((
        sample.fraction.clamp(0.0, 1.0) * 100.0,
        format!("{percent}%"),
    ))
}

fn update_pane(
    mut commands: Commands,
    gauge: Option<Res<PreparationGauge>>,
    panes: Query<Entity, With<CastingTimePane>>,
    mut fills: Query<&mut Node, With<CastingTimeFill>>,
    mut labels: Query<&mut Text, With<CastingTimePercent>>,
) {
    let Some((fill, label)) = gauge.and_then(|gauge| readout(gauge.sample())) else {
        for pane in &panes {
            commands.entity(pane).despawn();
        }
        return;
    };
    if panes.is_empty() {
        spawn_pane(&mut commands, fill, &label);
        return;
    }
    for mut node in &mut fills {
        if node.width != Val::Percent(fill) {
            node.width = Val::Percent(fill);
        }
    }
    for mut text in &mut labels {
        if **text != label {
            **text = label.clone();
        }
    }
}

/// The pane lies over the corner of an open window and does not move it
/// (docs/countdown-pointer-charge-delay-check-implement-d433-w174-20261226.json).
fn spawn_pane(commands: &mut Commands, fill: f32, label: &str) {
    let (mut node, background, border) = super::chrome::menu_frame();
    node.position_type = PositionType::Absolute;
    node.left = Val::ZERO;
    node.top = Val::ZERO;
    node.width = PANE_WIDTH.val();
    node.height = PANE_HEIGHT.val();
    node.flex_direction = FlexDirection::Row;
    node.align_items = AlignItems::Center;
    node.column_gap = space::PANEL_COLUMN_GAP.times(4.0).val();
    super::chrome::clear_title(&mut node);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            CastingTimePane,
            HudPlace::at(HudRegion::LeftStack),
            node,
            background,
            border,
            GlobalZIndex(style::WINDOW_Z + 1),
        ))
        .with_children(|pane| {
            super::chrome::spawn_title_row(pane, |row| {
                style::spawn_title(row, (), CAPTION);
            });
            // The shared gauge widget draws the measured track, caps and row-shaded fill.
            let parts = Gauge::new(GaugeKind::Mp, 1.0, fill)
                .stretch()
                .paint(GaugePaint::Tinted {
                    fill: style::bar::HP_FILL,
                })
                .spawn(pane);
            pane.commands().entity(parts.fill).insert(CastingTimeFill);
            style::spawn_outlined(
                pane,
                Node {
                    // Room for "100%".
                    min_width: style::text_size::BODY.times(2.5).val(),
                    justify_content: JustifyContent::FlexEnd,
                    ..default()
                },
                CastingTimePercent,
                label,
                style::text_size::BODY,
                theme::TEXT,
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_active_sample_shows_with_its_whole_percent() {
        let idle = PreparationSample {
            action: None,
            fraction: 0.5,
            ..default()
        };
        assert_eq!(readout(idle), None);
        let active = PreparationSample {
            action: Some(3),
            total: 160.0,
            remaining: 102.4,
            fraction: 0.36,
        };
        let (fill, label) = readout(active).unwrap();
        assert!((fill - 36.0).abs() < 1e-4);
        assert_eq!(label, "36%");
    }

    #[test]
    fn the_pane_takes_no_room_from_the_windows_of_its_region() {
        let mut world = World::new();
        spawn_pane(&mut world.commands(), 36.0, "36%");
        world.flush();
        let mut panes = world.query_filtered::<(&Node, &HudPlace), With<CastingTimePane>>();
        let (node, place) = panes.single(&world).unwrap();
        assert_eq!(node.position_type, PositionType::Absolute);
        assert_eq!((node.left, node.top), (Val::ZERO, Val::ZERO));
        assert_eq!(place.region, HudRegion::LeftStack);
    }
}
