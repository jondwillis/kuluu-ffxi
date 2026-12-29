use crate::hud::style::pt;
use bevy::prelude::*;
use bevy::text::LetterSpacing;

use crate::hud::menu_list::{FOCUS_BAR_HEIGHT, FRAME_PADDING, ROW_END, ROW_HEIGHT};
use crate::hud::overlay::ActiveOverlay;
use crate::hud::style::{self, theme};
use kuluu_render_core::snapshot::SceneState;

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

/// Rows the reference draws dim: the disabled screens, and Magic Skl. when
/// neither job has a magic skill.
pub fn status_entry_dimmed(
    entry: &StatusEntry,
    snap: &kuluu_snapshot::SceneSnapshot,
    monipulator: bool,
) -> bool {
    // The reference dims these three rows for a monipulator.
    if monipulator
        && matches!(
            entry.kind,
            StatusEntryKind::MasterLevels
                | StatusEntryKind::CombatSkill
                | StatusEntryKind::MagicSkill
        )
    {
        return true;
    }
    if entry.kind == StatusEntryKind::MasterLevels {
        return !master_levels_open(snap);
    }
    if entry.kind == StatusEntryKind::MeritPoints {
        return !merit_points_open(snap);
    }
    if entry.kind == StatusEntryKind::JobPoints {
        return !job_points_open(snap);
    }
    if entry.kind == StatusEntryKind::AlterEgoPoints {
        return !trust_ascension_open(snap);
    }
    if entry.kind == StatusEntryKind::MagicSkill {
        return !magic_skills_open(snap);
    }
    !entry.enabled
}

/// The reference enables Magic Skl. when the main or support job has a magic
/// skill. Before the skill table arrives only the main job is known.
pub fn magic_skills_open(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    if snap.skill_base.is_empty() {
        !NO_MAGIC_JOBS.contains(&snap.main_job)
    } else {
        !magic_skill_entries(snap).is_empty()
    }
}

/// s2c 0x061 unlocked master levels and the main job is level 99 (the
/// reference enables the row on exactly these two conditions).
pub fn master_levels_open(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    snap.stats
        .as_ref()
        .is_some_and(|stats| stats.master_levels_unlocked())
        && kuluu_render_core::snapshot::self_jobs(snap).is_some_and(|jobs| jobs.main_level >= 99)
}

/// The reference enables Merit Points while the server's merit word allows it.
/// A level 99 character without the Limit Breaker key item had the row dim
/// (docs/status-gates-and-job-line-colour-paired-implement-1462-w38-20261222.json).
pub fn merit_points_open(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    snap.progression
        .merit
        .is_some_and(|merit| merit.can_use_merit)
}

/// The reference enables Job Points at main job level 99. The access byte of
/// s2c 0x063 type 5 was set at every level and does not decide it.
pub fn job_points_open(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    snap.progression.job_points.is_some()
        && kuluu_render_core::snapshot::self_jobs(snap).is_some_and(|jobs| jobs.main_level >= 99)
}

/// Key items that open Trust Ascension: the cipher bracelet (Alter Ego Points)
/// and the Celestite Case (the type editors).
pub const CIPHER_BRACELET_KEY_ITEM: u16 = ffxi_vocab::key_item_names::KEY_ITEM_CIPHER_BRACELET;
/// Not in the server's key item list; from docs/trust-ascension-research-20261202.md F2.
pub const CELESTITE_CASE_KEY_ITEM: u16 = 3375;

/// The reference enables the Trust Ascension row at main job level 99 with one
/// of the two key items (docs/trust-ascension-research-20261202.md, F2).
pub fn trust_ascension_open(snap: &kuluu_snapshot::SceneSnapshot) -> bool {
    kuluu_render_core::snapshot::self_jobs(snap).is_some_and(|jobs| jobs.main_level >= 99)
        && [CIPHER_BRACELET_KEY_ITEM, CELESTITE_CASE_KEY_ITEM]
            .iter()
            .any(|item| snap.key_items.contains(item))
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
    /// Opened by Enter on Magic Skl. like Combat Skl.
    MagicSkills,
    /// Opened by Enter on Master Levels once s2c 0x061 unlocks it.
    MasterLevels,
}

/// A Status page cannot outlive the Status list: closing or replacing the
/// menu by any route clears it.
pub fn close_status_page_outside_status(
    mode: Res<kuluu_render_ui::input_mode::InputMode>,
    mut page: ResMut<StatusPageOpen>,
) {
    let status_open = match mode.menu_presentation() {
        kuluu_render_ui::input_mode::InputMode::Menu(stack) => stack
            .levels
            .iter()
            .any(|l| l.kind == kuluu_render_ui::input_mode::MenuKind::Status),
        _ => false,
    };
    if !status_open && *page != StatusPageOpen::None {
        *page = StatusPageOpen::None;
    }
}

/// Whether a member list, search row or party column draws this job's slot
/// blank: no job, or Monstrosity, which the reference never names there
/// (docs/monstrosity-filters-job23-party-name-implement-084c-w351-20261225.json).
pub(crate) fn job_slot_blank(job_id: u8) -> bool {
    job_id == 0 || job_id == kuluu_snapshot::MONSTROSITY_JOB
}

pub(crate) fn job_abbrev(job_id: u8) -> String {
    if job_id == kuluu_snapshot::MONSTROSITY_JOB {
        return String::new();
    }
    if job_id == 0 {
        return "---".to_string();
    }
    // Canonical 3-letter code from LSB (2 → "MNK"); truncating "Monk" gives "MON".
    match ffxi_vocab::job_names::abbrev(job_id as u16) {
        Some(code) => code.to_string(),
        None => format!("J{job_id}"),
    }
}

/// The Play Time chat line, or `None` until the server reports the time.
pub fn play_time_chat_line(snap: &kuluu_snapshot::SceneSnapshot) -> Option<String> {
    snap.play_time_total_s(kuluu_snapshot::recast_now_unix())
        .map(kuluu_snapshot::play_time_sentence)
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

/// The emphasis of a Job Levels row label: the main job is cursor gold and
/// the support job is highlight blue, from the snapshot's job identities.
pub fn job_row_emphasis(
    jobs: Option<kuluu_render_core::snapshot::SelfJobs>,
    job_id: u8,
) -> RowEmphasis {
    let Some(jobs) = jobs else {
        return RowEmphasis::Normal;
    };
    if job_id == jobs.main {
        RowEmphasis::Main
    } else if job_id == jobs.sub {
        RowEmphasis::Support
    } else {
        RowEmphasis::Normal
    }
}

/// Most rows a Status page lists: 22 jobs or 19 combat skills two per row.
const STATUS_PAGE_ROWS: usize = 11;
/// Cells per row: (name, value) twice, or (name, -, rank, level) for crafts.
const STATUS_PAGE_SLOTS: usize = 4;
/// Room between a name and its value in a pair row.
const LABEL_VALUE_GAP: style::Length = ROW_END;
/// Width of the craft name column: the reference draws the rank 100 pixels
/// right of the name.
const CRAFT_NAME_WIDTH: style::Length = style::Length::points(100.0);
/// Room between the two (name, value) pairs of a row.
const PAIR_GAP: style::Length = style::Length::points(10.0);
/// Room between the panel edge and its text.
const TEXT_INSET: style::Length = ROW_END.plus(style::space::GUTTER);

#[derive(Component)]
pub struct StatusPagePanel;

#[derive(Component)]
pub struct StatusPageTitle;

/// The Profile page body, shown only while the Profile page is open.
#[derive(Component)]
pub struct ProfileBody;

/// A Profile value line whose text comes from the snapshot.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProfileValue {
    Nation,
    Race,
    HomePoint,
    Rank,
    MasteryRank,
    GladiatorRank,
    PrestigeLabel,
    Prestige,
}

