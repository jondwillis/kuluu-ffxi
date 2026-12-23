//! The per-job category page of Job Points and its spend question. The
//! reference flow is in docs/job-points-observations-20261223.md.
//!
//! The category levels come from s2c 0x08D, which the server sends only in
//! answer to c2s 0x0C0; Kuluu asks when a Job Points page opens. Names and
//! descriptions come from the install's job point table.

use bevy::prelude::*;
use ffxi_dat::job_points::{category_id, JobPointTable, JOB_POINT_CATEGORIES};
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuPageContent, MenuPageId, MenuPresentation, MenuRoute, MenuRowAction,
    MenuSurface, MenuVerticalPolicy,
};
use kuluu_render::hud::progression_panel::ProgressionPanelView;
use kuluu_render::hud::status_panel::job_points_open;
use kuluu_render::{InputMode, MenuKind, MenuStack, SceneState};
use kuluu_session::state::AgentCommand;
use kuluu_snapshot::{JobPointLevel, SceneSnapshot, Stage};

use super::{list_page, page, panel_for, row, Effect, JOB_COUNT, JOB_HELP, JOB_LIST};
use crate::view_native::input::CommandTx;
use crate::view_native::DatRootRes;

const CATEGORY_PAGE_BASE: u64 = 1000;
pub(super) const PROMPT_PAGE: MenuPageId = MenuPageId(2000);
const ACTION_BASE: u64 = 10_000;
/// The level a category stops at.
const MAX_CATEGORY_LEVEL: u8 = 20;
const LIST_HEADER: &str = "Job Points";
/// The categories in the order the page lists them: the second one-hour
/// ability (category 2) comes before category 1.
const ROW_ORDER: [u8; JOB_POINT_CATEGORIES as usize] = [0, 2, 1, 3, 4, 5, 6, 7, 8, 9];

/// The install's job point table, empty without one.
#[derive(Resource, Default)]
pub(super) struct JobPointText(pub(super) JobPointTable);

/// Re-reads the table whenever the launcher swaps the install.
pub(super) fn load_text(root: Res<DatRootRes>, mut text: ResMut<JobPointText>) {
    text.0 = root
        .get()
        .map(|root| JobPointTable::open(root))
        .unwrap_or_default();
}

fn category_page(job: u8) -> MenuPageId {
    MenuPageId(CATEGORY_PAGE_BASE + u64::from(job))
}

fn job_of(page: MenuPageId) -> Option<u8> {
    (1..=JOB_COUNT).find(|job| category_page(*job) == page)
}

/// Every page this module publishes.
pub(super) fn page_ids() -> impl Iterator<Item = MenuPageId> {
    (1..=JOB_COUNT).map(category_page).chain([PROMPT_PAGE])
}

fn kind(page: MenuPageId) -> MenuKind {
    MenuKind::Provided {
        route: MenuRoute::Progression,
        page,
    }
}

