//! The search comment of another player. Opening the Options box on a row
//! whose player has a comment asks the search server for it, and the answer
//! prints in the chat log: a header with the name and the jobs, then the lines.
//! Every opening asks and prints again. The player's own row asks nothing.
//! While the search server link is busy an opening sends nothing and sounds
//! the refusal cue; the pending answer prints with the box open or closed.
//!
//! Reference behaviour: docs/charts/communication-search-comment.md,
//! docs/search-result-options-observations-20261223.json (`comment`), and for
//! the cut of a long line,
//! docs/owed-checks-focustarget-bank2-seacom-delivery-paired-observations-implement-0e8f-w93-20261225.json.

use super::search_link::SearchLink;
use super::*;

use std::borrow::Cow;

use kuluu_render::audio::{SfxEvent, SystemSfxTable};
use kuluu_render::catalogue_art::CatalogueOrdinaryGlyph;
use kuluu_render::chat_mask::ChatWordMask;
use kuluu_render::hud::row_options::{open_box, OptionsAbout};
use kuluu_render::hud::search_criteria::SearchCriteriaText;
use kuluu_snapshot::SceneSnapshot;

use crate::view_native::command_feedback::{CommandFeedbackEmitted, CommandFeedbackSet};
use crate::view_native::command_surface::CommandFeedback;

/// The log mode of every line of a comment.
const COMMENT_LOG_MODE: u8 = 204;
/// The comment lines stand two cells in from the header.
const LINE_INDENT: &str = "  ";
const HIDDEN_JOBS: &str = "？　？　？";
/// The header of an answer that names another character than the one asked.
const UNMATCHED_HEADER: &str = "??????:";
/// The main job whose header is the name alone (Monipulator).
const NAME_ONLY_JOB: u8 = 0x17;
/// The widest a comment line prints, cut mark included and indent excluded, in
/// the reference's logical pixels. The recorded cuts allow only 349 to 350.
const LINE_WIDTH_LIMIT: f32 = 350.0;
/// Ends a line that was cut to [`LINE_WIDTH_LIMIT`].
const CUT_MARK: &str = "...";
/// The width of a character outside printable ASCII: one full glyph cell. No
/// recorded comment holds one.
const WIDE_ADVANCE: f32 = 16.0;

pub struct PlayerCommentPlugin;

impl Plugin for PlayerCommentPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.init_resource::<CommentRequests>()
            .init_resource::<SearchCriteriaText>()
            .init_resource::<SearchLink>()
            .add_message::<SfxEvent>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (request_comment, print_comment)
                    .chain()
                    .after(super::player_search::player_search_input_system)
                    .after(super::text_input_system)
                    .before(CommandFeedbackSet)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), forget_requests);
    }
}

/// The request in flight. Each takes a new revision, so a late answer to an
/// earlier one is not printed.
#[derive(Resource, Debug, Default)]
struct CommentRequests {
    last_revision: u64,
    pending: Option<PendingComment>,
    /// The player whose Options box is open.
    open: Option<u32>,
}

#[derive(Debug)]
struct PendingComment {
    revision: u64,
    player: ListedPlayer,
    /// The zone and its generation at the send.
    zone: (Option<u16>, u64),
}

/// What the comment's header needs from the list row.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ListedPlayer {
    id: u32,
    name: String,
    /// Main and sub job, each with its level; `None` when hidden.
    jobs: Option<[(u8, u8); 2]>,
}

/// The row whose Options box is open.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenRow {
    id: u32,
    /// Present when the player has a comment to ask for.
    comment: Option<ListedPlayer>,
}

fn listed(
    id: Option<u32>,
    comment: Option<u32>,
    name: &str,
    jobs: Option<(u8, u8)>,
    levels: Option<(u8, u8)>,
) -> Option<OpenRow> {
    let id = id?;
    Some(OpenRow {
        id,
        comment: comment.map(|_| ListedPlayer {
            id,
            name: name.to_owned(),
            jobs: jobs
                .zip(levels)
                .map(|(jobs, levels)| [(jobs.0, levels.0), (jobs.1, levels.1)]),
        }),
    })
}

/// The other player's row of the open Options box.
fn open_row(mode: &InputMode, snapshot: &SceneSnapshot) -> Option<OpenRow> {
    let (options, _) = open_box(mode)?;
    if options.about == OptionsAbout::Own {
        return None;
    }
    let InputMode::Menu(stack) = mode else {
        return None;
    };
    if stack.member_options.is_some() {
        let row = snapshot
            .party_member_list
            .rows
            .get(stack.party_member_list?)?;
        listed(row.id, row.comment, &row.name, row.jobs, row.levels)
    } else {
        let index = stack.search_results?.cursor.checked_sub(1)?;
        let row = snapshot.player_search.rows.get(index)?;
        listed(row.id, row.comment, &row.name, row.jobs, row.levels)
    }
}

