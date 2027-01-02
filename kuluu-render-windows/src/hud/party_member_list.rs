//! Presents the Party > Member List search result.
//!
//! The reference opens a list window at the upper left while the Party rows
//! stay drawn at the right with Member List lit. Each row holds a type mark,
//! the member details, a nation emblem and the name. Rows keep the server
//! order. The first row is lit when the window opens
//! (docs/party-member-list-wire.json `window_observation`).
//!
//! The menu stack carries `party_member_list` while the window is open. The
//! party command owner sets it once the request left the client, and Escape
//! clears it. The marks and emblems are drawn from nodes, not client bitmaps.

use bevy::prelude::*;
use kuluu_snapshot::{PartyMemberListRow, PartyMemberListState, PartyMemberListView};

use super::layout::{HudPlace, HudRegion};
use super::list_view;
use super::menu_list::{self, FRAME_PADDING, ROW_END, ROW_HEIGHT};
use super::player_search::{DETAIL_WIDTH, MARK_SIZE, ROW_TEXT_SIZE};
use super::style::{self, space, theme, Length};
use super::typography::CatalogueItalic;
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};
use kuluu_render_ui::list_cursor::ListViewport;
use kuluu_render_ui::row_budget::RowBudget;

/// Rows the window can hold: an alliance of three parties.
const MAX_ROWS: usize = 18;
/// Rows the window frame is tall for.
const FRAME_ROWS: f32 = 15.0;
/// The window is as wide as the key item window.
const WINDOW_WIDTH_PANELS: f32 = 3.25;
/// Name glyphs drawn before the ellipsis. The reference cut a ten-letter name
/// after nine letters; no longer name was observed.
const NAME_GLYPHS: usize = 9;
const ELLIPSIS: char = '\u{2026}';
/// Name colour of the observed rows, a pale yellow.
pub(super) const NAME_TINT: Color = Color::srgb_u8(255, 245, 158);

pub struct PartyMemberListWindowPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl PartyMemberListWindowPlugin {
    /// `schedule` spawns the window; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for PartyMemberListWindowPlugin {
    fn build(&self, app: &mut App) {
        list_view::add_scroll_grip(app);
        app.init_resource::<MemberListViewport>()
            .add_systems(self.spawn_schedule, spawn_window)
            .add_systems(Update, (drag_grip, update_window).chain());
    }
}

/// True while the Party level is on top with its Member List or Level Sync
/// window open. Both draw the same rows.
pub fn window_open(mode: &InputMode) -> bool {
    matches!(mode, InputMode::Menu(stack)
        if (stack.party_member_list.is_some()
            || stack.level_sync.as_ref().is_some_and(|s| s.shows_window()))
            && stack
                .current()
                .is_some_and(|level| matches!(level.kind, MenuKind::Party(_))))
}

/// The nation emblem of a shown row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Emblem {
    pub nation: u8,
    pub rank: u8,
}

/// What one row draws.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    /// The `?` mark of a member who hides their details.
    pub unknown_mark: bool,
    pub details: String,
    pub emblem: Option<Emblem>,
    pub name: String,
    /// The server's leader flag. The observed frames draw no mark for it.
    pub leader: bool,
    /// The mark before the name of a member with a search comment.
    pub comment: Option<Color>,
}

/// What the window draws for the search server's answer.
#[derive(Debug, Clone, PartialEq)]
pub enum WindowView {
    /// No answer yet: an empty window.
    Waiting,
    Rows(Vec<RowView>),
    /// The query failed: an empty window.
    Unavailable,
}

pub fn row_count(list: &PartyMemberListView) -> usize {
    if list.state == PartyMemberListState::Rows {
        list.rows.len().min(MAX_ROWS)
    } else {
        0
    }
}

pub fn project(list: &PartyMemberListView) -> WindowView {
    match list.state {
        PartyMemberListState::Idle | PartyMemberListState::Pending => WindowView::Waiting,
        PartyMemberListState::Unavailable => WindowView::Unavailable,
        PartyMemberListState::Rows => WindowView::Rows(
            list.rows
                .iter()
                .take(row_count(list))
                .map(project_row)
                .collect(),
        ),
    }
}

