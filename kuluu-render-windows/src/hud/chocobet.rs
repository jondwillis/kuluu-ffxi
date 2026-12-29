//! Baseline presentation of the two Chocobet counter windows an event opens:
//! the odds board (opcode 0xB4 0x0F) and the entrant card (0x11).
//!
//! The snapshot's `chocobet` field is the single owner of the open window and
//! its rows. The column order, rank letters, groupings and countdowns follow
//! docs/chocobet-research-20261202.md "Window presentation"; the shapes and
//! colours are Kuluu's own.

use crate::hud::chrome;
use crate::hud::item_dat_root::ItemDatRoot;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::style::{self, pt, theme};
use crate::hud::weather_icon::{spawn_element_icon, WeatherElement};
use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::hud_hide::HudHidden;
use kuluu_snapshot::{ChocobetEntrant, ChocobetKind, ChocobetView};
use web_time::{SystemTime, UNIX_EPOCH};

const ENTRANTS: usize = 8;
const GAP: f32 = style::space::GUTTER.pt();
const WIDE_GAP: f32 = style::space::GUTTER.times(3.0).pt();
const TEXT_PX: f32 = style::text_size::VALUE.pt();
const TITLE_PX: f32 = style::text_size::BODY.pt();
const BADGE_WIDTH: f32 = 17.0;
const INFO_WIDTH: f32 = 172.0;
const STAT_LABEL_WIDTH: f32 = 25.0;
const STAT_VALUE_WIDTH: f32 = 18.0;
const ICON_PX: f32 = 14.0;
const ABILITY_WIDTH: f32 = 60.0;
const ARROW_PX: f32 = 9.0;
const CHIP_WIDTH: f32 = 13.0;
const ODDS_WIDTH: f32 = 46.0;

const ROW_SHADE_ALPHA: f32 = 0.55;

/// Lowest odds of each payout tier above the first, then the tier colours.
const TIER_FLOORS: [u16; 3] = [200, 1000, 3000];
const TIER_COLORS: [Color; 4] = [
    Color::srgb_u8(120, 200, 120),
    theme::TEXT,
    Color::srgb_u8(224, 208, 96),
    Color::srgb_u8(230, 140, 60),
];

/// The bib colour of entry 1..=8.
const BIB_COLORS: [Color; ENTRANTS] = [
    Color::srgb_u8(176, 172, 184),
    Color::srgb_u8(8, 8, 10),
    Color::srgb_u8(180, 30, 40),
    Color::srgb_u8(30, 34, 176),
    Color::srgb_u8(176, 168, 48),
    Color::srgb_u8(36, 160, 72),
    Color::srgb_u8(176, 30, 196),
    Color::srgb_u8(184, 140, 80),
];

/// Ability rank letters 0..=7 and their colours. `E` was not seen in the
/// pinned client.
const RANKS: [(&str, Color); 8] = [
    ("F", Color::srgb_u8(170, 110, 224)),
    ("E", Color::srgb_u8(128, 128, 232)),
    ("D", Color::srgb_u8(96, 156, 232)),
    ("C", Color::srgb_u8(110, 208, 216)),
    ("B", Color::srgb_u8(136, 208, 136)),
    ("A", Color::srgb_u8(216, 224, 160)),
    ("S", Color::srgb_u8(232, 164, 80)),
    ("SS", Color::srgb_u8(232, 96, 96)),
];
const STAT_LABELS: [&str; 4] = ["STR", "END", "DSC", "RCP"];

/// Plumage behind the sex mark: yellow, black, blue, red, green.
const PLUMAGE: [Color; 5] = [
    Color::srgb_u8(150, 140, 30),
    Color::srgb_u8(84, 62, 72),
    Color::srgb_u8(48, 80, 176),
    Color::srgb_u8(168, 52, 48),
    Color::srgb_u8(40, 136, 72),
];
const FEMALE: u8 = 1;

