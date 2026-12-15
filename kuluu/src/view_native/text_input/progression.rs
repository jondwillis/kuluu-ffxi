//! Owns the Progression route that Status > Merit Points and Status > Job
//! Points open: the Merit menu, its category lists, Mode Switch, and the job
//! list of Job Points.
//!
//! The pages and counters come from the balances of s2c 0x063 types 2 and 5
//! and from the held unlock key items. A page is published only while its
//! unlock holds. The reference flows are in
//! docs/merit-job-master-level-register-20261213.md and
//! docs/merit-spend-observations-20261122.json.
//!
//! Not yet driven: per-merit levels (s2c 0x08C), the Raise and Lower
//! requests, other merit categories, and the job point category pages.

use bevy::prelude::*;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::progression_panel::ProgressionPanelView;
use kuluu_render::hud::status_panel::{job_points_open, merit_points_open};
use kuluu_render::{InputMode, MenuKind, SceneState};
use kuluu_snapshot::{SceneSnapshot, Stage};

use super::provider_menu::{NativeProviderMenuSet, ProviderMenuAction};
use crate::view_native::command_feedback::CommandFeedbackEmitted;
use crate::view_native::command_surface::{CommandFeedback, MessageResource};
use crate::view_native::AppPhase;

const OWNER: MenuProviderId = MenuProviderId("native-progression");

pub const MERIT_MENU: MenuPageId = MenuPageId(1);
pub const MERIT_CATEGORIES: MenuPageId = MenuPageId(2);
pub const MERIT_HP_MP: MenuPageId = MenuPageId(3);
pub const MODE_SWITCH: MenuPageId = MenuPageId(4);
pub const JOB_LIST: MenuPageId = MenuPageId(5);

/// An adjustment row of a merit category. Enter raises it.
const RAISE: MenuActionId = MenuActionId(1);

/// The category rows before the per-job rows.
const CATEGORY_NAMES: [&str; 6] = [
    "HP/MP",
    "Attributes",
    "Combat Skills",
    "Magic Skills",
    "Others",
    "Weapon Skills",
];
/// Jobs 1 to 22 carry per-job merit categories and Job Point lists.
const JOB_COUNT: u8 = 22;
/// The level at which a job takes Job Points.
const JOB_POINT_LEVEL: u8 = 99;

/// Observed limits of the counters: Limit Points per merit, Capacity Points
/// per job, and Job Points held. Combo Total/Max is the observed fixture value.
const LIMIT_POINTS_MAX: u32 = 10_000;
const CAPACITY_POINTS_MAX: u32 = 30_000;
const JOB_POINTS_MAX: u32 = 500;
const COMBO_MAX: u32 = 75;

/// Entry of [`MessageResource::Errors`]: "That command cannot be used outside
/// of your Mog House."
const OUTSIDE_MOG_HOUSE: u16 = 178;

const MERIT_HELP: &str = "Displays the list of adjustable categories.";
const CATEGORY_HELP: &str = "Select the category you would like to adjust.";
const JOB_HELP: &str = "Select the job for which you wish to expend job points.";
const EXP_HELP: &str = "Defeating enemies will earn you experience points.";
const LIMIT_HELP: &str =
    "Defeating enemies will earn you limit points which are exchanged for merit points.";

const HP_MP_CATEGORY_HELP: &str = "Adjust your maximum HP and MP.";

/// The merit rows of the HP/MP category with the reference description.
const HP_MP_ROWS: [(&str, &str); 3] = [
    ("Max HP", "Adjust your maximum HP by 10 points."),
    ("Max MP", "Adjust your maximum MP by 10 points."),
    (
        "Maximum Merit Points",
        "Adjust the maximum merit points you can hold.",
    ),
];

pub struct ProgressionMenuPlugin;