/// An owned vector flag on the Profile page.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProfileFlag {
    Nation,
    Mentor,
}

/// The filled part of the Profile rank points gauge.
#[derive(Component)]
pub struct RankGaugeFill;

/// The grid that holds every row's cells, so a column lines up from row to row.
#[derive(Component)]
pub struct StatusPageCells;

#[derive(Component)]
pub struct StatusPageCell {
    pub row: usize,
    pub slot: usize,
}

/// Owns the Status pages beside the Status list: the [`StatusPageOpen`]
/// selection, the cleanup that clears it outside that list, and the panel
/// drawn from it and the snapshot. Omitting this plugin leaves the Status
/// menu navigable, with no page opening.
pub struct StatusUiPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl StatusUiPlugin {
    /// `schedule` spawns the panel; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for StatusUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StatusPageOpen>()
            .add_systems(self.spawn_schedule, spawn_status_page_panel)
            .add_systems(
                Update,
                (
                    close_status_page_outside_status,
                    update_status_page_panel.after(close_status_page_outside_status),
                ),
            );
    }
}

/// Reference Status pages: a menu window of one width beside the Status
/// window, headed by a band that carries the page name.
pub fn spawn_status_page_panel(mut commands: Commands) {
    let (mut node, fill, border) = crate::hud::chrome::menu_frame();
    node.flex_direction = FlexDirection::Column;
    node.width = PAGE_PANEL_WIDTH.val();
    node.padding = UiRect::new(
        Val::ZERO,
        Val::ZERO,
        style::space::GUTTER.val(),
        FRAME_PADDING.val(),
    );
    node.row_gap = Val::ZERO;
    node.display = Display::None;
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            StatusPagePanel,
            crate::hud::item_screen::CoversCompassClock,
            // Beside the Status window.
            crate::hud::layout::HudPlace::at(crate::hud::layout::HudRegion::LeftStack).order(1),
            node,
            fill,
            border,
            GlobalZIndex(style::WINDOW_Z),
        ))
        .with_children(|p| {
            crate::hud::chrome::spawn_heading_band(p, (StatusPageTitle, Text::new("")));
            spawn_profile_body(p);
            p.spawn((
                StatusPageCells,
                Node {
                    display: Display::None,
                    padding: UiRect::horizontal(TEXT_INSET.val()),
                    ..default()
                },
            ))
            .with_children(|grid| {
                for row in 0..STATUS_PAGE_ROWS {
                    for slot in 0..STATUS_PAGE_SLOTS {
                        let value = slot % 2 == 1;
                        grid.spawn((
                            StatusPageCell { row, slot },
                            Node {
                                grid_row: GridPlacement::start(row as i16 + 1),
                                grid_column: GridPlacement::start(slot as i16 + 1),
                                justify_self: if value {
                                    JustifySelf::End
                                } else {
                                    JustifySelf::Start
                                },
                                height: FOCUS_BAR_HEIGHT.val(),
                                ..default()
                            },
                            Text::new(""),
                            TextLayout::new(
                                if value { Justify::Right } else { Justify::Left },
                                bevy::text::LineBreak::NoWrap,
                            ),
                            style::text_font(style::text_size::VALUE),
                            LetterSpacing::Px(style::text_size::NARROW_TRACKING_PX),
                            TextColor(theme::TEXT),
                        ));
                    }
                }
            });
        });
}

/// One Profile line at the menu row pitch.
fn profile_line(column_gap: f32) -> Node {
    Node {
        flex_direction: FlexDirection::Row,
        align_items: AlignItems::Center,
        column_gap: pt(column_gap),
        height: ROW_HEIGHT.val(),
        padding: UiRect::horizontal(TEXT_INSET.val()),
        ..default()
    }
}

fn profile_text(p: &mut ChildSpawnerCommands, label: &str) {
    p.spawn((
        Text::new(label),
        style::text_font(style::text_size::VALUE),
        TextColor(theme::TEXT),
    ));
}

fn profile_value(p: &mut ChildSpawnerCommands, value: ProfileValue) {
    p.spawn((
        value,
        Text::new(""),
        style::text_font(style::text_size::VALUE),
        TextColor(theme::TEXT),
    ));
}

