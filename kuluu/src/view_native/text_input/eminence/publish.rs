//! Publishes the Records of Eminence pages to the Quests route and describes
//! them to the shared Quests list window and detail pane.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use kuluu_render::hud::menu_navigation::{
    MenuActionId, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderRow, MenuProviders,
    MenuRoute, MenuRowAction, MenuSurface, MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::vanabout_detail::{
    DetailQuestion, QuestsDetailOverlay, QuestsDetailOverlayView, VanaboutDetail,
    VanaboutDetailPresentationAvailable,
};
use kuluu_render::hud::vanabout_list::{
    QuestsListPage, QuestsListPages, VanaboutListPresentationAvailable,
};
use kuluu_render::SceneState;
use kuluu_snapshot::{RoeActiveLog, RoeState, SceneSnapshot, Stage};

use super::input::OpenDetail;
use super::model::{
    category_pages, current_page, rewards_text, EmptyCategoryText, ListPage, ObjectiveStatus,
    RoeCategories, CURRENT_PAGE, DETAIL_PAGE, NO, TITLE, YES,
};
use crate::view_native::text_input::quests_menu::{RoeObjectives, OWNER};

/// The pages built from the last snapshot, and the pages published.
#[derive(Resource, Default, Debug)]
pub struct EminencePages {
    pub pages: Vec<(MenuPageId, ListPage)>,
    published: Vec<MenuPageId>,
}

impl EminencePages {
    pub fn page(&self, page: MenuPageId) -> Option<&ListPage> {
        self.pages
            .iter()
            .find(|(id, _)| *id == page)
            .map(|(_, content)| content)
    }
}

/// The snapshot parts the pages are built from.
#[derive(PartialEq)]
pub(super) struct BuildKey {
    log: Option<RoeActiveLog>,
    roe: RoeState,
    job_levels: Vec<u8>,
    objectives: usize,
    categories: usize,
}

impl BuildKey {
    fn of(
        snapshot: &SceneSnapshot,
        objectives: &RoeObjectives,
        categories: &RoeCategories,
    ) -> Self {
        Self {
            log: snapshot.roe_active_log.clone(),
            roe: snapshot.roe.clone(),
            job_levels: snapshot.job_levels.clone(),
            objectives: objectives.0.len(),
            categories: categories.0.len(),
        }
    }
}

#[derive(SystemParam)]
pub(super) struct Presenters<'w> {
    list: Option<Res<'w, VanaboutListPresentationAvailable>>,
    detail: Option<Res<'w, VanaboutDetailPresentationAvailable>>,
}

#[derive(SystemParam)]
pub(super) struct Views<'w> {
    lists: ResMut<'w, QuestsListPages>,
    overlay: ResMut<'w, QuestsDetailOverlay>,
}

fn surface(owned: bool) -> MenuSurface {
    if owned {
        MenuSurface::FeatureOwned
    } else {
        MenuSurface::Generic
    }
}

/// The menu page of a list. Without the list window each label carries the
/// progress text.
fn list_content(page: &ListPage, owned: bool) -> MenuPageContent {
    let rows = page
        .rows
        .iter()
        .map(|row| {
            let name = row.view.name.clone().unwrap_or_default();
            let label = match (owned, row.view.progress_text()) {
                (false, Some(progress)) => format!("{name}  {progress}"),
                _ => name,
            };
            MenuProviderRow {
                note: None,
                id: row.id,
                label,
                help: String::new(),
                enabled: true,
                action: row.action,
            }
        })
        .collect();
    MenuPageContent {
        title: TITLE.into(),
        rows,
        vertical: MenuVerticalPolicy::Wrap,
        presentation: MenuPresentation {
            surface: surface(owned),
            // The reference keeps Commands drawn while a list is open.
            retain_root_backdrop: owned,
            ..default()
        },
    }
}

fn answer(id: kuluu_render::hud::menu_navigation::MenuRowId, label: &str) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id,
        label: label.into(),
        help: String::new(),
        enabled: true,
        action: MenuRowAction::Domain(MenuActionId(id.0)),
    }
}

fn prompt_content(owned: bool) -> MenuPageContent {
    MenuPageContent {
        title: TITLE.into(),
        rows: vec![answer(YES, "Yes"), answer(NO, "No")],
        vertical: MenuVerticalPolicy::SideBySide,
        presentation: MenuPresentation {
            surface: surface(owned),
            // The reference keeps Commands drawn behind the question.
            retain_root_backdrop: owned,
            ..default()
        },
    }
}