impl Plugin for ProgressionMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Progression, OWNER)
            .expect("Progression requires one route owner");
        app.init_resource::<ProgressionPanelView>()
            .add_message::<ProviderMenuAction>()
            .add_message::<CommandFeedbackEmitted>()
            .add_systems(
                Update,
                (
                    publish.in_set(MenuNavigationSet::Providers),
                    apply_actions.in_set(NativeProviderMenuSet::Effects),
                    update_panel.after(NativeProviderMenuSet::Effects),
                )
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

fn reset(mut providers: ResMut<MenuProviders>, mut panel: ResMut<ProgressionPanelView>) {
    providers.clear_route(MenuRoute::Progression);
    panel.set_if_neq(ProgressionPanelView::default());
}

fn row(
    id: u64,
    label: impl Into<String>,
    help: &str,
    enabled: bool,
    action: MenuRowAction,
) -> MenuProviderRow {
    MenuProviderRow {
        id: MenuRowId(id),
        label: label.into(),
        help: help.into(),
        enabled,
        action,
    }
}

fn page(title: &str, rows: Vec<MenuProviderRow>) -> MenuPageContent {
    MenuPageContent {
        title: title.into(),
        rows,
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation {
            surface: MenuSurface::Generic,
            ..default()
        },
    }
}

/// A page whose list the progression panel draws in the large left window.
fn list_page(
    title: &str,
    rows: Vec<MenuProviderRow>,
    retain_root_backdrop: bool,
) -> MenuPageContent {
    MenuPageContent {
        presentation: MenuPresentation {
            surface: MenuSurface::FeatureOwned,
            retain_root_backdrop,
            counter: None,
        },
        ..page(title, rows)
    }
}

fn job_name(job: u8) -> String {
    ffxi_vocab::job_names::lookup(u16::from(job))
        .unwrap_or_default()
        .to_owned()
}

fn job_level(snap: &SceneSnapshot, job: u8) -> u8 {
    snap.job_levels.get(usize::from(job)).copied().unwrap_or(0)
}

/// The merit pages, published while Limit Breaker is held.
fn merit_pages() -> Vec<(MenuPageId, MenuPageContent)> {
    let menu = page(
        "Merit Points",
        vec![
            row(
                1,
                "Categories",
                MERIT_HELP,
                true,
                MenuRowAction::OpenPage(MERIT_CATEGORIES),
            ),
            row(
                2,
                "Mode Switch",
                "",
                true,
                MenuRowAction::OpenPage(MODE_SWITCH),
            ),
        ],
    );
    let mut categories: Vec<_> = CATEGORY_NAMES
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let action = if i == 0 {
                MenuRowAction::OpenPage(MERIT_HP_MP)
            } else {
                MenuRowAction::ReadOnly
            };
            row(10 + i as u64, *name, CATEGORY_HELP, true, action)
        })
        .collect();
    categories.extend((1..=JOB_COUNT).map(|job| {
        row(
            100 + u64::from(job),
            job_name(job),
            CATEGORY_HELP,
            true,
            MenuRowAction::ReadOnly,
        )
    }));
    let hp_mp = HP_MP_ROWS
        .iter()
        .enumerate()
        .map(|(i, (name, _))| {
            row(
                200 + i as u64,
                *name,
                CATEGORY_HELP,
                true,
                MenuRowAction::Domain(RAISE),
            )
        })
        .collect();
    let mode = page(
        "Mode Switch",
        vec![
            row(300, "EXP", EXP_HELP, true, MenuRowAction::ReadOnly),
            row(
                301,
                "Limit Points",
                LIMIT_HELP,
                true,
                MenuRowAction::ReadOnly,
            ),
        ],
    );
    vec![
        (MERIT_MENU, menu),
        (MERIT_CATEGORIES, list_page("Categories", categories, false)),
        (MERIT_HP_MP, list_page("Categories", hp_mp, false)),
        (MODE_SWITCH, mode),
    ]
}

