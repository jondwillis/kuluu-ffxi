#![cfg(feature = "enhanced-cast-bar")]
//! Optional centered spell-name widget driven by the reactor's optimistic `SelfCasting` projection.
//! The original October client also has an upper-left Casting Time gauge.
//! See `docs/feature-census-october-cure.json`; this widget does not implement that baseline surface.

use crate::hud::style::pt;
use bevy::prelude::*;
use bevy::ui::BackgroundGradient;
use kuluu_snapshot::SelfCasting;

use super::chrome::{PanelChrome, PANEL_EDGE};
use super::gauge::{tinted_fill_bands, Gauge, GaugeKind, GaugePaint};
use super::typography::CatalogueItalic;
use crate::hud::style::{self, space, text_size, theme, Length};
use kuluu_render_core::snapshot::SceneState;

#[derive(Component)]
pub struct CastBarPanel;

#[derive(Component)]
pub struct CastBarLabel;

#[derive(Component)]
pub struct CastBarTrack;

#[derive(Component)]
pub struct CastBarFill;

/// The row shading of the fill, repainted when a cast is interrupted.
#[derive(Component)]
pub struct CastBarShading;

const CAST_BAR_PANEL_WIDTH_PX: f32 = 260.0;

const PADDING_X: Length = space::GUTTER.times(6.0);

/// Sized so the track fits the panel inside its horizontal padding.
const BAR_WIDTH_PX: f32 = CAST_BAR_PANEL_WIDTH_PX - 2.0 * PADDING_X.pt();

const BAR_KIND: GaugeKind = GaugeKind::Mp;

/// Scales the shared gauge art to a 12 point bar.
const BAR_SCALE: f32 = 2.0;

/// What the cast bar should show for a snapshot state. Pure so the mapping is
/// unit-testable without a Bevy app.
#[derive(Debug, Clone, PartialEq)]
pub struct CastBarModel {
    pub visible: bool,
    pub label: String,
    /// Cast progress fill fraction 0..=1.
    pub fill: f32,
    pub interrupted: bool,
}

impl CastBarModel {
    pub const HIDDEN: Self = Self {
        visible: false,
        label: String::new(),
        fill: 0.0,
        interrupted: false,
    };
}

pub fn compute_model(casting: Option<&SelfCasting>) -> CastBarModel {
    let Some(c) = casting else {
        return CastBarModel::HIDDEN;
    };
    let fill = if c.total_ms == 0 {
        0.0
    } else {
        (c.elapsed_ms as f32 / c.total_ms as f32).clamp(0.0, 1.0)
    };
    CastBarModel {
        visible: true,
        label: c.name.clone(),
        fill,
        interrupted: c.interrupted,
    }
}

/// Draws the centred spell-name bar from the self-cast progress.
pub struct CastBarPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl CastBarPlugin {
    /// `schedule` spawns the bar; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for CastBarPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(self.spawn_schedule, spawn_cast_bar)
            .add_systems(Update, update_cast_bar);
    }
}

pub fn spawn_cast_bar(mut commands: Commands) {
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            CastBarPanel,
            Node {
                position_type: PositionType::Absolute,
                top: pt(90.0),
                left: Val::Percent(50.0),
                margin: UiRect {
                    left: pt(-CAST_BAR_PANEL_WIDTH_PX / 2.0),
                    ..default()
                },
                width: pt(CAST_BAR_PANEL_WIDTH_PX),
                padding: UiRect::axes(PADDING_X.val(), space::GUTTER.times(4.0).val()),
                border: UiRect::all(pt(1.0)),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: space::GUTTER.times(2.0).val(),
                display: Display::None,
                ..default()
            },
            PanelChrome::PLAIN,
            BackgroundColor(Color::NONE),
            BorderColor::all(PANEL_EDGE),
        ))
        .with_children(|p| {
            p.spawn((
                CastBarLabel,
                CatalogueItalic,
                Text::new(""),
                style::text_font(text_size::BODY),
                TextColor(theme::TITLE),
            ));
            p.spawn((
                CastBarTrack,
                Node {
                    width: pt(BAR_WIDTH_PX),
                    flex_direction: FlexDirection::Row,
                    ..default()
                },
            ))
            .with_children(|track| {
                let parts = Gauge::new(BAR_KIND, BAR_SCALE, 0.0)
                    .stretch()
                    .paint(GaugePaint::Tinted {
                        fill: theme::CURSOR,
                    })
                    .spawn(track);
                let mut commands = track.commands();
                commands.entity(parts.fill).insert(CastBarFill);
                commands.entity(parts.bands[1]).insert(CastBarShading);
            });
        });
}

