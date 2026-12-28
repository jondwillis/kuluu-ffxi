//! The baseline Casting Time pane in Kuluu-owned chrome.
//!
//! The reference shows a small titled pane at the upper left while the local
//! player prepares a spell or an item: the caption "Casting Time", a filling
//! track and the whole percent (docs/casting-time-geometry-observations.json).
//! This pane reads only [`PreparationGauge`]; it spawns when an action
//! becomes active and despawns when the action ends, so no stale pane
//! survives a refusal, an interruption or a zone change.

use bevy::{picking::Pickable, prelude::*};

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
        app.add_systems(
            Update,
            (update_pane, ignore_pane_picking)
                .chain()
                .in_set(PreparationGaugeSet::Present),
        );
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

/// The pane takes no pointer input, so a row of the window under it keeps
/// hover and click. The shared chrome and gauge parts carry no picking mark,
/// and chrome layers can arrive after the spawn, so every frame marks them.
fn ignore_pane_picking(
    mut commands: Commands,
    panes: Query<Entity, With<CastingTimePane>>,
    children: Query<&Children>,
    pickable: Query<&Pickable>,
) {
    for pane in &panes {
        for entity in std::iter::once(pane).chain(children.iter_descendants(pane)) {
            if pickable.get(entity).ok() != Some(&Pickable::IGNORE) {
                commands.entity(entity).insert(Pickable::IGNORE);
            }
        }
    }
}

/// The pane lies over the corner of an open window and does not move it
/// (docs/countdown-pointer-charge-delay-check-implement-d433-w174-20261226.json).
fn spawn_pane(commands: &mut Commands, fill: f32, label: &str) {
    let (mut node, background, border) = super::chrome::menu_frame();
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
            HudPlace::at(HudRegion::OnWindows),
            node,
            background,
            border,
            Pickable::IGNORE,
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
    use bevy::ecs::system::RunSystemOnce;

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
    fn the_pane_lies_on_the_windows_and_not_in_their_row() {
        let mut world = World::new();
        spawn_pane(&mut world.commands(), 36.0, "36%");
        world.flush();
        let mut panes = world.query_filtered::<&HudPlace, With<CastingTimePane>>();
        assert_eq!(panes.single(&world).unwrap().region, HudRegion::OnWindows);
    }

    #[test]
    fn the_pane_and_every_part_of_it_ignore_picking() {
        let mut world = World::new();
        spawn_pane(&mut world.commands(), 36.0, "36%");
        world.flush();
        let pane = world
            .query_filtered::<Entity, With<CastingTimePane>>()
            .single(&world)
            .unwrap();
        // A chrome layer added after the spawn must be marked too.
        world.spawn((Node::default(), ChildOf(pane)));
        world.run_system_once(ignore_pane_picking).unwrap();
        let mut parts = vec![pane];
        let mut next = 0;
        while next < parts.len() {
            if let Some(children) = world.get::<Children>(parts[next]) {
                parts.extend(children.iter());
            }
            next += 1;
        }
        assert!(parts.len() > 3);
        for part in parts {
            assert_eq!(world.get::<Pickable>(part), Some(&Pickable::IGNORE));
        }
    }
}