/// The job list of Job Points. A job below the Job Point level is dim.
fn job_pages(snap: &SceneSnapshot) -> Vec<(MenuPageId, MenuPageContent)> {
    let rows = (1..=JOB_COUNT)
        .map(|job| {
            row(
                400 + u64::from(job),
                job_name(job),
                JOB_HELP,
                job_level(snap, job) >= JOB_POINT_LEVEL,
                MenuRowAction::ReadOnly,
            )
        })
        .collect();
    vec![(JOB_LIST, list_page("Categories", rows, false))]
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    mut providers: ResMut<MenuProviders>,
) {
    let Some(snap) = scene
        .as_deref()
        .map(|scene| &scene.snapshot)
        .filter(|snap| input.is_some() && snap.stage == Stage::InZone)
    else {
        providers.clear_route(MenuRoute::Progression);
        return;
    };
    let mut pages = Vec::new();
    if merit_points_open(snap) {
        pages.extend(merit_pages());
    }
    if job_points_open(snap) {
        pages.extend(job_pages(snap));
    }
    // An unchanged page keeps its key; clearing the route each frame gave every
    // page a new key and respawned the open list before it was drawn.
    for id in [
        MERIT_MENU,
        MERIT_CATEGORIES,
        MERIT_HP_MP,
        MODE_SWITCH,
        JOB_LIST,
    ] {
        if !pages.iter().any(|(page, _)| *page == id) {
            providers.clear_page(MenuRoute::Progression, id);
        }
    }
    for (id, content) in pages {
        providers
            .publish_presented(MenuRoute::Progression, OWNER, id, content)
            .expect("Progression owns its pages");
    }
}

/// Enter on a merit row outside the Mog House prints the refusal. Inside
/// it the Raise request is not yet sent.
fn apply_actions(
    mut actions: MessageReader<ProviderMenuAction>,
    providers: Res<MenuProviders>,
    scene: Option<Res<SceneState>>,
    mut feedback: MessageWriter<CommandFeedbackEmitted>,
) {
    for action in actions.read() {
        if action.selection.projection.route != MenuRoute::Progression
            || action.action != RAISE
            || providers.resolve(action.selection).is_err()
        {
            continue;
        }
        let inside = scene
            .as_deref()
            .is_some_and(|scene| scene.snapshot.self_in_mog_house());
        if !inside {
            feedback.write(CommandFeedbackEmitted(CommandFeedback::game_message(
                MessageResource::Errors,
                OUTSIDE_MOG_HOUSE,
            )));
        }
    }
}

fn counter(label: &str, value: String) -> (String, String) {
    (label.to_owned(), value)
}

/// The counters and description under the open page.
fn panel_for(snap: &SceneSnapshot, page: MenuPageId, cursor: usize) -> ProgressionPanelView {
    let merit = snap.progression.merit.unwrap_or_default();
    match page {
        MERIT_MENU | MODE_SWITCH => ProgressionPanelView {
            counters: vec![
                counter(
                    "Limit Points",
                    format!("{}/{LIMIT_POINTS_MAX}", merit.limit_points),
                ),
                counter(
                    "Merit Points",
                    format!("{}/{} P", merit.merit_points, merit.max_merit_points),
                ),
            ],
            description: Vec::new(),
            ..default()
        },
        MERIT_CATEGORIES | MERIT_HP_MP => {
            let description = if page == MERIT_HP_MP {
                let (name, help) = HP_MP_ROWS[cursor.min(HP_MP_ROWS.len() - 1)];
                vec![name.to_owned(), help.to_owned()]
            } else if cursor == 0 {
                vec![
                    CATEGORY_NAMES[0].to_owned(),
                    HP_MP_CATEGORY_HELP.to_owned(),
                    format!("Max. total ability increases: {COMBO_MAX}"),
                ]
            } else {
                vec![CATEGORY_NAMES.get(cursor).map_or_else(
                    || job_name(u8::try_from(cursor - CATEGORY_NAMES.len() + 1).unwrap_or(0)),
                    |name| (*name).to_owned(),
                )]
            };
            ProgressionPanelView {
                counters: vec![
                    counter("Merit Points", format!("{} P", merit.merit_points)),
                    counter("Combo Total/Max", format!("0/{COMBO_MAX}")),
                ],
                description,
                list: true,
                menu: vec!["Categories".to_owned(), "Mode Switch".to_owned()],
                menu_cursor: 0,
                values: if page == MERIT_HP_MP {
                    vec!["0".to_owned(); HP_MP_ROWS.len()]
                } else {
                    Vec::new()
                },
            }
        }
        JOB_LIST => {
            let job = u8::try_from(cursor + 1).unwrap_or(0);
            let points = snap
                .progression
                .job_points
                .as_ref()
                .and_then(|points| points.job(job))
                .copied()
                .unwrap_or_default();
            let abbrev = ffxi_vocab::job_names::abbrev(u16::from(job)).unwrap_or_default();
            ProgressionPanelView {
                counters: vec![
                    counter(
                        "Capacity Points",
                        format!("{}/{CAPACITY_POINTS_MAX}", points.capacity_points),
                    ),
                    counter(
                        "Job Points",
                        format!("{}/{JOB_POINTS_MAX} P", points.job_points),
                    ),
                ],
                description: vec![
                    job_name(job),
                    format!(
                        "Adjust various abilities for {abbrev} lv. {JOB_POINT_LEVEL} or above."
                    ),
                ],
                list: true,
                ..default()
            }
        }
        _ => ProgressionPanelView::default(),
    }
}