/// The Profile page body: identity lines, the rank points gauge, and the
/// Monstrosity section. Values are filled by [`update_status_page_panel`].
fn spawn_profile_body(p: &mut ChildSpawnerCommands) {
    p.spawn((
        ProfileBody,
        Node {
            display: Display::None,
            flex_direction: FlexDirection::Column,
            width: Val::Percent(100.0),
            ..default()
        },
    ))
    .with_children(|body| {
        body.spawn(profile_line(4.0)).with_children(|row| {
            profile_text(row, "Nation:");
            row.spawn((
                ProfileFlag::Nation,
                Node {
                    width: pt(14.0),
                    height: pt(11.0),
                    border: UiRect::all(pt(1.0)),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(theme::FAINT),
                BorderColor::all(theme::TEXT),
            ))
            .with_children(|flag| {
                flag.spawn((
                    Node {
                        width: pt(5.0),
                        height: pt(5.0),
                        ..default()
                    },
                    BackgroundColor(theme::COIN_FACE),
                ));
            });
            profile_value(row, ProfileValue::Nation);
        });

        body.spawn(profile_line(4.0)).with_children(|row| {
            profile_text(row, "Race:");
            profile_value(row, ProfileValue::Race);
        });

        body.spawn(profile_line(2.0)).with_children(|row| {
            profile_text(row, "Home Point:");
            profile_value(row, ProfileValue::HomePoint);
        });

        body.spawn(profile_line(4.0)).with_children(|row| {
            profile_text(row, "Rank:");
            profile_value(row, ProfileValue::Rank);
            row.spawn((
                Text::new("Rank Points"),
                style::text_font(style::text_size::VALUE),
                TextColor(theme::TEXT),
                Node {
                    margin: UiRect::left(pt(8.0)),
                    ..default()
                },
            ));
        });

        // The gauge spans the panel under the rank value with green end caps.
        body.spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::Center,
            column_gap: pt(3.0),
            height: ROW_HEIGHT.val(),
            margin: UiRect::bottom(ROW_HEIGHT.times(0.5).val()),
            padding: UiRect::new(pt(90.0), pt(24.0), Val::ZERO, Val::ZERO),
            ..default()
        })
        .with_children(|row| {
            let cap = || Node {
                width: pt(2.0),
                height: pt(8.0),
                flex_shrink: 0.0,
                ..default()
            };
            row.spawn((cap(), BackgroundColor(GAUGE_CAP)));
            row.spawn((
                Node {
                    flex_grow: 1.0,
                    height: pt(3.0),
                    ..default()
                },
                BackgroundColor(GAUGE_TRACK),
            ))
            .with_children(|track| {
                track.spawn((
                    RankGaugeFill,
                    Node {
                        width: Val::Percent(0.0),
                        height: Val::Percent(100.0),
                        ..default()
                    },
                    BackgroundColor(GAUGE_FILL),
                ));
            });
            row.spawn((cap(), BackgroundColor(GAUGE_CAP)));
        });

        body.spawn(profile_line(4.0)).with_children(|row| {
            profile_text(row, "Mastery Rank:");
            profile_value(row, ProfileValue::MasteryRank);
            row.spawn((
                Text::new("Mentor:"),
                style::text_font(style::text_size::VALUE),
                TextColor(theme::TEXT),
                Node {
                    margin: UiRect::left(pt(12.0)),
                    ..default()
                },
            ));
            row.spawn((
                ProfileFlag::Mentor,
                Node {
                    width: pt(12.0),
                    height: pt(13.0),
                    align_items: AlignItems::FlexStart,
                    justify_content: JustifyContent::FlexEnd,
                    column_gap: pt(1.0),
                    ..default()
                },
                BackgroundColor(Color::NONE),
                BorderColor::all(Color::NONE),
            ))
            .with_children(|flag| {
                flag.spawn((
                    Node {
                        width: pt(2.0),
                        height: pt(12.0),
                        ..default()
                    },
                    BackgroundColor(theme::COIN_HIGHLIGHT),
                ));
                flag.spawn((
                    Node {
                        width: pt(8.0),
                        height: pt(6.0),
                        ..default()
                    },
                    BackgroundColor(MENTOR_FLAG),
                ));
            });
        });

        crate::hud::chrome::spawn_heading_band(body, Text::new("Monstrosity"));

        body.spawn(profile_line(12.0)).with_children(|row| {
            profile_text(row, "Gladiator Rank:");
            profile_value(row, ProfileValue::GladiatorRank);
        });

        body.spawn(profile_line(12.0)).with_children(|row| {
            profile_value(row, ProfileValue::PrestigeLabel);
            profile_value(row, ProfileValue::Prestige);
        });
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

/// The jobs s2c 0x01B flags for the Master Levels window, in job-id order. A
/// flagged job at level 0 is listed and an unflagged job with a level is not.
pub fn master_level_entries(
    snap: &kuluu_snapshot::SceneSnapshot,
    overlay: &ActiveOverlay,
) -> Vec<JobLevelRow> {
    let levels: Vec<(u8, u8)> = (1..u32::BITS as u8)
        .filter(|&job| snap.job_mastery_flags & (1 << job) != 0)
        .map(|job| {
            let level = snap.job_mastery_levels.get(usize::from(job)).copied();
            (job, level.unwrap_or(0))
        })
        .collect();
    job_level_rows(overlay, &levels)
}

/// Combat skill ids in the order the reference lists them (skill id order).
const COMBAT_SKILL_IDS: [u8; 19] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 25, 26, 27, 28, 29, 30, 31,
];
/// Divine through Handbell.
const MAGIC_SKILL_IDS: std::ops::RangeInclusive<u8> = 32..=45;
/// Fishing through Synergy.
pub(crate) const CRAFT_SKILL_IDS: std::ops::RangeInclusive<u8> = 48..=57;
/// CLISTATUS2 bit 15: capped; alone, the job cannot use the skill.
const SKILL_CAPPED: u16 = 0x8000;
/// xi.craftRank (vendor/server/scripts/enum/craft_rank.lua). The Craft Skills
/// page and the shop Buy list draw these words (Recruit through Craftsman
/// observed on the Buy list).
pub(crate) const CRAFT_RANKS: [&str; 16] = [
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

/// (name, level, at cap) for each combat skill the job can use. The reference lists
/// 16 for a WAR, omitting Katana, Great Katana and Guard,
/// which CLISTATUS2 sends as a bare capped bit.
pub fn combat_skill_entries(
    snap: &kuluu_snapshot::SceneSnapshot,
) -> Vec<(&'static str, u16, bool)> {
    skill_entries(snap, COMBAT_SKILL_IDS)
}

/// (name, level, capped) for each magic skill the job pair has, in skill id
/// order.
pub fn magic_skill_entries(snap: &kuluu_snapshot::SceneSnapshot) -> Vec<(&'static str, u16, bool)> {
    skill_entries(snap, MAGIC_SKILL_IDS)
}

fn skill_entries(
    snap: &kuluu_snapshot::SceneSnapshot,
    ids: impl IntoIterator<Item = u8>,
) -> Vec<(&'static str, u16, bool)> {
    ids.into_iter()
        .filter_map(|id| {
            let raw = *snap.skill_base.get(id as usize)?;
            if raw == SKILL_CAPPED {
                return None;
            }
            let level = raw & !SKILL_CAPPED;
            let capped = raw & SKILL_CAPPED != 0 && level != 0;
            Some((ffxi_vocab::skill_names::lookup(id)?, level, capped))
        })
        .collect()
}

/// The 0-based rank in a raw 0x062 craft entry (bits 0-4).
pub(crate) fn craft_rank(raw: u16) -> u8 {
    (raw & 0x1F) as u8
}

/// The rank word for a 0-based craft rank, Amateur at 0.
pub(crate) fn craft_rank_name(rank: u8) -> Option<&'static str> {
    CRAFT_RANKS.get(usize::from(rank)).copied()
}

/// (name, rank, level) for each craft, such as "Amateur (0)".
pub fn craft_skill_entries(
    snap: &kuluu_snapshot::SceneSnapshot,
) -> Vec<(&'static str, &'static str, u16)> {
    CRAFT_SKILL_IDS
        .filter_map(|id| {
            let raw = *snap.skill_base.get(id as usize)?;
            let rank = craft_rank_name(craft_rank(raw))?;
            let level = (raw & !SKILL_CAPPED) >> 5;
            Some((ffxi_vocab::skill_names::lookup(id)?, rank, level))
        })
        .collect()
}

/// Width of every Status page panel in the reference.
const PAGE_PANEL_WIDTH: style::Length = style::Length::points(250.0);
/// Rank points the gauge fills at. The reference gauge was empty at rank
/// points zero only, so the full scale is unobserved.
pub const RANK_POINTS_FULL: u16 = 5000;
/// Gladiator rank text observed on the reference Profile page.
pub const GLADIATOR_RANK: &str = "Gla";

const GAUGE_TRACK: Color = Color::Srgba(Srgba::new(70.0 / 255.0, 74.0 / 255.0, 92.0 / 255.0, 1.0));
const GAUGE_CAP: Color = Color::Srgba(Srgba::new(120.0 / 255.0, 190.0 / 255.0, 90.0 / 255.0, 1.0));
const GAUGE_FILL: Color =
    Color::Srgba(Srgba::new(170.0 / 255.0, 230.0 / 255.0, 140.0 / 255.0, 1.0));
const MENTOR_FLAG: Color =
    Color::Srgba(Srgba::new(240.0 / 255.0, 150.0 / 255.0, 40.0 / 255.0, 1.0));

/// Values the Profile page draws. `None` marks a value the server has not
/// sent, which the page shows as the missing-value placeholder.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileView {
    pub nation: Option<u8>,
    pub race: Option<String>,
    pub home_point: Option<String>,
    pub rank: Option<u16>,
    pub rank_points_pct: Option<f32>,
    pub mastery_rank: Option<u8>,
    pub mentor: Option<bool>,
    pub gladiator_rank: Option<&'static str>,
    pub prestige_label: String,
    pub prestige: Option<u32>,
}

