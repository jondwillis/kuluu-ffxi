//! The search comment of another player. Opening the Options box on a row
//! whose player has a comment asks the search server for it, and the answer
//! prints in the chat log: a header with the name and the jobs, then the lines.
//! Every opening asks and prints again. The player's own row asks nothing.
//!
//! Reference behaviour:
//! docs/search-result-options-observations-20261223.json (`comment`).

use super::*;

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

pub struct PlayerCommentPlugin;

impl Plugin for PlayerCommentPlugin {
    fn build(&self, app: &mut App) {
        use crate::view_native::AppPhase;
        app.init_resource::<CommentRequests>()
            .init_resource::<SearchCriteriaText>()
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
    pending: Option<(u64, ListedPlayer)>,
    /// The player whose Options box is open.
    open: Option<u32>,
}

/// What the comment's header needs from the list row.
#[derive(Debug, Clone, PartialEq, Eq)]
struct ListedPlayer {
    id: u32,
    name: String,
    /// Main and sub job, each with its level; `None` when hidden.
    jobs: Option<[(u8, u8); 2]>,
}

fn listed(
    id: Option<u32>,
    comment: Option<u32>,
    name: &str,
    jobs: Option<(u8, u8)>,
    levels: Option<(u8, u8)>,
) -> Option<ListedPlayer> {
    comment?;
    Some(ListedPlayer {
        id: id?,
        name: name.to_owned(),
        jobs: jobs
            .zip(levels)
            .map(|(jobs, levels)| [(jobs.0, levels.0), (jobs.1, levels.1)]),
    })
}

/// The player of the open Options box, when their comment is to be read.
fn open_player(mode: &InputMode, snapshot: &SceneSnapshot) -> Option<ListedPlayer> {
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

fn request_comment(
    mode: Res<InputMode>,
    scene: Res<SceneState>,
    commands: Option<Res<CommandTx>>,
    mut requests: ResMut<CommentRequests>,
) {
    let player = open_player(&mode, &scene.snapshot);
    let open = player.as_ref().map(|player| player.id);
    if requests.open == open {
        return;
    }
    requests.open = open;
    let Some(player) = player else {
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
        requests.pending = Some((revision, player));
    } else {
        tracing::warn!("search comment: the session took no command");
    }
}

fn print_comment(
    scene: Res<SceneState>,
    text: Res<SearchCriteriaText>,
    mask: Option<Res<ChatWordMask>>,
    mut requests: ResMut<CommentRequests>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    let answer = &scene.snapshot.player_comment;
    let Some((_, player)) = requests
        .pending
        .take_if(|(revision, _)| *revision == answer.revision)
    else {
        return;
    };
    let mask = mask.as_deref().and_then(|mask| mask.0.as_deref());
    let body = answer
        .lines
        .iter()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let line = mask
                .and_then(|mask| mask.mask(line))
                .unwrap_or_else(|| line.clone());
            format!("{LINE_INDENT}{line}")
        });
    let lines = std::iter::once(header(&player, &text))
        .chain(body)
        .collect();
    feedback.write(CommandFeedbackEmitted(CommandFeedback::ModeLines {
        log_mode: COMMENT_LOG_MODE,
        lines,
    }));
}

fn header(player: &ListedPlayer, text: &SearchCriteriaText) -> String {
    let field = |(job, level): (u8, u8)| {
        let name = text.job_name(usize::from(job) - 1);
        format!("Lv{level:2}  {name}")
    };
    let jobs = match player.jobs {
        Some([main, _]) if main.0 == 0 => HIDDEN_JOBS.to_owned(),
        Some([main, (0, _)]) => field(main),
        Some([main, sub]) => format!("{} / {}", field(main), field(sub)),
        None => HIDDEN_JOBS.to_owned(),
    };
    format!("{} ({jobs}):", player.name)
}

fn forget_requests(mut requests: ResMut<CommentRequests>) {
    requests.pending = None;
    requests.open = None;
}

#[cfg(test)]
mod tests {
    use super::*;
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
        assert_eq!(
            open_player(&mode(OptionsAbout::Other), &snapshot),
            Some(player(Some([(3, 99), (0, 0)])))
        );
        assert_eq!(open_player(&mode(OptionsAbout::Own), &snapshot), None);
        snapshot.player_search.rows[0].comment = None;
        assert_eq!(open_player(&mode(OptionsAbout::Other), &snapshot), None);
    }
}
