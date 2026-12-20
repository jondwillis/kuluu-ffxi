//! The Help Desk's Adventuring Primer browser and support request list.
//!
//! Every text comes from the installed client's data: the primer topics and
//! entries (`ffxi_dat::primer`), the support request tree
//! (`ffxi_dat::support_desk`) and the notice table's `Go back.` and `Return.`.
//! Without that data the root rows stay inert, as before. The pages are the
//! observed ones: the six topics, a topic's entries, the four support
//! requests and the first question
//! (artifacts/parity-survey-20261111/pairs/r07-primer.png, ref-r1/r08r.png,
//! pairs/r16-hd2.png). Rows whose reference result was not observed stay
//! read-only: an entry's illustrated page, support requests after the first,
//! and the answers of a question.

use bevy::prelude::*;
use ffxi_dat::menu_text::NOTICE_MESSAGE_FILE_ID;
use ffxi_dat::primer::PrimerTables;
use ffxi_dat::support_desk::{SupportTree, ROOT_NODE};
use ffxi_dat::MenuTextTable;
use kuluu_render::hud::help_desk_list::{HelpDeskListPage, HelpDeskListPages, ListLayout};
use kuluu_render::hud::menu_navigation::{
    MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy,
};

use crate::view_native::slash_commands::{SlashCommandRegistry, PRIMER_COMMANDS};
use crate::view_native::{AppPhase, DatRootRes};

const OWNER: MenuProviderId = MenuProviderId("native-help-desk");

/// Notice table entries `Go back.` and `Return.` (ROM/165/72.DAT, game
/// 30261102_0).
const NOTICE_GO_BACK: u16 = 121;
const NOTICE_RETURN: u16 = 122;

/// The page of the six topics.
pub const PRIMER_TOPICS: MenuPageId = MenuPageId(1);
/// The page of the support requests.
pub const SUPPORT_LIST: MenuPageId = MenuPageId(2);

const TOPIC_PAGE_BASE: u64 = 0x100;
const SUPPORT_NODE_PAGE_BASE: u64 = 0x1000;

fn topic_page(index: usize) -> MenuPageId {
    MenuPageId(TOPIC_PAGE_BASE + index as u64)
}

fn support_page(node: u32) -> MenuPageId {
    MenuPageId(SUPPORT_NODE_PAGE_BASE + u64::from(node))
}

/// The data the pages draw from, read again when the install changes.
#[derive(Resource, Default)]
pub struct HelpDeskData {
    pub primer: Option<PrimerTables>,
    pub support: Option<SupportTree>,
    go_back: Option<String>,
    return_: Option<String>,
}

impl HelpDeskData {
    /// The support list needs the tree and both command row labels.
    pub fn has_support_list(&self) -> bool {
        self.support.is_some() && self.go_back.is_some() && self.return_.is_some()
    }

    fn load(root: &ffxi_dat::DatRoot) -> Self {
        let notices = MenuTextTable::open_from_root(root, NOTICE_MESSAGE_FILE_ID);
        Self {
            primer: PrimerTables::open(root),
            support: SupportTree::open(root),
            go_back: notices.get(NOTICE_GO_BACK).map(str::to_owned),
            return_: notices.get(NOTICE_RETURN).map(str::to_owned),
        }
    }
}

/// Owns the pages below the Help Desk entry page. Without it the Adventuring
/// Primer and Help Desk rows stay inert.
pub struct HelpDeskPagesPlugin;

impl Plugin for HelpDeskPagesPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HelpDeskData>()
            .init_resource::<HelpDeskListPages>()
            .init_resource::<SlashCommandRegistry>()
            .add_systems(
                Update,
                (reload_data, publish_pages.after(super::help_desk::publish))
                    .chain()
                    .in_set(MenuNavigationSet::Providers)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
        app.world_mut()
            .resource_mut::<SlashCommandRegistry>()
            .register("Adventuring Primer", PRIMER_COMMANDS)
            .expect("Adventuring Primer requires one slash command owner");
    }
}

fn reset(mut pages: ResMut<HelpDeskListPages>) {
    pages.clear();
}

fn reload_data(root: Option<Res<DatRootRes>>, mut data: ResMut<HelpDeskData>) {
    let Some(root) = root.filter(|root| root.is_changed()) else {
        return;
    };
    *data = root
        .0
        .as_deref()
        .map(HelpDeskData::load)
        .unwrap_or_default();
}

fn row(id: usize, label: &str, action: MenuRowAction) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id: MenuRowId(id as u64),
        label: label.into(),
        help: String::new(),
        enabled: true,
        action,
    }
}

