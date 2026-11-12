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
        enabled: false,
    },
    StatusEntry {
        kind: StatusEntryKind::JobPoints,
        label: "Job Points",
        enabled: false,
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

/// Rows the reference draws dim (artifacts/vgn-status-20261030): the
/// disabled screens, and Magic Skl. for a main job without magic. Only a WAR
/// main was observed; the sub-job case is unobserved.
pub fn status_entry_dimmed(entry: &StatusEntry, snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    !entry.enabled
        || (entry.kind == StatusEntryKind::MagicSkill && NO_MAGIC_JOBS.contains(&snap.main_job))
}

pub fn status_entry_count() -> usize {
    STATUS_ENTRIES.len()
}

const PANEL_WIDTH_PX: f32 = 280.0;

#[derive(Component)]
pub struct StatusPanel;

#[derive(Component)]
pub struct StatusHeaderRow;

#[derive(Component)]
pub struct StatusVitalsRow;

#[derive(Component)]
pub struct StatusItemLevelRow;

#[derive(Component)]
pub struct StatusAttrRow {
    pub attr_index: usize,
}

pub const PRIMARY_ATTRS: &[&str] = &["STR", "DEX", "VIT", "AGI", "INT", "MND", "CHR"];

pub fn spawn_status_panel(mut commands: Commands) {
    commands
        .spawn((
            crate::components::InGameEntity,
            StatusPanel,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(48.0),
                left: Val::Px(8.0),
                width: Val::Px(PANEL_WIDTH_PX),
                padding: UiRect::axes(Val::Px(10.0), Val::Px(8.0)),
                border: UiRect::all(Val::Px(1.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                display: Display::None,
                ..default()
            },
            BackgroundColor(theme::FRAME_BG),
            BorderColor::all(theme::FRAME_EDGE),
        ))
        .with_children(|p| {
            p.spawn((
                StatusHeaderRow,
                Text::new(""),
                style::text_font(14.0),
                TextColor(theme::TITLE),
            ));
            p.spawn((
                StatusVitalsRow,
                Text::new(""),
                style::text_font(13.0),
                TextColor(theme::TEXT),
            ));
            p.spawn((
                StatusItemLevelRow,
                Text::new(""),
                style::text_font(13.0),
                TextColor(theme::MUTED),
            ));
            for attr_index in 0..PRIMARY_ATTRS.len() {
                p.spawn((
                    StatusAttrRow { attr_index },
                    Text::new(""),
                    style::text_font(13.0),
                    TextColor(theme::TEXT),
                ));
            }
        });
}

/// The Status page shown beside the Status list, if any.
#[derive(Resource, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StatusPageOpen {
    #[default]
    None,
    Profile,
    /// Opened by Enter on Job Levels; the Status list keeps the cursor and
    /// Escape closes only this panel (kuluu-next-vgn).
    JobLevels,
    /// Opened by Enter on Combat Skl. or Craft Skl. like Job Levels
    /// (kuluu-next-zdd.9.1). Escape closing only the panel is unobserved.
    CombatSkills,
    CraftSkills,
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

pub fn update_status_panel(
    open: Res<StatusPageOpen>,
    state: Res<SceneState>,
    mut panel_q: Query<&mut Node, With<StatusPanel>>,
    mut header_q: Query<
        &mut Text,
        (
            With<StatusHeaderRow>,
            Without<StatusVitalsRow>,
            Without<StatusItemLevelRow>,
            Without<StatusAttrRow>,
        ),
    >,
    mut vitals_q: Query<
        &mut Text,
        (
            With<StatusVitalsRow>,
            Without<StatusHeaderRow>,
            Without<StatusItemLevelRow>,
            Without<StatusAttrRow>,
        ),
    >,
    mut ilvl_q: Query<
        &mut Text,
        (
            With<StatusItemLevelRow>,
            Without<StatusHeaderRow>,
            Without<StatusVitalsRow>,
            Without<StatusAttrRow>,
        ),
    >,
    mut attr_q: Query<
        (&StatusAttrRow, &mut Text),
        (
            Without<StatusHeaderRow>,
            Without<StatusVitalsRow>,
            Without<StatusItemLevelRow>,
        ),
    >,
) {
    let Ok(mut panel_node) = panel_q.single_mut() else {
        return;
    };
    if *open != StatusPageOpen::Profile {
        if panel_node.display != Display::None {
            panel_node.display = Display::None;
        }
        return;
    }
    if panel_node.display == Display::None {
        panel_node.display = Display::Flex;
    }

    let snap = &state.snapshot;
    let me = crate::snapshot::resolve_self(&snap.party, snap.self_char_id);

    if let Ok(mut text) = header_q.single_mut() {
        let want = profile_header(snap, me);
        if **text != want {
            **text = want;
        }
    }

    if let Ok(mut text) = vitals_q.single_mut() {
        let want = match me {
            Some(m) => format!("HP {}   MP {}   TP {}", m.hp, m.mp, m.tp),
            None => "HP —   MP —   TP —".to_string(),
        };
        if **text != want {
            **text = want;
        }
    }

    if let Ok(mut text) = ilvl_q.single_mut() {
        let want = match snap.stats.as_ref().filter(|s| s.item_level > 0) {
            Some(s) => format!("Item Level: {}", s.item_level),
            None => "Item Level: —".to_string(),
        };
        if **text != want {
            **text = want;
        }
    }

    for (row, mut text) in attr_q.iter_mut() {
        let Some(name) = PRIMARY_ATTRS.get(row.attr_index) else {
            continue;
        };
        let want = match snap.stats.as_ref() {
            Some(s) => {
                let base = attr_value(s, row.attr_index).unwrap_or(0);
                let bonus = s.bonus.get(row.attr_index).copied().unwrap_or(0);
                if bonus != 0 {
                    format!("{name:<4}{base:>4} {bonus:+}")
                } else {
                    format!("{name:<4}{base:>4}")
                }
            }
            None => format!("{name:<4}   —"),
        };
        if **text != want {
            **text = want;
        }
    }
}

fn profile_header(
    snap: &kuluu_snapshot::SceneSnapshot,
    me: Option<&kuluu_snapshot::PartyMember>,
) -> String {
    let name = me
        .and_then(|m| m.name.clone())
        .or_else(|| snap.char_name.clone())
        .unwrap_or_else(|| "—".to_string());
    match me {
        Some(m) => {
            let main = job_abbrev(m.main_job);
            if m.sub_job != 0 {
                let sub = job_abbrev(m.sub_job);
                format!("{name}  {main}{} / {sub}{}", m.main_job_lv, m.sub_job_lv)
            } else {
                format!("{name}  {main}{}", m.main_job_lv)
            }
        }
        None => name,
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

fn attr_value(stats: &kuluu_snapshot::CharStats, attr_index: usize) -> Option<u16> {
    Some(match attr_index {
        0 => stats.str_,
        1 => stats.dex,
        2 => stats.vit,
        3 => stats.agi,
        4 => stats.int_,
        5 => stats.mnd,
        6 => stats.chr,
        _ => return None,
    })
}

pub fn play_time_chat_line(snap: &kuluu_snapshot::SceneSnapshot) -> String {
    let total = snap.play_time_s;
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
/// text segment, beside the Status list (vgn 07; zdd9 03, 13).
pub fn spawn_status_page_panel(mut commands: Commands) {
    let (mut node, bg, border) = style::window_frame();
    node.position_type = PositionType::Absolute;
    node.top = style::space::BELOW_TOP_ROW.val();
    node.left = Val::Px(style::space::MARGIN.pt() + super::menu_help_bar::TITLE_BOX_W);
    node.flex_direction = FlexDirection::Column;
    node.display = Display::None;
    commands
        .spawn((
            crate::components::InGameEntity,
            StatusPagePanel,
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
                        column_gap: Val::Px(12.0),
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
pub fn job_level_entries(snap: &kuluu_snapshot::SceneSnapshot, overlay: &ActiveOverlay) -> Vec<JobLevelRow> {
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
/// observed on screen (zdd9 frame 13).
const CRAFT_RANKS: [&str; 16] = [
    "Amateur", "Recruit", "Initiate", "Novice", "Apprentice", "Journeyman", "Craftsman",
    "Artisan", "Adept", "Veteran", "Expert", "Authority", "Luminary", "Master",
    "Grandmaster", "Legend",
];

/// (name, level) for each combat skill the job can use. The reference lists
/// 16 for a WAR, omitting Katana, Great Katana and Guard (zdd9 frame 03),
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

/// (name, rank, level) for each craft (zdd9 frame 13: "Amateur (0)").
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
) -> Option<StatusPageGrid> {
    match open {
        StatusPageOpen::None | StatusPageOpen::Profile => None,
        StatusPageOpen::JobLevels => Some(StatusPageGrid {
            title: "Job Levels",
            widths: PAIR_WIDTHS,
            rows: pair_rows(
                job_level_entries(snap, overlay)
                    .into_iter()
                    .map(|r| (r.name.to_string(), r.level.to_string(), r.job_id == snap.main_job))
                    .collect(),
            ),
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
    mut panel_q: Query<&mut Node, (With<StatusPagePanel>, Without<StatusPageRow>, Without<StatusPageCell>)>,
    mut title_q: Query<&mut Text, (With<StatusPageTitle>, Without<StatusPageCell>)>,
    mut row_q: Query<(&StatusPageRow, &mut Node), (Without<StatusPagePanel>, Without<StatusPageCell>)>,
    mut cell_q: Query<(&StatusPageCell, &mut Node, &mut Text, &mut TextColor), (Without<StatusPagePanel>, Without<StatusPageRow>)>,
) {
    let Ok(mut panel) = panel_q.single_mut() else {
        return;
    };
    let grid = status_page_grid(*open, &state.snapshot, &overlay);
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
        if node.width != Val::Px(width) {
            node.width = Val::Px(width);
        }
        let (want_text, highlight) = grid
            .rows
            .get(cell.row)
            .map(|r| r[cell.slot].clone())
            .unwrap_or_default();
        if **text != want_text {
            **text = want_text;
        }
        let want_color = if highlight { theme::CURSOR } else { theme::TEXT };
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
            [("Warrior", 2), ("Monk", 1), ("White Mage", 1), ("Red Mage", 1)]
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

    /// zdd9 frame 03: 16 skills, row-major pairs, Katana/Great Katana/Guard
    /// omitted, all 0.
    #[test]
    fn combat_skills_grid_matches_the_reference_warrior() {
        let snap = kuluu_snapshot::SceneSnapshot {
            skill_base: warrior_skills(),
            ..Default::default()
        };
        let grid =
            status_page_grid(StatusPageOpen::CombatSkills, &snap, &ActiveOverlay::default()).unwrap();
        assert_eq!(grid.title, "Combat Skills");
        let rows: Vec<[&str; 4]> = grid
            .rows
            .iter()
            .map(|r| [r[0].0.as_str(), r[1].0.as_str(), r[2].0.as_str(), r[3].0.as_str()])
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

    /// zdd9 frame 13: ten crafts, each "Amateur (0)".
    #[test]
    fn craft_skills_grid_matches_the_reference() {
        let mut skill_base = warrior_skills();
        let snap0 = kuluu_snapshot::SceneSnapshot {
            skill_base: skill_base.clone(),
            ..Default::default()
        };
        let grid =
            status_page_grid(StatusPageOpen::CraftSkills, &snap0, &ActiveOverlay::default()).unwrap();
        assert_eq!(grid.title, "Craft Skills");
        assert_eq!(grid.rows.len(), 10);
        assert_eq!(grid.rows[0][0].0, "Fishing");
        assert_eq!(grid.rows[9][0].0, "Synergy");
        assert!(grid.rows.iter().all(|r| r[2].0 == "Amateur" && r[3].0 == "(0)"));
        skill_base[49] = 0x8000 | (20 << 5) | 2;
        let snap = kuluu_snapshot::SceneSnapshot {
            skill_base,
            ..Default::default()
        };
        assert_eq!(craft_skill_entries(&snap)[1], ("Woodworking", "Initiate", 20));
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
        let mp = STATUS_ENTRIES
            .iter()
            .find(|e| e.kind == StatusEntryKind::MeritPoints)
            .unwrap();
        assert!(!mp.enabled, "Merit Points disabled");
    }

    /// vgn frames s00-s13: Master Levels, Magic Skl. (WAR main), Merit Points,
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
