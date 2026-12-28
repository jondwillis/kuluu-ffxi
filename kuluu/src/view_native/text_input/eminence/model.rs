//! Typed state of the Records of Eminence branch, without Bevy UI.
//!
//! The rows and the detail come from the install's objective and category
//! tables (ffxi_dat files 55672 and 55673) and the session's s2c 0x110,
//! 0x111 and 0x112 state. docs/roe-data-sources-20261215.md records the
//! sources; docs/roe-observations.json records the reference route.

use bevy::prelude::*;
use ffxi_dat::roe_category::{RoeCategoryTree, RoeChildKey, RoeState as RoeConditions};
use ffxi_dat::roe_objective::{RoeObjective, RoeObjectiveTable};
use kuluu_render::hud::menu_navigation::{MenuActionId, MenuPageId, MenuRowAction, MenuRowId};
use kuluu_render::hud::vanabout_detail::{DetailQuestion, DetailState};
use kuluu_render::hud::vanabout_list::{VanaboutListRow, VanaboutRowClass};
use kuluu_snapshot::{RoeActiveLog, SceneSnapshot};

/// The RoE Current list.
pub const CURRENT_PAGE: MenuPageId = MenuPageId(6);
/// The Yes | No prompt level under an objective detail.
pub const DETAIL_PAGE: MenuPageId = MenuPageId(7);
/// Category pages are this base plus the category key.
const CATEGORY_PAGE_BASE: u64 = 0x1_0000;

/// The title bar of every RoE level (77.DAT entry 133).
pub const TITLE: &str = "RoE";
/// The heading of the category tree root when its record has no name
/// (77.DAT entry 110).
pub const OBJECTIVE_LIST: &str = "Objective List";
/// The heading of the Current list, before its count.
const CURRENT: &str = "Current";
/// The text of an empty Current list.
pub const NO_CURRENT: &str = "No current objectives.";
/// The menu label table (`ffxi_dat::menu_text::MENU_LABEL_FILE_ID`) entry of
/// the line an Objective List category with no rows draws.
pub const EMPTY_CATEGORY_ENTRY: u16 = 135;

/// The line of an empty category, read from [`EMPTY_CATEGORY_ENTRY`]. The
/// default is for an install without the table.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct EmptyCategoryText(pub String);

impl Default for EmptyCategoryText {
    fn default() -> Self {
        Self("No objectives are available at this time.".into())
    }
}

/// The slots a character can fill; the denominator of `Current n/30`.
pub const CURRENT_LIMIT: usize = RoeActiveLog::SET_SLOTS;

pub const YES: MenuRowId = MenuRowId(701);
pub const NO: MenuRowId = MenuRowId(702);
pub const YES_CURSOR: usize = 0;
pub const NO_CURSOR: usize = 1;

/// The page of the category with `key`.
pub fn category_page(key: u16) -> MenuPageId {
    MenuPageId(CATEGORY_PAGE_BASE + u64::from(key))
}

/// The category key of a category page.
pub fn page_category(page: MenuPageId) -> Option<u16> {
    page.0
        .checked_sub(CATEGORY_PAGE_BASE)
        .and_then(|key| u16::try_from(key).ok())
}

/// The pages the Quests root opens, present while the branch is installed.
/// Without it the root's Records of Eminence rows stay read-only.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct EminenceEntry {
    pub current: MenuPageId,
    pub objective_list: MenuPageId,
}

/// The install's category tree. Empty when the install's file is unavailable.
#[derive(Resource, Default)]
pub struct RoeCategories(pub RoeCategoryTree);

/// A confirmed request, sent as c2s 0x10C, 0x10D or 0x10E.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum EminenceRequest {
    Set(u16),
    Remove(u16),
    Claim(u16),
}

/// Where the objective stands for the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectiveStatus {
    /// In the log with this count. `fixed` marks slot 63 or 42, which the
    /// player neither sets nor removes.
    Current { count: u32, fixed: bool },
    /// Not in the log and completed, and not repeatable.
    Done,
    /// Not in the log. `full` when slots 0 to 29 hold no free slot.
    Available { full: bool },
}

impl ObjectiveStatus {
    pub fn of(snapshot: &SceneSnapshot, objective: &RoeObjective) -> Self {
        let current = snapshot.roe_active_log.as_ref().and_then(|log| {
            log.current_slots()
                .into_iter()
                .find(|(_, slot)| slot.id == objective.id)
        });
        match current {
            Some((index, slot)) => Self::Current {
                count: slot.count,
                fixed: index >= RoeActiveLog::SET_SLOTS,
            },
            None if !objective.repeatable && snapshot.roe.is_completed(objective.id) => Self::Done,
            None => Self::Available {
                full: set_count(snapshot) >= CURRENT_LIMIT,
            },
        }
    }