/// The self entity of the snapshot, which carries race and mentor flag.
fn self_entity(snap: &kuluu_snapshot::SceneSnapshot) -> Option<&kuluu_snapshot::Entity> {
    let id = snap.self_char_id?;
    snap.entities.iter().find(|e| e.id == id)
}

pub fn profile_view(
    snap: &kuluu_snapshot::SceneSnapshot,
    text: &super::status_text::StatusText,
) -> ProfileView {
    let stats = snap.stats.as_ref();
    let me = self_entity(snap);
    let race = me.and_then(|e| match e.look {
        Some(kuluu_snapshot::EntityLook::Equipped { race, .. }) => Some(race),
        _ => None,
    });
    ProfileView {
        nation: stats.map(|s| s.nation),
        race: race.map(|race| text.race_name(race).to_string()),
        home_point: stats.and_then(|s| text.area_short_name(s.home_point_zone).map(str::to_string)),
        rank: stats.map(|s| s.rank),
        rank_points_pct: stats
            .map(|s| (f32::from(s.rank_points) / f32::from(RANK_POINTS_FULL)).clamp(0.0, 1.0)),
        mastery_rank: snap.mastery_rank,
        mentor: me.map(|e| e.char_flags.mentor),
        gladiator_rank: stats.map(|_| GLADIATOR_RANK),
        prestige_label: text.prestige_label().to_string(),
        prestige: super::currencies::prestige(snap),
    }
}

/// The help line for the Profile page: "Title: " and the earned title name.
pub fn profile_help(
    snap: &kuluu_snapshot::SceneSnapshot,
    text: &super::status_text::StatusText,
) -> String {
    let title = snap.stats.as_ref().map_or(0, |s| s.title_id);
    text.title_help(title)
}

/// How a Status page row label is coloured. Job Levels marks the main job
/// row with the cursor gold and the support job row with the panel highlight
/// blue (reference observation; docs/parity-scorecard/status.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowEmphasis {
    #[default]
    Normal,
    /// The main job row.
    Main,
    /// The support job row.
    Support,
    /// A skill value at its job and level cap.
    Capped,
}

impl RowEmphasis {
    /// The shared text token for this emphasis.
    pub fn colour(self) -> Color {
        match self {
            Self::Normal => theme::TEXT,
            Self::Main => theme::CURSOR,
            Self::Support | Self::Capped => theme::PANEL_HIGHLIGHT,
        }
    }
}

/// The column layout of a page's rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageColumns {
    /// Two (name, value) pairs. The names share the slack equally and never
    /// shrink below the longest one; each value column fits its widest value.
    Pairs,
    /// Name, rank and level, as Craft Skills draws.
    Craft,
}

impl PageColumns {
    fn tracks(self) -> Vec<RepeatedGridTrack> {
        match self {
            Self::Pairs => vec![
                GridTrack::fr(1.0),
                GridTrack::max_content(),
                GridTrack::fr(1.0),
                GridTrack::max_content(),
            ],
            Self::Craft => vec![
                GridTrack::max_content(),
                GridTrack::max_content(),
                GridTrack::fr(1.0),
                GridTrack::max_content(),
            ],
        }
    }

    fn column_gap(self) -> Val {
        match self {
            Self::Pairs => LABEL_VALUE_GAP.val(),
            Self::Craft => Val::ZERO,
        }
    }

    /// Whether the page draws a slot; a craft row has no first value.
    fn draws(self, slot: usize) -> bool {
        self == Self::Pairs || slot != 1
    }

    fn cell_width(self, slot: usize) -> Val {
        if self == Self::Craft && slot == 0 {
            CRAFT_NAME_WIDTH.val()
        } else {
            Val::Auto
        }
    }

    /// The second pair stands [`PAIR_GAP`] from the first value.
    fn cell_margin_left(self, slot: usize) -> Val {
        if self == Self::Pairs && slot == 2 {
            PAIR_GAP.plus(-LABEL_VALUE_GAP).val()
        } else {
            Val::ZERO
        }
    }
}

/// What the Status page panel draws: a title, a column layout, and rows of four
/// (text, emphasis) cells. The Profile page fills `profile` instead of rows.
pub struct StatusPageGrid {
    pub title: &'static str,
    pub columns: PageColumns,
    pub rows: Vec<[(String, RowEmphasis); STATUS_PAGE_SLOTS]>,
    pub profile: Option<ProfileView>,
}

fn pair_rows(
    pairs: Vec<(String, String, RowEmphasis)>,
) -> Vec<[(String, RowEmphasis); STATUS_PAGE_SLOTS]> {
    pairs
        .chunks(2)
        .map(|chunk| {
            let mut row: [(String, RowEmphasis); STATUS_PAGE_SLOTS] = Default::default();
            for (col, (name, value, emphasis)) in chunk.iter().enumerate() {
                row[col * 2] = (name.clone(), *emphasis);
                row[col * 2 + 1] = (value.clone(), RowEmphasis::Normal);
            }
            row
        })
        .collect()
}

fn skill_grid(title: &'static str, entries: Vec<(&'static str, u16, bool)>) -> StatusPageGrid {
    let mut rows = pair_rows(
        entries
            .iter()
            .map(|&(name, level, _)| (name.to_string(), level.to_string(), RowEmphasis::Normal))
            .collect(),
    );
    for (i, &(_, _, capped)) in entries.iter().enumerate() {
        if capped {
            rows[i / 2][i % 2 * 2 + 1].1 = RowEmphasis::Capped;
        }
    }
    StatusPageGrid {
        title,
        columns: PageColumns::Pairs,
        profile: None,
        rows,
    }
}

