use crate::hud::style::pt;
use bevy::prelude::*;

use crate::hud::overlay::ActiveOverlay;
use crate::hud::style::{self, theme};
use crate::snapshot::SceneState;

#[derive(Debug, Clone, Copy)]
pub struct StatusEntry {
    pub kind: StatusEntryKind,
    pub label: &'static str,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusEntryKind {
    Profile,
    JobLevels,
    MasterLevels,
    CombatSkill,
    MagicSkill,
    CraftSkill,
    Currencies,
    Currencies2,
    Unity,
    PlayTime,
    MeritPoints,
    JobPoints,
    AlterEgoPoints,
}

pub const STATUS_ENTRIES: &[StatusEntry] = &[
    StatusEntry {
        kind: StatusEntryKind::Profile,
        label: "Profile",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::JobLevels,
        label: "Job Levels",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::MasterLevels,
        label: "Master Levels",
        enabled: false,
    },
    StatusEntry {
        kind: StatusEntryKind::CombatSkill,
        label: "Combat Skl.",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::MagicSkill,
        label: "Magic Skl.",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::CraftSkill,
        label: "Craft Skl.",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::Currencies,
        label: "Currencies",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::Currencies2,
        label: "Currencies 2",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::Unity,
        label: "Unity",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::PlayTime,
        label: "Play Time",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::MeritPoints,
        label: "Merit Points",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::JobPoints,
        label: "Job Points",
        enabled: true,
    },
    StatusEntry {
        kind: StatusEntryKind::AlterEgoPoints,
        label: "Alter Ego Points",
        enabled: false,
    },
];

/// Main jobs without a magic skill (JOBTYPE ids): WAR, MNK, THF, BST, RNG,
/// SAM, DRG, COR, PUP, DNC.
const NO_MAGIC_JOBS: &[u8] = &[1, 2, 6, 9, 11, 12, 14, 17, 18, 19];

/// Rows the reference draws dim: the
/// disabled screens, and Magic Skl. for a main job without magic. Only a WAR
/// main was observed; the sub-job case is unobserved.
pub fn status_entry_dimmed(entry: &StatusEntry, snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    if entry.kind == StatusEntryKind::MasterLevels {
        return !master_levels_open(snap);
    }
    if entry.kind == StatusEntryKind::MeritPoints {
        return !merit_points_open(snap);
    }
    if entry.kind == StatusEntryKind::JobPoints {
        return !job_points_open(snap);
    }
    !entry.enabled
        || (entry.kind == StatusEntryKind::MagicSkill && NO_MAGIC_JOBS.contains(&snap.main_job))
}

/// s2c 0x061 unlocked master levels and the main job is level 99 (the
/// reference enables the row on exactly these two conditions).
pub fn master_levels_open(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    snap.stats
        .as_ref()
        .is_some_and(|stats| stats.master_levels_unlocked())
        && crate::snapshot::self_jobs(snap).is_some_and(|jobs| jobs.main_level >= 99)
}

/// Key item Limit Breaker: the reference enables Merit Points while the
/// player holds it (docs/merit-job-master-level-register-20261213.md).
pub const KEY_ITEM_LIMIT_BREAKER: u16 = 606;
/// Key item Job Breaker: the reference enables Job Points while the player
/// holds it.
pub const KEY_ITEM_JOB_BREAKER: u16 = 2544;

pub fn merit_points_open(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    snap.key_items.contains(&KEY_ITEM_LIMIT_BREAKER)
}

pub fn job_points_open(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    snap.key_items.contains(&KEY_ITEM_JOB_BREAKER)
}

pub fn status_entry_count() -> usize {
    STATUS_ENTRIES.len()
}

pub const PRIMARY_ATTRS: &[&str] = &["STR", "DEX", "VIT", "AGI", "INT", "MND", "CHR"];