fn zone_of(snapshot: &SceneSnapshot) -> (Option<u16>, u64) {
    (snapshot.zone_id, snapshot.zone_generation)
}

fn request_comment(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    commands: Option<Res<CommandTx>>,
    mut requests: ResMut<CommentRequests>,
    mut link: ResMut<SearchLink>,
    sounds: Option<Res<SystemSfxTable>>,
    mut sfx: MessageWriter<SfxEvent>,
) {
    let row = open_row(&mode, &scene.snapshot);
    let open = row.as_ref().map(|row| row.id);
    if requests.open == open {
        return;
    }
    requests.open = open;
    let Some(row) = row else {
        return;
    };
    // The busy test comes before the comment test, so a row without a comment
    // sounds the cue too.
    if link.busy() {
        if let Some(se_id) = sounds.as_deref().and_then(|table| table.ui_menu_error) {
            sfx.write(SfxEvent::new(se_id));
        }
        return;
    }
    let Some(player) = row.comment else {
        return;
    };
    // The last answer's revision keeps a restarted owner from reusing it.
    let revision = requests
        .last_revision
        .max(scene.snapshot.player_comment.revision)
        + 1;
    let command = AgentCommand::PlayerComment {
        revision,
        id: player.id,
    };
    if commands.is_some_and(|tx| tx.0.try_send(command).is_ok()) {
        requests.last_revision = revision;
        requests.pending = Some(PendingComment {
            revision,
            player,
            zone: zone_of(&scene.snapshot),
        });
        link.comment = true;
    } else {
        tracing::warn!("search comment: the session took no command");
    }
}

/// Prints the answer when it arrives. A failed request answers with no text,
/// which prints nothing and ends the busy state like an empty comment.
fn print_comment(
    scene: Res<SceneState>,
    text: Res<SearchCriteriaText>,
    mask: Option<Res<ChatWordMask>>,
    mut requests: ResMut<CommentRequests>,
    mut link: ResMut<SearchLink>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    let zone = zone_of(&scene.snapshot);
    if requests
        .pending
        .take_if(|pending| pending.zone != zone)
        .is_some()
    {
        link.comment = false;
    }
    let answer = &scene.snapshot.player_comment;
    let Some(PendingComment { player, .. }) = requests
        .pending
        .take_if(|pending| pending.revision == answer.revision)
    else {
        return;
    };
    link.comment = false;
    if answer.lines.iter().all(String::is_empty) {
        return;
    }
    let mask = mask.as_deref().and_then(|mask| mask.0.as_deref());
    let body = answer
        .lines
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let line = mask
                .and_then(|mask| mask.mask(line))
                .unwrap_or_else(|| line.clone());
            format!("{LINE_INDENT}{}", cut_line(&line))
        });
    let head = if answer.id == player.id {
        header(&player, &text)
    } else {
        UNMATCHED_HEADER.to_owned()
    };
    let lines = std::iter::once(head).chain(body).collect();
    feedback.write(CommandFeedbackEmitted(CommandFeedback::ModeLines {
        log_mode: COMMENT_LOG_MODE,
        lines,
    }));
}

/// The reference advance of `ch`. The cut is measured with these whatever face
/// draws the log, so the same characters show as in the reference.
fn advance(ch: char) -> f32 {
    CatalogueOrdinaryGlyph::from_char(ch).map_or(WIDE_ADVANCE, CatalogueOrdinaryGlyph::advance)
}

fn line_width(text: &str) -> f32 {
    text.chars().map(advance).sum()
}

/// `line` whole when it fits, else its longest start that fits with the mark.
fn cut_line(line: &str) -> Cow<'_, str> {
    if line_width(line) <= LINE_WIDTH_LIMIT {
        return Cow::Borrowed(line);
    }
    let mut width = line_width(CUT_MARK);
    let kept: String = line
        .chars()
        .take_while(|&ch| {
            width += advance(ch);
            width <= LINE_WIDTH_LIMIT
        })
        .collect();
    Cow::Owned(format!("{kept}{CUT_MARK}"))
}

