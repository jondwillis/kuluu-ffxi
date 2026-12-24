//! The Missions route: the category list and the mission pages and cards.
//!
//! The categories open a page of the same cycle the title arrows step through:
//! the nation list, then one page per expansion and add-on. A page shows the
//! current mission or its empty or refusal line, then the completed missions.
//! The rules that turn the s2c 0x056 values into rows, and the texts, are in
//! docs/mission-journal-observations-20261222.json. Titles and card text come
//! from the install's mission tables. A page opens only once the current values
//! and both completed blocks have arrived. Not listed: The Voracious
//! Resurgence, which the reference window does not reach.

use bevy::prelude::*;
use ffxi_dat::journal_metadata::{
    MissionMetadataRow, MissionMetadataTable, MISSION_METADATA_ASSETS,
};
use kuluu_render::hud::menu_navigation::{
    MenuNavigationSet, MenuPageContent, MenuPageId, MenuPresentation, MenuProviderId,
    MenuProviderRow, MenuProviders, MenuRoute, MenuRowAction, MenuRowId, MenuSurface,
    MenuVerticalPolicy, ProviderMenuInputAvailable,
};
use kuluu_render::hud::quest_journal::{
    mission_card_page, mission_page, QuestJournalPage, QuestJournalPresentationAvailable,
    QuestJournalView, MISSION_PAGES,
};
use kuluu_render::journal_metadata::JournalMetadataCache;
use kuluu_render::SceneState;
use kuluu_snapshot::{MissionCurrent, MissionLog, QuestLog, Stage, QUEST_AREA_BYTES};

use super::{InputMode, MenuKind, SlashWriters};
use crate::view_native::slash_commands::SlashOutcome;
use crate::view_native::AppPhase;

pub(super) const OWNER: MenuProviderId = MenuProviderId("missions");

/// Shift-JIS 0x8140 as the table decoder leaves it, one char per byte. Some
/// card texts start their lines with it.
const IDEOGRAPHIC_SPACE: &str = "\u{81}@";

const TITLE: &str = "Missions";
const LIST_TITLE: &str = "Search by Allegiance";
const LIST_HELP: &str = "View list of current missions.";
const NO_CURRENT: &str = "No current missions.";
const NO_COMPLETED: &str = "No completed missions.";
const NOT_ALLOWED: &str = "Not allowed under current allegiance.";

/// The category rows and the table page each opens. Nations opens the own
/// nation's page.
const CATEGORIES: [(&str, Option<usize>); 7] = [
    ("Nations", None),
    ("Zilart", Some(ZILART)),
    ("Promathia", Some(PROMATHIA)),
    ("Aht Urhgan", Some(AHT_URHGAN)),
    ("Altana", Some(WINGS)),
    ("Adoulin", Some(ADOULIN)),
    ("Add-ons", Some(RHAPSODIES)),
];

/// Indices into the mission table list.
const ZILART: usize = 3;
const PROMATHIA: usize = 4;
const ASSAULT: usize = 5;
const AHT_URHGAN: usize = 6;
const CAMPAIGN: usize = 7;
const WINGS: usize = 8;
const ADOULIN: usize = 9;
const RHAPSODIES: usize = 10;
const ACP: usize = 12;
const ASA: usize = 14;