fn update_panel(
    mode: Option<Res<InputMode>>,
    scene: Option<Res<SceneState>>,
    mut panel: ResMut<ProgressionPanelView>,
) {
    let open = mode.as_deref().and_then(|mode| {
        let InputMode::Menu(stack) = mode else {
            return None;
        };
        let level = stack.current()?;
        match level.kind {
            MenuKind::Provided {
                route: MenuRoute::Progression,
                page,
            } => Some((page, level.cursor)),
            _ => None,
        }
    });
    let next = match (open, scene.as_deref()) {
        (Some((page, cursor)), Some(scene)) => panel_for(&scene.snapshot, page, cursor),
        _ => ProgressionPanelView::default(),
    };
    panel.set_if_neq(next);
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render::hud::status_panel::{KEY_ITEM_JOB_BREAKER, KEY_ITEM_LIMIT_BREAKER};
    use kuluu_snapshot::{JobPointBalance, JobPointValues, MeritValues};

    fn snap() -> SceneSnapshot {
        let mut snap = SceneSnapshot {
            job_levels: vec![0; 23],
            ..Default::default()
        };
        snap.job_levels[1] = 99;
        snap.progression.merit = Some(MeritValues {
            limit_points: 0,
            merit_points: 30,
            max_merit_points: 30,
        });
        let mut jobs = vec![JobPointBalance::default(); 24];
        jobs[1].job_points = 500;
        snap.progression.job_points = Some(JobPointValues { access: true, jobs });
        snap
    }

    #[test]
    fn merit_pages_follow_the_observed_menu() {
        let pages = merit_pages();
        let labels = |id| -> Vec<String> {
            pages
                .iter()
                .find(|(page, _)| *page == id)
                .unwrap()
                .1
                .rows
                .iter()
                .map(|row| row.label.clone())
                .collect()
        };
        assert_eq!(labels(MERIT_MENU), ["Categories", "Mode Switch"]);
        assert_eq!(labels(MODE_SWITCH), ["EXP", "Limit Points"]);
        let categories = labels(MERIT_CATEGORIES);
        assert_eq!(&categories[..6], CATEGORY_NAMES);
        assert_eq!(categories[6], "Warrior");
        assert_eq!(categories.len(), 6 + usize::from(JOB_COUNT));
        assert_eq!(
            labels(MERIT_HP_MP),
            ["Max HP", "Max MP", "Maximum Merit Points"]
        );
    }

    #[test]
    fn republishing_unchanged_pages_keeps_the_projection_key() {
        let mut app = App::new();
        let mut snapshot = snap();
        snapshot.stage = Stage::InZone;
        snapshot.key_items = vec![KEY_ITEM_LIMIT_BREAKER, KEY_ITEM_JOB_BREAKER];
        let scene = SceneState {
            snapshot,
            ..Default::default()
        };
        app.insert_resource(scene)
            .init_resource::<ProviderMenuInputAvailable>()
            .init_resource::<MenuProviders>()
            .add_systems(Update, publish);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Progression, OWNER)
            .unwrap();
        let key = |app: &App| {
            app.world()
                .resource::<MenuProviders>()
                .projection(MenuRoute::Progression, MERIT_CATEGORIES)
                .map(|projection| projection.key)
        };
        app.update();
        let first = key(&app);
        assert!(first.is_some());
        app.update();
        assert_eq!(key(&app), first, "a new key each frame respawns the list");
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .key_items = vec![KEY_ITEM_JOB_BREAKER];
        app.update();
        assert!(key(&app).is_none(), "a lost unlock removes its pages");
    }

    #[test]
    fn merit_sub_pages_keep_the_categories_title() {
        let titles: Vec<_> = merit_pages()
            .into_iter()
            .filter(|(id, _)| *id == MERIT_CATEGORIES || *id == MERIT_HP_MP)
            .map(|(_, content)| content.title)
            .collect();
        assert_eq!(titles, ["Categories", "Categories"]);
        let hp_mp = merit_pages().into_iter().find(|(id, _)| *id == MERIT_HP_MP);
        let rows = hp_mp.unwrap().1.rows;
        assert!(rows.iter().all(|row| row.help == CATEGORY_HELP));
    }

    #[test]
    fn hp_mp_rows_describe_in_the_box_not_the_help_bar() {
        let panel = panel_for(&snap(), MERIT_HP_MP, 0);
        assert_eq!(panel.description[1], "Adjust your maximum HP by 10 points.");
    }

    #[test]
    fn job_list_dims_jobs_below_99() {
        let pages = job_pages(&snap());
        let rows = &pages[0].1.rows;
        assert!(rows[0].enabled && rows[0].label == "Warrior");
        assert!(rows[1..].iter().all(|row| !row.enabled));
    }

    #[test]
    fn counters_show_balances_and_zero_when_unreceived() {
        let panel = panel_for(&snap(), MERIT_MENU, 0);
        assert_eq!(panel.counters[1], ("Merit Points".into(), "30/30 P".into()));
        let panel = panel_for(&SceneSnapshot::default(), MERIT_MENU, 0);
        assert_eq!(panel.counters[0].1, "0/10000");
        let jobs = panel_for(&snap(), JOB_LIST, 0);
        assert_eq!(
            jobs.counters[0],
            ("Capacity Points".into(), "0/30000".into())
        );
        assert_eq!(jobs.counters[1].1, "500/500 P");
        assert_eq!(
            jobs.description,
            [
                "Warrior",
                "Adjust various abilities for WAR lv. 99 or above."
            ]
        );
    }

    #[test]
    fn merit_lists_keep_the_merit_menu_drawn_and_job_points_does_not() {
        for page in [MERIT_CATEGORIES, MERIT_HP_MP] {
            let panel = panel_for(&snap(), page, 0);
            assert_eq!(panel.menu, ["Categories", "Mode Switch"]);
            assert_eq!(panel.menu_cursor, 0);
        }
        assert!(panel_for(&snap(), JOB_LIST, 0).menu.is_empty());
    }

    #[test]
    fn pages_follow_the_unlock_key_items() {
        let mut snap = snap();
        assert!(!merit_points_open(&snap) && !job_points_open(&snap));
        snap.key_items = vec![KEY_ITEM_LIMIT_BREAKER, KEY_ITEM_JOB_BREAKER];
        assert!(merit_points_open(&snap) && job_points_open(&snap));
    }
}