fn header(player: &ListedPlayer, text: &SearchCriteriaText) -> String {
    let field = |(job, level): (u8, u8)| {
        let name = text.job_name(usize::from(job) - 1);
        format!("Lv{level:2}  {name}")
    };
    let jobs = match player.jobs {
        Some([main, _]) if main.0 == 0 => HIDDEN_JOBS.to_owned(),
        Some([(NAME_ONLY_JOB, _), _]) => return format!("{} :", player.name),
        Some([main, (0, _)]) => field(main),
        Some([main, sub]) => format!("{} / {}", field(main), field(sub)),
        None => HIDDEN_JOBS.to_owned(),
    };
    format!("{} ({jobs}):", player.name)
}

fn forget_requests(mut requests: ResMut<CommentRequests>, mut link: ResMut<SearchLink>) {
    requests.pending = None;
    requests.open = None;
    link.comment = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_native::text_input::player_search::{
        submit_player_search, PlayerSearchQueries, PlayerSearchSubmit, SearchFilter, SearchList,
        SearchOrigin,
    };
    use kuluu_render::hud::row_options::{RowOption, RowOptions};
    use kuluu_snapshot::{PlayerSearchRow, PlayerSearchState, PlayerSearchView};

    fn player(jobs: Option<[(u8, u8); 2]>) -> ListedPlayer {
        ListedPlayer {
            id: 18,
            name: "Surveyfivn".into(),
            jobs,
        }
    }

    #[test]
    fn the_header_names_the_jobs_as_the_reference_prints_them() {
        let text = SearchCriteriaText::default();
        let shown = |jobs| header(&player(jobs), &text);
        assert_eq!(
            shown(Some([(3, 99), (0, 0)])),
            "Surveyfivn (Lv99  White Mage):"
        );
        assert_eq!(
            shown(Some([(3, 99), (4, 5)])),
            "Surveyfivn (Lv99  White Mage / Lv 5  Black Mage):"
        );
        assert_eq!(shown(None), "Surveyfivn (？　？　？):");
        assert_eq!(shown(Some([(0x17, 99), (3, 49)])), "Surveyfivn :");
    }

    #[test]
    fn a_long_comment_line_is_cut_where_the_reference_cuts_it() {
        let whole = "i".repeat(40);
        assert_eq!(cut_line(&whole), whole);
        assert_eq!(cut_line("short line"), "short line");
        assert_eq!(cut_line(&"W".repeat(40)), format!("{}...", "W".repeat(23)));
        for (line, shown) in [
            (
                "AAAAAAAAA1 AAAAAAAAA2 AAAAAAAAA3 AAAAAAA",
                "AAAAAAAAA1 AAAAAAAAA2 AAAAAAAAA...",
            ),
            (
                "BBBBBBBBB1 BBBBBBBBB2 BBBBBBBBB3 BBBBBBB",
                "BBBBBBBBB1 BBBBBBBBB2 BBBBBBBBB...",
            ),
            (
                "CCCCCCCCC1 CCCCCCCCC2 CCCCCCCCC3 LINE333",
                "CCCCCCCCC1 CCCCCCCCC2 CCCCCCCCC3 LI...",
            ),
        ] {
            assert_eq!(cut_line(line), shown);
        }
    }

    fn mode(about: OptionsAbout) -> InputMode {
        let mut stack = MenuStack::direct(MenuKind::Search);
        stack.search_results = Some(kuluu_render::hud::player_search::SearchResultsFocus {
            cursor: 1,
            row_option: Some(RowOption::Rows(RowOptions { about, cursor: 0 })),
            ..Default::default()
        });
        InputMode::Menu(stack)
    }

    #[test]
    fn only_another_player_with_a_comment_is_asked_for() {
        let mut snapshot = SceneSnapshot {
            player_search: PlayerSearchView {
                state: PlayerSearchState::Rows,
                rows: vec![PlayerSearchRow {
                    name: "Surveyfivn".into(),
                    id: Some(18),
                    comment: Some(0x11),
                    jobs: Some((3, 0)),
                    levels: Some((99, 0)),
                    ..Default::default()
                }],
                ..Default::default()
            },
            ..Default::default()
        };
        let asked = |snapshot: &SceneSnapshot, about| {
            open_row(&mode(about), snapshot).and_then(|row| row.comment)
        };
        assert_eq!(
            asked(&snapshot, OptionsAbout::Other),
            Some(player(Some([(3, 99), (0, 0)])))
        );
        assert_eq!(asked(&snapshot, OptionsAbout::Own), None);
        snapshot.player_search.rows[0].comment = None;
        assert_eq!(asked(&snapshot, OptionsAbout::Other), None);
    }

    fn two_rows() -> SceneSnapshot {
        let row = |name: &str, id| PlayerSearchRow {
            name: name.into(),
            id: Some(id),
            comment: Some(0x11),
            jobs: Some((3, 0)),
            levels: Some((99, 0)),
            ..Default::default()
        };
        SceneSnapshot {
            zone_id: Some(100),
            player_search: PlayerSearchView {
                state: PlayerSearchState::Rows,
                rows: vec![row("Surveyfivn", 18), row("Surveyfivr", 19)],
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn comment_app() -> (App, tokio::sync::mpsc::Receiver<AgentCommand>) {
        let (tx, rx) = tokio::sync::mpsc::channel(8);
        let mut app = App::new();
        app.add_message::<CommandFeedbackEmitted>()
            .add_message::<SfxEvent>()
            .add_message::<PlayerSearchSubmit>()
            .init_resource::<CommentRequests>()
            .init_resource::<SearchCriteriaText>()
            .init_resource::<SearchLink>()
            .init_resource::<PlayerSearchQueries>()
            .insert_resource(SystemSfxTable::reference_baseline())
            .insert_resource(CommandTx(tx))
            .insert_resource(SceneState {
                snapshot: two_rows(),
                ..Default::default()
            })
            .insert_resource(InputMode::World)
            .add_systems(
                Update,
                (submit_player_search, request_comment, print_comment).chain(),
            );
        (app, rx)
    }

    fn open(app: &mut App, row: usize) {
        let mut mode = mode(OptionsAbout::Other);
        if let InputMode::Menu(stack) = &mut mode {
            if let Some(focus) = stack.search_results.as_mut() {
                focus.cursor = row;
            }
        }
        app.insert_resource(mode);
        app.update();
    }

    fn close(app: &mut App) {
        app.insert_resource(InputMode::World);
        app.update();
    }

    fn answer(app: &mut App, revision: u64, id: u32, line: &str) {
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .player_comment = kuluu_snapshot::PlayerCommentView {
            revision,
            id,
            lines: [line.to_owned(), String::new(), String::new()],
        };
        app.update();
    }

    fn printed(app: &mut App) -> Vec<String> {
        app.world_mut()
            .resource_mut::<Messages<CommandFeedbackEmitted>>()
            .drain()
            .flat_map(|emitted| match emitted.0 {
                CommandFeedback::ModeLines { lines, .. } => lines,
                _ => Vec::new(),
            })
            .collect()
    }

    fn cues(app: &mut App) -> usize {
        app.world_mut()
            .resource_mut::<Messages<SfxEvent>>()
            .drain()
            .count()
    }

    #[test]
    fn a_pending_comment_holds_the_search_link_until_its_answer() {
        let (mut app, mut rx) = comment_app();
        open(&mut app, 1);
        assert!(matches!(
            rx.try_recv(),
            Ok(AgentCommand::PlayerComment { id: 18, .. })
        ));
        close(&mut app);
        open(&mut app, 2);
        assert!(rx.try_recv().is_err(), "a second opening sends nothing");
        assert_eq!(cues(&mut app), 1);
        app.world_mut().write_message(PlayerSearchSubmit {
            scope: kuluu_snapshot::PlayerSearchScope::World,
            origin: SearchOrigin::Command,
            filter: SearchFilter::default(),
            zone: None,
            name: None,
            list: SearchList::Query,
        });
        app.update();
        assert!(rx.try_recv().is_err(), "a new search is dropped");
        assert_eq!(cues(&mut app), 0, "a typed search is dropped quietly");
        close(&mut app);
        answer(&mut app, 1, 18, "hello");
        assert_eq!(
            printed(&mut app),
            ["Surveyfivn (Lv99  White Mage):", "  hello"]
        );
        assert!(!app.world().resource::<SearchLink>().busy());
    }

    #[test]
    fn a_failed_request_ends_the_busy_state_and_prints_nothing() {
        let (mut app, _rx) = comment_app();
        open(&mut app, 1);
        answer(&mut app, 1, 0, "");
        assert!(printed(&mut app).is_empty());
        assert!(!app.world().resource::<SearchLink>().busy());
    }

    #[test]
    fn a_zone_change_ends_the_busy_state() {
        let (mut app, _rx) = comment_app();
        open(&mut app, 1);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .zone_id = Some(101);
        app.update();
        assert!(!app.world().resource::<SearchLink>().busy());
    }

    #[test]
    fn an_answer_for_another_character_is_not_named() {
        let (mut app, _rx) = comment_app();
        open(&mut app, 1);
        answer(&mut app, 1, 99, "hello");
        assert_eq!(printed(&mut app), ["??????:", "  hello"]);
    }
}