/// The Status page shown beside the Status list, if any.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StatusPageOpen {
    #[default]
    None,
    Profile,
    /// Opened by Enter on Job Levels; the Status list keeps the cursor and
    /// Escape closes only this panel.
    JobLevels,
    /// Opened by Enter on Combat Skl. or Craft Skl. like Job Levels
    /// (kuluu-next-zdd.9.1). Escape closing only the panel is unobserved.
    CombatSkills,
    CraftSkills,
    /// Opened by Enter on Master Levels once s2c 0x061 unlocks it.
    MasterLevels,
}

/// A Status page cannot outlive the Status list: closing or replacing the
/// menu by any route clears it.
pub fn close_status_page_outside_status(
    mode: Res<crate::input_mode::InputMode>,
    mut page: ResMut<StatusPageOpen>,
) {
    let status_open = match &*mode {
        crate::input_mode::InputMode::Menu(stack) => stack
            .levels
            .iter()
            .any(|l| l.kind == crate::input_mode::MenuKind::Status),
        _ => false,
    };
    if !status_open && *page != StatusPageOpen::None {
        *page = StatusPageOpen::None;
    }
}

pub(crate) fn job_abbrev(job_id: u8) -> String {
    if job_id == 0 {
        return "---".to_string();
    }
    // Canonical 3-letter code from LSB (2 → "MNK"); truncating "Monk" gives "MON".
    match ffxi_vocab::job_names::abbrev(job_id as u16) {
        Some(code) => code.to_string(),
        None => format!("J{job_id}"),
    }
}

pub fn play_time_chat_line(snap: &kuluu_snapshot::SceneSnapshot) -> String {
    let total = snap
        .play_time_total_s(kuluu_snapshot::recast_now_unix())
        .unwrap_or(snap.play_time_s);
    let days = total / 86_400;
    let hours = (total % 86_400) / 3_600;
    let mins = (total % 3_600) / 60;
    if days > 0 {
        format!("Play time: {days}d {hours}h {mins}m")
    } else if hours > 0 {
        format!("Play time: {hours}h {mins}m")
    } else {
        format!("Play time: {mins}m")
    }
}

pub fn status_entries_for(_overlay: &ActiveOverlay) -> &'static [StatusEntry] {
    STATUS_ENTRIES
}

#[derive(Debug, Clone)]
pub struct JobLevelRow {
    pub job_id: u8,
    pub name: &'static str,
    pub level: u8,
}

pub fn job_level_rows(overlay: &ActiveOverlay, levels: &[(u8, u8)]) -> Vec<JobLevelRow> {
    levels
        .iter()
        .filter(|(job_id, _)| overlay.0.job_allowed(*job_id))
        .filter_map(|&(job_id, level)| {
            ffxi_vocab::job_names::lookup(job_id as u16).map(|name| JobLevelRow {
                job_id,
                name,
                level,
            })
        })
        .collect()
}

/// Most rows a Status page lists: 22 jobs or 19 combat skills two per row.
const STATUS_PAGE_ROWS: usize = 11;
/// Cells per row: (name, value) twice, or (name, -, rank, level) for crafts.
const STATUS_PAGE_SLOTS: usize = 4;

#[derive(Component)]
pub struct StatusPagePanel;

#[derive(Component)]
pub struct StatusPageTitle;

/// One panel row; rows past the listed entries are hidden so the frame's row
/// gap does not pad the bottom.
#[derive(Component)]
pub struct StatusPageRow(pub usize);

#[derive(Component)]
pub struct StatusPageCell {
    pub row: usize,
    pub slot: usize,
}

/// Reference frames: a titled panel under the help bar, aligned with its
/// text segment, beside the Status list.
/// Draws the Status pages beside the Status list from [`StatusPageOpen`] and
/// the snapshot. The HUD keeps the page selection, so omitting this plugin
/// leaves the Status menu navigable without the side panel.
pub struct StatusPresentationPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl StatusPresentationPlugin {
    /// `schedule` spawns the panel; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for StatusPresentationPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(self.spawn_schedule, spawn_status_page_panel)
            .add_systems(
                Update,
                update_status_page_panel.after(close_status_page_outside_status),
            );
    }
}