/// The completed bits of a table in a block that holds several.
const TABLE_BITS: usize = 64;
/// The first bytes of Aht Urhgan and of Wings of the Goddess in the block they share.
const AHT_URHGAN_DONE_BYTE: usize = 0;
const WINGS_DONE_BYTE: usize = AHT_URHGAN_DONE_BYTE + TABLE_BITS / 8;
/// The Aht Urhgan quest area, whose pages also carry mission values.
const AHT_URHGAN_AREA: usize = 6;
/// The bytes of the Aht Urhgan completed quest page that hold the Assault bits.
const ASSAULT_DONE_BYTE: usize = 16;
/// The bytes of the Aht Urhgan current quest page that hold each current value.
const ASSAULT_WORD: usize = 16;
const AHT_URHGAN_WORD: usize = 20;
const WINGS_WORD: usize = 24;
const CAMPAIGN_WORD: usize = 28;
/// The rows that declined mission sets show in place of their value: Zilart
/// while its value is below the given one, the add-ons while theirs is zero.
const DECLINED_ZILART_ROW: u32 = 63;
const DECLINED_ZILART_BELOW: u32 = 4;
const DECLINED_ACP_ROW: u32 = 12;
const DECLINED_ASA_ROW: u32 = 15;
/// The Promathia ids where the story branches, each with the first id of every
/// chapter and the place of that chapter in the chapter nibbles.
const PROMATHIA_BRANCHES: [(u32, &[(u32, u32)]); 2] = [
    (325, &[(330, 0), (340, 1)]),
    (530, &[(540, 2), (550, 3), (560, 4)]),
];
/// The value a threshold page reads for "none".
const NO_MISSION: u32 = 999;
/// What a declined expansion's zero reads as: past every row.
const DECLINED_VALUE: u32 = 1000;

const DECLINED_ZILART: u16 = 1 << 0;
const DECLINED_ACP: u16 = 1 << 1;
const DECLINED_ASA: u16 = 1 << 2;
const DECLINED_PROMATHIA: u16 = 1 << 3;
const DECLINED_ADOULIN: u16 = 1 << 5;
const DECLINED_RHAPSODIES: u16 = 1 << 6;

/// The provider page a slash line opens directly. `/mission` opens the nation
/// the mission log names, and nothing before the log arrives.
pub(super) fn open_provider(
    outcome: &SlashOutcome,
    scene: &SceneState,
    slash_writers: &SlashWriters,
) -> Option<InputMode> {
    let (route, page) = match outcome {
        SlashOutcome::OpenProviderDirect { route, page } => (*route, *page),
        SlashOutcome::OpenOwnNationMissions => {
            let nation = usize::from(scene.snapshot.mission_log.current?.nation);
            (MenuRoute::Missions, mission_page(nation))
        }
        _ => return None,
    };
    slash_writers
        .provider_menu
        .open_direct(MenuKind::Provided { route, page })
}

/// Publishes the Missions route. Without this plugin the root Missions row
/// stays dim.
pub struct MissionJournalPlugin;

impl Plugin for MissionJournalPlugin {
    fn build(&self, app: &mut App) {
        crate::view_native::slash_commands::register_mission_commands(app);
        app.init_resource::<MenuProviders>()
            .init_resource::<QuestJournalView>()
            .add_systems(
                Update,
                publish
                    .in_set(MenuNavigationSet::Providers)
                    .run_if(in_state(AppPhase::InGame)),
            )
            .add_systems(OnExit(AppPhase::InGame), reset);
        app.world_mut()
            .resource_mut::<MenuProviders>()
            .register(MenuRoute::Missions, OWNER)
            .expect("Missions has one owner");
    }
}

fn reset(mut providers: ResMut<MenuProviders>, mut view: ResMut<QuestJournalView>) {
    providers.clear_route(MenuRoute::Missions);
    view.missions.clear();
}

/// The values the mission pages read, once all have arrived.
struct Progress<'a> {
    current: MissionCurrent,
    nations: &'a [u8; QUEST_AREA_BYTES],
    aht_urhgan_wings: &'a [u8; QUEST_AREA_BYTES],
    campaign: &'a [Option<[u8; QUEST_AREA_BYTES]>; 2],
    /// The Aht Urhgan current quest page: Assault, Aht Urhgan, Wings and
    /// Campaign current values in its second half.
    quest_current: &'a [u8; QUEST_AREA_BYTES],
    quest_completed: &'a [u8; QUEST_AREA_BYTES],
}

fn progress<'a>(missions: &'a MissionLog, quests: &'a QuestLog) -> Option<Progress<'a>> {
    Some(Progress {
        current: missions.current?,
        nations: missions.nations.as_ref()?,
        aht_urhgan_wings: missions.aht_urhgan_wings.as_ref()?,
        campaign: &missions.campaign,
        quest_current: quests.current[AHT_URHGAN_AREA].as_ref()?,
        quest_completed: quests.completed[AHT_URHGAN_AREA].as_ref()?,
    })
}