const ARROW_TEAL: Color = Color::srgb_u8(100, 200, 176);
const ARROW_BLUE: Color = Color::srgb_u8(90, 150, 255);
const ARROW_PINK: Color = Color::srgb_u8(196, 110, 144);
const ARROW_GREY: Color = Color::srgb_u8(164, 148, 136);

/// Which entries' pair groups stack in each board column, left to right.
const BOARD_COLUMNS: [&[usize]; 4] = [&[1], &[2, 7], &[3, 6], &[4, 5]];

#[derive(Component)]
pub struct ChocobetWindowRoot;

/// The window's rows, rebuilt when the data they show changes.
#[derive(Component)]
pub struct ChocobetBody;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub enum ChocobetClock {
    Betting,
    Refresh,
}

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

fn spawn_chocobet_window(mut commands: Commands) {
    let (mut node, fill, chrome) = chrome::menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.padding = UiRect::all(pt(WIDE_GAP));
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
            window.spawn((
                ChocobetBody,
                Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: pt(GAP),
                    ..default()
                },
            ));
        });
}

fn text(line: impl Into<String>, px: f32, color: Color) -> impl Bundle {
    (
        Text::new(line),
        style::text_font(px),
        TextColor(color),
        TextLayout::no_wrap(),
    )
}

fn row(gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: pt(gap),
        ..default()
    }
}

fn column() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        ..default()
    }
}

fn sized(width: f32) -> Node {
    Node {
        width: pt(width),
        ..row(0.0)
    }
}

/// A number on its bib colour.
fn bib(parent: &mut ChildSpawnerCommands, number: usize, width: Val) {
    parent
        .spawn((
            Node {
                width,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
            BackgroundColor(BIB_COLORS[number - 1]),
        ))
        .with_children(|cell| {
            cell.spawn(text(number.to_string(), TEXT_PX, Color::WHITE));
        });
}

/// A stroke of a drawn mark, placed in percent of its square.
fn stroke(left: f32, top: f32, width: f32, height: f32, turn: f32, color: Color) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(left),
            top: Val::Percent(top),
            width: Val::Percent(width),
            height: Val::Percent(height),
            ..default()
        },
        BackgroundColor(color),
        UiTransform::from_rotation(Rot2::degrees(turn)),
    )
}

fn ring(left: f32, top: f32, size: f32) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            left: Val::Percent(left),
            top: Val::Percent(top),
            width: Val::Percent(size),
            height: Val::Percent(size),
            border: UiRect::all(pt(1.0)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(Color::WHITE),
    )
}

fn sex_mark(parent: &mut ChildSpawnerCommands, entrant: &ChocobetEntrant) {
    let plumage = PLUMAGE
        .get(usize::from(entrant.color))
        .copied()
        .unwrap_or(theme::NEUTRAL_GREY);
    parent
        .spawn((
            Node {
                width: pt(ICON_PX),
                height: pt(ICON_PX),
                border_radius: BorderRadius::MAX,
                ..default()
            },
            BackgroundColor(plumage),
        ))
        .with_children(|mark| {
            if entrant.gender == FEMALE {
                mark.spawn(ring(27.0, 10.0, 46.0));
                mark.spawn(stroke(45.0, 55.0, 10.0, 36.0, 0.0, Color::WHITE));
                mark.spawn(stroke(31.0, 68.0, 38.0, 9.0, 0.0, Color::WHITE));
            } else {
                mark.spawn(ring(14.0, 38.0, 46.0));
                mark.spawn(stroke(46.0, 31.0, 38.0, 9.0, -45.0, Color::WHITE));
                mark.spawn(stroke(58.0, 17.0, 28.0, 9.0, 0.0, Color::WHITE));
                mark.spawn(stroke(77.0, 17.0, 9.0, 28.0, 0.0, Color::WHITE));
            }
        });
}

