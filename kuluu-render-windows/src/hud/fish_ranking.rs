//! Baseline presentation of the Fish Ranking list window opened by event
//! opcode 0xB3 case 2.
//!
//! The window sits in the upper-left stack and draws one row per ranked entry.
//! The window's title picks the column set ([`RankingLayout`]). A rank of 0
//! takes no row and a rank past 10 is dimmer. The snapshot's `fish_ranking`
//! field is the single owner of the open window and its rows
//! (docs/fish-ranking-row-layout-observations-implement-1462-w87-20261223.json).
//!
//! The window has no scroll input. Where the room above the chat log is shorter
//! than the window, its rows and their text close up, so that all of them show.

use crate::hud::chrome;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::status_panel::{craft_rank_name, job_abbrev};
use crate::hud::style::{self, pt, theme};
use crate::hud::vanabout_list::rgb8;
use bevy::prelude::*;
use bevy::text::LineHeight;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_core::vana_time::{VanaDate, EARTH_EPOCH_UNIX};
use kuluu_render_ui::hud_hide::HudHidden;
use kuluu_render_ui::row_budget::RowBudget;
use kuluu_snapshot::{FishRankingRow, FishRankingView};

/// Reference window size at 1280x720.
const WINDOW_SIZE: Vec2 = Vec2::new(366.0, 244.0);
const ROWS: usize = 13;
const ROW_TOP_PX: f32 = 8.0;
const ROW_PITCH_PX: f32 = 16.0;
const TEXT_PX: f32 = style::text_size::BODY.pt();
/// Room left of a row's pitch above its text size.
const TEXT_LEADING_PX: f32 = 0.5;
/// The closest the rows come. A shorter room is passed.
const MIN_PITCH_PX: f32 = 9.0;
/// The room over the first row when the rows close up.
const SHORT_TOP_PX: f32 = style::space::GUTTER.pt();
/// Both sides of the window frame's one-point border.
const BORDERS_PX: f32 = 2.0;
/// The rank numbers end at one right edge, 15 points into the window. This
/// is that edge less the frame's two border pixels.
const RANK_END_PX: f32 = 13.0;
/// Characters of a name that the title 4 column set keeps.
const TITLE_NAME_CHARS: usize = 13;
/// The last rank drawn at full strength.
const BRIGHT_RANKS: u32 = 10;
/// The rank number past [`BRIGHT_RANKS`], 7/8 of the text colour.
const DIM_RANK: Color = rgb8(203, 205, 212);
/// The job summary column is drawn smaller than the other columns.
const SUMMARY_TEXT_SHARE: f32 = 0.8;
const MARKER_SIZE_PX: Vec2 = Vec2::new(16.0, 14.0);
/// The marker starts this far before the fishing rank's column, behind it.
const MARKER_LEAD_PX: f32 = 6.0;
/// The grid column of the fishing rank in the summary column set.
const FISH_RANK_COLUMN: i16 = 4;
/// The nation marker behind the fishing rank, by allegiance: San d'Oria,
/// Bastok, Windurst.
const NATION_MARKERS: [Color; 3] = [rgb8(168, 31, 79), rgb8(41, 61, 148), rgb8(128, 128, 59)];

/// Columns per row; a column set may leave the last ones empty.
const CELLS: usize = 6;

/// The column set of one ranking title.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RankingLayout {
    /// Titles 1 to 3: job summary, nation and fishing rank, name, score and
    /// Vana'diel date.
    Summary,
    /// Title 4: fishing rank title, name and score.
    Title,
    /// Title 5: name, score, entry code and Earth date.
    Code,
    /// Titles 6 and 7: name, points and Earth date.
    Points,
}

/// One grid column of a row.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Track {
    Fixed(f32),
    /// As wide as its cell.
    Fit,
    /// The width the other columns leave.
    Rest,
}

impl RankingLayout {
    /// `None` for a title with no column set, which draws no rows.
    pub fn of(title: u8) -> Option<Self> {
        match title {
            1..=3 => Some(Self::Summary),
            4 => Some(Self::Title),
            5 => Some(Self::Code),
            6 | 7 => Some(Self::Points),
            _ => None,
        }
    }