fn bit(bits: &[u8], index: usize) -> bool {
    bits.get(index / 8)
        .is_some_and(|byte| byte & (1 << (index % 8)) != 0)
}

fn nibble(packed: u32, at: u32) -> u32 {
    (packed >> (at * 4)) & 0xF
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Current {
    /// A row of the table.
    Row(usize),
    None,
    NotAllowed,
}

impl Progress<'_> {
    fn quest_word(&self, at: usize) -> u32 {
        let bytes = &self.quest_current[at..at + 4];
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
    }

    fn declined(&self, flag: u16) -> bool {
        self.current.declined & flag != 0
    }

    /// Adoulin and Rhapsodies: the value and whether it is the declined one.
    fn threshold(&self, table: usize) -> (u32, u16) {
        match table {
            ADOULIN => (self.current.adoulin, DECLINED_ADOULIN),
            _ => (self.current.rhapsodies, DECLINED_RHAPSODIES),
        }
    }

    fn current_row(&self, table: usize, rows: &[MissionMetadataRow]) -> Current {
        let listed = |index: u32| {
            let index = index as usize;
            if index < rows.len() {
                Current::Row(index)
            } else {
                Current::None
            }
        };
        let unless_zero = |index: u32| {
            if index == 0 {
                Current::None
            } else {
                listed(index)
            }
        };
        let now = &self.current;
        match table {
            0..=2 if usize::from(now.nation) != table => Current::NotAllowed,
            0..=2 if now.nation_mission == u16::MAX => Current::None,
            0..=2 => listed(u32::from(now.nation_mission)),
            ZILART if now.zilart == u32::from(u16::MAX) => Current::None,
            ZILART if now.zilart < DECLINED_ZILART_BELOW && self.declined(DECLINED_ZILART) => {
                listed(DECLINED_ZILART_ROW)
            }
            ZILART => listed(now.zilart),
            PROMATHIA => {
                let value = match now.promathia {
                    0 if self.declined(DECLINED_PROMATHIA) => DECLINED_VALUE,
                    value => value,
                };
                last_at_most(rows, value)
            }
            ASSAULT => unless_zero(self.quest_word(ASSAULT_WORD)),
            AHT_URHGAN => listed(self.quest_word(AHT_URHGAN_WORD)),
            WINGS => listed(self.quest_word(WINGS_WORD)),
            CAMPAIGN => unless_zero(self.quest_word(CAMPAIGN_WORD)),
            ADOULIN | RHAPSODIES => {
                let (value, flag) = self.threshold(table);
                match value {
                    NO_MISSION => Current::None,
                    0 if self.declined(flag) => last_at_most(rows, DECLINED_VALUE),
                    value => last_at_most(rows, value),
                }
            }
            ACP..=ASA => {
                let value = nibble(u32::from(now.addons), (table - ACP) as u32);
                match (table, value) {
                    (ACP, 0) if self.declined(DECLINED_ACP) => listed(DECLINED_ACP_ROW),
                    (ASA, 0) if self.declined(DECLINED_ASA) => listed(DECLINED_ASA_ROW),
                    _ => listed(value),
                }
            }
            _ => Current::None,
        }
    }

    fn completed(&self, table: usize, rows: &[MissionMetadataRow], index: usize) -> bool {
        match table {
            0..=ZILART => index < TABLE_BITS && bit(self.nations, table * TABLE_BITS + index),
            PROMATHIA => self.promathia_completed(rows[index].progress_id),
            ASSAULT => bit(&self.quest_completed[ASSAULT_DONE_BYTE..], index),
            AHT_URHGAN | WINGS => {
                let first = match table {
                    AHT_URHGAN => AHT_URHGAN_DONE_BYTE,
                    _ => WINGS_DONE_BYTE,
                };
                index < TABLE_BITS && bit(&self.aht_urhgan_wings[first..], index)
            }
            CAMPAIGN => {
                let half = QUEST_AREA_BYTES * 8;
                self.campaign
                    .get(index / half)
                    .and_then(|block| block.as_ref())
                    .is_some_and(|block| bit(block, index % half))
            }
            ADOULIN | RHAPSODIES => rows
                .get(index + 1)
                .is_some_and(|next| next.progress_id <= self.threshold(table).0),
            ACP..=ASA => {
                index < nibble(u32::from(self.current.addons), (table - ACP) as u32) as usize
            }
            _ => false,
        }
    }

    /// Ids up to the current value are done. At the two chapter branch ids the
    /// chapter rows count from the chapter nibbles instead.
    fn promathia_completed(&self, id: u32) -> bool {
        let value = self.current.promathia;
        let mut chapters = PROMATHIA_BRANCHES
            .iter()
            .filter(|(branch, _)| *branch == value)
            .flat_map(|(_, chapters)| *chapters);
        id <= value
            || chapters.any(|&(first, at)| {
                id >= first && id - first <= nibble(self.current.promathia_chapters, at)
            })
    }
}