/// The snapshot when the Quests route can show the branch.
fn admitted<'a>(
    scene: Option<&'a SceneState>,
    input: bool,
    providers: &MenuProviders,
) -> Option<&'a SceneSnapshot> {
    let snapshot = &scene?.snapshot;
    let in_zone =
        snapshot.stage == Stage::InZone && snapshot.self_char_id.is_some_and(|id| id != 0);
    (input && in_zone && providers.root_ready(MenuRoute::Quests)).then_some(snapshot)
}

/// Builds the Current page and, once the session holds the whole RoE state,
/// the category pages. The pages are rebuilt only when their sources change.
pub(super) fn publish_pages(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    objectives: Res<RoeObjectives>,
    categories: Res<RoeCategories>,
    empty_category: Res<EmptyCategoryText>,
    presenters: Presenters,
    mut pages: ResMut<EminencePages>,
    mut views: Views,
    mut providers: ResMut<MenuProviders>,
    mut built: Local<Option<BuildKey>>,
) {
    let Some(snapshot) = admitted(scene.as_deref(), input.is_some(), &providers) else {
        *built = None;
        for page in std::mem::take(&mut pages.published) {
            providers.clear_page(MenuRoute::Quests, page);
        }
        pages.pages.clear();
        views.lists.set_if_neq(QuestsListPages::default());
        return;
    };
    let key = BuildKey::of(snapshot, &objectives, &categories);
    if built.as_ref() != Some(&key) || empty_category.is_changed() {
        let mut next = vec![(CURRENT_PAGE, current_page(snapshot, &objectives.0))];
        if snapshot.roe.ready {
            next.extend(
                category_pages(snapshot, &categories.0, &objectives.0)
                    .into_iter()
                    .map(|(page, mut list)| {
                        list.empty = Some(empty_category.0.clone());
                        (page, list)
                    }),
            );
        }
        pages.pages = next;
        *built = Some(key);
    }
    let owned = presenters.list.is_some();
    let mut published = Vec::with_capacity(pages.pages.len() + 1);
    for (page, list) in &pages.pages {
        providers
            .publish_presented(MenuRoute::Quests, OWNER, *page, list_content(list, owned))
            .expect("Quests owns its pages");
        published.push(*page);
    }
    providers
        .publish_presented(
            MenuRoute::Quests,
            OWNER,
            DETAIL_PAGE,
            prompt_content(presenters.detail.is_some()),
        )
        .expect("Quests owns its pages");
    published.push(DETAIL_PAGE);
    for stale in pages
        .published
        .iter()
        .filter(|page| !published.contains(page))
    {
        providers.clear_page(MenuRoute::Quests, *stale);
    }
    pages.published = published;
    let lists = QuestsListPages(
        pages
            .pages
            .iter()
            .map(|(page, list)| {
                let content = QuestsListPage {
                    heading: list.heading.clone(),
                    count: list.count.clone(),
                    rows: list.rows.iter().map(|row| row.view.clone()).collect(),
                    empty: list.empty.clone(),
                };
                (*page, content)
            })
            .collect(),
    );
    views.lists.set_if_neq(lists);
}

/// Describes the open detail to the shared detail pane.
pub(super) fn publish_detail(
    scene: Option<Res<SceneState>>,
    objectives: Res<RoeObjectives>,
    open: Res<OpenDetail>,
    mut views: Views,
) {
    let view = open.target.as_ref().and_then(|target| {
        let snapshot = &scene.as_deref()?.snapshot;
        let objective = objectives.0.get(target.id)?;
        let status = ObjectiveStatus::of(snapshot, objective);
        let detail = VanaboutDetail {
            title: objective.name.clone(),
            description: if target.second_page && !objective.next_page.is_empty() {
                objective.next_page.clone()
            } else {
                objective.description.clone()
            },
            count: status.count(objective.required),
            required: objective.required,
            rewards: rewards_text(objective),
            repeatable: objective.repeatable,
            state: status.detail_state(objective.required),
            completed: snapshot.roe.is_completed(target.id),
            has_next_page: !objective.next_page.is_empty(),
            prompt: target.prompt.is_some(),
            question: target.prompt.unwrap_or(DetailQuestion::Set),
            hold: 0.0,
            hold_bar: true,
        };
        Some(QuestsDetailOverlayView {
            detail,
            prompt_page: DETAIL_PAGE,
            list_page: target.list_page,
        })
    });
    views.overlay.set_if_neq(QuestsDetailOverlay(view));
}