    /// The grid columns of a row, left to right. The widths come from the
    /// reference frames at 1280x720.
    fn tracks(self) -> &'static [Track] {
        use Track::{Fit, Fixed, Rest};
        match self {
            Self::Summary => &[
                Fixed(RANK_END_PX),
                Fixed(7.0),
                Fixed(122.0),
                Fixed(19.0),
                Rest,
                Fit,
                Fixed(76.0),
                Fixed(20.0),
            ],
            Self::Title => &[
                Fixed(RANK_END_PX),
                Fixed(11.0),
                Fixed(96.0),
                Rest,
                Fit,
                Fixed(47.0),
            ],
            Self::Code => &[
                Fixed(RANK_END_PX),
                Fixed(7.0),
                Rest,
                Fit,
                Fixed(4.0),
                Fixed(82.0),
                Fixed(76.0),
                Fixed(20.0),
            ],
            Self::Points => &[
                Fixed(RANK_END_PX),
                Fixed(11.0),
                Rest,
                Fit,
                Fixed(97.0),
                Fixed(20.0),
            ],
        }
    }

    /// The grid column (from 1) and alignment of each cell. The first cell is
    /// the rank.
    fn places(self) -> &'static [(i16, JustifySelf)] {
        use JustifySelf::{End, Start};
        match self {
            Self::Summary => &[
                (1, End),
                (3, Start),
                (FISH_RANK_COLUMN, Start),
                (5, Start),
                (6, End),
                (7, End),
            ],
            Self::Title => &[(1, End), (3, Start), (4, Start), (5, End)],
            Self::Code => &[(1, End), (3, Start), (4, End), (6, Start), (7, End)],
            Self::Points => &[(1, End), (3, Start), (4, End), (5, End)],
        }
    }

    fn cells(self, row: &FishRankingRow) -> [Option<String>; CELLS] {
        let rank = Some(row.rank.to_string());
        let name = Some(row.name.trim().to_string());
        let score = row.score as i32;
        let bracketed = (score != 0).then(|| format!("[{score}]"));
        let fish_rank = row.fish_rank.max(1).to_string();
        match self {
            Self::Summary => [
                rank,
                Some(job_summary(row)),
                Some(fish_rank),
                name,
                bracketed,
                Some(vana_date(row.submit_time)),
            ],
            Self::Title => [
                rank,
                craft_rank_name(row.fish_rank).map(str::to_string),
                Some(cut_name(row.name.trim())),
                bracketed,
                None,
                None,
            ],
            Self::Code => [
                rank,
                name,
                (score != -1).then(|| score.to_string()),
                Some(format!(
                    "[{}-{}-{}]",
                    u16::from_le_bytes([row.race, row.race_high]),
                    row.fish_rank,
                    row.allegiance
                )),
                Some(earth_date(&chrono::Local, row.submit_time)),
                None,
            ],
            Self::Points => [
                rank,
                name,
                (score != 0).then(|| format!("{score} P")),
                Some(earth_date(&chrono::Local, row.submit_time)),
                None,
                None,
            ],
        }
    }
}

/// `name`, or its first [`TITLE_NAME_CHARS`] and `...` when it is longer. Only
/// the title 4 column set cuts a name.
fn cut_name(name: &str) -> String {
    match name.char_indices().nth(TITLE_NAME_CHARS) {
        Some((end, _)) => format!("{}...", &name[..end]),
        None => name.to_string(),
    }
}

/// `[JOBlv/SUBlv]Race`; a missing support job leaves its place blank.
fn job_summary(row: &FishRankingRow) -> String {
    let sub = if row.sub_job == 0 {
        "     ".to_string()
    } else {
        format!("{}{:02}", job_abbrev(row.sub_job), row.sub_level)
    };
    let race = match row.race {
        1 | 2 => "Hum",
        3 | 4 => "Elv",
        5 | 6 => "Tar",
        7 => "Mit",
        8 => "Gal",
        _ => "",
    };
    format!(
        "[{}{:02}/{sub}]{race}",
        job_abbrev(row.main_job),
        row.main_level
    )
}