/// The row with exactly `value`, else the last row with the largest id below it.
fn last_at_most(rows: &[MissionMetadataRow], value: u32) -> Current {
    let mut best: Option<usize> = None;
    for (index, row) in rows.iter().enumerate() {
        if row.progress_id <= value
            && best.is_none_or(|best| rows[best].progress_id <= row.progress_id)
        {
            best = Some(index);
        }
    }
    best.map_or(Current::None, Current::Row)
}

/// The title as drawn and its indent steps: a pair of leading underscores is
/// one step and is not drawn.
fn title(row: &MissionMetadataRow) -> (&str, u8) {
    let shown = row.title.trim_start_matches('_');
    let underscores = row.title.len() - shown.len();
    (shown, underscores.div_ceil(2) as u8)
}

struct Page {
    id: MenuPageId,
    rows: Vec<MenuProviderRow>,
    drawn: QuestJournalPage,
}

fn row(id: u64, label: &str, action: MenuRowAction) -> MenuProviderRow {
    MenuProviderRow {
        note: None,
        id: MenuRowId(id),
        label: label.into(),
        help: String::new(),
        enabled: true,
        action,
    }
}

fn card(table: usize, entry: &MissionMetadataRow) -> Page {
    Page {
        id: mission_card_page(table, entry.source_row),
        rows: Vec::new(),
        drawn: QuestJournalPage::Card {
            name: title(entry).0.into(),
            lines: entry
                .detail
                .lines()
                .map(|line| line.replace(IDEOGRAPHIC_SPACE, " ").trim_end().to_owned())
                .collect(),
        },
    }
}

fn pages<'a>(
    progress: &Progress,
    table: impl Fn(usize) -> Option<&'a MissionMetadataTable>,
) -> Vec<Page> {
    let mut pages = Vec::new();
    for (index, name) in MISSION_PAGES {
        let Some(table) = table(index) else {
            continue;
        };
        let entries = table.rows();
        let open = |entry: &MissionMetadataRow| {
            MenuRowAction::OpenPage(mission_card_page(index, entry.source_row))
        };
        let mut cards = Vec::new();
        let (line, current_orb) = match progress.current_row(index, entries) {
            Current::Row(at) => {
                let entry = &entries[at];
                cards.push(card(index, entry));
                (row(0, title(entry).0, open(entry)), true)
            }
            Current::None => (row(0, NO_CURRENT, MenuRowAction::ReadOnly), false),
            Current::NotAllowed => (row(0, NOT_ALLOWED, MenuRowAction::ReadOnly), false),
        };
        let mut rows = vec![line];
        let mut indents = Vec::new();
        for (at, entry) in entries.iter().enumerate() {
            if entry.title.is_empty() || !progress.completed(index, entries, at) {
                continue;
            }
            let (shown, steps) = title(entry);
            rows.push(row(u64::from(entry.source_row) + 1, shown, open(entry)));
            indents.push(steps);
            cards.push(card(index, entry));
        }
        pages.push(Page {
            id: mission_page(index),
            rows,
            drawn: QuestJournalPage::Missions {
                title: name.into(),
                current_orb,
                indents,
                empty_completed: NO_COMPLETED.into(),
            },
        });
        for card in cards {
            if !pages.iter().any(|page: &Page| page.id == card.id) {
                pages.push(card);
            }
        }
    }
    pages
}