pub fn project_row(row: &PartyMemberListRow) -> RowView {
    let shown = !row.anonymous;
    let details = match (shown, row.jobs, row.levels) {
        (true, Some((main, sub)), Some((main_level, sub_level))) => format!(
            "[{}/{}]{}",
            super::player_search::job_field(main, main_level),
            super::player_search::job_field(sub, sub_level),
            race_tag(main, sub, row.race),
        ),
        // Hidden details leave the brackets empty.
        _ => "[   /   ]".to_string(),
    };
    let emblem = match (shown, row.nation, row.rank) {
        (true, Some(nation), Some(rank)) => Some(Emblem { nation, rank }),
        _ => None,
    };
    RowView {
        unknown_mark: !shown,
        details,
        emblem,
        name: clip_name(&row.name),
        leader: row.leader,
        comment: super::player_search::comment_color(row.comment),
    }
}

/// The race tag of a shown row. A Monstrosity main or support job omits it,
/// although the server sends the race.
pub(super) fn race_tag(main: u8, sub: u8, race: Option<u8>) -> &'static str {
    if [main, sub].contains(&kuluu_snapshot::MONSTROSITY_JOB) {
        ""
    } else {
        race_abbrev(race)
    }
}

/// Race tag after the details. Only Hume was observed; the others follow the
/// same three-letter pattern and stay unverified.
pub(super) fn race_abbrev(race: Option<u8>) -> &'static str {
    match race {
        Some(1 | 2) => "Hum",
        Some(3 | 4) => "Elv",
        Some(5 | 6) => "Tar",
        Some(7) => "Mit",
        Some(8) => "Gal",
        _ => "",
    }
}

fn clip_name(name: &str) -> String {
    if name.chars().count() <= NAME_GLYPHS {
        return name.to_string();
    }
    let mut out: String = name.chars().take(NAME_GLYPHS).collect();
    out.push(ELLIPSIS);
    out
}

pub(super) fn emblem_color(nation: u8) -> Color {
    match nation {
        // San d'Oria was observed red. The other two are unobserved.
        0 => Color::srgb_u8(199, 46, 56),
        1 => Color::srgb_u8(56, 87, 199),
        _ => Color::srgb_u8(56, 158, 87),
    }
}

#[derive(Component)]
struct Window;

#[derive(Component, Clone, Copy)]
struct RowSlot(usize);

#[derive(Component)]
struct ScrollTrack;

#[derive(Component)]
struct ScrollThumb;

#[derive(Component, Clone, Copy)]
enum Part {
    Details,
    Name,
    EmblemRank,
    UnknownMark,
}

/// The `Node` that holds a part's mark, so it can hide as a unit.
#[derive(Component, Clone, Copy)]
enum Mark {
    Unknown,
    Emblem,
    Comment,
}

fn spawn_window(mut commands: Commands) {
    let (mut node, fill, border) = super::chrome::menu_frame();
    node.display = Display::None;
    node.flex_direction = FlexDirection::Column;
    node.min_width = space::PANEL_WIDTH.times(WINDOW_WIDTH_PANELS).val();
    node.padding = UiRect::vertical(FRAME_PADDING.val());
    // The reference stacks the rows with no gap.
    node.row_gap = Val::ZERO;
    node.min_height = window_min_height(MAX_ROWS);
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            Window,
            super::item_screen::CoversCompassClock,
            RowBudget::new(MAX_ROWS, ROW_HEIGHT.pt()),
            HudPlace::at(HudRegion::LeftStack),
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|window| {
            for slot in 0..MAX_ROWS {
                window
                    .spawn((
                        RowSlot(slot),
                        Node {
                            display: Display::None,
                            align_items: AlignItems::Center,
                            column_gap: ROW_END.val(),
                            height: ROW_HEIGHT.val(),
                            padding: UiRect::horizontal(ROW_END.val()),
                            ..default()
                        },
                        BackgroundGradient::default(),
                    ))
                    .with_children(spawn_row);
            }
            window
                .spawn(list_view::scrollbar_dock())
                .with_children(|dock| {
                    list_view::spawn_scrollbar(dock, ScrollTrack, ScrollThumb);
                });
        });
}

