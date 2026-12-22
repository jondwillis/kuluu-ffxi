//! The quest journal pages of the Quests route: each region's Current and
//! Completed lists and the quest cards.
//!
//! The Quests root (`quests_menu`) opens the own nation's list of either kind.
//! The pages exist only once every region's s2c 0x056 bits have arrived, as
//! the reference journal waits for its ready mask
//! (docs/adoulin-assignments-research-20261202.md section F2); until then the
//! root rows open nothing. Quest names and card text come from the install's
//! quest tables. The reference lists and empty-state texts are in
//! docs/feature-census-october-quest-pages.json.
//!
//! A list follows the table's row order, not the quest ids, and drops a
//! title's leading `+` (docs/quest-journal-paired-observations-20261221.json).
//! Not modelled: the Coalition region, whose ports and titles are decoded but
//! not listed. Not observed: what a quest without a table row shows (it is
//! left out here).

use bevy::prelude::*;
use ffxi_dat::journal_metadata::{quest_area_file_id, MissionMetadataRow, MissionMetadataTable};
use kuluu_render::hud::menu_navigation::{
    MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderRow,
    MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface, MenuVerticalPolicy,
    ProviderMenuInputAvailable,
};
use kuluu_render::hud::quest_journal::{
    detail_page, list_page, region_title, QuestJournalPage, QuestJournalPresentationAvailable,
    QuestJournalView, REGIONS,
};
use kuluu_render::journal_metadata::JournalMetadataCache;
use kuluu_render::SceneState;
use kuluu_snapshot::{QuestLog, Stage, QUEST_AREA_BYTES};

use super::quests_menu::OWNER;
use crate::view_native::AppPhase;

const EMPTY_CURRENT: &str = "No current quests.";
const EMPTY_COMPLETED: &str = "No completed quests.";

/// Publishes the quest lists and cards. Without this plugin the Quests root
/// keeps its Current and Completed rows and they open nothing.
pub struct QuestJournalPlugin;

impl Plugin for QuestJournalPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuProviders>()
            .init_resource::<QuestJournalView>()
            .init_resource::<PublishedPages>()
            .add_systems(
                Update,
                publish
                    .in_set(MenuNavigationSet::Providers)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
    }
}

#[derive(Resource, Default)]
struct PublishedPages(Vec<MenuPageId>);

fn reset(mut published: ResMut<PublishedPages>, mut view: ResMut<QuestJournalView>) {
    published.0.clear();
    view.pages.clear();
}

/// Whether both kinds of every listed region have arrived.
pub fn log_ready(log: &QuestLog) -> bool {
    (0..REGIONS.len()).all(|area| log.current[area].is_some() && log.completed[area].is_some())
}

fn has(bits: &[u8; QUEST_AREA_BYTES], id: u32) -> bool {
    bits.get(id as usize / 8)
        .is_some_and(|byte| byte & (1 << (id % 8)) != 0)
}

/// The table rows of the set quest bits, one per id, in table order.
fn listed<'a>(
    table: &'a MissionMetadataTable,
    bits: &[u8; QUEST_AREA_BYTES],
) -> Vec<&'a MissionMetadataRow> {
    let mut seen = std::collections::BTreeSet::new();
    table
        .rows()
        .iter()
        .filter(|row| has(bits, row.progress_id) && !row.title.is_empty())
        .filter(|row| seen.insert(row.progress_id))
        .collect()
}

fn row_name(row: &MissionMetadataRow) -> &str {
    row.title.strip_prefix('+').unwrap_or(&row.title)
}

/// The menu content and the presentation of one page.
struct Page {
    id: MenuPageId,
    rows: Vec<MenuProviderRow>,
    drawn: QuestJournalPage,
}

fn pages<'a>(
    log: &QuestLog,
    table: impl Fn(usize) -> Option<&'a MissionMetadataTable>,
) -> Vec<Page> {
    let mut pages = Vec::new();
    for area in 0..REGIONS.len() {
        let Some(table) = table(area) else {
            continue;
        };
        for (completed, areas) in [(false, &log.current), (true, &log.completed)] {
            let quests = areas[area]
                .as_ref()
                .map_or_else(Vec::new, |bits| listed(table, bits));
            let rows = quests
                .iter()
                .map(|quest| MenuProviderRow {
                    note: None,
                    id: MenuRowId(u64::from(quest.progress_id)),
                    label: row_name(quest).into(),
                    help: String::new(),
                    enabled: true,
                    action: MenuRowAction::OpenPage(detail_page(area, quest.progress_id)),
                })
                .collect();
            pages.push(Page {
                id: list_page(completed, area),
                rows,
                drawn: QuestJournalPage::List {
                    title: region_title(completed, area),
                    empty: if completed {
                        EMPTY_COMPLETED
                    } else {
                        EMPTY_CURRENT
                    }
                    .into(),
                },
            });
            for quest in quests {
                let id = detail_page(area, quest.progress_id);
                if pages.iter().any(|page| page.id == id) {
                    continue;
                }
                pages.push(Page {
                    id,
                    rows: Vec::new(),
                    drawn: QuestJournalPage::Card {
                        name: row_name(quest).into(),
                        lines: quest
                            .detail
                            .lines()
                            .map(|line| line.trim_end().to_owned())
                            .collect(),
                    },
                });
            }
        }
    }
    pages
}