    /// How the detail pane draws the title and mark.
    pub fn detail_state(self, required: u32) -> DetailState {
        match self {
            Self::Current { count, .. } if count >= required => DetailState::Claimable,
            Self::Current { .. } => DetailState::InLog,
            Self::Done => DetailState::Done,
            Self::Available { .. } => DetailState::Plain,
        }
    }

    /// The count a list row or the detail shows. A completed objective reads
    /// full, as in docs/feature-census-october-first-objective.json.
    pub fn count(self, required: u32) -> u32 {
        match self {
            Self::Current { count, .. } => count,
            Self::Done => required,
            Self::Available { .. } => 0,
        }
    }
}

/// The objectives in slots 0 to 29, the ones the player set. Slots 63 and
/// 42 are listed in Current but do not fill the 30 slots.
pub fn set_count(snapshot: &SceneSnapshot) -> usize {
    snapshot.roe_active_log.as_ref().map_or(0, |log| {
        log.current_slots()
            .iter()
            .filter(|(index, _)| *index < RoeActiveLog::SET_SLOTS)
            .count()
    })
}

/// The question Enter on an objective row asks. The first Enter opens the
/// detail with it. The select rules are in
/// docs/roe-data-sources-20261215.md: on the Current list a completable
/// objective asks to claim and another asks to remove; slot 63 and 42
/// objectives and a full log ask nothing. The Objective List offers only
/// Set, so an objective already in the log asks nothing there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offer {
    pub question: Option<DetailQuestion>,
}

impl Offer {
    pub fn of(status: ObjectiveStatus, required: u32, list_page: MenuPageId) -> Self {
        let on_current_list = list_page == CURRENT_PAGE;
        let question = match status {
            ObjectiveStatus::Current { .. } if !on_current_list => None,
            ObjectiveStatus::Current { count, .. } if count >= required => {
                Some(DetailQuestion::Claim)
            }
            ObjectiveStatus::Current { fixed: true, .. }
            | ObjectiveStatus::Done
            | ObjectiveStatus::Available { full: true } => None,
            ObjectiveStatus::Current { .. } => Some(DetailQuestion::Remove),
            ObjectiveStatus::Available { full: false } => Some(DetailQuestion::Set),
        };
        Self { question }
    }
}

/// The prompt cursor when a question opens: No for a removal, Yes otherwise.
pub fn default_cursor(question: DetailQuestion) -> usize {
    match question {
        DetailQuestion::Remove | DetailQuestion::Reset | DetailQuestion::Hold => NO_CURSOR,
        DetailQuestion::Set | DetailQuestion::Claim => YES_CURSOR,
    }
}

/// The request that Yes sends for a question.
pub fn request(question: DetailQuestion, id: u16) -> Option<EminenceRequest> {
    match question {
        DetailQuestion::Set => Some(EminenceRequest::Set(id)),
        DetailQuestion::Remove | DetailQuestion::Reset => Some(EminenceRequest::Remove(id)),
        DetailQuestion::Claim => Some(EminenceRequest::Claim(id)),
        DetailQuestion::Hold => None,
    }
}

/// The reward line after `Rewards:`. Sparks and EXP were observed; the
/// capacity and accolade words use the 77.DAT labels ` CAP` and ` Acc.`.
pub fn rewards_text(objective: &RoeObjective) -> String {
    [
        (objective.sparks, "Spa."),
        (objective.exp, "EXP"),
        (objective.capacity_points, "CAP"),
        (objective.accolades, "Acc."),
    ]
    .into_iter()
    .filter(|(value, _)| *value > 0)
    .map(|(value, label)| format!("{value} {label}"))
    .collect::<Vec<_>>()
    .join(" ")
}

/// One drawn list row and its menu row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRow {
    pub view: VanaboutListRow,
    pub id: MenuRowId,
    pub action: MenuRowAction,
}

/// One list page: its heading and rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListPage {
    pub heading: String,
    /// The count the heading line shows in its own column.
    pub count: Option<String>,
    pub rows: Vec<ListRow>,
    pub empty: Option<String>,
}

