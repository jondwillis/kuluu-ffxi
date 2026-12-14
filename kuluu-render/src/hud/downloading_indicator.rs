//! The "Downloading data ..." indicator: the label with three fixed periods, flanked by four
//! mirrored circles per side that grow toward the text.
//!
//! The reference dims the outermost pair, advances the dimmed pair inward one step at a time,
//! then brightens all pairs. The cycle repeats in about 0.69 s on both the black loading screen
//! and the world-arrival bar (`docs/downloading-data-animation-observations-20261120.json`).
//! This module owns the widget and the single clock; consumers spawn it and may set
//! [`DownloadingIndicator::opacity`] on the row they spawned.

use bevy::picking::Pickable;
use bevy::prelude::*;

/// Label text, with the three fixed periods the reference draws.
pub const DOWNLOADING_LABEL: &str = "Downloading data ...";

/// Seconds for one pass through the five brightness states.
pub const CYCLE_SECS: f32 = 0.69;

/// Circle count on each side of the label.
const PAIRS: usize = 4;

/// Brightness states per cycle: one for each dimmed pair, then all bright.
const PHASES: usize = PAIRS + 1;

/// Space between neighbouring parts, in root units.
const DOT_GAP_REM: f32 = 0.5;

/// Diameter of the innermost circle, in root units.
const DOT_MIN_REM: f32 = 0.3;

/// Diameter added for each circle further from the label, in root units.
const DOT_STEP_REM: f32 = 0.1;

/// Brightness of a dimmed circle.
const DIM_ALPHA: f32 = 0.3;

/// The indicator's row, parent of its circles and label. Consumers own the parent panel and its
/// visibility.
#[derive(Component)]
pub struct DownloadingIndicator {
    /// Multiplier on every part's alpha, for consumers that fade their panel.
    pub opacity: f32,
    /// Colour of the label and circles before dimming.
    pub color: Color,
}

#[derive(Component)]
struct DownloadingLabel;

#[derive(Component)]
struct DownloadingDot {
    /// Distance from the outside: 0 is the outermost, smallest circle.
    pair: usize,
}

/// Current brightness state, 0 to 4. State `n < 4` dims pair `n`; state 4 dims none.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadingIndicatorPhase(pub usize);

/// Brightness state at `elapsed` seconds.
pub fn phase_at(elapsed: f32) -> usize {
    ((elapsed.max(0.0) / CYCLE_SECS * PHASES as f32) as usize) % PHASES
}

/// Alpha multiplier of the circle at `pair` in `phase`.
pub fn dot_alpha(pair: usize, phase: usize) -> f32 {
    if pair == phase {
        DIM_ALPHA
    } else {
        1.0
    }
}

/// Draws the indicators from their `opacity`. A consumer that fades an indicator runs before it.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DownloadingIndicatorSet;

pub struct DownloadingIndicatorPlugin;

impl Plugin for DownloadingIndicatorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DownloadingIndicatorPhase>()
            .add_systems(
                Update,
                animate_downloading_indicators.in_set(DownloadingIndicatorSet),
            );
    }
}