fn content(rows: Vec<MenuProviderRow>, owned: bool) -> MenuPageContent {
    MenuPageContent {
        title: "Quests".into(),
        rows,
        vertical: MenuVerticalPolicy::Wrap,
        presentation: MenuPresentation {
            surface: if owned {
                MenuSurface::FeatureOwned
            } else {
                MenuSurface::Generic
            },
            retain_root_backdrop: owned,
            ..default()
        },
    }
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    metadata: Option<Res<JournalMetadataCache>>,
    presenter: Option<Res<QuestJournalPresentationAvailable>>,
    mut published: ResMut<PublishedPages>,
    mut view: ResMut<QuestJournalView>,
    mut providers: ResMut<MenuProviders>,
    mut built: Local<Option<(QuestLog, u64, bool)>>,
) {
    let log = scene
        .as_deref()
        .map(|scene| &scene.snapshot)
        .filter(|snapshot| {
            input.is_some()
                && snapshot.stage == Stage::InZone
                && snapshot.self_char_id.is_some_and(|id| id != 0)
        })
        .map(|snapshot| &snapshot.quest_log)
        .filter(|log| log_ready(log));
    let (Some(log), Some(metadata)) = (log, metadata) else {
        *built = None;
        for page in std::mem::take(&mut published.0) {
            providers.clear_page(MenuRoute::Quests, page);
        }
        if !view.pages.is_empty() {
            view.pages.clear();
        }
        return;
    };
    let owned = presenter.is_some();
    let key = (log.clone(), metadata.generation(), owned);
    // The Quests owner clears the whole route when play stops, so republish
    // when the route lost these pages.
    let present = published
        .0
        .first()
        .is_some_and(|&page| providers.projection(MenuRoute::Quests, page).is_some());
    if built.as_ref() == Some(&key) && present {
        return;
    }
    let next = pages(log, |area| {
        let file = quest_area_file_id(u8::try_from(area).ok()?)?;
        metadata.table(file).ok()
    });
    let mut ids = Vec::with_capacity(next.len());
    let mut drawn = Vec::with_capacity(next.len());
    for page in next {
        providers
            .publish_presented(MenuRoute::Quests, OWNER, page.id, content(page.rows, owned))
            .expect("Quests owns its pages");
        ids.push(page.id);
        drawn.push((page.id, page.drawn));
    }
    for stale in published.0.iter().filter(|page| !ids.contains(page)) {
        providers.clear_page(MenuRoute::Quests, *stale);
    }
    published.0 = ids;
    view.pages = drawn;
    *built = Some(key);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[(u32, &str, &str)]) -> MissionMetadataTable {
        MissionMetadataTable::from_rows(
            55706,
            rows.iter()
                .enumerate()
                .map(|(source_row, &(id, title, detail))| MissionMetadataRow {
                    source_row: source_row as u32,
                    progress_id: id,
                    title: title.into(),
                    detail: detail.into(),
                })
                .collect(),
        )
    }

    fn bits(ids: &[u32]) -> [u8; QUEST_AREA_BYTES] {
        let mut bits = [0; QUEST_AREA_BYTES];
        for &id in ids {
            bits[id as usize / 8] |= 1 << (id % 8);
        }
        bits
    }

    fn full_log() -> QuestLog {
        let mut log = QuestLog::default();
        for area in 0..REGIONS.len() {
            log.current[area] = Some(bits(&[]));
            log.completed[area] = Some(bits(&[]));
        }
        log
    }

    fn find(pages: &[Page], id: MenuPageId) -> &Page {
        pages.iter().find(|page| page.id == id).unwrap()
    }

    fn labels(page: &Page) -> Vec<&str> {
        page.rows.iter().map(|row| row.label.as_str()).collect()
    }

    #[test]
    fn the_journal_waits_for_every_region_port() {
        let mut log = full_log();
        assert!(log_ready(&log));
        log.completed[9] = None;
        assert!(!log_ready(&log));
        log.completed[9] = Some(bits(&[]));
        log.current[10] = None;
        assert!(log_ready(&log), "Coalition is not waited for");
    }

    #[test]
    fn lists_hold_the_set_bits_in_table_order_with_a_card_each() {
        let quests = table(&[
            (9, "Ninth", "Client: B\nSummary:\n Line."),
            (4, "+Fourth", "Client: A"),
            (5, "Unset", ""),
            (8, "", ""),
        ]);
        let mut log = full_log();
        log.current[0] = Some(bits(&[4, 8, 9, 200]));
        log.completed[0] = Some(bits(&[9]));
        let built = pages(&log, |area| (area == 0).then_some(&quests));
        assert_eq!(
            labels(find(&built, list_page(false, 0))),
            ["Ninth", "Fourth"]
        );
        assert_eq!(labels(find(&built, list_page(true, 0))), ["Ninth"]);
        assert_eq!(
            find(&built, list_page(false, 0)).rows[0].action,
            MenuRowAction::OpenPage(detail_page(0, 9))
        );
        assert_eq!(
            find(&built, detail_page(0, 9)).drawn,
            QuestJournalPage::Card {
                name: "Ninth".into(),
                lines: vec!["Client: B".into(), "Summary:".into(), " Line.".into()],
            }
        );
        assert_eq!(
            built
                .iter()
                .filter(|page| page.id == detail_page(0, 9))
                .count(),
            1
        );
    }

    #[test]
    fn an_empty_list_keeps_its_title_and_empty_line() {
        let quests = table(&[(4, "Fourth", "")]);
        let built = pages(&full_log(), |_| Some(&quests));
        assert_eq!(
            built.len(),
            REGIONS.len() * 2,
            "one list per region and kind"
        );
        let page = find(&built, list_page(true, 3));
        assert!(page.rows.is_empty());
        assert_eq!(
            page.drawn,
            QuestJournalPage::List {
                title: "Jeuno: Completed Quests".into(),
                empty: EMPTY_COMPLETED.into(),
            }
        );
    }
}