pub fn spawn_status_page_panel(mut commands: Commands) {
    let (mut node, bg, border) = style::window_frame();
    node.flex_direction = FlexDirection::Column;
    node.display = Display::None;
    commands
        .spawn((
            crate::components::InGameEntity,
            StatusPagePanel,
            // Beside the Status window.
            crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::LeftStack).order(1),
            crate::hud::chrome::PanelChrome::PLAIN,
            node,
            bg,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                StatusPageTitle,
                Text::new(""),
                style::text_font(14.0),
                TextColor(theme::TITLE),
            ));
            for row in 0..STATUS_PAGE_ROWS {
                p.spawn((
                    StatusPageRow(row),
                    Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: pt(12.0),
                        ..default()
                    },
                ))
                .with_children(|r| {
                    for slot in 0..STATUS_PAGE_SLOTS {
                        let justify = if slot % 2 == 1 {
                            Justify::Right
                        } else {
                            Justify::Left
                        };
                        r.spawn((
                            StatusPageCell { row, slot },
                            Node::default(),
                            Text::new(""),
                            TextLayout::justify(justify),
                            style::text_font(13.0),
                            TextColor(theme::TEXT),
                        ));
                    }
                });
            }
        });
}

/// Jobs with a level, in job-id order. The reference lists the six starter
/// jobs at level 1; how locked jobs appear is unobserved.
pub fn job_level_entries(
    snap: &kuluu_snapshot::SceneSnapshot,
    overlay: &ActiveOverlay,
) -> Vec<JobLevelRow> {
    let levels: Vec<(u8, u8)> = snap
        .job_levels
        .iter()
        .enumerate()
        .skip(1)
        .filter(|&(_, &level)| level > 0)
        .map(|(job, &level)| (job as u8, level))
        .collect();
    job_level_rows(overlay, &levels)
}

/// Combat skill ids in the order the reference lists them (skill id order).
const COMBAT_SKILL_IDS: [u8; 19] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 25, 26, 27, 28, 29, 30, 31,
];
/// Fishing through Synergy.
const CRAFT_SKILL_IDS: std::ops::RangeInclusive<u8> = 48..=57;
/// CLISTATUS2 bit 15: capped; alone, the job cannot use the skill.
const SKILL_CAPPED: u16 = 0x8000;
/// xi.craftRank (vendor/server/scripts/enum/craft_rank.lua). Only Amateur is
/// observed on screen.
const CRAFT_RANKS: [&str; 16] = [
    "Amateur",
    "Recruit",
    "Initiate",
    "Novice",
    "Apprentice",
    "Journeyman",
    "Craftsman",
    "Artisan",
    "Adept",
    "Veteran",
    "Expert",
    "Authority",
    "Luminary",
    "Master",
    "Grandmaster",
    "Legend",
];

/// (name, level) for each combat skill the job can use. The reference lists
/// 16 for a WAR, omitting Katana, Great Katana and Guard,
/// which CLISTATUS2 sends as a bare capped bit.
pub fn combat_skill_entries(snap: &kuluu_snapshot::SceneSnapshot) -> Vec<(&'static str, u16)> {
    COMBAT_SKILL_IDS
        .iter()
        .filter_map(|&id| {
            let raw = *snap.skill_base.get(id as usize)?;
            if raw == SKILL_CAPPED {
                return None;
            }
            Some((ffxi_vocab::skill_names::lookup(id)?, raw & !SKILL_CAPPED))
        })
        .collect()
}