/// The category list. A category opens its page once the pages exist.
fn category_list(nation: Option<u8>) -> MenuPageContent {
    let rows = CATEGORIES
        .iter()
        .enumerate()
        .map(|(at, &(label, table))| {
            let table = table.or(nation.map(usize::from));
            let mut entry = row(
                at as u64,
                label,
                table.map_or(MenuRowAction::ReadOnly, |table| {
                    MenuRowAction::OpenPage(mission_page(table))
                }),
            );
            entry.help = LIST_HELP.into();
            entry
        })
        .collect();
    MenuPageContent {
        title: LIST_TITLE.into(),
        rows,
        vertical: MenuVerticalPolicy::Wrap,
        presentation: MenuPresentation {
            untitled_list: true,
            sideways: None,
            ..default()
        },
    }
}

fn content(rows: Vec<MenuProviderRow>, owned: bool) -> MenuPageContent {
    MenuPageContent {
        title: TITLE.into(),
        rows,
        vertical: MenuVerticalPolicy::Wrap,
        presentation: MenuPresentation {
            surface: if owned {
                MenuSurface::FeatureOwned
            } else {
                MenuSurface::Generic
            },
            retain_root_backdrop: owned,
            retain_route_root: owned,
            ..default()
        },
    }
}

#[derive(Default, PartialEq)]
struct Built {
    missions: MissionLog,
    quests: QuestLog,
    generation: u64,
    owned: bool,
}