/// The height of a window that draws up to `rows`.
fn window_min_height(rows: usize) -> Val {
    ROW_HEIGHT
        .times(FRAME_ROWS.min(rows as f32))
        .plus(FRAME_PADDING.times(2.0))
        .val()
}

fn spawn_row(row: &mut ChildSpawnerCommands) {
    // The unknown mark holds its column on every row so the details align.
    row.spawn(mark_node(Mark::Unknown, theme::SEARCH_HIDDEN_MARK))
        .with_children(|mark| {
            mark.spawn((
                Part::UnknownMark,
                Text::new("?"),
                style::text_font(Length::points(10.0)),
                TextColor(Color::WHITE),
            ));
        });
    row.spawn(Node {
        width: DETAIL_WIDTH.val(),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|cell| {
        cell.spawn((
            Part::Details,
            Text::new(""),
            TextLayout::no_wrap(),
            style::text_font(ROW_TEXT_SIZE),
            TextColor(theme::TEXT),
            style::text_outline(),
        ));
    });
    row.spawn(mark_node(Mark::Emblem, theme::DANGER))
        .with_children(|mark| {
            mark.spawn((
                Part::EmblemRank,
                CatalogueItalic,
                Text::new(""),
                style::text_font(Length::points(9.0)),
                TextColor(Color::WHITE),
            ));
        });
    row.spawn(super::player_search::comment_mark(Mark::Comment));
    row.spawn(menu_list::focus_cell(false).0)
        .with_children(|cell| {
            cell.spawn((
                Part::Name,
                CatalogueItalic,
                Text::new(""),
                TextLayout::no_wrap(),
                style::text_font(ROW_TEXT_SIZE),
                TextColor(NAME_TINT),
                style::text_outline(),
            ));
        });
}

fn mark_node(mark: Mark, fill: Color) -> impl Bundle {
    (
        mark,
        crate::hud::chrome::mark_badge(MARK_SIZE, fill),
        Visibility::Hidden,
    )
}

/// The rows the open window draws.
#[derive(Resource, Default)]
struct MemberListViewport(ListViewport);

/// Scrolls the window by the pointer. The window's cursor is not that of the Party level.
fn drag_grip(
    mut mode: ResMut<InputMode>,
    scene: Res<SceneState>,
    mut drag: ResMut<list_view::ScrollGripDrag>,
    mut viewport: ResMut<MemberListViewport>,
    thumbs: Query<Entity, With<ScrollThumb>>,
    budgets: Query<&RowBudget, With<Window>>,
) {
    let Ok(thumb) = thumbs.single() else {
        return;
    };
    if !window_open(&mode) {
        return;
    }
    let InputMode::Menu(stack) = mode.bypass_change_detection() else {
        return;
    };
    if stack.member_options.is_some() {
        return;
    }
    let cursor = match stack.level_sync.as_mut() {
        Some(sync) => Some(&mut sync.cursor),
        None => stack.party_member_list.as_mut(),
    };
    let Some(cursor) = cursor else {
        return;
    };
    let total = row_count(&scene.snapshot.party_member_list);
    let visible = budgets.single().map_or(MAX_ROWS, RowBudget::visible);
    let next = drag.page_for_own_cursor(thumb, viewport.0.start, *cursor, total, visible);
    if let Some((start, row)) = next {
        viewport.0.start = start;
        *cursor = row;
        mode.set_changed();
    }
}

type WindowNode = (
    With<Window>,
    Without<RowSlot>,
    Without<ScrollTrack>,
    Without<ScrollThumb>,
);
type SlotNodes = (Without<Window>, Without<ScrollTrack>, Without<ScrollThumb>);
type MarkParts = (
    &'static Mark,
    &'static mut Visibility,
    &'static mut BackgroundColor,
);
type MarkNodes = (Without<Window>, Without<RowSlot>);
type TrackNode = (With<ScrollTrack>, Without<ScrollThumb>);

fn update_window(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    mut window_q: Query<&mut Node, WindowNode>,
    mut slots: Query<(&RowSlot, &mut Node, &mut BackgroundGradient, &Children), SlotNodes>,
    mut tracks: Query<&mut Node, TrackNode>,
    mut thumbs: Query<&mut Node, With<ScrollThumb>>,
    mut marks: Query<MarkParts, MarkNodes>,
    mut texts: Query<(&Part, &mut Text)>,
    mut colors: Query<&mut TextColor, With<Part>>,
    children_q: Query<&Children>,
    budgets: Query<&RowBudget, With<Window>>,
    mut viewport: ResMut<MemberListViewport>,
) {
    let viewport = &mut viewport.0;
    let Ok(mut window) = window_q.single_mut() else {
        return;
    };
    let presented = mode.menu_presentation();
    let open = window_open(presented);
    let want = if open { Display::Flex } else { Display::None };
    if window.display != want {
        window.display = want;
    }
    if !open {
        *viewport = ListViewport::default();
        return;
    }
    let visible = budgets.single().map_or(MAX_ROWS, RowBudget::visible);
    let min_height = window_min_height(visible);
    if window.min_height != min_height {
        window.min_height = min_height;
    }
    let rows = match project(&scene.snapshot.party_member_list) {
        WindowView::Rows(rows) => rows,
        WindowView::Waiting | WindowView::Unavailable => Vec::new(),
    };
    let InputMode::Menu(stack) = presented else {
        return;
    };
    let names = super::player_search::PartyNames::of(&scene.snapshot);
    let lit = stack.member_options.is_none() && matches!(&*mode, InputMode::Menu(_));
    let syncing = stack.level_sync.as_ref();
    let cursor = syncing
        .map(|s| s.cursor)
        .or(stack.party_member_list)
        .unwrap_or_default()
        .min(rows.len().saturating_sub(1));
    viewport.follow_rows(cursor, rows.len(), visible);
    // The bar shows only while the budget hides rows.
    if let (Ok(mut track), Ok(mut thumb)) = (tracks.single_mut(), thumbs.single_mut()) {
        list_view::apply_scrollbar_page(
            &mut track,
            &mut thumb,
            viewport.start,
            rows.len().min(MAX_ROWS),
            visible,
        );
    }
    let drawn = viewport.start..viewport.start + visible;
    for (slot, mut node, mut fill, row_children) in &mut slots {
        let row = rows.get(slot.0);
        let display = if row.is_some() && drawn.contains(&slot.0) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let Some(row) = row else {
            continue;
        };
        let want = menu_list::focus_cell(lit && slot.0 == cursor).1;
        if *fill != want {
            *fill = want;
        }
        for &child in row_children {
            if let Ok((mark, mut visibility, mut color)) = marks.get_mut(child) {
                let (shown, tint) = match (mark, row.emblem) {
                    (Mark::Unknown, _) => (row.unknown_mark, None),
                    (Mark::Emblem, Some(e)) => (true, Some(emblem_color(e.nation))),
                    (Mark::Emblem, None) => (false, None),
                    (Mark::Comment, _) => (row.comment.is_some(), row.comment),
                };
                let want = if shown {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                if *visibility != want {
                    *visibility = want;
                }
                if let Some(tint) = tint {
                    color.0 = tint;
                }
            }
            for descendant in std::iter::once(child).chain(children_q.iter_descendants(child)) {
                let Ok((part, mut text)) = texts.get_mut(descendant) else {
                    continue;
                };
                let want = match part {
                    Part::Details => row.details.clone(),
                    // The Level Sync window drew a ten-letter name whole.
                    Part::Name => syncing
                        .and_then(|_| scene.snapshot.party_member_list.rows.get(slot.0))
                        .map_or_else(|| row.name.clone(), |full| full.name.clone()),
                    Part::EmblemRank => row.emblem.map(|e| e.rank.to_string()).unwrap_or_default(),
                    Part::UnknownMark => "?".to_string(),
                };
                if text.0 != want {
                    text.0 = want;
                }
                // Level Sync dims a member who hides their details: Enter does
                // nothing on that row.
                if let Ok(mut color) = colors.get_mut(descendant) {
                    let dim = syncing.is_some() && row.unknown_mark;
                    let want = match part {
                        Part::Name if !dim => scene
                            .snapshot
                            .party_member_list
                            .rows
                            .get(slot.0)
                            .filter(|_| syncing.is_none())
                            .map_or(NAME_TINT, |full| names.relation(&full.name).color()),
                        Part::Name | Part::Details if dim => theme::MUTED,
                        Part::Details => theme::TEXT,
                        _ => color.0,
                    };
                    if color.0 != want {
                        color.0 = want;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn the_row_marks_are_shared_badges() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(spawn_row);
        });
        app.update();
        let (badge, fill, edge) =
            crate::hud::chrome::mark_badge(MARK_SIZE, theme::SEARCH_HIDDEN_MARK);
        let world = app.world_mut();
        let mut marks = world.query::<(&Mark, &Node, &BackgroundColor, &BorderColor)>();
        let unknown = marks
            .iter(world)
            .find(|(mark, ..)| matches!(mark, Mark::Unknown))
            .unwrap();
        assert_eq!((unknown.1, unknown.2, unknown.3), (&badge, &fill, &edge));
    }

    /// The reference draws the name and the party number italic, and the details upright.
    #[test]
    fn a_row_name_and_party_number_are_italic() {
        use crate::hud::typography::CatalogueItalic;
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(spawn_row);
        });
        app.update();
        let world = app.world_mut();
        for (part, italic) in world.query::<(&Part, Has<CatalogueItalic>)>().iter(world) {
            let want = matches!(part, Part::Name | Part::EmblemRank);
            assert_eq!(italic, want);
        }
    }

    /// The reference starts a row's name 133 px right of its opening bracket and draws the
    /// sixteen characters of a shown row's details 107 px wide.
    #[test]
    fn the_row_text_and_name_column_follow_the_reference() {
        use crate::hud::style::{points_of, text_size};
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.run_system_once(spawn_window).unwrap();
        world.flush();
        let row = world
            .query::<(Entity, &RowSlot)>()
            .iter(&world)
            .find_map(|(entity, slot)| (slot.0 == 0).then_some(entity))
            .unwrap();
        let children: Vec<Entity> = world.get::<Children>(row).unwrap().to_vec();
        let part_of = |cell: Entity| {
            world
                .get::<Children>(cell)
                .and_then(|texts| texts.iter().find_map(|t| world.get::<Part>(t)))
        };
        let at = |want: fn(&Part) -> bool| {
            children
                .iter()
                .position(|cell| part_of(*cell).is_some_and(want))
                .unwrap()
        };
        let details = at(|part| matches!(part, Part::Details));
        let name = at(|part| matches!(part, Part::Name));

        let px = |val: Val| points_of(val).unwrap_or(0.0);
        let gap = px(world.get::<Node>(row).unwrap().column_gap);
        let columns: f32 = children[details..name]
            .iter()
            .map(|cell| {
                let node = world.get::<Node>(*cell).unwrap();
                px(node.width) + px(node.margin.left) + px(node.margin.right) + gap
            })
            .sum();
        let offset = columns + px(world.get::<Node>(children[name]).unwrap().padding.left);
        let ratio = offset / 133.0;
        assert!((0.9..=1.1).contains(&ratio), "name column: {ratio}");

        for cell in [children[details], children[name]] {
            let text = world.get::<Children>(cell).unwrap()[0];
            assert_eq!(
                world.get::<TextFont>(text).unwrap().font_size,
                bevy::text::FontSize::from(text_size::TITLE)
            );
        }
    }

    fn anonymous(name: &str) -> PartyMemberListRow {
        PartyMemberListRow {
            name: name.into(),
            anonymous: true,
            ..Default::default()
        }
    }

    fn shown_leader() -> PartyMemberListRow {
        PartyMemberListRow {
            name: "Surveyfour".into(),
            leader: true,
            jobs: Some((19, 4)),
            levels: Some((99, 49)),
            race: Some(1),
            nation: Some(0),
            rank: Some(1),
            ..Default::default()
        }
    }

    #[test]
    fn an_anonymous_row_has_the_unknown_mark_and_empty_brackets() {
        let row = project_row(&anonymous("Surveyfoun"));
        assert!(row.unknown_mark);
        assert_eq!(row.details, "[   /   ]");
        assert_eq!(row.emblem, None);
        assert_eq!(row.name, "Surveyfou\u{2026}");
        assert!(!row.leader);
    }

    /// A member without a support job draws blank columns, and a level below
    /// ten is zero padded.
    #[test]
    fn job_columns_are_padded_and_a_missing_support_job_is_blank() {
        let row = project_row(&PartyMemberListRow {
            jobs: Some((3, 0)),
            levels: Some((5, 0)),
            race: Some(1),
            ..Default::default()
        });
        assert_eq!(row.details, "[WHM05/     ]Hum");
    }

    /// A Monstrosity job slot is blank and the row has no race tag.
    #[test]
    fn a_monstrosity_job_is_blank_and_omits_the_race() {
        let details = |jobs, levels| {
            project_row(&PartyMemberListRow {
                jobs: Some(jobs),
                levels: Some(levels),
                race: Some(5),
                ..Default::default()
            })
            .details
        };
        assert_eq!(details((23, 23), (99, 99)), "[     /     ]");
        assert_eq!(details((13, 23), (99, 1)), "[NIN99/     ]");
    }

    #[test]
    fn a_shown_row_has_details_emblem_and_name() {
        let row = project_row(&shown_leader());
        assert!(!row.unknown_mark);
        assert_eq!(row.details, "[DNC99/BLM49]Hum");
        assert_eq!(row.emblem, Some(Emblem { nation: 0, rank: 1 }));
        assert!(row.leader);
    }

    #[test]
    fn short_names_are_kept_and_rows_keep_server_order() {
        let list = PartyMemberListView {
            state: PartyMemberListState::Rows,
            rows: vec![anonymous("Ab"), shown_leader()],
        };
        let WindowView::Rows(rows) = project(&list) else {
            panic!("rows expected");
        };
        assert_eq!(rows[0].name, "Ab");
        assert_eq!(rows[1].details, "[DNC99/BLM49]Hum");
    }

    #[test]
    fn states_without_rows_draw_an_empty_window() {
        for state in [
            PartyMemberListState::Idle,
            PartyMemberListState::Pending,
            PartyMemberListState::Unavailable,
        ] {
            let list = PartyMemberListView {
                state,
                rows: vec![shown_leader()],
            };
            assert!(!matches!(project(&list), WindowView::Rows(_)));
        }
        assert_eq!(
            project(&PartyMemberListView {
                state: PartyMemberListState::Unavailable,
                rows: vec![],
            }),
            WindowView::Unavailable
        );
    }

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<Window, _>(spawn_window);
    }

    #[test]
    fn the_window_draws_rows_while_the_party_level_has_it_open() {
        let mut app = App::new();
        app.init_resource::<MemberListViewport>()
            .add_systems(Startup, spawn_window)
            .add_systems(Update, update_window);
        let mut scene = SceneState::default();
        scene.snapshot.party_member_list = PartyMemberListView {
            state: PartyMemberListState::Rows,
            rows: vec![anonymous("Surveyfoun"), shown_leader()],
        };
        app.insert_resource(scene);
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Party(crate::hud::party_menu::PartyRole::Member));
        stack.party_member_list = Some(0);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        app.update();

        let world = app.world_mut();
        let mut shown = world
            .query::<(&RowSlot, &Node)>()
            .iter(world)
            .filter(|(_, node)| node.display == Display::Flex)
            .map(|(slot, _)| slot.0)
            .collect::<Vec<_>>();
        shown.sort();
        assert_eq!(shown, [0, 1]);
        let names: Vec<String> = world
            .query::<(&Part, &Text)>()
            .iter(world)
            .filter(|(part, _)| matches!(part, Part::Name))
            .map(|(_, text)| text.0.clone())
            .filter(|name| !name.is_empty())
            .collect();
        assert_eq!(names.len(), 2);
        assert!(names.contains(&"Surveyfou\u{2026}".to_string()));

        if let InputMode::Menu(stack) = &mut *world.resource_mut::<InputMode>() {
            stack.party_member_list = Some(1);
        }
        app.update();
        let world = app.world_mut();
        let focused = menu_list::focus_cell(true).1;
        let active: Vec<_> = world
            .query::<(&RowSlot, &BackgroundGradient)>()
            .iter(world)
            .filter_map(|(slot, fill)| (*fill == focused).then_some(slot.0))
            .collect();
        assert_eq!(active, [1]);

        // Closing the window hides it.
        if let InputMode::Menu(stack) = &mut *world.resource_mut::<InputMode>() {
            stack.party_member_list = None;
        }
        app.update();
        let world = app.world_mut();
        let window = world.query::<(&Window, &Node)>().single(world).unwrap();
        assert_eq!(window.1.display, Display::None);
    }

    /// The list draws whole rows clear of the log and keeps the cursor's row
    /// drawn; at scale 1 it draws every member.
    #[test]
    fn the_list_stays_clear_of_the_log_at_each_size_and_scale() {
        use crate::hud::row_budget_probe::{app, assert_rows_clear, cases, rects, settle};
        for (window, scale) in cases() {
            let mut laid = app(window, scale);
            laid.init_resource::<MemberListViewport>()
                .add_systems(Startup, spawn_window)
                .add_systems(Update, update_window)
                .insert_resource(SceneState {
                    snapshot: kuluu_snapshot::SceneSnapshot {
                        party_member_list: PartyMemberListView {
                            state: PartyMemberListState::Rows,
                            rows: vec![shown_leader(); MAX_ROWS],
                        },
                        ..Default::default()
                    },
                    ..Default::default()
                });
            for cursor in [0, MAX_ROWS - 1, 0] {
                let mut stack = MenuStack::root();
                stack.push(MenuKind::Party(Default::default()));
                stack.party_member_list = Some(cursor);
                laid.insert_resource(InputMode::Menu(stack));
                settle(&mut laid);
                let case = format!("{window} x{scale} cursor {cursor}");
                let frame = rects::<With<Window>>(&mut laid)[0];
                let rows = rects::<With<RowSlot>>(&mut laid);
                assert_rows_clear(&mut laid, frame, &rows, ROW_HEIGHT.pt() * scale, &case);
                let visible = laid
                    .world_mut()
                    .query::<&RowBudget>()
                    .single(laid.world())
                    .unwrap()
                    .visible();
                assert_eq!(rows.len(), visible, "{case}");
                let drawn: Vec<usize> = laid
                    .world_mut()
                    .query::<(&RowSlot, &Node)>()
                    .iter(laid.world())
                    .filter(|(_, node)| node.display != Display::None)
                    .map(|(slot, _)| slot.0)
                    .collect();
                assert!(drawn.contains(&cursor), "{case}: {drawn:?}");
                if scale == 1.0 {
                    assert_eq!(visible, MAX_ROWS, "{case}");
                }
                let bar = laid
                    .world_mut()
                    .query_filtered::<&Node, With<ScrollTrack>>()
                    .single(laid.world())
                    .unwrap()
                    .display;
                assert_eq!(bar != Display::None, visible < MAX_ROWS, "{case}");
            }
        }
    }
}