/// (name, rank, level) for each craft, such as "Amateur (0)".
pub fn craft_skill_entries(
    snap: &kuluu_snapshot::SceneSnapshot,
) -> Vec<(&'static str, &'static str, u16)> {
    CRAFT_SKILL_IDS
        .filter_map(|id| {
            let raw = *snap.skill_base.get(id as usize)?;
            let rank = CRAFT_RANKS.get(usize::from(raw & 0x1F))?;
            let level = (raw & !SKILL_CAPPED) >> 5;
            Some((ffxi_vocab::skill_names::lookup(id)?, *rank, level))
        })
        .collect()
}

/// What the Status page panel draws: a title, slot widths, and rows of four
/// (text, highlighted) cells.
pub struct StatusPageGrid {
    pub title: &'static str,
    pub widths: [f32; STATUS_PAGE_SLOTS],
    pub rows: Vec<[(String, bool); STATUS_PAGE_SLOTS]>,
}

const PAIR_WIDTHS: [f32; STATUS_PAGE_SLOTS] = [110.0, 24.0, 110.0, 24.0];
const CRAFT_WIDTHS: [f32; STATUS_PAGE_SLOTS] = [100.0, 0.0, 110.0, 40.0];
const PROFILE_WIDTHS: [f32; STATUS_PAGE_SLOTS] = [70.0, 110.0, 0.0, 0.0];

fn pair_rows(pairs: Vec<(String, String, bool)>) -> Vec<[(String, bool); STATUS_PAGE_SLOTS]> {
    pairs
        .chunks(2)
        .map(|chunk| {
            let mut row: [(String, bool); STATUS_PAGE_SLOTS] = Default::default();
            for (col, (name, value, highlight)) in chunk.iter().enumerate() {
                row[col * 2] = (name.clone(), *highlight);
                row[col * 2 + 1] = (value.clone(), false);
            }
            row
        })
        .collect()
}

pub fn status_page_grid(
    open: StatusPageOpen,
    snap: &kuluu_snapshot::SceneSnapshot,
    overlay: &ActiveOverlay,
    text: &super::status_text::StatusText,
) -> Option<StatusPageGrid> {
    match open {
        StatusPageOpen::None => None,
        // Nation and rank only. The reference page also lists the race, the
        // home point, rank points and more (kuluu-next-6cdn).
        StatusPageOpen::Profile => Some(StatusPageGrid {
            title: "Profile",
            widths: PROFILE_WIDTHS,
            rows: snap
                .stats
                .as_ref()
                .map(|stats| {
                    let nation = ["San d'Oria", "Bastok", "Windurst"]
                        .get(usize::from(stats.nation))
                        .copied()
                        .unwrap_or("—");
                    [
                        ("Nation:", nation.to_string()),
                        ("Rank:", stats.rank.to_string()),
                    ]
                    .into_iter()
                    .map(|(label, value)| {
                        [
                            (label.to_string(), false),
                            (value, false),
                            Default::default(),
                            Default::default(),
                        ]
                    })
                    .collect()
                })
                .unwrap_or_default(),
        }),
        StatusPageOpen::JobLevels => Some(StatusPageGrid {
            title: "Job Levels",
            widths: PAIR_WIDTHS,
            rows: pair_rows(
                job_level_entries(snap, overlay)
                    .into_iter()
                    .map(|r| {
                        let name = text.job_name(r.job_id).unwrap_or(r.name);
                        (
                            name.to_string(),
                            r.level.to_string(),
                            r.job_id == snap.main_job,
                        )
                    })
                    .collect(),
            ),
        }),
        // The reference draws a title bar over an empty body: the per-job
        // master levels need s2c 0x01B data that no capture has supplied.
        StatusPageOpen::MasterLevels => Some(StatusPageGrid {
            title: "Master Levels",
            widths: PROFILE_WIDTHS,
            rows: Default::default(),
        }),
        StatusPageOpen::CombatSkills => Some(StatusPageGrid {
            title: "Combat Skills",
            widths: PAIR_WIDTHS,
            rows: pair_rows(
                combat_skill_entries(snap)
                    .into_iter()
                    .map(|(name, level)| (name.to_string(), level.to_string(), false))
                    .collect(),
            ),
        }),
        StatusPageOpen::CraftSkills => Some(StatusPageGrid {
            title: "Craft Skills",
            widths: CRAFT_WIDTHS,
            rows: craft_skill_entries(snap)
                .into_iter()
                .map(|(name, rank, level)| {
                    [
                        (name.to_string(), false),
                        (String::new(), false),
                        (rank.to_string(), false),
                        (format!("({level})"), false),
                    ]
                })
                .collect(),
        }),
    }
}