fn submit_unix(submit_time: u32) -> u64 {
    EARTH_EPOCH_UNIX + u64::from(submit_time)
}

fn vana_date(submit_time: u32) -> String {
    let date = VanaDate::from_earth_unix(submit_unix(submit_time));
    format!("{}/{}/{}", date.year, date.month, date.day)
}

fn earth_date<Tz: chrono::TimeZone>(zone: &Tz, submit_time: u32) -> String
where
    Tz::Offset: std::fmt::Display,
{
    match zone
        .timestamp_opt(submit_unix(submit_time) as i64, 0)
        .single()
    {
        Some(at) => at.format("%Y,%b.%-d").to_string(),
        None => String::new(),
    }
}

#[derive(Component)]
pub struct FishRankingWindow;

#[derive(Component)]
pub struct FishRankingCell {
    pub slot: usize,
    pub column: usize,
}

/// One row of the window, a grid of the layout's columns.
#[derive(Component)]
pub struct FishRankingLine {
    pub slot: usize,
}

/// The nation marker of one row in the summary column set.
#[derive(Component)]
pub struct FishRankingMarker {
    pub slot: usize,
}

fn grid_tracks(layout: RankingLayout) -> Vec<RepeatedGridTrack> {
    layout
        .tracks()
        .iter()
        .map(|track| match *track {
            Track::Fixed(points) => GridTrack::rem(style::Length::points(points).rem()),
            Track::Fit => GridTrack::auto(),
            Track::Rest => GridTrack::flex(1.0),
        })
        .collect()
}

/// The row pitch in a room of `room` points: the reference pitch where the
/// window fits, else the half point pitch that fits every row.
fn row_pitch(room: Option<f32>) -> f32 {
    match room {
        Some(room) if room < WINDOW_SIZE.y => {
            let share = (room - SHORT_TOP_PX - BORDERS_PX) / ROWS as f32;
            ((share * 2.0).floor() / 2.0).clamp(MIN_PITCH_PX, ROW_PITCH_PX)
        }
        _ => ROW_PITCH_PX,
    }
}

/// The text size of a row of `pitch` points.
fn text_size(pitch: f32) -> f32 {
    (pitch - TEXT_LEADING_PX).min(TEXT_PX)
}

/// The window's top padding and height for rows of `pitch` points.
fn window_extent(pitch: f32) -> (f32, f32) {
    if pitch < ROW_PITCH_PX {
        let height = ROWS as f32 * pitch + SHORT_TOP_PX + BORDERS_PX;
        (SHORT_TOP_PX, height)
    } else {
        (ROW_TOP_PX, WINDOW_SIZE.y)
    }
}

fn row_node() -> Node {
    Node {
        display: Display::Grid,
        grid_template_columns: grid_tracks(RankingLayout::Summary),
        align_items: AlignItems::Start,
        height: pt(ROW_PITCH_PX),
        flex_shrink: 0.0,
        ..default()
    }
}

/// The node of one cell; a cell the row does not draw takes no column.
fn cell_node(place: Option<(i16, JustifySelf)>) -> Node {
    let Some((column, justify_self)) = place else {
        return Node {
            display: Display::None,
            ..default()
        };
    };
    Node {
        grid_row: GridPlacement::start(1),
        grid_column: GridPlacement::start(column),
        justify_self,
        ..default()
    }
}

/// The marker shares the fishing rank's column and stands behind it.
fn marker_node(shown: bool, pitch: f32) -> Node {
    let size = MARKER_SIZE_PX * (pitch / ROW_PITCH_PX);
    Node {
        display: if shown { Display::Flex } else { Display::None },
        grid_row: GridPlacement::start(1),
        grid_column: GridPlacement::start(FISH_RANK_COLUMN),
        justify_self: JustifySelf::Start,
        align_self: AlignSelf::Center,
        margin: UiRect::left(pt(-MARKER_LEAD_PX)),
        width: pt(size.x),
        height: pt(size.y),
        ..default()
    }
}