fn publish(
    scene: Option<Res<SceneState>>,
    input: Option<Res<ProviderMenuInputAvailable>>,
    metadata: Option<Res<JournalMetadataCache>>,
    presenter: Option<Res<QuestJournalPresentationAvailable>>,
    mut view: ResMut<QuestJournalView>,
    mut providers: ResMut<MenuProviders>,
    mut built: Local<Option<Built>>,
) {
    let snapshot = scene
        .as_deref()
        .map(|scene| &scene.snapshot)
        .filter(|snapshot| {
            input.is_some()
                && snapshot.stage == Stage::InZone
                && snapshot.self_char_id.is_some_and(|id| id != 0)
        });
    let (Some(snapshot), Some(metadata)) = (snapshot, metadata) else {
        *built = None;
        providers.clear_route(MenuRoute::Missions);
        if !view.missions.is_empty() {
            view.missions.clear();
        }
        return;
    };
    let key = Built {
        missions: snapshot.mission_log.clone(),
        quests: snapshot.quest_log.clone(),
        generation: metadata.generation(),
        owned: presenter.is_some(),
    };
    if built.as_ref() == Some(&key) && providers.root_ready(MenuRoute::Missions) {
        return;
    }
    providers.clear_route(MenuRoute::Missions);
    let next = progress(&key.missions, &key.quests).map_or_else(Vec::new, |progress| {
        pages(&progress, |table| {
            metadata
                .table(MISSION_METADATA_ASSETS.get(table)?.file_id)
                .ok()
        })
    });
    let nation = key.missions.current.map(|current| current.nation);
    providers
        .publish_presented(
            MenuRoute::Missions,
            OWNER,
            MenuPageId::ROOT,
            category_list(nation),
        )
        .expect("Missions owns its pages");
    let mut drawn = Vec::with_capacity(next.len());
    for page in next {
        providers
            .publish_presented(
                MenuRoute::Missions,
                OWNER,
                page.id,
                content(page.rows, key.owned),
            )
            .expect("Missions owns its pages");
        drawn.push((page.id, page.drawn));
    }
    view.missions = drawn;
    *built = Some(key);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(rows: &[(u32, &str)]) -> MissionMetadataTable {
        MissionMetadataTable::from_rows(
            55715,
            rows.iter()
                .enumerate()
                .map(|(source_row, &(id, title))| MissionMetadataRow {
                    source_row: source_row as u32,
                    progress_id: id,
                    title: title.into(),
                    detail: "Mission Orders:\n Line.".into(),
                })
                .collect(),
        )
    }

    fn logs(current: MissionCurrent) -> (MissionLog, QuestLog) {
        let missions = MissionLog {
            current: Some(current),
            nations: Some([0; QUEST_AREA_BYTES]),
            aht_urhgan_wings: Some([0; QUEST_AREA_BYTES]),
            campaign: Default::default(),
        };
        let mut quests = QuestLog::default();
        quests.current[AHT_URHGAN_AREA] = Some([0; QUEST_AREA_BYTES]);
        quests.completed[AHT_URHGAN_AREA] = Some([0; QUEST_AREA_BYTES]);
        (missions, quests)
    }

    fn built(
        missions: &MissionLog,
        quests: &QuestLog,
        index: usize,
        entries: &MissionMetadataTable,
    ) -> (Vec<String>, QuestJournalPage) {
        let progress = progress(missions, quests).unwrap();
        let page = pages(&progress, |table| (table == index).then_some(entries))
            .into_iter()
            .find(|page| page.id == mission_page(index))
            .unwrap();
        (
            page.rows.into_iter().map(|row| row.label).collect(),
            page.drawn,
        )
    }

    #[test]
    fn a_nation_page_lists_its_bits_and_refuses_another_nation() {
        let entries = table(&[(0, "Smash"), (1, "Hunt"), (2, "Drill")]);
        let (mut missions, quests) = logs(MissionCurrent {
            nation: 1,
            nation_mission: 2,
            ..Default::default()
        });
        let mut done = [0; QUEST_AREA_BYTES];
        done[0] = 0b1;
        done[8] = 0b10;
        missions.nations = Some(done);
        assert_eq!(built(&missions, &quests, 1, &entries).0, ["Drill", "Hunt"]);
        assert_eq!(
            built(&missions, &quests, 0, &entries).0,
            [NOT_ALLOWED, "Smash"]
        );
    }

    #[test]
    fn a_threshold_page_takes_the_last_reached_row_and_indents_the_done_ones() {
        let entries = table(&[
            (0, "Start"),
            (110, "Chapter"),
            (110, "__Resonance"),
            (111, "__Emissary"),
            (112, "__Free"),
        ]);
        let (missions, quests) = logs(MissionCurrent {
            rhapsodies: 111,
            ..Default::default()
        });
        let (labels, drawn) = built(&missions, &quests, RHAPSODIES, &entries);
        assert_eq!(labels, ["Emissary", "Start", "Chapter", "Resonance"]);
        let QuestJournalPage::Missions { indents, .. } = drawn else {
            panic!("mission page");
        };
        assert_eq!(indents, [0, 0, 1]);
    }

    #[test]
    fn promathia_reads_ids_and_its_current_counts_as_done() {
        let entries = table(&[(101, "Flames"), (110, "Rites")]);
        let (missions, quests) = logs(MissionCurrent {
            promathia: 101,
            ..Default::default()
        });
        assert_eq!(
            built(&missions, &quests, PROMATHIA, &entries).0,
            ["Flames", "Flames"]
        );
    }

    #[test]
    fn row_valued_pages_differ_on_zero() {
        let entries = table(&[(0, "First"), (1, "Second")]);
        let (missions, quests) = logs(MissionCurrent {
            zilart: u32::from(u16::MAX),
            ..Default::default()
        });
        for (index, expected) in [
            (ZILART, NO_CURRENT),
            (ASSAULT, NO_CURRENT),
            (CAMPAIGN, NO_CURRENT),
            (AHT_URHGAN, "First"),
            (WINGS, "First"),
            (ASA, "First"),
        ] {
            assert_eq!(built(&missions, &quests, index, &entries).0, [expected]);
        }
    }

    #[test]
    fn nations_opens_the_own_nation_and_waits_for_it() {
        let unknown = category_list(None);
        assert_eq!(unknown.rows.len(), CATEGORIES.len());
        assert_eq!(unknown.rows[0].action, MenuRowAction::ReadOnly);
        assert_eq!(
            category_list(Some(2)).rows[0].action,
            MenuRowAction::OpenPage(mission_page(2))
        );
    }
}