pub fn update_status_page_panel(
    open: Res<StatusPageOpen>,
    state: Res<SceneState>,
    overlay: Res<ActiveOverlay>,
    mut panel_q: Query<
        &mut Node,
        (
            With<StatusPagePanel>,
            Without<StatusPageRow>,
            Without<StatusPageCell>,
        ),
    >,
    mut title_q: Query<&mut Text, (With<StatusPageTitle>, Without<StatusPageCell>)>,
    mut row_q: Query<
        (&StatusPageRow, &mut Node),
        (Without<StatusPagePanel>, Without<StatusPageCell>),
    >,
    mut cell_q: Query<
        (&StatusPageCell, &mut Node, &mut Text, &mut TextColor),
        (Without<StatusPagePanel>, Without<StatusPageRow>),
    >,
    status_text: Option<Res<super::status_text::StatusText>>,
) {
    let Ok(mut panel) = panel_q.single_mut() else {
        return;
    };
    let fallback = super::status_text::StatusText::default();
    let grid = status_page_grid(
        *open,
        &state.snapshot,
        &overlay,
        status_text.as_deref().unwrap_or(&fallback),
    );
    let want = if grid.is_some() {
        Display::Flex
    } else {
        Display::None
    };
    if panel.display != want {
        panel.display = want;
    }
    let Some(grid) = grid else {
        return;
    };
    if let Ok(mut title) = title_q.single_mut() {
        if **title != *grid.title {
            **title = grid.title.to_string();
        }
    }
    // Hide whole empty rows so the frame hugs the listed entries.
    for (row, mut node) in row_q.iter_mut() {
        let display = if row.0 < grid.rows.len() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (cell, mut node, mut text, mut color) in cell_q.iter_mut() {
        let width = grid.widths[cell.slot];
        let display = if width > 0.0 {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if node.width != pt(width) {
            node.width = pt(width);
        }
        let (want_text, highlight) = grid
            .rows
            .get(cell.row)
            .map(|r| r[cell.slot].clone())
            .unwrap_or_default();
        if **text != want_text {
            **text = want_text;
        }
        let want_color = if highlight {
            theme::CURSOR
        } else {
            theme::TEXT
        };
        if color.0 != want_color {
            color.0 = want_color;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_level_entries_list_levelled_jobs_in_job_order() {
        let mut snap = kuluu_snapshot::SceneSnapshot {
            job_levels: vec![0, 2, 1, 1, 0, 1],
            ..Default::default()
        };
        let rows = job_level_entries(&snap, &ActiveOverlay::default());
        let got: Vec<_> = rows.iter().map(|r| (r.name, r.level)).collect();
        assert_eq!(
            got,
            [
                ("Warrior", 2),
                ("Monk", 1),
                ("White Mage", 1),
                ("Red Mage", 1)
            ]
        );
        snap.job_levels.clear();
        assert!(job_level_entries(&snap, &ActiveOverlay::default()).is_empty());
    }

    /// A level-1 WAR skill table as LSB builds it: unusable skills and all
    /// magic are a bare capped bit, crafts are Amateur 0.
    fn warrior_skills() -> Vec<u16> {
        let mut t = vec![0u16; 64];
        for id in [9, 10, 28].into_iter().chain(13..=21).chain(32..=47) {
            t[id] = 0x8000;
        }
        for v in &mut t[58..] {
            *v = 0xFFFF;
        }
        t
    }

    /// 16 skills, row-major pairs, Katana/Great Katana/Guard
    /// omitted, all 0.
    #[test]
    fn combat_skills_grid_matches_the_reference_warrior() {
        let snap = kuluu_snapshot::SceneSnapshot {
            skill_base: warrior_skills(),
            ..Default::default()
        };
        let grid = status_page_grid(
            StatusPageOpen::CombatSkills,
            &snap,
            &ActiveOverlay::default(),
            &Default::default(),
        )
        .unwrap();
        assert_eq!(grid.title, "Combat Skills");
        let rows: Vec<[&str; 4]> = grid
            .rows
            .iter()
            .map(|r| {
                [
                    r[0].0.as_str(),
                    r[1].0.as_str(),
                    r[2].0.as_str(),
                    r[3].0.as_str(),
                ]
            })
            .collect();
        assert_eq!(
            rows,
            [
                ["Hand-to-Hand", "0", "Dagger", "0"],
                ["Sword", "0", "Great Sword", "0"],
                ["Axe", "0", "Great Axe", "0"],
                ["Scythe", "0", "Polearm", "0"],
                ["Club", "0", "Staff", "0"],
                ["Archery", "0", "Marksmanship", "0"],
                ["Throwing", "0", "Evasion", "0"],
                ["Shield", "0", "Parrying", "0"],
            ]
        );
    }

    /// Capped skills keep their level; the capped bit is not shown as a value.
    #[test]
    fn capped_combat_skill_shows_its_level() {
        let mut skill_base = warrior_skills();
        skill_base[3] = 0x8000 | 5;
        let snap = kuluu_snapshot::SceneSnapshot {
            skill_base,
            ..Default::default()
        };
        assert!(combat_skill_entries(&snap).contains(&("Sword", 5)));
    }

    /// Ten crafts, each "Amateur (0)".
    #[test]
    fn craft_skills_grid_matches_the_reference() {
        let mut skill_base = warrior_skills();
        let snap0 = kuluu_snapshot::SceneSnapshot {
            skill_base: skill_base.clone(),
            ..Default::default()
        };
        let grid = status_page_grid(
            StatusPageOpen::CraftSkills,
            &snap0,
            &ActiveOverlay::default(),
            &Default::default(),
        )
        .unwrap();
        assert_eq!(grid.title, "Craft Skills");
        assert_eq!(grid.rows.len(), 10);
        assert_eq!(grid.rows[0][0].0, "Fishing");
        assert_eq!(grid.rows[9][0].0, "Synergy");
        assert!(grid
            .rows
            .iter()
            .all(|r| r[2].0 == "Amateur" && r[3].0 == "(0)"));
        skill_base[49] = 0x8000 | (20 << 5) | 2;
        let snap = kuluu_snapshot::SceneSnapshot {
            skill_base,
            ..Default::default()
        };
        assert_eq!(
            craft_skill_entries(&snap)[1],
            ("Woodworking", "Initiate", 20)
        );
    }

    /// No CLISTATUS2 yet: the skill panels list nothing rather than zeros.
    #[test]
    fn skill_panels_are_empty_before_the_skill_table_arrives() {
        let snap = kuluu_snapshot::SceneSnapshot::default();
        assert!(combat_skill_entries(&snap).is_empty());
        assert!(craft_skill_entries(&snap).is_empty());
    }

    #[test]
    fn status_entries_have_disabled_post_classic_screens() {
        let ml = STATUS_ENTRIES
            .iter()
            .find(|e| e.kind == StatusEntryKind::MasterLevels)
            .unwrap();
        assert!(!ml.enabled, "Master Levels disabled");
    }

    /// Master Levels, Magic Skl. (WAR main), Merit Points,
    /// Job Points and Alter Ego Points draw dim; the rest do not.
    #[test]
    fn reference_dims_match_a_warrior() {
        let mut snap = kuluu_snapshot::SceneSnapshot {
            main_job: 1,
            ..Default::default()
        };
        let dim: Vec<&str> = STATUS_ENTRIES
            .iter()
            .filter(|e| status_entry_dimmed(e, &snap))
            .map(|e| e.label)
            .collect();
        assert_eq!(
            dim,
            [
                "Master Levels",
                "Magic Skl.",
                "Merit Points",
                "Job Points",
                "Alter Ego Points"
            ]
        );
        snap.key_items = vec![KEY_ITEM_LIMIT_BREAKER, KEY_ITEM_JOB_BREAKER];
        let dim: Vec<&str> = STATUS_ENTRIES
            .iter()
            .filter(|e| status_entry_dimmed(e, &snap))
            .map(|e| e.label)
            .collect();
        assert_eq!(
            dim,
            ["Master Levels", "Magic Skl.", "Alter Ego Points"],
            "the unlock key items enable the rows"
        );
        snap.key_items = vec![KEY_ITEM_JOB_BREAKER];
        assert!(status_entry_dimmed(
            STATUS_ENTRIES
                .iter()
                .find(|e| e.kind == StatusEntryKind::MeritPoints)
                .unwrap(),
            &snap
        ));
        snap.main_job = 4;
        let magic = STATUS_ENTRIES
            .iter()
            .find(|e| e.kind == StatusEntryKind::MagicSkill)
            .unwrap();
        assert!(
            !status_entry_dimmed(magic, &snap),
            "BLM main keeps Magic Skl."
        );
    }

    /// kuluu-next-f6s0.64: the row stays dim until 0x061 unlocks it at 99.
    #[test]
    fn master_levels_row_follows_the_unlock_bit() {
        let row = STATUS_ENTRIES
            .iter()
            .find(|e| e.kind == StatusEntryKind::MasterLevels)
            .unwrap();
        let mut snap = kuluu_snapshot::SceneSnapshot {
            stats: Some(kuluu_snapshot::CharStats {
                mastery_flags: 1,
                mastery_job: 1,
                master_level: 10,
                ..Default::default()
            }),
            received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
                main_job: 1,
                main_level: 99,
                sub_job: 0,
                sub_level: 0,
            }),
            ..Default::default()
        };
        assert!(!status_entry_dimmed(row, &snap));
        let grid = status_page_grid(
            StatusPageOpen::MasterLevels,
            &snap,
            &ActiveOverlay::default(),
            &Default::default(),
        )
        .unwrap();
        assert!(grid.rows.is_empty(), "the reference body is empty");
        snap.stats.as_mut().unwrap().mastery_flags = 0;
        assert!(status_entry_dimmed(row, &snap));
    }

    #[test]
    fn status_entry_order_matches_retail() {
        assert_eq!(STATUS_ENTRIES[0].kind, StatusEntryKind::Profile);
        assert_eq!(STATUS_ENTRIES[1].kind, StatusEntryKind::JobLevels);
        assert_eq!(status_entry_count(), 13);
        assert_eq!(
            STATUS_ENTRIES.last().unwrap().kind,
            StatusEntryKind::AlterEgoPoints
        );
    }

    #[test]
    fn job_abbrev_uses_canonical_codes() {
        assert_eq!(job_abbrev(0), "---");
        assert_eq!(job_abbrev(1), "WAR");
        assert_eq!(job_abbrev(2), "MNK"); // not "MON"
        assert_eq!(job_abbrev(3), "WHM"); // not "WHI"
        assert_eq!(job_abbrev(4), "BLM"); // not "BLA"
    }

    #[test]
    fn primary_attrs_count_is_seven() {
        assert_eq!(PRIMARY_ATTRS.len(), 7);
        assert_eq!(PRIMARY_ATTRS[0], "STR");
        assert_eq!(PRIMARY_ATTRS[6], "CHR");
    }
}