/// The element of a racing weather preference; 0 draws nothing.
fn preferred_element(weather: u8) -> Option<WeatherElement> {
    use WeatherElement::*;
    Some(match weather {
        1 => Fire,
        2 => Water,
        3 => Earth,
        4 => Wind,
        5 => Ice,
        6 => Lightning,
        7 => Light,
        8 => Dark,
        _ => return None,
    })
}

/// The names the card prints for the ability ids; 0 is no ability. The reference was seen to
/// print 1, 3 and 5 (docs/chocobet-research-20261202.md). The names of 2, 4 and 6 are
/// unconfirmed.
fn ability_name(id: u8) -> Option<&'static str> {
    Some(match id {
        1 => "Gallop",
        2 => "Canter",
        3 => "Burrow",
        4 => "Bore",
        5 => "Regen",
        6 => "Treasure",
        _ => return None,
    })
}

/// The two arrows of a racing order, as clockwise turns from pointing right.
fn order_arrows(order: u8) -> [(f32, Color); 2] {
    match order {
        0 => [(-45.0, ARROW_GREY); 2],
        1 => [(0.0, ARROW_TEAL); 2],
        _ => [(45.0, ARROW_BLUE), (-90.0, ARROW_PINK)],
    }
}

fn arrow(parent: &mut ChildSpawnerCommands, turn: f32, color: Color) {
    parent
        .spawn((
            Node {
                width: pt(ARROW_PX),
                height: pt(ARROW_PX),
                ..default()
            },
            UiTransform::from_rotation(Rot2::degrees(turn)),
        ))
        .with_children(|shape| {
            shape.spawn(stroke(5.0, 40.0, 80.0, 20.0, 0.0, color));
            shape.spawn(stroke(52.0, 22.0, 50.0, 20.0, 45.0, color));
            shape.spawn(stroke(52.0, 58.0, 50.0, 20.0, -45.0, color));
        });
}

fn entrant_row(parent: &mut ChildSpawnerCommands, slot: usize, entrant: &ChocobetEntrant) {
    parent
        .spawn((
            row(WIDE_GAP),
            BackgroundColor(Color::BLACK.with_alpha(ROW_SHADE_ALPHA)),
        ))
        .with_children(|line| {
            bib(line, slot + 1, pt(BADGE_WIDTH));
            line.spawn(Node {
                width: pt(INFO_WIDTH),
                ..column()
            })
            .with_children(|info| {
                info.spawn(text(entrant.name.clone(), TEXT_PX, theme::TEXT));
                info.spawn(row(0.0)).with_children(|stats| {
                    for (label, rank) in STAT_LABELS.iter().zip(entrant.ranks) {
                        let (letter, color) = RANKS[usize::from(rank).min(RANKS.len() - 1)];
                        stats.spawn(sized(STAT_LABEL_WIDTH)).with_children(|cell| {
                            cell.spawn(text(*label, TEXT_PX, theme::TEXT));
                        });
                        stats.spawn(sized(STAT_VALUE_WIDTH)).with_children(|cell| {
                            cell.spawn(text(letter, TEXT_PX, color));
                        });
                    }
                });
            });
            sex_mark(line, entrant);
            line.spawn(Node {
                width: pt(ICON_PX),
                height: pt(ICON_PX),
                ..default()
            })
            .with_children(|cell| {
                if let Some(element) = preferred_element(entrant.weather) {
                    spawn_element_icon(cell, element);
                }
            });
            line.spawn(Node {
                width: pt(ABILITY_WIDTH),
                align_items: AlignItems::FlexEnd,
                ..column()
            })
            .with_children(|cell| {
                for name in entrant.abilities.iter().filter_map(|&id| ability_name(id)) {
                    cell.spawn(text(name, TEXT_PX, theme::TEXT));
                }
            });
            line.spawn(row(GAP)).with_children(|cell| {
                for (turn, color) in order_arrows(entrant.order) {
                    arrow(cell, turn, color);
                }
            });
        });
}

