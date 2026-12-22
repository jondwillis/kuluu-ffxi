//! Baseline presentation of the two Chocobet counter windows an event opens:
//! the odds board (opcode 0xB4 0x0F) and the entrant card (0x11).
//!
//! The snapshot's `chocobet` field is the single owner of the open window and
//! its rows. Odds are drawn raw in quinella pair order, one column per first
//! entry, with the pinned client's four payout tiers (Bead
//! kuluu-next-f6s0.27.8.1).

use crate::hud::chrome;
use crate::hud::item_dat_root::ItemDatRoot;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::{self, pt, theme};
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHidden;
use kuluu_snapshot::{ChocobetEntrant, ChocobetKind, ChocobetView};
use web_time::{SystemTime, UNIX_EPOCH};

const ENTRANTS: usize = 8;
const TEXT_PX: f32 = style::text_size::BODY.pt();
const COLUMN_GAP_PX: f32 = 12.0;
const ROW_GAP_PX: f32 = 2.0;
const PADDING_PX: f32 = 10.0;
/// Lowest odds of each payout tier above the first, then the tier colours.
const TIER_FLOORS: [u16; 3] = [200, 1000, 3000];
const TIER_COLORS: [Color; 4] = [theme::GOOD, theme::TEXT, theme::WARN, theme::DANGER];

#[derive(Component)]
pub struct ChocobetWindowRoot;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum ChocobetText {
    Title,
    Countdown,
    Pair(usize),
    Entrant(usize),
}

/// The odds grid and the entrant list, only one of which shows.
#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub struct ChocobetBody(ChocobetKind);

pub struct ChocobetPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl ChocobetPlugin {
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for ChocobetPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(self.spawn_schedule, spawn_chocobet_window)
            .add_systems(Update, update_chocobet_window);
    }
}

fn label(kind: ChocobetText) -> impl Bundle {
    (
        kind,
        Text::new(String::new()),
        style::text_font(TEXT_PX),
        TextColor(theme::TEXT),
        TextLayout::no_wrap(),
    )
}

/// Pair number `(first, second)` of each odds index: 1-2..1-8, 2-3..2-8, ..
fn pairs() -> impl Iterator<Item = (usize, usize)> {
    (1..ENTRANTS).flat_map(|first| (first + 1..=ENTRANTS).map(move |second| (first, second)))
}

fn spawn_chocobet_window(mut commands: Commands) {
    let (mut node, fill, chrome) = chrome::menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.row_gap = pt(ROW_GAP_PX);
    node.padding = UiRect::all(pt(PADDING_PX));
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            ChocobetWindowRoot,
            HudPlace::at(HudRegion::LeftStack),
            node,
            fill,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            window.spawn(label(ChocobetText::Title));
            window.spawn(label(ChocobetText::Countdown));
            window
                .spawn((
                    ChocobetBody(ChocobetKind::Toteboard),
                    Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: pt(COLUMN_GAP_PX),
                        ..default()
                    },
                ))
                .with_children(|grid| {
                    let mut index = 0;
                    for first in 1..ENTRANTS {
                        grid.spawn(Node {
                            flex_direction: FlexDirection::Column,
                            row_gap: pt(ROW_GAP_PX),
                            ..default()
                        })
                        .with_children(|column| {
                            for _ in first..ENTRANTS {
                                column.spawn(label(ChocobetText::Pair(index)));
                                index += 1;
                            }
                        });
                    }
                });
            window
                .spawn((
                    ChocobetBody(ChocobetKind::Racecard),
                    Node {
                        flex_direction: FlexDirection::Column,
                        row_gap: pt(ROW_GAP_PX),
                        ..default()
                    },
                ))
                .with_children(|list| {
                    for slot in 0..ENTRANTS {
                        list.spawn(label(ChocobetText::Entrant(slot)));
                    }
                });
        });
}

fn odds_color(odds: u16) -> Color {
    let tier = TIER_FLOORS.iter().filter(|&&floor| odds >= floor).count();
    TIER_COLORS[tier]
}