fn content(rows: Vec<MenuProviderRow>) -> MenuPageContent {
    MenuPageContent {
        title: "Help Desk".into(),
        rows,
        vertical: MenuVerticalPolicy::Clamp,
        presentation: MenuPresentation {
            surface: MenuSurface::FeatureOwned,
            // The reference hides the Commands window under these lists.
            retain_root_backdrop: false,
            counter: None,
            underlined_row: None,
        },
    }
}

/// One page of the route with its drawing.
struct Page {
    id: MenuPageId,
    content: MenuPageContent,
    drawing: HelpDeskListPage,
}

fn primer_pages(primer: &PrimerTables) -> Vec<Page> {
    let mut pages = vec![Page {
        id: PRIMER_TOPICS,
        content: content(
            primer
                .topics()
                .iter()
                .enumerate()
                .map(|(index, topic)| {
                    row(
                        index,
                        &topic.label,
                        MenuRowAction::OpenPage(topic_page(index)),
                    )
                })
                .collect(),
        ),
        drawing: HelpDeskListPage {
            layout: ListLayout::Topics,
            header: None,
            intro: None,
            bullets: Vec::new(),
        },
    }];
    for (index, topic) in primer.topics().iter().enumerate() {
        let rows = topic
            .entries
            .iter()
            .filter_map(|id| primer.entry(*id))
            .enumerate()
            // An entry's illustrated page is not read yet.
            .map(|(position, entry)| row(position, &entry.label, MenuRowAction::ReadOnly))
            .collect();
        pages.push(Page {
            id: topic_page(index),
            content: content(rows),
            drawing: HelpDeskListPage {
                layout: ListLayout::Entries,
                header: Some(topic.label.clone()),
                intro: None,
                bullets: Vec::new(),
            },
        });
    }
    pages
}

fn support_pages(tree: &SupportTree, go_back: &str, return_: &str) -> Vec<Page> {
    let mut pages = Vec::new();
    let Some(root) = tree.node(ROOT_NODE) else {
        return pages;
    };
    let mut rows: Vec<MenuProviderRow> = root
        .slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            // Only the first request was opened in the reference.
            let action = match (index, slot.target) {
                (0, Some(node)) if tree.node(node).is_some() => {
                    MenuRowAction::OpenPage(support_page(node))
                }
                _ => MenuRowAction::ReadOnly,
            };
            row(index, &slot.text, action)
        })
        .collect();
    let mut bullets = vec![true; rows.len()];
    rows.push(row(rows.len(), return_, MenuRowAction::ClosePage));
    bullets.push(false);
    pages.push(Page {
        id: SUPPORT_LIST,
        content: content(rows),
        drawing: HelpDeskListPage {
            layout: ListLayout::Wrapped,
            header: None,
            intro: None,
            bullets,
        },
    });
    if let Some(node) = root
        .slots
        .first()
        .and_then(|slot| slot.target)
        .and_then(|target| tree.node(target))
    {
        let mut rows: Vec<MenuProviderRow> = node
            .slots
            .iter()
            .enumerate()
            // The answers were not activated in the reference.
            .map(|(index, slot)| row(index, &slot.text, MenuRowAction::ReadOnly))
            .collect();
        let mut bullets = vec![true; rows.len()];
        rows.push(row(rows.len(), go_back, MenuRowAction::ClosePage));
        rows.push(row(rows.len(), return_, MenuRowAction::ClosePage));
        bullets.extend([false, false]);
        pages.push(Page {
            id: support_page(node.id),
            content: content(rows),
            drawing: HelpDeskListPage {
                layout: ListLayout::Wrapped,
                header: None,
                intro: Some(node.header.clone()),
                bullets,
            },
        });
    }
    pages
}