fn odds_color(odds: u16) -> Color {
    let tier = TIER_FLOORS.iter().filter(|&&floor| odds >= floor).count();
    TIER_COLORS[tier]
}

/// The odds index of the quinella pair `first`-`second`, in the packet's
/// order 1-2..1-8, 2-3..2-8, ..
fn pair_index(first: usize, second: usize) -> usize {
    (1..first).map(|entry| ENTRANTS - entry).sum::<usize>() + second - first - 1
}

fn pair_group(parent: &mut ChildSpawnerCommands, first: usize, odds: &[u16]) {
    parent.spawn(column()).with_children(|group| {
        group.spawn(row(0.0)).with_children(|head| {
            bib(head, first, pt(CHIP_WIDTH + GAP + ODDS_WIDTH));
        });
        for second in first + 1..=ENTRANTS {
            let Some(&price) = odds.get(pair_index(first, second)) else {
                continue;
            };
            group.spawn(row(GAP)).with_children(|line| {
                line.spawn((
                    Node {
                        justify_content: JustifyContent::Center,
                        ..sized(CHIP_WIDTH)
                    },
                    BackgroundColor(Color::srgb_u8(128, 156, 184)),
                ))
                .with_children(|chip| {
                    chip.spawn(text(second.to_string(), TEXT_PX, Color::WHITE));
                });
                line.spawn(Node {
                    justify_content: JustifyContent::FlexEnd,
                    ..sized(ODDS_WIDTH)
                })
                .with_children(|cell| {
                    cell.spawn(text(price.to_string(), TEXT_PX, odds_color(price)));
                });
            });
        }
    });
}

fn right_aligned(parent: &mut ChildSpawnerCommands, clock: ChocobetClock) {
    parent
        .spawn(Node {
            justify_content: JustifyContent::FlexEnd,
            ..row(0.0)
        })
        .with_children(|line| {
            line.spawn((clock, text("", TITLE_PX, theme::TEXT)));
        });
}