/// `m:ss`, or `h:mm:ss` past an hour.
fn countdown_text(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn entrant_text(slot: usize, entrant: &ChocobetEntrant) -> String {
    let sex = if entrant.gender == 0 { "M" } else { "F" };
    let [strength, endurance, discernment, receptivity] = entrant.ranks;
    format!(
        "{} {} {} STR {strength} END {endurance} DSC {discernment} RCP {receptivity}",
        slot + 1,
        entrant.name,
        sex
    )
}

fn text_for(
    view: &ChocobetView,
    kind: ChocobetText,
    now_ms: u64,
    race_names: &[String],
) -> Option<(String, Color)> {
    let plain = |text: String| Some((text, theme::TEXT));
    match kind {
        ChocobetText::Title => match (&view.kind, &view.race) {
            (ChocobetKind::Toteboard, Some(race)) => {
                let number = format!("Race No. {}", race.number);
                plain(match race_names.get(usize::from(race.grade)) {
                    Some(name) if !name.is_empty() => format!("{name} ({number})"),
                    _ => number,
                })
            }
            (ChocobetKind::Toteboard, None) => None,
            (ChocobetKind::Racecard, _) => plain("Chocobo entrants".to_string()),
        },
        ChocobetText::Countdown => {
            let left = view
                .betting_ends_unix_ms
                .saturating_sub(now_ms)
                .div_ceil(1000);
            plain(if left == 0 {
                "Bet placement closed".to_string()
            } else {
                format!("Betting ends in ({})", countdown_text(left))
            })
        }
        ChocobetText::Pair(index) => {
            let odds = *view.odds.get(index)?;
            let (first, second) = pairs().nth(index)?;
            Some((format!("{first}-{second} {odds}"), odds_color(odds)))
        }
        ChocobetText::Entrant(slot) => plain(entrant_text(slot, view.entrants.get(slot)?)),
    }
}

fn update_chocobet_window(
    state: Res<SceneState>,
    hud_hidden: Option<Res<HudHidden>>,
    dat_root: Option<Res<ItemDatRoot>>,
    mut race_names: Local<Option<Vec<String>>>,
    mut windows: Query<&mut Node, (With<ChocobetWindowRoot>, Without<ChocobetBody>)>,
    mut bodies: Query<(&ChocobetBody, &mut Node), Without<ChocobetWindowRoot>>,
    mut texts: Query<(&ChocobetText, &mut Text, &mut TextColor)>,
) {
    let view = state
        .snapshot
        .chocobet
        .as_ref()
        .filter(|_| !hud_hidden.is_some_and(|hidden| hidden.any()));
    let shown = |visible: bool| {
        if visible {
            Display::Flex
        } else {
            Display::None
        }
    };
    for mut window in &mut windows {
        let display = shown(view.is_some());
        if window.display != display {
            window.display = display;
        }
    }
    let Some(view) = view else {
        return;
    };
    for (body, mut node) in &mut bodies {
        let display = shown(body.0 == view.kind);
        if node.display != display {
            node.display = display;
        }
    }
    if race_names.is_none() {
        *race_names = dat_root
            .and_then(|root| root.0.clone())
            .and_then(|root| ffxi_dat::race_names::open_race_names(&root));
    }
    let names = race_names.as_deref().unwrap_or_default();
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    for (kind, mut text, mut color) in &mut texts {
        let (line, line_color) =
            text_for(view, *kind, now_ms, names).unwrap_or((String::new(), theme::TEXT));
        if text.0 != line {
            text.0 = line;
        }
        if color.0 != line_color {
            color.0 = line_color;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAIRS: usize = 28;

    fn board() -> ChocobetView {
        ChocobetView {
            kind: ChocobetKind::Toteboard,
            betting_ends_unix_ms: 600_000,
            odds: (0..PAIRS as u16).map(|i| 150 + i * 150).collect(),
            ..default()
        }
    }

    #[test]
    fn pair_cells_cover_the_quinella_order_and_tier_colours() {
        assert_eq!(pairs().count(), PAIRS);
        let view = board();
        let cell = |index| text_for(&view, ChocobetText::Pair(index), 0, &[]).unwrap();
        assert_eq!(cell(0).0, "1-2 150");
        assert_eq!(cell(7).0, "2-3 1200");
        assert_eq!(cell(27).0, "7-8 4200");
        assert_eq!(odds_color(199), TIER_COLORS[0]);
        assert_eq!(odds_color(200), TIER_COLORS[1]);
        assert_eq!(odds_color(1000), TIER_COLORS[2]);
        assert_eq!(odds_color(3000), TIER_COLORS[3]);
    }

    #[test]
    fn countdown_runs_down_to_closed() {
        let view = board();
        let line = |now| {
            text_for(&view, ChocobetText::Countdown, now, &[])
                .unwrap()
                .0
        };
        assert_eq!(line(0), "Betting ends in (10:00)");
        assert_eq!(line(599_000), "Betting ends in (0:01)");
        assert_eq!(line(600_000), "Bet placement closed");
        assert_eq!(countdown_text(3_661), "1:01:01");

        let mut titled = view.clone();
        titled.race = Some(kuluu_snapshot::ChocobetRace {
            number: 42,
            grade: 1,
        });
        let names = vec!["CS Event Race".to_string(), "C1 Crystal Stakes".to_string()];
        assert_eq!(
            text_for(&titled, ChocobetText::Title, 0, &names).unwrap().0,
            "C1 Crystal Stakes (Race No. 42)"
        );
    }

    #[test]
    fn a_window_and_one_cell_per_pair_and_entrant_spawn_hidden() {
        let mut app = App::new();
        app.add_plugins(ChocobetPlugin::new(Startup));
        app.init_resource::<SceneState>();
        app.update();
        let world = app.world_mut();
        let cells = world.query::<&ChocobetText>().iter(world).count();
        assert_eq!(cells, 2 + PAIRS + ENTRANTS);
        let mut windows = world.query_filtered::<&Node, With<ChocobetWindowRoot>>();
        assert_eq!(windows.single(world).unwrap().display, Display::None);
    }
}