fn page_of(level_kind: MenuKind) -> Option<MenuPageId> {
    match level_kind {
        MenuKind::Provided {
            route: MenuRoute::Progression,
            page,
        } => Some(page),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum JobAction {
    Open(u8),
    /// Enter on a category row; the job is the open page's.
    Select,
    Yes,
    No,
}

impl JobAction {
    pub(super) fn id(self) -> MenuActionId {
        MenuActionId(
            ACTION_BASE
                + match self {
                    Self::Open(job) => u64::from(job),
                    Self::Select => 100,
                    Self::Yes => 101,
                    Self::No => 102,
                },
        )
    }

    pub(super) fn of(id: MenuActionId) -> Option<Self> {
        (1..=JOB_COUNT)
            .map(Self::Open)
            .chain([Self::Select, Self::Yes, Self::No])
            .find(|action| action.id() == id)
    }
}

/// The category of the open category page or of the question above it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Selected {
    job: u8,
    category: u8,
}

fn selected(stack: &MenuStack) -> Option<Selected> {
    stack.levels.iter().rev().find_map(|level| {
        let job = job_of(page_of(level.kind)?)?;
        Some(Selected {
            job,
            category: ROW_ORDER[level.cursor.min(ROW_ORDER.len() - 1)],
        })
    })
}

fn level_of(snap: &SceneSnapshot, at: Selected) -> Option<JobPointLevel> {
    snap.progression
        .job_point_level(category_id(at.job, at.category))
        .copied()
}

fn held(snap: &SceneSnapshot, job: u8) -> u16 {
    snap.progression
        .job_points
        .as_ref()
        .and_then(|points| points.job(job))
        .map_or(0, |balance| balance.job_points)
}

/// Whether the question opens: the level is known, below the top, and its cost
/// is in hand.
fn affordable(snap: &SceneSnapshot, at: Selected) -> bool {
    level_of(snap, at)
        .is_some_and(|l| l.level < MAX_CATEGORY_LEVEL && l.next_cost <= held(snap, at.job))
}

/// The question for one category. The reference showed a cost of 1; the plural
/// for a larger cost is not yet observed.
fn question(snap: &SceneSnapshot, text: &JobPointTable, at: Selected) -> Option<String> {
    let cost = level_of(snap, at)?.next_cost;
    let name = text.category(at.job, at.category)?.name;
    let points = if cost == 1 { "point" } else { "points" };
    Some(format!(
        "Use {cost} job {points} to raise your \"{name}\" by one level?"
    ))
}

/// The category pages of the jobs at the job point level, and the question.
pub(super) fn pages(
    snap: &SceneSnapshot,
    text: &JobPointTable,
    open: impl Fn(u8) -> bool,
    stack: Option<&MenuStack>,
    prompt_drawn: bool,
) -> Vec<(MenuPageId, MenuPageContent)> {
    let mut pages: Vec<_> = (1..=JOB_COUNT)
        .filter(|job| open(*job))
        .filter_map(|job| {
            let rows: Vec<_> = ROW_ORDER
                .into_iter()
                .filter_map(|category| {
                    let entry = text.category(job, category)?;
                    Some(row(
                        u64::from(category) + 1,
                        entry.name,
                        JOB_HELP,
                        true,
                        MenuRowAction::Domain(JobAction::Select.id()),
                    ))
                })
                .collect();
            (!rows.is_empty()).then(|| (category_page(job), list_page("Categories", rows, false)))
        })
        .collect();
    let answers = vec![
        row(
            1,
            "Yes",
            "",
            true,
            MenuRowAction::Domain(JobAction::Yes.id()),
        ),
        row(2, "No", "", true, MenuRowAction::Domain(JobAction::No.id())),
    ];
    let title = stack
        .and_then(selected)
        .and_then(|at| question(snap, text, at))
        .unwrap_or_default();
    let prompt = if prompt_drawn {
        MenuPageContent {
            vertical: MenuVerticalPolicy::SideBySide,
            presentation: MenuPresentation {
                surface: MenuSurface::FeatureOwned,
                ..default()
            },
            ..page("", answers)
        }
    } else {
        MenuPageContent {
            vertical: MenuVerticalPolicy::Wrap,
            ..page(&title, answers)
        }
    };
    pages.push((PROMPT_PAGE, prompt));
    pages
}

/// Applies one action to the menu stack.
pub(super) fn step(stack: &mut MenuStack, action: JobAction, snap: &SceneSnapshot) -> Effect {
    match action {
        JobAction::Open(job) => stack.push(kind(category_page(job))),
        JobAction::Select if !snap.self_in_mog_house() => return Effect::Refuse,
        JobAction::Select => {
            if selected(stack).is_some_and(|at| affordable(snap, at)) {
                stack.push(kind(PROMPT_PAGE));
                // The question opens on No.
                if let Some(level) = stack.current_mut() {
                    level.cursor = 1;
                }
            }
        }
        JobAction::Yes => {
            let at = selected(stack);
            stack.pop();
            if let Some(at) = at {
                return Effect::Send(AgentCommand::SpendJobPoint {
                    id: category_id(at.job, at.category),
                });
            }
        }
        JobAction::No => {
            stack.pop();
        }
    }
    Effect::None
}

/// The question the shared Yes | No window shows, with its cursor.
pub(super) fn prompt(
    stack: &MenuStack,
    snap: &SceneSnapshot,
    text: &JobPointTable,
) -> Option<(String, usize)> {
    let level = stack.current()?;
    if page_of(level.kind)? != PROMPT_PAGE {
        return None;
    }
    Some((question(snap, text, selected(stack)?)?, level.cursor.min(1)))
}

/// The panel of the job list, a category page, or the question above it.
pub(super) fn panel(
    stack: &MenuStack,
    snap: &SceneSnapshot,
    text: &JobPointTable,
) -> Option<ProgressionPanelView> {
    let level = stack.current()?;
    let top = page_of(level.kind)?;
    if top == JOB_LIST {
        let job = u8::try_from(level.cursor + 1).ok()?;
        let mut view = panel_for(snap, JOB_LIST, level.cursor);
        view.description
            .extend(text.job_help(job).map(str::to_owned));
        return Some(view);
    }
    if top != PROMPT_PAGE && job_of(top).is_none() {
        return None;
    }
    let at = selected(stack)?;
    // The counters are those of the job list, on this job.
    let mut view = panel_for(snap, JOB_LIST, usize::from(at.job) - 1);
    let in_mog_house = snap.self_in_mog_house();
    let rows: Vec<_> = ROW_ORDER
        .into_iter()
        .filter_map(|category| {
            let name = text.category(at.job, category)?.name.to_owned();
            Some((
                name,
                level_of(
                    snap,
                    Selected {
                        job: at.job,
                        category,
                    },
                ),
            ))
        })
        .collect();
    view.values = rows
        .iter()
        .map(|(_, level)| {
            level.map_or_else(String::new, |l| format!("{}/{MAX_CATEGORY_LEVEL}", l.level))
        })
        .collect();
    view.costs = rows
        .iter()
        .map(|(_, level)| {
            level
                .filter(|l| in_mog_house && l.level < MAX_CATEGORY_LEVEL)
                .map(|l| {
                    (
                        format!("NEXT {} P", l.next_cost),
                        l.next_cost > held(snap, at.job),
                    )
                })
        })
        .collect();
    view.description = text
        .category(at.job, at.category)
        .map_or_else(Vec::new, |c| {
            std::iter::once(c.name)
                .chain(c.description)
                .map(str::to_owned)
                .collect()
        });
    view.header = Some(LIST_HEADER.to_owned());
    if top == PROMPT_PAGE {
        view.rows = rows.into_iter().map(|(name, _)| name).collect();
        view.levels_above = 1;
    }
    Some(view)
}

/// Asks for the category levels when a Job Points page opens.
pub(super) fn request_levels(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    command: Option<Res<CommandTx>>,
    mut was_open: Local<bool>,
) {
    let open = scene.as_deref().is_some_and(|scene| {
        scene.snapshot.stage == Stage::InZone && job_points_open(&scene.snapshot)
    }) && mode.as_deref().is_some_and(|mode| match mode {
        InputMode::Menu(stack) => stack.levels.iter().any(|level| {
            page_of(level.kind).is_some_and(|page| page == JOB_LIST || job_of(page).is_some())
        }),
        _ => false,
    });
    if open && !*was_open {
        if let Some(command) = command.as_deref() {
            if let Err(error) = command.0.try_send(AgentCommand::RequestJobPoints) {
                tracing::warn!(%error, "job point request not queued");
            }
        }
    }
    *was_open = open;
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{JobPointBalance, JobPointValues};

    const WAR: u8 = 1;

    fn text() -> JobPointTable {
        let mut entries = vec![String::new(); 128];
        entries[3] = "Help line.".into();
        for category in 0..usize::from(JOB_POINT_CATEGORIES) {
            entries[64 + category * 2] = format!("Category {category}");
            entries[65 + category * 2] = "Effect.\nIncrease.".into();
        }
        JobPointTable::from_entries(entries)
    }

    fn snap(job_points: u16, levels: &[(u8, u8, u16)]) -> SceneSnapshot {
        let mut snap = SceneSnapshot {
            stage: Stage::InZone,
            ..default()
        };
        let mut jobs = vec![JobPointBalance::default(); 24];
        jobs[usize::from(WAR)].job_points = job_points;
        snap.progression.job_points = Some(JobPointValues { access: true, jobs });
        for (category, level, next_cost) in levels {
            snap.progression.set_job_point_level(JobPointLevel {
                id: category_id(WAR, *category),
                next_cost: *next_cost,
                level: *level,
            });
        }
        snap
    }

    fn inside(mut snap: SceneSnapshot) -> SceneSnapshot {
        snap.myroom = Some(kuluu_snapshot::MyRoom {
            model: 0,
            sub_map: 0,
        });
        snap
    }

    fn category_stack(cursor: usize) -> MenuStack {
        let mut stack = MenuStack::direct(kind(JOB_LIST));
        stack.push(kind(category_page(WAR)));
        stack.current_mut().unwrap().cursor = cursor;
        stack
    }

    fn top(stack: &MenuStack) -> Option<MenuPageId> {
        page_of(stack.current()?.kind)
    }

    #[test]
    fn rows_show_the_level_and_the_cost_only_inside_the_mog_house() {
        let levels = [(0, 1, 2), (1, 0, 1), (2, 20, 0)];
        let outside = panel(&category_stack(0), &snap(1, &levels), &text()).unwrap();
        assert_eq!(&outside.values[..4], ["1/20", "20/20", "0/20", ""]);
        assert!(outside.costs.iter().all(Option::is_none));
        assert_eq!(outside.header.as_deref(), Some("Job Points"));
        assert_eq!(outside.description, ["Category 0", "Effect.", "Increase."]);

        let view = panel(&category_stack(1), &inside(snap(1, &levels)), &text()).unwrap();
        assert_eq!(view.costs[0], Some(("NEXT 2 P".to_owned(), true)));
        assert_eq!(view.costs[1], None);
        assert_eq!(view.costs[2], Some(("NEXT 1 P".to_owned(), false)));
        assert_eq!(view.counters[1].1, "1/500 P");
        assert_eq!(view.description[0], "Category 2");
    }

    #[test]
    fn the_job_list_takes_its_help_from_the_table() {
        let stack = MenuStack::direct(kind(JOB_LIST));
        let view = panel(&stack, &snap(0, &[]), &text()).unwrap();
        assert_eq!(view.description[1..], ["Help line."]);
    }

    #[test]
    fn enter_outside_refuses_and_an_unaffordable_category_does_nothing() {
        let levels = [(0, 1, 2)];
        let mut stack = category_stack(0);
        assert_eq!(
            step(&mut stack, JobAction::Select, &snap(30, &levels)),
            Effect::Refuse
        );
        assert_eq!(
            step(&mut stack, JobAction::Select, &inside(snap(1, &levels))),
            Effect::None
        );
        assert_eq!(top(&stack), Some(category_page(WAR)));
    }

    #[test]
    fn yes_spends_on_the_row_and_no_closes_the_question() {
        let snap = inside(snap(30, &[(1, 0, 1)]));
        let mut stack = category_stack(2);
        assert_eq!(step(&mut stack, JobAction::Select, &snap), Effect::None);
        assert_eq!(top(&stack), Some(PROMPT_PAGE));
        assert_eq!(
            prompt(&stack, &snap, &text()),
            Some((
                "Use 1 job point to raise your \"Category 1\" by one level?".to_owned(),
                1
            ))
        );
        assert_eq!(panel(&stack, &snap, &text()).unwrap().levels_above, 1);
        assert_eq!(step(&mut stack, JobAction::No, &snap), Effect::None);
        assert_eq!(top(&stack), Some(category_page(WAR)));

        step(&mut stack, JobAction::Select, &snap);
        assert_eq!(
            step(&mut stack, JobAction::Yes, &snap),
            Effect::Send(AgentCommand::SpendJobPoint {
                id: category_id(WAR, 1)
            })
        );
        assert_eq!(top(&stack), Some(category_page(WAR)));
    }

    #[test]
    fn page_and_action_ids_round_trip() {
        for job in 1..=JOB_COUNT {
            assert_eq!(job_of(category_page(job)), Some(job));
            assert_eq!(
                JobAction::of(JobAction::Open(job).id()),
                Some(JobAction::Open(job))
            );
        }
        for action in [JobAction::Select, JobAction::Yes, JobAction::No] {
            assert_eq!(JobAction::of(action.id()), Some(action));
        }
    }
}