/// Spawns the hidden ranking list window. The host despawns `InGameEntity`
/// roots on leaving the game.
pub fn spawn_fish_ranking_window(mut commands: Commands) {
    let (mut node, fill, chrome) = chrome::menu_frame();
    node.width = pt(WINDOW_SIZE.x);
    node.height = pt(WINDOW_SIZE.y);
    node.padding = UiRect::top(pt(ROW_TOP_PX));
    node.row_gap = Val::ZERO;
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            FishRankingWindow,
            RowBudget::new(ROWS, ROW_PITCH_PX),
            HudPlace::at(HudRegion::LeftStack),
            node,
            fill,
            chrome,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            for slot in 0..ROWS {
                window
                    .spawn((FishRankingLine { slot }, row_node()))
                    .with_children(|line| {
                        line.spawn((
                            FishRankingMarker { slot },
                            marker_node(false, ROW_PITCH_PX),
                            BackgroundColor(Color::NONE),
                            Visibility::Hidden,
                        ));
                        for column in 0..CELLS {
                            line.spawn((
                                FishRankingCell { slot, column },
                                Text::new(String::new()),
                                style::text_font(TEXT_PX),
                                LineHeight::Px(ROW_PITCH_PX),
                                TextColor(theme::TEXT),
                                TextLayout::no_wrap(),
                                cell_node(None),
                                Visibility::Hidden,
                                ZIndex(1),
                            ));
                        }
                    });
            }
        });
}