#[allow(clippy::type_complexity)]
pub fn update_cast_bar(
    state: Res<SceneState>,
    mut panel_q: Query<&mut Node, (With<CastBarPanel>, Without<CastBarFill>)>,
    mut label_q: Query<&mut Text, With<CastBarLabel>>,
    mut fill_q: Query<&mut Node, (With<CastBarFill>, Without<CastBarPanel>)>,
    mut shading_q: Query<&mut BackgroundGradient, With<CastBarShading>>,
) {
    if !state.dirty {
        return;
    }
    let model = compute_model(state.snapshot.self_casting.as_ref());

    if let Ok(mut node) = panel_q.single_mut() {
        node.display = if model.visible {
            Display::Flex
        } else {
            Display::None
        };
    }
    if !model.visible {
        return;
    }
    if let Ok(mut text) = label_q.single_mut() {
        if **text != model.label {
            **text = model.label.clone();
        }
    }
    if let Ok(mut node) = fill_q.single_mut() {
        node.width = Val::Percent(model.fill * 100.0);
    }
    if let Ok(mut shading) = shading_q.single_mut() {
        let want = fill_shading(model.interrupted);
        if *shading != want {
            *shading = want;
        }
    }
}

fn fill_shading(interrupted: bool) -> BackgroundGradient {
    let fill = if interrupted {
        theme::DANGER
    } else {
        theme::CURSOR
    };
    tinted_fill_bands(BAR_KIND, fill, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn casting(name: &str, elapsed_ms: u32, total_ms: u32, interrupted: bool) -> SelfCasting {
        SelfCasting {
            name: name.to_string(),
            elapsed_ms,
            total_ms,
            interrupted,
        }
    }

    #[test]
    fn the_box_takes_the_shared_chrome() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.run_system_once(spawn_cast_bar).unwrap();
        assert_eq!(
            world
                .query_filtered::<(), (With<CastBarPanel>, With<PanelChrome>)>()
                .iter(&world)
                .count(),
            1
        );
        assert!(world
            .query::<&BorderColor>()
            .iter(&world)
            .all(|edge| *edge != BorderColor::all(theme::FRAME_EDGE)));
        assert!(world
            .query::<&BackgroundColor>()
            .iter(&world)
            .all(|fill| fill.0 != theme::FRAME_BG));
    }

    #[test]
    fn an_interrupted_cast_repaints_the_fill() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.init_resource::<SceneState>();
        world.run_system_once(spawn_cast_bar).unwrap();
        for interrupted in [true, false] {
            let mut state = world.resource_mut::<SceneState>();
            state.snapshot.self_casting = Some(casting("fire", 250, 500, interrupted));
            state.dirty = true;
            world.run_system_once(update_cast_bar).unwrap();
            let fill = world
                .query_filtered::<&Node, With<CastBarFill>>()
                .single(&world)
                .unwrap();
            assert_eq!(fill.width, Val::Percent(50.0));
            let shading = world
                .query_filtered::<&BackgroundGradient, With<CastBarShading>>()
                .single(&world)
                .unwrap();
            assert_eq!(*shading, fill_shading(interrupted));
        }
        assert_ne!(fill_shading(true), fill_shading(false));
    }

    #[test]
    fn hidden_when_not_casting() {
        assert_eq!(compute_model(None), CastBarModel::HIDDEN);
    }

    #[test]
    fn fill_tracks_elapsed_over_total() {
        let m = compute_model(Some(&casting("stone", 250, 500, false)));
        assert!(m.visible);
        assert_eq!(m.label, "stone");
        assert_eq!(m.fill, 0.5);
    }

    #[test]
    fn fill_clamps_on_overshoot() {
        let m = compute_model(Some(&casting("cure", 3000, 2000, false)));
        assert_eq!(m.fill, 1.0);
    }

    #[test]
    fn zero_total_reads_empty() {
        let m = compute_model(Some(&casting("x", 100, 0, false)));
        assert_eq!(m.fill, 0.0);
    }

    #[test]
    fn interrupted_flag_passthrough() {
        let m = compute_model(Some(&casting("fire", 100, 500, true)));
        assert!(m.interrupted);
    }
}