fn publish_pages(
    data: Res<HelpDeskData>,
    mut providers: ResMut<MenuProviders>,
    mut drawings: ResMut<HelpDeskListPages>,
) {
    if providers
        .projection(MenuRoute::HelpDesk, MenuPageId::ROOT)
        .is_none()
    {
        drawings.clear();
        return;
    }
    let mut pages = data.primer.as_ref().map(primer_pages).unwrap_or_default();
    if let (Some(tree), Some(go_back), Some(return_)) =
        (&data.support, &data.go_back, &data.return_)
    {
        pages.extend(support_pages(tree, go_back, return_));
    }
    for page in pages {
        drawings.set(page.id, page.drawing);
        providers
            .publish_presented(MenuRoute::HelpDesk, OWNER, page.id, page.content)
            .expect("Help Desk owns its page rows");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_dat::primer::{PrimerEntry, PrimerTopic};

    const TREE: &str = "DEF DATASET 1\n  DEF SELECTNODE 0\n    HEADER \"\" \"\" \"\" \"\"\n    SLOT 1 \"j\" \"First request.\" \"d\" \"f\"\n    SLOT 2 \"j\" \"Second request.\" \"d\" \"f\"\n  END NODE\n  DEF SELECTNODE 1\n    HEADER \"j\" \"Have you read it?\" \"d\" \"f\"\n    SLOT 1 \"j\" \"Yes.\" \"d\" \"f\"\n  END NODE\n  DEF LINK 1\n    UP 1 0 1\n  END LINK\n  DEF LINK 2\n    UP 2 0 1\n  END LINK\nEND DATASET\n";

    fn primer() -> PrimerTables {
        let entry = |id, label: &str| PrimerEntry {
            id,
            label: label.into(),
            description: String::new(),
        };
        PrimerTables::from_parts(
            vec![
                PrimerTopic {
                    label: "Basics".into(),
                    description: String::new(),
                    entries: vec![1, 2],
                },
                PrimerTopic {
                    label: "Story Content".into(),
                    description: String::new(),
                    entries: vec![3],
                },
            ],
            vec![
                entry(1, "Movement"),
                entry(2, "Camera"),
                entry(3, "Missions"),
            ],
        )
    }

    fn labels(page: &Page) -> Vec<&str> {
        page.content.rows.iter().map(|r| r.label.as_str()).collect()
    }

    #[test]
    fn topics_open_their_entry_lists_under_a_header() {
        let pages = primer_pages(&primer());
        assert_eq!(pages.len(), 3);
        assert_eq!(labels(&pages[0]), ["Basics", "Story Content"]);
        assert_eq!(
            pages[0].content.rows[1].action,
            MenuRowAction::OpenPage(topic_page(1))
        );
        assert_eq!(labels(&pages[1]), ["Movement", "Camera"]);
        assert_eq!(pages[1].drawing.header.as_deref(), Some("Basics"));
        assert_eq!(pages[1].drawing.layout, ListLayout::Entries);
        // An entry's illustrated page is not read yet, so Enter does nothing.
        assert!(pages[1]
            .content
            .rows
            .iter()
            .all(|row| row.action == MenuRowAction::ReadOnly));
        for page in &pages {
            assert_eq!(page.content.presentation.surface, MenuSurface::FeatureOwned);
            assert!(!page.content.presentation.retain_root_backdrop);
            assert!(page.content.rows.iter().all(|row| row.help.is_empty()));
        }
    }

    #[test]
    fn only_the_first_request_opens_and_every_list_ends_with_return() {
        let tree = SupportTree::parse(TREE.as_bytes()).unwrap();
        let pages = support_pages(&tree, "Go back.", "Return.");
        assert_eq!(pages.len(), 2);
        let list = &pages[0];
        assert_eq!(
            labels(list),
            ["First request.", "Second request.", "Return."]
        );
        assert_eq!(
            list.content.rows[0].action,
            MenuRowAction::OpenPage(support_page(1))
        );
        assert_eq!(list.content.rows[1].action, MenuRowAction::ReadOnly);
        assert_eq!(list.content.rows[2].action, MenuRowAction::ClosePage);
        assert_eq!(list.drawing.bullets, [true, true, false]);
        let question = &pages[1];
        assert_eq!(labels(question), ["Yes.", "Go back.", "Return."]);
        assert_eq!(question.drawing.intro.as_deref(), Some("Have you read it?"));
        assert_eq!(question.content.rows[0].action, MenuRowAction::ReadOnly);
        assert_eq!(question.content.rows[1].action, MenuRowAction::ClosePage);
        assert_eq!(question.content.rows[2].action, MenuRowAction::ClosePage);
    }

    #[test]
    fn pages_follow_the_root_projection_and_the_data() {
        let mut app = App::new();
        app.insert_resource(HelpDeskData {
            primer: Some(primer()),
            support: SupportTree::parse(TREE.as_bytes()),
            go_back: Some("Go back.".into()),
            return_: Some("Return.".into()),
        })
        .init_resource::<MenuProviders>()
        .init_resource::<HelpDeskListPages>()
        .add_systems(Update, publish_pages);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::HelpDesk, OWNER)
            .unwrap();
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::HelpDesk, PRIMER_TOPICS)
            .is_none());
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .publish_presented(
                MenuRoute::HelpDesk,
                OWNER,
                MenuPageId::ROOT,
                content(vec![row(0, "Q&A", MenuRowAction::ReadOnly)]),
            )
            .unwrap();
        app.update();
        let providers = app.world().resource::<MenuProviders>();
        for page in [PRIMER_TOPICS, topic_page(0), SUPPORT_LIST, support_page(1)] {
            assert!(providers.projection(MenuRoute::HelpDesk, page).is_some());
        }
        providers
            .projection(MenuRoute::HelpDesk, SUPPORT_LIST)
            .unwrap();
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .clear_route(MenuRoute::HelpDesk);
        app.update();
        assert!(app
            .world()
            .resource::<MenuProviders>()
            .projection(MenuRoute::HelpDesk, SUPPORT_LIST)
            .is_none());
    }
}