/// Shows the window while the snapshot carries a ranking view and fills its
/// rows. A closed view or a hidden HUD hides the window.
pub fn update_fish_ranking_window(
    state: Res<SceneState>,
    hud_hidden: Option<Res<HudHidden>>,
    mut windows: Query<(&mut Node, Option<&RowBudget>), With<FishRankingWindow>>,
    mut lines: Query<&mut Node, (With<FishRankingLine>, Without<FishRankingWindow>)>,
    mut cells: Query<
        (
            &FishRankingCell,
            &mut Node,
            &mut Text,
            &mut TextFont,
            &mut LineHeight,
            &mut TextColor,
            &mut Visibility,
        ),
        (Without<FishRankingWindow>, Without<FishRankingLine>),
    >,
    mut markers: Query<
        (
            &FishRankingMarker,
            &mut Node,
            &mut BackgroundColor,
            &mut Visibility,
        ),
        (
            Without<FishRankingCell>,
            Without<FishRankingLine>,
            Without<FishRankingWindow>,
        ),
    >,
) {
    let view = state
        .snapshot
        .fish_ranking
        .as_ref()
        .filter(|_| !hud_hidden.is_some_and(|hidden| hidden.any()));
    let display = if view.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    let mut pitch = ROW_PITCH_PX;
    for (mut window, budget) in &mut windows {
        if window.display != display {
            window.display = display;
        }
        pitch = row_pitch(budget.and_then(RowBudget::room));
        let (top, height) = window_extent(pitch);
        if window.height != pt(height) {
            window.height = pt(height);
            window.padding = UiRect::top(pt(top));
        }
    }
    for mut line in &mut lines {
        if line.height != pt(pitch) {
            line.height = pt(pitch);
        }
    }
    let layout = view.and_then(|view| RankingLayout::of(view.title));
    if let Some(layout) = layout {
        let tracks = grid_tracks(layout);
        for mut line in &mut lines {
            if line.grid_template_columns != tracks {
                line.grid_template_columns = tracks.clone();
            }
        }
    }
    for (cell, mut node, mut text, mut font, mut line_height, mut colour, mut visibility) in
        &mut cells
    {
        let drawn = view.zip(layout).and_then(|(view, layout)| {
            let row = drawn_row(view, cell.slot)?;
            let line = layout.cells(row)[cell.column].take()?;
            Some((row, layout, line))
        });
        let Some((row, layout, line)) = drawn else {
            node.set_if_neq(cell_node(None));
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        node.set_if_neq(cell_node(layout.places().get(cell.column).copied()));
        let summary = layout == RankingLayout::Summary && cell.column == 1;
        let share = if summary { SUMMARY_TEXT_SHARE } else { 1.0 };
        let size = text_size(pitch) * share;
        let wanted = style::text_font(size);
        if font.font_size != wanted.font_size {
            *font = wanted;
        }
        if *line_height != LineHeight::Px(pitch) {
            *line_height = LineHeight::Px(pitch);
        }
        let wanted = if cell.column == 0 && row.rank > BRIGHT_RANKS {
            DIM_RANK
        } else {
            theme::TEXT
        };
        if colour.0 != wanted {
            colour.0 = wanted;
        }
        if text.0 != line {
            text.0 = line;
        }
        visibility.set_if_neq(Visibility::Inherited);
    }
    for (marker, mut node, mut fill, mut visibility) in &mut markers {
        let nation = view
            .filter(|_| layout == Some(RankingLayout::Summary))
            .and_then(|view| drawn_row(view, marker.slot))
            .and_then(|row| NATION_MARKERS.get(usize::from(row.allegiance)));
        node.set_if_neq(marker_node(nation.is_some(), pitch));
        match nation {
            Some(&nation) => {
                if fill.0 != nation {
                    fill.0 = nation;
                }
                visibility.set_if_neq(Visibility::Inherited);
            }
            None => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

fn drawn_row(view: &FishRankingView, slot: usize) -> Option<&FishRankingRow> {
    view.rows.iter().filter(|row| row.rank != 0).nth(slot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ui::UiGlobalTransform;

    fn row(rank: u32, fish_rank: u8, name: &str, score: u32) -> FishRankingRow {
        FishRankingRow {
            rank,
            fish_rank,
            name: name.into(),
            score,
            ..Default::default()
        }
    }

    fn cells(view: &FishRankingView, slot: usize) -> Vec<String> {
        let layout = RankingLayout::of(view.title).unwrap();
        drawn_row(view, slot)
            .map(|row| layout.cells(row).into_iter().flatten().collect())
            .unwrap_or_default()
    }

    /// The laid-out rectangle in target pixels.
    fn rect(world: &World, entity: Entity) -> Rect {
        let computed = world.get::<ComputedNode>(entity).expect("laid out");
        let transform = world.get::<UiGlobalTransform>(entity).expect("laid out");
        Rect::from_center_size(transform.translation, computed.size())
    }

    /// Every title's column set keeps its rows in order and its cells apart,
    /// in column order and inside the window at each UI Scale.
    #[test]
    fn the_rows_and_columns_hold_at_each_ui_scale() {
        for (scale, title) in [1.0, 1.5, 2.0]
            .into_iter()
            .flat_map(|scale| [1, 4, 5, 6].map(|title| (scale, title)))
        {
            let mut app = crate::hud::icon_cell::tests::layout_app();
            let mut state = SceneState::default();
            state.snapshot.fish_ranking = Some(FishRankingView {
                title,
                // Short values: a long name, date or two-digit rank can be
                // wider than its column.
                rows: [(1, "Angler"), (2, "Nibble"), (3, "Alpha")]
                    .map(|(rank, name)| FishRankingRow {
                        main_job: 1,
                        main_level: 75,
                        race: 1,
                        submit_time: 3_024_000,
                        ..row(rank, 1, name, 5)
                    })
                    .to_vec(),
            });
            app.insert_resource(state)
                .insert_resource(UiScale(scale))
                .add_systems(Startup, spawn_fish_ranking_window)
                .add_systems(Update, update_fish_ranking_window);
            for _ in 0..4 {
                app.update();
            }
            let world = app.world_mut();
            let window = world
                .query_filtered::<Entity, With<FishRankingWindow>>()
                .single(world)
                .unwrap();
            let mut drawn: Vec<(usize, usize, Entity)> = world
                .query::<(Entity, &FishRankingCell, &Node)>()
                .iter(world)
                .filter(|(_, _, node)| node.display != Display::None)
                .map(|(entity, cell, _)| (cell.slot, cell.column, entity))
                .collect();
            drawn.sort_by_key(|&(slot, column, _)| (slot, column));
            let layout = RankingLayout::of(title).unwrap();
            assert_eq!(drawn.len(), 3 * layout.places().len(), "title {title}");
            let panel = rect(world, window);
            let cells: Vec<(usize, Rect)> = drawn
                .iter()
                .map(|&(slot, _, entity)| (slot, rect(world, entity)))
                .collect();
            for (index, &(slot, cell)) in cells.iter().enumerate() {
                assert!(
                    cell.min.x >= panel.min.x
                        && cell.min.y >= panel.min.y
                        && cell.max.x <= panel.max.x
                        && cell.max.y <= panel.max.y,
                    "title {title} scale {scale}: {cell:?} outside {panel:?}"
                );
                let Some(&(next_slot, next)) = cells.get(index + 1) else {
                    continue;
                };
                if next_slot == slot {
                    assert!(
                        next.min.x >= cell.max.x - 0.5,
                        "title {title} scale {scale}: {cell:?} then {next:?}"
                    );
                } else {
                    assert!(
                        next.min.y >= cell.max.y - 0.5,
                        "title {title} scale {scale}: row {next_slot} under {slot}"
                    );
                }
            }
        }
    }

    #[test]
    fn title_4_draws_rank_title_name_and_score() {
        let view = FishRankingView {
            title: 4,
            rows: vec![
                row(1, 0, "Angler", 1200),
                row(0, 0, "Unranked", 5),
                row(2, 1, "Nibble", 0),
                row(11, 10, "WWWWWWWWWWWWWW", u32::MAX),
            ],
        };
        assert_eq!(cells(&view, 0), ["1", "Amateur", "Angler", "[1200]"]);
        assert_eq!(cells(&view, 1), ["2", "Recruit", "Nibble"]);
        assert_eq!(
            cells(&view, 2),
            ["11", "Expert", "WWWWWWWWWWWWW...", "[-1]"]
        );
        assert!(cells(&view, 3).is_empty());
    }

    #[test]
    fn the_other_titles_draw_their_own_column_sets() {
        let entry = FishRankingRow {
            main_job: 1,
            sub_job: 0,
            main_level: 3,
            race: 8,
            race_high: 1,
            allegiance: 2,
            submit_time: 1_000_000_000,
            ..row(4, 0, "Alpha", 6)
        };
        assert_eq!(
            RankingLayout::Summary.cells(&entry).map(Option::unwrap),
            ["4", "[WAR03/     ]Gal", "1", "Alpha", "[6]", "1689/10/2"]
        );
        let code = RankingLayout::Code.cells(&entry);
        assert_eq!(code[3].as_deref(), Some("[264-0-2]"));
        assert_eq!(code[2].as_deref(), Some("6"));
        let points = RankingLayout::Points.cells(&entry);
        assert_eq!(points[2].as_deref(), Some("6 P"));
        assert_eq!(earth_date(&chrono::Utc, entry.submit_time), "2033,Sep.8");
        assert_eq!(RankingLayout::of(0), None);
    }

    /// The window stays clear of the log and draws every row. Only UI Scale 2
    /// on the 720-line window is short of room, where the rows close up.
    #[test]
    fn the_window_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{
            app, assert_fixed, assert_rows_clear, cases, rects, settle,
        };
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            let mut state = SceneState::default();
            state.snapshot.fish_ranking = Some(FishRankingView {
                title: 1,
                rows: (1..=ROWS as u32)
                    .map(|rank| row(rank, 1, "Angler", 5))
                    .collect(),
            });
            laid.insert_resource(state)
                .add_systems(Startup, spawn_fish_ranking_window)
                .add_systems(Update, update_fish_ranking_window);
            settle(&mut laid);
            let case = format!("{window} x{scale}");
            assert_fixed::<FishRankingWindow>(&mut laid, window, scale, false, &case);
            let frame = rects::<With<FishRankingWindow>>(&mut laid)[0];
            let lines = rects::<With<FishRankingLine>>(&mut laid);
            let short = window.y == 720 && scale == 2.0;
            let pitch = if short { 10.5 } else { ROW_PITCH_PX };
            assert_eq!(lines.len(), ROWS, "{case}");
            assert_rows_clear(&mut laid, frame, &lines, pitch * scale, &case);
            if !short {
                assert!(
                    (frame.height() - WINDOW_SIZE.y * scale).abs() <= 1.0,
                    "{case}: {frame:?}"
                );
            }
        }
    }
}