impl ListPage {
    pub fn objective(&self, id: u16) -> Option<&ListRow> {
        self.rows
            .iter()
            .find(|row| row.action == MenuRowAction::Domain(MenuActionId(u64::from(id))))
    }
}

fn objective_row(objective: &RoeObjective, status: ObjectiveStatus, completed: bool) -> ListRow {
    let count = status.count(objective.required);
    let class = if matches!(status, ObjectiveStatus::Current { .. }) && count >= objective.required
    {
        VanaboutRowClass::Completable
    } else if status == ObjectiveStatus::Done {
        VanaboutRowClass::Done
    } else {
        VanaboutRowClass::InLog
    };
    ListRow {
        view: VanaboutListRow {
            slot: 0,
            id: objective.id,
            name: Some(objective.name.clone()),
            count,
            required: Some(objective.required),
            removable: false,
            class,
            record_dot: completed || class == VanaboutRowClass::Completable,
        },
        id: MenuRowId(u64::from(objective.id)),
        action: MenuRowAction::Domain(MenuActionId(u64::from(objective.id))),
    }
}

/// The Current list: slot 63, slot 42, then slots 0 to 29, each with a
/// known objective.
pub fn current_page(snapshot: &SceneSnapshot, objectives: &RoeObjectiveTable) -> ListPage {
    let slots = snapshot
        .roe_active_log
        .as_ref()
        .map(RoeActiveLog::current_slots)
        .unwrap_or_default();
    let rows = slots
        .iter()
        .filter_map(|(index, slot)| {
            let objective = objectives.get(slot.id)?;
            let fixed = *index >= RoeActiveLog::SET_SLOTS;
            Some(objective_row(
                objective,
                ObjectiveStatus::Current {
                    count: slot.count,
                    fixed,
                },
                snapshot.roe.is_completed(objective.id),
            ))
        })
        .collect();
    ListPage {
        heading: CURRENT.into(),
        count: Some(format!("{}/{CURRENT_LIMIT}", slots.len())),
        rows,
        empty: Some(NO_CURRENT.into()),
    }
}

/// The condition state of the category tree for this player.
pub fn conditions(snapshot: &SceneSnapshot) -> RoeConditions {
    RoeConditions {
        completed: snapshot.roe.completed.clone(),
        job_levels: snapshot.job_levels.clone(),
        ..RoeConditions::default()
    }
}

/// Every category page reachable from the root through visible children.
pub fn category_pages(
    snapshot: &SceneSnapshot,
    tree: &RoeCategoryTree,
    objectives: &RoeObjectiveTable,
) -> Vec<(MenuPageId, ListPage)> {
    let state = conditions(snapshot);
    let mut pages = Vec::new();
    let mut pending = vec![ffxi_dat::roe_category::ROE_ROOT_KEY];
    while let Some(key) = pending.pop() {
        let Some(category) = tree.get(key) else {
            continue;
        };
        if pages.iter().any(|(page, _)| *page == category_page(key)) {
            continue;
        }
        let mut rows = Vec::new();
        for child in category.visible_children(&state) {
            match child.key {
                RoeChildKey::Category(child_key) => {
                    let Some(child) = tree.get(child_key) else {
                        continue;
                    };
                    pending.push(child_key);
                    rows.push(ListRow {
                        view: VanaboutListRow {
                            slot: 0,
                            id: child_key,
                            name: Some(child.name.clone()),
                            count: 0,
                            required: None,
                            removable: false,
                            class: VanaboutRowClass::Category,
                            record_dot: false,
                        },
                        id: MenuRowId(CATEGORY_PAGE_BASE + u64::from(child_key)),
                        action: MenuRowAction::OpenPage(category_page(child_key)),
                    });
                }
                RoeChildKey::Objective(id) => {
                    if let Some(objective) = objectives.get(id) {
                        rows.push(objective_row(
                            objective,
                            ObjectiveStatus::of(snapshot, objective),
                            snapshot.roe.is_completed(id),
                        ));
                    }
                }
                RoeChildKey::Unresearched(_) => {}
            }
        }
        // A key that repeats among the children keeps only its first row.
        let mut seen = std::collections::BTreeSet::new();
        rows.retain(|row| seen.insert(row.id));
        pages.push((
            category_page(key),
            ListPage {
                heading: if category.name.is_empty() && key == ffxi_dat::roe_category::ROE_ROOT_KEY
                {
                    OBJECTIVE_LIST.into()
                } else {
                    category.name.clone()
                },
                count: None,
                rows,
                empty: None,
            },
        ));
    }
    pages
}