pub fn status_page_grid(
    open: StatusPageOpen,
    snap: &kuluu_snapshot::SceneSnapshot,
    overlay: &ActiveOverlay,
    text: &super::status_text::StatusText,
) -> Option<StatusPageGrid> {
    match open {
        StatusPageOpen::None => None,
        StatusPageOpen::Profile => Some(StatusPageGrid {
            title: "Profile",
            columns: PageColumns::Pairs,
            rows: Default::default(),
            profile: Some(profile_view(snap, text)),
        }),
        StatusPageOpen::JobLevels => Some(StatusPageGrid {
            title: "Job Levels",
            columns: PageColumns::Pairs,
            profile: None,
            rows: pair_rows(
                job_level_entries(snap, overlay)
                    .into_iter()
                    .map(|r| {
                        let name = text.job_name(r.job_id).unwrap_or(r.name);
                        let emphasis = job_row_emphasis(
                            kuluu_render_core::snapshot::self_jobs(snap),
                            r.job_id,
                        );
                        (name.to_string(), r.level.to_string(), emphasis)
                    })
                    .collect(),
            ),
        }),
        // Observed: docs/packet-inject-batch2-paired-observations-survey-b64a-w8-20261226.json
        // case M. Only the main job name takes the cursor colour.
        StatusPageOpen::MasterLevels => Some(StatusPageGrid {
            title: "Master Levels",
            columns: PageColumns::Pairs,
            profile: None,
            rows: pair_rows(
                master_level_entries(snap, overlay)
                    .into_iter()
                    .map(|r| {
                        let name = text.job_name(r.job_id).unwrap_or(r.name);
                        let main = kuluu_render_core::snapshot::self_jobs(snap)
                            .is_some_and(|jobs| jobs.main == r.job_id);
                        let emphasis = if main {
                            RowEmphasis::Main
                        } else {
                            RowEmphasis::Normal
                        };
                        (name.to_string(), r.level.to_string(), emphasis)
                    })
                    .collect(),
            ),
        }),
        StatusPageOpen::CombatSkills => {
            Some(skill_grid("Combat Skills", combat_skill_entries(snap)))
        }
        StatusPageOpen::MagicSkills => Some(skill_grid(
            "Magic Skills",
            magic_skill_entries(snap)
                .into_iter()
                .map(|(name, level, capped)| {
                    (name.strip_suffix(" Magic").unwrap_or(name), level, capped)
                })
                .collect(),
        )),
        StatusPageOpen::CraftSkills => Some(StatusPageGrid {
            title: "Craft Skills",
            columns: PageColumns::Craft,
            profile: None,
            rows: craft_skill_entries(snap)
                .into_iter()
                .map(|(name, rank, level)| {
                    [
                        (name.to_string(), RowEmphasis::Normal),
                        (String::new(), RowEmphasis::Normal),
                        (rank.to_string(), RowEmphasis::Normal),
                        (format!("({level})"), RowEmphasis::Normal),
                    ]
                })
                .collect(),
        }),
    }
}