fn board_rows(body: &mut ChildSpawnerCommands, view: &ChocobetView, race_names: &[String]) {
    let Some(race) = &view.race else {
        return;
    };
    let number = format!("Race No. {}", race.number);
    let title = match race_names.get(usize::from(race.grade)) {
        Some(name) if !name.is_empty() => format!("{name} ({number})"),
        _ => number,
    };
    body.spawn(text("Chocobo Races", TEXT_PX, theme::TITLE));
    body.spawn(text(title, TITLE_PX, theme::TEXT));
    right_aligned(body, ChocobetClock::Betting);
    body.spawn(Node {
        align_items: AlignItems::Stretch,
        ..row(GAP)
    })
    .with_children(|grid| {
        for entries in BOARD_COLUMNS {
            // The second group sits on the floor of the tallest column.
            grid.spawn(Node {
                justify_content: JustifyContent::SpaceBetween,
                ..column()
            })
            .with_children(|stack| {
                for &first in entries {
                    pair_group(stack, first, &view.odds);
                }
            });
        }
    });
    right_aligned(body, ChocobetClock::Refresh);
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

fn clock_text(view: &ChocobetView, clock: ChocobetClock, now_ms: u64) -> String {
    let seconds_to = |end: u64| end.saturating_sub(now_ms).div_ceil(1000);
    let betting = seconds_to(view.betting_ends_unix_ms);
    match clock {
        ChocobetClock::Betting if betting == 0 => "Bet placement closed".to_string(),
        ChocobetClock::Betting => format!("Betting ends in ({})", countdown_text(betting)),
        ChocobetClock::Refresh if betting == 0 || view.refresh_ends_unix_ms == 0 => String::new(),
        ChocobetClock::Refresh => format!(
            "Toteboard updated in ({})",
            countdown_text(seconds_to(view.refresh_ends_unix_ms))
        ),
    }
}

/// What the rows are built from. The countdowns change without a rebuild.
type Shown = (
    ChocobetKind,
    Option<kuluu_snapshot::ChocobetRace>,
    Vec<u16>,
    Vec<ChocobetEntrant>,
);

/// Whether the data the open window draws has arrived.
fn has_data(view: &ChocobetView) -> bool {
    match view.kind {
        ChocobetKind::Toteboard => view.race.is_some(),
        ChocobetKind::Racecard => !view.entrants.is_empty(),
    }
}

/// What the window keeps between frames.
#[derive(Default)]
struct Cache {
    race_names: Option<Vec<String>>,
    built: Option<Shown>,
}

fn update_chocobet_window(
    mut commands: Commands,
    state: Res<SceneState>,
    hud_hidden: Option<Res<HudHidden>>,
    dat_root: Option<Res<ItemDatRoot>>,
    mut cache: Local<Cache>,
    mut windows: Query<&mut Node, With<ChocobetWindowRoot>>,
    bodies: Query<Entity, With<ChocobetBody>>,
    mut clocks: Query<(&ChocobetClock, &mut Text)>,
) {
    let view = state
        .snapshot
        .chocobet
        .as_ref()
        .filter(|view| has_data(view) && !hud_hidden.is_some_and(|hidden| hidden.any()));
    for mut window in &mut windows {
        let display = if view.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if window.display != display {
            window.display = display;
        }
    }
    let Some(view) = view else {
        return;
    };
    let cache = &mut *cache;
    // Keep a failed load too, so a missing file is not read again every frame.
    if cache.race_names.is_none() {
        if let Some(root) = dat_root.and_then(|root| root.0.clone()) {
            cache.race_names =
                Some(ffxi_dat::race_names::open_race_names(&root).unwrap_or_default());
        }
    }
    let shown: Shown = (
        view.kind,
        view.race.clone(),
        view.odds.clone(),
        view.entrants.clone(),
    );
    if cache.built.as_ref() != Some(&shown) {
        let names = cache.race_names.as_deref().unwrap_or_default();
        for body in &bodies {
            commands
                .entity(body)
                .despawn_related::<Children>()
                .with_children(|rows| match view.kind {
                    ChocobetKind::Toteboard => board_rows(rows, view, names),
                    ChocobetKind::Racecard => {
                        for (slot, entrant) in view.entrants.iter().take(ENTRANTS).enumerate() {
                            entrant_row(rows, slot, entrant);
                        }
                    }
                });
        }
        cache.built = Some(shown);
    }
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    for (&clock, mut line) in &mut clocks {
        let wanted = clock_text(view, clock, now_ms);
        if line.0 != wanted {
            line.0 = wanted;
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
            refresh_ends_unix_ms: 30_000,
            race: Some(kuluu_snapshot::ChocobetRace {
                number: 42,
                grade: 1,
            }),
            odds: (0..PAIRS as u16).map(|i| 150 + i * 150).collect(),
            ..default()
        }
    }

    fn app_with(view: Option<ChocobetView>) -> App {
        let mut app = App::new();
        app.add_plugins(ChocobetPlugin::new(Startup));
        app.init_resource::<SceneState>();
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .chocobet = view;
        app.update();
        app.update();
        app
    }

    fn texts(app: &mut App) -> Vec<String> {
        let world = app.world_mut();
        world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect()
    }

    fn display(app: &mut App) -> Display {
        let world = app.world_mut();
        let mut windows = world.query_filtered::<&Node, With<ChocobetWindowRoot>>();
        windows.single(world).unwrap().display
    }

    #[test]
    fn pair_index_follows_the_packet_order_and_every_pair_has_a_column() {
        let mut index = 0;
        for first in 1..ENTRANTS {
            for second in first + 1..=ENTRANTS {
                assert_eq!(pair_index(first, second), index);
                index += 1;
            }
        }
        assert_eq!(index, PAIRS);
        let mut entries: Vec<usize> = BOARD_COLUMNS
            .iter()
            .flat_map(|c| c.iter().copied())
            .collect();
        entries.sort_unstable();
        assert_eq!(entries, (1..ENTRANTS).collect::<Vec<_>>());
        assert_eq!(odds_color(199), TIER_COLORS[0]);
        assert_eq!(odds_color(200), TIER_COLORS[1]);
        assert_eq!(odds_color(1000), TIER_COLORS[2]);
        assert_eq!(odds_color(3000), TIER_COLORS[3]);
    }

    #[test]
    fn countdowns_run_down_to_closed() {
        let view = board();
        let line = |clock, now| clock_text(&view, clock, now);
        assert_eq!(line(ChocobetClock::Betting, 0), "Betting ends in (10:00)");
        assert_eq!(
            line(ChocobetClock::Refresh, 0),
            "Toteboard updated in (0:30)"
        );
        assert_eq!(
            line(ChocobetClock::Betting, 600_000),
            "Bet placement closed"
        );
        assert_eq!(line(ChocobetClock::Refresh, 600_000), "");
        assert_eq!(countdown_text(3_661), "1:01:01");
    }

    #[test]
    fn a_board_waits_for_its_data_and_then_draws_every_pair() {
        let mut empty = board();
        empty.race = None;
        let mut app = app_with(Some(empty));
        assert_eq!(display(&mut app), Display::None);

        let mut app = app_with(Some(board()));
        assert_eq!(display(&mut app), Display::Flex);
        let lines = texts(&mut app);
        assert!(lines.contains(&"Race No. 42".to_string()));
        assert_eq!(lines.iter().filter(|line| *line == "150").count(), 1);
        assert_eq!(lines.iter().filter(|line| *line == "4200").count(), 1);
    }

    #[test]
    fn the_card_lists_names_ranks_and_abilities_and_closes_with_the_view() {
        let card = ChocobetView {
            kind: ChocobetKind::Racecard,
            entrants: vec![ChocobetEntrant {
                name: "Sumpter".to_string(),
                ranks: [4, 3, 7, 6],
                abilities: [3, 1],
                ..default()
            }],
            ..default()
        };
        let mut app = app_with(Some(card));
        let lines = texts(&mut app);
        for wanted in [
            "1", "Sumpter", "STR", "B", "C", "SS", "S", "Burrow", "Gallop",
        ] {
            assert!(lines.contains(&wanted.to_string()), "{wanted}");
        }
        assert!(!lines.iter().any(|line| line.starts_with("Betting")));
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .chocobet = None;
        app.update();
        assert_eq!(display(&mut app), Display::None);
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::hud::row_budget_probe::{app, assert_fixed, cases};

    fn board() -> ChocobetView {
        ChocobetView {
            kind: ChocobetKind::Toteboard,
            race: Some(kuluu_snapshot::ChocobetRace {
                number: 42,
                grade: 1,
            }),
            odds: (0..28).map(|i| 150 + i * 150).collect(),
            ..default()
        }
    }

    fn card() -> ChocobetView {
        ChocobetView {
            kind: ChocobetKind::Racecard,
            entrants: (0..ENTRANTS)
                .map(|_| ChocobetEntrant {
                    name: "Entrant".into(),
                    abilities: [1, 2],
                    ..default()
                })
                .collect(),
            ..default()
        }
    }

    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        for (window, scale) in cases() {
            for (name, view) in [("board", board()), ("card", card())] {
                let mut laid = app(window, scale);
                laid.init_resource::<SceneState>()
                    .add_plugins(ChocobetPlugin::new(Startup));
                laid.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .chocobet = Some(view);
                let case = format!("{window} x{scale} {name}");
                assert_fixed::<ChocobetWindowRoot>(&mut laid, window, scale, Some(2.0), &case);
            }
        }
    }
}