/// Spawns one indicator row as a child of `parent` and returns the row. `font` styles the
/// label; circle size and spacing are in root units. The row centres the circles on the label
/// whatever the parent's alignment. A consumer fades the indicator through the row's `opacity`.
pub fn spawn_downloading_indicator(
    parent: &mut ChildSpawnerCommands,
    font: TextFont,
    color: Color,
) -> Entity {
    parent
        .spawn((
            DownloadingIndicator {
                opacity: 1.0,
                color,
            },
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|row| {
            for pair in 0..PAIRS {
                spawn_dot(row, pair, color);
            }
            row.spawn((
                DownloadingLabel,
                super::typography::CatalogueItalic,
                Text::new(DOWNLOADING_LABEL),
                TextLayout {
                    linebreak: LineBreak::NoWrap,
                    ..default()
                },
                font,
                TextColor(color),
                Node {
                    margin: UiRect::horizontal(Val::Rem(DOT_GAP_REM)),
                    flex_shrink: 0.0,
                    ..default()
                },
                Pickable::IGNORE,
            ));
            for pair in (0..PAIRS).rev() {
                spawn_dot(row, pair, color);
            }
        })
        .id()
}

fn spawn_dot(row: &mut ChildSpawnerCommands, pair: usize, color: Color) {
    let size = DOT_MIN_REM + DOT_STEP_REM * pair as f32;
    row.spawn((
        DownloadingDot { pair },
        Node {
            width: Val::Rem(size),
            height: Val::Rem(size),
            flex_shrink: 0.0,
            margin: UiRect::horizontal(Val::Rem(DOT_GAP_REM / 2.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BackgroundColor(color),
        Pickable::IGNORE,
    ));
}

fn animate_downloading_indicators(
    time: Res<Time>,
    mut phase: ResMut<DownloadingIndicatorPhase>,
    rows: Query<(&DownloadingIndicator, &Children)>,
    mut dots: Query<(&DownloadingDot, &mut BackgroundColor)>,
    mut labels: Query<&mut TextColor, With<DownloadingLabel>>,
) {
    let next = phase_at(time.elapsed_secs());
    if phase.0 != next {
        phase.0 = next;
    }
    for (indicator, children) in &rows {
        let shade = |alpha: f32| {
            let base = indicator.color.alpha() * indicator.opacity;
            indicator.color.with_alpha(base * alpha)
        };
        for child in children {
            if let Ok((dot, mut bg)) = dots.get_mut(*child) {
                let want = shade(dot_alpha(dot.pair, phase.0));
                if bg.0 != want {
                    bg.0 = want;
                }
            } else if let Ok(mut tc) = labels.get_mut(*child) {
                let want = shade(1.0);
                if tc.0 != want {
                    tc.0 = want;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_five_states_cycle_in_the_observed_period() {
        let seen: Vec<_> = (0..PHASES)
            .map(|i| phase_at((i as f32 + 0.5) * CYCLE_SECS / PHASES as f32))
            .collect();
        assert_eq!(seen, vec![0, 1, 2, 3, 4]);
        assert_eq!(phase_at(CYCLE_SECS + 0.01), 0);
    }

    #[test]
    fn the_dimmed_pair_advances_inward_then_all_brighten() {
        assert_eq!(dot_alpha(0, 0), DIM_ALPHA);
        assert_eq!(dot_alpha(1, 0), 1.0);
        assert_eq!(dot_alpha(2, 2), DIM_ALPHA);
        assert!((0..PAIRS).all(|p| dot_alpha(p, 4) == 1.0));
    }

    #[test]
    fn the_label_keeps_three_fixed_periods() {
        assert!(DOWNLOADING_LABEL.ends_with("..."));
    }

    /// The black loading screen aligns its children to the bottom of a full-height node. The
    /// circles must sit in the indicator's own centred row, not in that parent, or they leave
    /// the label for the middle of the screen.
    #[test]
    fn one_row_holds_the_parts_and_fades_them_together() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, DownloadingIndicatorPlugin));
        let panel = app
            .world_mut()
            .spawn(Node {
                height: Val::Percent(100.0),
                align_items: AlignItems::FlexEnd,
                ..default()
            })
            .id();
        app.world_mut().commands().entity(panel).with_children(|p| {
            spawn_downloading_indicator(p, TextFont::default(), Color::WHITE);
        });
        app.update();

        let world = app.world_mut();
        let rows: Vec<Entity> = world.get::<Children>(panel).unwrap().to_vec();
        assert_eq!(rows.len(), 1, "the parent gets a single row");
        let row = rows[0];
        assert_eq!(
            world.get::<Node>(row).unwrap().align_items,
            AlignItems::Center
        );
        let parts: Vec<Entity> = world.get::<Children>(row).unwrap().to_vec();
        assert_eq!(parts.len(), 2 * PAIRS + 1);
        let label_at = parts
            .iter()
            .position(|e| world.get::<DownloadingLabel>(*e).is_some());
        assert_eq!(label_at, Some(PAIRS), "label between the circle sets");

        world.get_mut::<DownloadingIndicator>(row).unwrap().opacity = 0.5;
        app.update();
        let world = app.world();
        let label = world.get::<TextColor>(parts[PAIRS]).unwrap().0.alpha();
        assert!((label - 0.5).abs() < 1e-6, "{label}");
        for part in parts.iter().filter(|e| **e != parts[PAIRS]) {
            let alpha = world.get::<BackgroundColor>(*part).unwrap().0.alpha();
            assert!(alpha > 0.0 && alpha <= 0.5, "{alpha}");
        }
    }
}