/// The text of one Profile value line, with the missing-value placeholder.
pub fn profile_value_text(view: &ProfileView, value: ProfileValue) -> String {
    use super::status_text::MISSING_VALUE as MISSING;
    const NATIONS: [&str; 3] = ["San d'Oria", "Bastok", "Windurst"];
    match value {
        ProfileValue::Nation => view
            .nation
            .and_then(|nation| NATIONS.get(usize::from(nation)).copied())
            .unwrap_or(MISSING)
            .to_string(),
        ProfileValue::Race => view.race.clone().unwrap_or_else(|| MISSING.to_string()),
        ProfileValue::HomePoint => view
            .home_point
            .clone()
            .unwrap_or_else(|| MISSING.to_string()),
        ProfileValue::Rank => view
            .rank
            .map_or_else(|| MISSING.to_string(), |rank| rank.to_string()),
        ProfileValue::MasteryRank => view
            .mastery_rank
            .map_or_else(|| MISSING.to_string(), |rank| rank.to_string()),
        ProfileValue::GladiatorRank => view
            .gladiator_rank
            .map_or_else(|| MISSING.to_string(), str::to_string),
        ProfileValue::PrestigeLabel => format!("{}:", view.prestige_label),
        ProfileValue::Prestige => view
            .prestige
            .map_or_else(|| MISSING.to_string(), |p| p.to_string()),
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
            Without<StatusPageCells>,
            Without<StatusPageCell>,
            Without<ProfileBody>,
            Without<RankGaugeFill>,
        ),
    >,
    mut title_q: Query<&mut Text, (With<StatusPageTitle>, Without<StatusPageCell>)>,
    mut cells_q: Query<
        &mut Node,
        (
            With<StatusPageCells>,
            Without<StatusPagePanel>,
            Without<StatusPageCell>,
            Without<ProfileBody>,
            Without<RankGaugeFill>,
        ),
    >,
    mut cell_q: Query<
        (&StatusPageCell, &mut Node, &mut Text, &mut TextColor),
        (
            Without<StatusPagePanel>,
            Without<StatusPageCells>,
            Without<ProfileBody>,
            Without<RankGaugeFill>,
        ),
    >,
    mut body_q: Query<
        &mut Node,
        (
            With<ProfileBody>,
            Without<StatusPagePanel>,
            Without<StatusPageCells>,
            Without<StatusPageCell>,
            Without<RankGaugeFill>,
        ),
    >,
    mut gauge_q: Query<
        &mut Node,
        (
            With<RankGaugeFill>,
            Without<StatusPagePanel>,
            Without<StatusPageCells>,
            Without<StatusPageCell>,
            Without<ProfileBody>,
        ),
    >,
    mut value_q: Query<
        (&ProfileValue, &mut Text),
        (Without<StatusPageTitle>, Without<StatusPageCell>),
    >,
    mut flag_q: Query<(&ProfileFlag, &mut BackgroundColor, &mut BorderColor)>,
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
    if let Ok(mut node) = cells_q.single_mut() {
        let display = if grid.rows.is_empty() {
            Display::None
        } else {
            Display::Grid
        };
        if node.display != display {
            node.display = display;
        }
        let tracks = grid.columns.tracks();
        if node.grid_template_columns != tracks {
            node.grid_template_columns = tracks;
        }
        let gap = grid.columns.column_gap();
        if node.column_gap != gap {
            node.column_gap = gap;
        }
    }
    for (cell, mut node, mut text, mut color) in cell_q.iter_mut() {
        // A hidden cell takes no track, so the frame hugs the listed rows.
        let display = if cell.row < grid.rows.len() && grid.columns.draws(cell.slot) {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        let width = grid.columns.cell_width(cell.slot);
        if node.width != width {
            node.width = width;
        }
        let margin = grid.columns.cell_margin_left(cell.slot);
        if node.margin.left != margin {
            node.margin.left = margin;
        }
        let (want_text, emphasis) = grid
            .rows
            .get(cell.row)
            .map(|r| r[cell.slot].clone())
            .unwrap_or_default();
        if **text != want_text {
            **text = want_text;
        }
        let want_color = emphasis.colour();
        if color.0 != want_color {
            color.0 = want_color;
        }
    }
    for mut node in body_q.iter_mut() {
        let display = if grid.profile.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    let Some(view) = grid.profile.as_ref() else {
        return;
    };
    for (value, mut text) in value_q.iter_mut() {
        let want_text = profile_value_text(view, *value);
        if **text != want_text {
            **text = want_text;
        }
    }
    let nation_color = view
        .nation
        .map_or(theme::FAINT, super::party_member_list::emblem_color);
    for (flag, mut bg, mut border) in flag_q.iter_mut() {
        match flag {
            ProfileFlag::Nation => {
                let color = nation_color;
                if bg.0 != color {
                    bg.0 = color;
                }
                let edge = color.lighter(0.5);
                if border.top != edge {
                    *border = BorderColor::all(edge);
                }
            }
            ProfileFlag::Mentor => {
                if bg.0 != Color::NONE {
                    bg.0 = Color::NONE;
                }
                if border.top != Color::NONE {
                    *border = BorderColor::all(Color::NONE);
                }
            }
        }
    }
    let pct = view.rank_points_pct.unwrap_or(0.0) * 100.0;
    for mut node in gauge_q.iter_mut() {
        let width = Val::Percent(pct);
        if node.width != width {
            node.width = width;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::StatusPagePanel, _>(
            super::spawn_status_page_panel,
        );
    }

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

    /// The installed job-name table gives the corrected Puppetmaster label,
    /// the main job row is cursor gold and the support job row is highlight
    /// blue while its level stays white.
    #[test]
    fn job_levels_colours_the_main_and_support_job_rows() {
        let text = super::super::status_text::StatusText {
            jobs: crate::hud::status_text::test_table(&[(18, "Puppetmaster")]),
            ..Default::default()
        };
        let mut job_levels = vec![0u8; 23];
        job_levels[3] = 99;
        job_levels[15] = 99;
        job_levels[18] = 75;
        let snap = kuluu_snapshot::SceneSnapshot {
            job_levels,
            received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
                main_job: 15,
                main_level: 99,
                sub_job: 3,
                sub_level: 49,
            }),
            ..Default::default()
        };
        let grid = status_page_grid(
            StatusPageOpen::JobLevels,
            &snap,
            &ActiveOverlay::default(),
            &text,
        )
        .unwrap();
        assert_eq!(grid.title, "Job Levels");
        assert_eq!(
            grid.rows[0][0],
            ("White Mage".to_string(), RowEmphasis::Support)
        );
        assert_eq!(grid.rows[0][1], ("99".to_string(), RowEmphasis::Normal));
        assert_eq!(grid.rows[0][2], ("Summoner".to_string(), RowEmphasis::Main));
        assert_eq!(grid.rows[0][3], ("99".to_string(), RowEmphasis::Normal));
        assert_eq!(
            grid.rows[1][0],
            ("Puppetmaster".to_string(), RowEmphasis::Normal)
        );
        assert_eq!(RowEmphasis::Main.colour(), theme::CURSOR);
        assert_eq!(RowEmphasis::Support.colour(), theme::PANEL_HIGHLIGHT);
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
        assert!(combat_skill_entries(&snap).contains(&("Sword", 5, true)));
    }

    /// A capped non-zero value draws the highlight blue; an uncapped one stays pale.
    #[test]
    fn capped_combat_skill_value_is_coloured() {
        let mut skill_base = warrior_skills();
        skill_base[2] = 0x8000 | 7;
        skill_base[3] = 5;
        let snap = kuluu_snapshot::SceneSnapshot {
            skill_base,
            ..Default::default()
        };
        let grid = status_page_grid(
            StatusPageOpen::CombatSkills,
            &snap,
            &ActiveOverlay::default(),
            &Default::default(),
        )
        .unwrap();
        let cells: Vec<_> = grid.rows.iter().flatten().collect();
        let value = |v: &str| cells.iter().find(|c| c.0 == v).unwrap().1;
        assert_eq!(value("7"), RowEmphasis::Capped);
        assert_eq!(value("5"), RowEmphasis::Normal);
        assert_eq!(RowEmphasis::Capped.colour(), theme::PANEL_HIGHLIGHT);
    }

    /// Ten crafts, each "Amateur (0)".
    /// A DNC99/BLM49 lists the support job's skills in id order, two per row
    /// (reference observation, docs/target-status-paired-observations-20261120.json).
    #[test]
    fn magic_skills_grid_lists_the_support_job_skills() {
        let mut skill_base = vec![SKILL_CAPPED; 64];
        for (id, level) in [(34, 124), (35, 139), (36, 150), (37, 150)] {
            skill_base[id] = level;
        }
        let snap = kuluu_snapshot::SceneSnapshot {
            main_job: 19,
            skill_base,
            ..Default::default()
        };
        assert!(magic_skills_open(&snap), "support job grants magic");
        let grid = status_page_grid(
            StatusPageOpen::MagicSkills,
            &snap,
            &ActiveOverlay::default(),
            &crate::hud::status_text::StatusText::default(),
        )
        .unwrap();
        let cells: Vec<Vec<&str>> = grid
            .rows
            .iter()
            .map(|r| r.iter().map(|c| c.0.as_str()).collect())
            .collect();
        assert_eq!(
            cells,
            [
                ["Enhancing", "124", "Enfeebling", "139"],
                ["Elemental", "150", "Dark", "150"],
            ]
        );
    }

    #[test]
    fn magic_skills_stay_dim_without_a_magic_skill() {
        let snap = kuluu_snapshot::SceneSnapshot {
            main_job: 3,
            skill_base: vec![SKILL_CAPPED; 64],
            ..Default::default()
        };
        assert!(!magic_skills_open(&snap));
        assert!(magic_skill_entries(&snap).is_empty());
    }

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
            .filter(|e| status_entry_dimmed(e, &snap, snap.is_monipulator()))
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
        snap.progression.merit = Some(kuluu_snapshot::MeritValues {
            can_use_merit: true,
            ..Default::default()
        });
        snap.progression.job_points = Some(Default::default());
        snap.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 1,
            main_level: 99,
            sub_job: 0,
            sub_level: 0,
        });
        let dim: Vec<&str> = STATUS_ENTRIES
            .iter()
            .filter(|e| status_entry_dimmed(e, &snap, snap.is_monipulator()))
            .map(|e| e.label)
            .collect();
        assert_eq!(
            dim,
            ["Master Levels", "Magic Skl.", "Alter Ego Points"],
            "merit access and level 99 enable the rows"
        );
        snap.progression.merit = None;
        assert!(status_entry_dimmed(
            STATUS_ENTRIES
                .iter()
                .find(|e| e.kind == StatusEntryKind::MeritPoints)
                .unwrap(),
            &snap,
            snap.is_monipulator()
        ));
        snap.main_job = 4;
        let magic = STATUS_ENTRIES
            .iter()
            .find(|e| e.kind == StatusEntryKind::MagicSkill)
            .unwrap();
        assert!(
            !status_entry_dimmed(magic, &snap, snap.is_monipulator()),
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
        assert!(!status_entry_dimmed(row, &snap, snap.is_monipulator()));
        let grid = status_page_grid(
            StatusPageOpen::MasterLevels,
            &snap,
            &ActiveOverlay::default(),
            &Default::default(),
        )
        .unwrap();
        assert!(grid.rows.is_empty(), "no job is flagged");
        snap.stats.as_mut().unwrap().mastery_flags = 0;
        assert!(status_entry_dimmed(row, &snap, snap.is_monipulator()));
    }

    /// Flags choose the rows, not levels, and only the main job name is gold.
    #[test]
    fn master_levels_lists_the_flagged_jobs_in_two_columns() {
        let mut job_mastery_levels = vec![0u8; 24];
        for (job, level) in [(1, 10), (2, 20), (4, 50), (5, 7), (22, 1)] {
            job_mastery_levels[job] = level;
        }
        let snap = kuluu_snapshot::SceneSnapshot {
            job_mastery_flags: 0x0040_001e,
            job_mastery_levels,
            received_clistatus_jobs: Some(kuluu_snapshot::CliStatusJobContext {
                main_job: 1,
                main_level: 99,
                sub_job: 2,
                sub_level: 49,
            }),
            ..Default::default()
        };
        let grid = status_page_grid(
            StatusPageOpen::MasterLevels,
            &snap,
            &ActiveOverlay::default(),
            &Default::default(),
        )
        .unwrap();
        let cells: Vec<[&str; 4]> = grid
            .rows
            .iter()
            .map(|r| std::array::from_fn(|i| r[i].0.as_str()))
            .collect();
        assert_eq!(
            cells,
            [
                ["Warrior", "10", "Monk", "20"],
                ["White Mage", "0", "Black Mage", "50"],
                ["Rune Fencer", "1", "", ""],
            ]
        );
        assert_eq!(grid.rows[0][0].1, RowEmphasis::Main);
        assert_eq!(grid.rows[0][1].1, RowEmphasis::Normal);
        assert_eq!(grid.rows[0][2].1, RowEmphasis::Normal);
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
        assert_eq!(job_abbrev(23), ""); // Monstrosity has no code
        assert_eq!(job_abbrev(2), "MNK"); // not "MON"
        assert_eq!(job_abbrev(3), "WHM"); // not "WHI"
        assert_eq!(job_abbrev(4), "BLM"); // not "BLA"
    }

    fn self_entity_with(race: u8, mentor: bool) -> kuluu_snapshot::Entity {
        kuluu_snapshot::Entity {
            id: 7,
            act_index: 7,
            kind: kuluu_snapshot::EntityKind::Pc,
            name: Some("Tester".to_string()),
            pos: kuluu_snapshot::Vec3::default(),
            heading: 0,
            hp_pct: None,
            bt_target_id: 0,
            name_vis: None,
            face_target: 0,
            position_update: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: Some(kuluu_snapshot::EntityLook::Equipped {
                face: 0,
                race,
                head: 0,
                body: 0,
                hands: 0,
                legs: 0,
                feet: 0,
                main: 0,
                sub: 0,
                ranged: 0,
            }),
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: kuluu_snapshot::CharFlags {
                mentor,
                ..Default::default()
            },
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    fn profile_texts(view: &ProfileView) -> Vec<(ProfileValue, String)> {
        [
            ProfileValue::Nation,
            ProfileValue::Race,
            ProfileValue::HomePoint,
            ProfileValue::Rank,
            ProfileValue::MasteryRank,
            ProfileValue::GladiatorRank,
            ProfileValue::PrestigeLabel,
            ProfileValue::Prestige,
        ]
        .into_iter()
        .map(|value| (value, profile_value_text(view, value)))
        .collect()
    }

    #[test]
    fn profile_page_shows_the_reference_fresh_character_values() {
        let text = super::super::status_text::StatusText {
            help: crate::hud::status_text::test_table(&[(78, "Title: ")]),
            titles: crate::hud::status_text::test_table(&[
                (206, "New Adventurer"),
                (45, "Bean Cuisine Salter"),
            ]),
            races: crate::hud::status_text::test_table(&[(0, "Hume Male")]),
            area_short_names: vec![String::new(); 230]
                .into_iter()
                .chain(std::iter::once("SSandOria".to_string()))
                .collect(),
            menu: crate::hud::status_text::test_table(&[(176, "Prestige")]),
            ..Default::default()
        };
        let mut currencies = vec![0u8; 108];
        currencies[106..108].copy_from_slice(&0u16.to_le_bytes());
        let snap = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(7),
            entities: vec![self_entity_with(1, false)],
            mastery_rank: Some(1),
            currencies_1: currencies,
            stats: Some(kuluu_snapshot::CharStats {
                nation: 0,
                rank: 1,
                title_id: 206,
                rank_points: 0,
                home_point_zone: 230,
                ..Default::default()
            }),
            ..Default::default()
        };
        let grid = status_page_grid(
            StatusPageOpen::Profile,
            &snap,
            &ActiveOverlay::default(),
            &text,
        )
        .unwrap();
        assert_eq!(grid.title, "Profile");
        assert!(grid.rows.is_empty());
        let view = grid.profile.as_ref().unwrap();
        assert_eq!(profile_help(&snap, &text), "Title: New Adventurer");
        assert_eq!(
            profile_texts(view),
            [
                (ProfileValue::Nation, "San d'Oria".to_string()),
                (ProfileValue::Race, "Hume".to_string()),
                (ProfileValue::HomePoint, "SSandOria".to_string()),
                (ProfileValue::Rank, "1".to_string()),
                (ProfileValue::MasteryRank, "1".to_string()),
                (ProfileValue::GladiatorRank, "Gla".to_string()),
                (ProfileValue::PrestigeLabel, "Prestige:".to_string()),
                (ProfileValue::Prestige, "0".to_string()),
            ]
        );
        assert_eq!(view.rank_points_pct, Some(0.0), "gauge empty at zero");
        assert_eq!(view.mentor, Some(false));
    }

    #[test]
    fn profile_page_follows_a_title_change_and_a_rank_six_character() {
        let text = super::super::status_text::StatusText {
            help: crate::hud::status_text::test_table(&[(78, "Title: ")]),
            titles: crate::hud::status_text::test_table(&[
                (206, "New Adventurer"),
                (45, "Bean Cuisine Salter"),
            ]),
            races: crate::hud::status_text::test_table(&[(0, "Hume Male")]),
            area_short_names: vec![String::new(); 230]
                .into_iter()
                .chain(std::iter::once("SSandOria".to_string()))
                .collect(),
            ..Default::default()
        };
        let mut currencies = vec![0u8; 108];
        currencies[106..108].copy_from_slice(&1250u16.to_le_bytes());
        let mut snap = kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(7),
            entities: vec![self_entity_with(1, true)],
            mastery_rank: Some(1),
            currencies_1: currencies,
            stats: Some(kuluu_snapshot::CharStats {
                nation: 1,
                rank: 6,
                title_id: 206,
                rank_points: 0,
                home_point_zone: 230,
                ..Default::default()
            }),
            ..Default::default()
        };
        let view = status_page_grid(
            StatusPageOpen::Profile,
            &snap,
            &ActiveOverlay::default(),
            &text,
        )
        .unwrap()
        .profile
        .unwrap();
        assert_eq!(profile_value_text(&view, ProfileValue::Nation), "Bastok");
        assert_eq!(profile_value_text(&view, ProfileValue::Rank), "6");
        assert_eq!(view.mentor, Some(true));
        assert_eq!(view.prestige, Some(1250));
        assert_eq!(profile_value_text(&view, ProfileValue::Prestige), "1250");
        assert_eq!(view.rank_points_pct, Some(0.0));

        // A title update arrives in a fresh stat block without a relog.
        snap.stats.as_mut().unwrap().title_id = 45;
        snap.stats.as_mut().unwrap().rank_points = RANK_POINTS_FULL / 2;
        assert_eq!(profile_help(&snap, &text), "Title: Bean Cuisine Salter");
        let view = status_page_grid(
            StatusPageOpen::Profile,
            &snap,
            &ActiveOverlay::default(),
            &text,
        )
        .unwrap()
        .profile
        .unwrap();
        assert_eq!(view.rank_points_pct, Some(0.5));
    }

    #[test]
    fn profile_page_shows_placeholders_for_unavailable_values() {
        let snap = kuluu_snapshot::SceneSnapshot::default();
        let text = super::super::status_text::StatusText::default();
        let view = status_page_grid(
            StatusPageOpen::Profile,
            &snap,
            &ActiveOverlay::default(),
            &text,
        )
        .unwrap()
        .profile
        .unwrap();
        for (value, shown) in profile_texts(&view) {
            if value == ProfileValue::PrestigeLabel {
                assert_eq!(shown, "Prestige:");
            } else {
                assert_eq!(shown, "—", "{value:?} missing is not zero");
            }
        }
        assert_eq!(view.rank, None);
        assert_eq!(view.prestige, None);
        assert_eq!(view.rank_points_pct, None);
        assert_eq!(profile_help(&snap, &text), "Title: —");
    }

    #[test]
    fn page_panel_spawns_with_the_shared_chrome_and_heading_bands() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_status_page_panel);
        app.update();
        let (chrome, width) = app
            .world_mut()
            .query_filtered::<(&crate::hud::chrome::PanelChrome, &Node), With<StatusPagePanel>>()
            .single(app.world())
            .map(|(chrome, node)| (*chrome, node.width))
            .unwrap();
        assert!(chrome.is_menu_window());
        assert_eq!(width, PAGE_PANEL_WIDTH.val());
        let mut bands = app
            .world_mut()
            .query_filtered::<(), With<crate::hud::chrome::HeadingBand>>();
        assert_eq!(
            bands.iter(app.world()).count(),
            2,
            "page name and Monstrosity"
        );
    }

    /// The longest recorded names leave room for their gap and a three digit
    /// value in both pairs of the reference panel width.
    #[test]
    fn longest_skill_names_keep_a_gap_to_their_values() {
        let size = style::text_size::VALUE.pt();
        let width = |text: &str| {
            kuluu_render_ui::ui_font::text_width_px(text, size)
                + style::text_size::NARROW_TRACKING_PX * text.chars().count() as f32
        };
        // The frame's border is 1 point on each side.
        let room = PAGE_PANEL_WIDTH.pt() - 2.0 - TEXT_INSET.pt() * 2.0;
        assert!(LABEL_VALUE_GAP.pt() > 0.0);
        for name in [
            "Hand-to-Hand",
            "Marksmanship",
            "Great Katana",
            "Puppetmaster",
        ] {
            let pair = width(name) + LABEL_VALUE_GAP.pt() + width("373");
            assert!(
                pair * 2.0 + PAIR_GAP.pt() <= room,
                "{name}: {pair} of {room}"
            );
        }
    }

    #[test]
    fn pair_values_right_align_in_their_own_grid_columns() {
        let mut app = App::new();
        app.insert_resource(StatusPageOpen::CombatSkills)
            .insert_resource(SceneState {
                snapshot: kuluu_snapshot::SceneSnapshot {
                    skill_base: warrior_skills(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .init_resource::<ActiveOverlay>()
            .add_systems(Startup, spawn_status_page_panel)
            .add_systems(Update, update_status_page_panel);
        app.update();
        let (display, columns, gap) = app
            .world_mut()
            .query_filtered::<&Node, With<StatusPageCells>>()
            .single(app.world())
            .map(|n| (n.display, n.grid_template_columns.clone(), n.column_gap))
            .unwrap();
        assert_eq!(display, Display::Grid);
        assert_eq!(columns, PageColumns::Pairs.tracks());
        assert_eq!(gap, LABEL_VALUE_GAP.val());
        let mut cells = app.world_mut().query::<(&StatusPageCell, &Node)>();
        for (cell, node) in cells.iter(app.world()) {
            assert_eq!(node.width, Val::Auto, "no fixed column width");
            let want = if cell.slot % 2 == 1 {
                JustifySelf::End
            } else {
                JustifySelf::Start
            };
            assert_eq!(node.justify_self, want);
        }
    }

    #[test]
    fn profile_page_closes_with_the_status_list() {
        let mut app = App::new();
        app.insert_resource(StatusPageOpen::Profile)
            .insert_resource(kuluu_render_ui::input_mode::InputMode::Menu(
                kuluu_render_ui::input_mode::MenuStack::root(),
            ));
        app.add_systems(Update, close_status_page_outside_status);
        app.update();
        assert_eq!(
            *app.world().resource::<StatusPageOpen>(),
            StatusPageOpen::None
        );
    }

    #[test]
    fn play_time_line_uses_the_reference_sentence_and_waits_for_the_report() {
        let mut snap = kuluu_snapshot::SceneSnapshot::default();
        assert_eq!(play_time_chat_line(&snap), None);
        let now = kuluu_snapshot::recast_now_unix();
        snap.play_time_synced_unix = now;
        snap.play_time_s = 0;
        let line = play_time_chat_line(&snap).unwrap();
        assert!(line.starts_with("Total time played is: "), "{line}");
        assert!(line.ends_with('.'), "{line}");
    }

    #[test]
    fn primary_attrs_count_is_seven() {
        assert_eq!(PRIMARY_ATTRS.len(), 7);
        assert_eq!(PRIMARY_ATTRS[0], "STR");
        assert_eq!(PRIMARY_ATTRS[6], "CHR");
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::hud::row_budget_probe::{app, assert_fixed, cases};

    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        for (window, scale) in cases() {
            for page in [StatusPageOpen::Profile, StatusPageOpen::JobLevels] {
                let mut laid = app(window, scale);
                laid.insert_resource(page)
                    .init_resource::<SceneState>()
                    .init_resource::<ActiveOverlay>()
                    .add_systems(Startup, spawn_status_page_panel)
                    .add_systems(Update, update_status_page_panel);
                laid.world_mut()
                    .resource_mut::<SceneState>()
                    .snapshot
                    .job_levels = vec![99; 23];
                let case = format!("{window} x{scale} {page:?}");
                assert_fixed::<StatusPagePanel>(&mut laid, window, scale, Some(2.0), &case);
            }
        }
    }
}
