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

/// Most jobs a JOB_INFO table can list, two per panel row.
const JOB_PANEL_ROWS: usize = 11;

#[derive(Component)]
pub struct JobLevelsPanel;

/// One panel row; rows past the listed jobs are hidden so the frame's row
/// gap does not pad the bottom.
#[derive(Component)]
pub struct JobLevelsRow(pub usize);

#[derive(Component)]
pub struct JobLevelsCell {
    pub index: usize,
    pub level: bool,
}

/// Reference frame 07: a "Job Levels" panel under the help bar, aligned with
/// its text segment, listing (job, level) pairs two per row.
pub fn spawn_job_levels_panel(mut commands: Commands) {
    let (mut node, bg, border) = style::window_frame();
    node.position_type = PositionType::Absolute;
    node.top = Val::Px(style::HUD_TOP_ROW_BOTTOM_PX);
    node.left = Val::Px(style::HUD_MARGIN_PX + super::menu_help_bar::TITLE_BOX_W);
    node.flex_direction = FlexDirection::Column;
    node.display = Display::None;
    commands
        .spawn((
            crate::components::InGameEntity,
            JobLevelsPanel,
            crate::hud::chrome::PanelChrome::PLAIN,
            node,
            bg,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new("Job Levels"),
                style::text_font(14.0),
                TextColor(theme::TITLE),
            ));
            for row in 0..JOB_PANEL_ROWS {
                p.spawn((
                    JobLevelsRow(row),
                    Node {
                        flex_direction: FlexDirection::Row,
                        column_gap: Val::Px(12.0),
                        ..default()
                    },
                ))
                .with_children(|r| {
                    for col in 0..2 {
                        let index = row * 2 + col;
                        for (level, width, justify) in [
                            (false, 110.0, Justify::Left),
                            (true, 24.0, Justify::Right),
                        ] {
                            r.spawn((
                                JobLevelsCell { index, level },
                                Node {
                                    width: Val::Px(width),
                                    ..default()
                                },
                                Text::new(""),
                                TextLayout::justify(justify),
                                style::text_font(13.0),
                                TextColor(theme::TEXT),
                            ));
                        }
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

pub fn update_job_levels_panel(
    open: Res<StatusPageOpen>,
    state: Res<SceneState>,
    overlay: Res<ActiveOverlay>,
    mut panel_q: Query<&mut Node, (With<JobLevelsPanel>, Without<JobLevelsRow>)>,
    mut row_q: Query<(&JobLevelsRow, &mut Node), Without<JobLevelsPanel>>,
    mut cell_q: Query<(&JobLevelsCell, &mut Text, &mut TextColor)>,
) {
    let Ok(mut panel) = panel_q.single_mut() else {
        return;
    };
    let shown = *open == StatusPageOpen::JobLevels;
    let want = if shown { Display::Flex } else { Display::None };
    if panel.display != want {
        panel.display = want;
    }
    if !shown {
        return;
    }
    let snap = &state.snapshot;
    let rows = job_level_entries(snap, &overlay);
    // Hide whole empty rows so the frame hugs the listed jobs.
    let used_rows = rows.len().div_ceil(2);
    for (row, mut node) in row_q.iter_mut() {
        let display = if row.0 < used_rows {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (cell, mut text, mut color) in cell_q.iter_mut() {
        let entry = rows.get(cell.index);
        let want_text = match entry {
            Some(row) if cell.level => row.level.to_string(),
            Some(row) => row.name.to_string(),
            None => String::new(),
        };
        if **text != want_text {
            **text = want_text;
        }
        let main = entry.is_some_and(|row| row.job_id == snap.main_job);
        let want_color = if main && !cell.level {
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
            [("Warrior", 2), ("Monk", 1), ("White Mage", 1), ("Red Mage", 1)]
        );
        snap.job_levels.clear();
        assert!(job_level_entries(&snap, &ActiveOverlay::default()).is_empty());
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
