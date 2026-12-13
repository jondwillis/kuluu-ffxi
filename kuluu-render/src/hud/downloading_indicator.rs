//! The "Downloading data ..." indicator: the label with three fixed periods, flanked by four
//! mirrored circles per side that grow toward the text.
//!
//! The reference dims the outermost pair, advances the dimmed pair inward one step at a time,
//! then brightens all pairs. The cycle repeats in about 0.69 s on both the black loading screen
//! and the world-arrival bar (`docs/downloading-data-animation-observations-20261120.json`).
//! This module owns the widget and the single clock; consumers spawn it and may set
//! [`DownloadingIndicator::opacity`].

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

/// Brightness of a dimmed circle.
const DIM_ALPHA: f32 = 0.3;

/// Carried by each part of an indicator. Consumers own the parent panel and its visibility.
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

pub struct DownloadingIndicatorPlugin;

impl Plugin for DownloadingIndicatorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DownloadingIndicatorPhase>()
            .add_systems(Update, animate_downloading_indicators);
    }
}

/// Spawns one indicator as consecutive children of `parent`, which lays them out as a row.
/// `font` styles the label; circle size and spacing are in root units. Every part carries its
/// own [`DownloadingIndicator`], so a consumer fades the indicator by setting `opacity` on each.
pub fn spawn_downloading_indicator(
    parent: &mut ChildSpawnerCommands,
    font: TextFont,
    color: Color,
) {
    let part = || DownloadingIndicator {
        opacity: 1.0,
        color,
    };
    for pair in 0..PAIRS {
        spawn_dot(parent, pair, part(), color);
    }
    parent.spawn((
        DownloadingLabel,
        part(),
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
        spawn_dot(parent, pair, part(), color);
    }
}

fn spawn_dot(
    parent: &mut ChildSpawnerCommands,
    pair: usize,
    indicator: DownloadingIndicator,
    color: Color,
) {
    let size = 0.3 + 0.1 * pair as f32;
    parent.spawn((
        DownloadingDot { pair },
        indicator,
        Node {
            width: Val::Rem(size),
            height: Val::Rem(size),
            align_self: AlignSelf::Center,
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
    mut dots: Query<(&DownloadingIndicator, &DownloadingDot, &mut BackgroundColor)>,
    mut labels: Query<(&DownloadingIndicator, &mut TextColor), With<DownloadingLabel>>,
) {
    let next = phase_at(time.elapsed_secs());
    if phase.0 != next {
        phase.0 = next;
    }
    for (indicator, dot, mut bg) in &mut dots {
        let alpha = indicator.opacity * dot_alpha(dot.pair, phase.0);
        let want = indicator.color.with_alpha(indicator.color.alpha() * alpha);
        if bg.0 != want {
            bg.0 = want;
        }
    }
    for (indicator, mut tc) in &mut labels {
        let want = indicator
            .color
            .with_alpha(indicator.color.alpha() * indicator.opacity);
        if tc.0 != want {
            tc.0 = want;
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
}
