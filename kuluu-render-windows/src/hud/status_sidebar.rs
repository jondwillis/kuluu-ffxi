//! The Status sidebar: the player's name, job, vitals, attributes and
//! experience. The reference shows it at the upper left while the Status list
//! has the cursor, with every Status page to its right
//! (docs/status-sidebar-observations.json).

use bevy::ecs::schedule::{InternedScheduleLabel, ScheduleLabel};
use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineHeight};

use super::layout::{HudPlace, HudRegion};
use super::menu_navigation::{MenuPageId, MenuRoute};
use super::status_panel::PRIMARY_ATTRS;
use super::style::{self, bar, space, theme};
use kuluu_render_core::snapshot::SceneState;
use kuluu_render_ui::input_mode::{InputMode, MenuKind};

/// Space after each character of a Status column line. The reference letter-spaces
/// these lines, so its labels, job lines and vitals run wider than the bare face.
const TRACKING: LetterSpacing = LetterSpacing::Px(TRACKING_PX);
const TRACKING_PX: f32 = 0.75;
/// Room on each side of a capital I in an all-capital label, as a share of the text
/// size. The reference gives I about as wide a cell as the other capitals, so VIT
/// and INT run as wide as STR.
const CAPITAL_I_BEARING_EM: f32 = 0.18;
/// The room of a name or job line: [`space::PANEL_WIDTH`] less the frame border and
/// [`IDENTITY_PADDING`].
const IDENTITY_LINE_WIDTH: style::Length = style::Length::points(104.0);

/// ILv, HP, MP and TP, then the seven attributes.
const VALUE_LINES: usize = 4 + PRIMARY_ATTRS.len();
/// One more for the monster sidebar, which has two lines for the item level.
const VALUE_ROWS: usize = VALUE_LINES + 1;
const VITAL_LABELS: [&str; 4] = ["ILv", "HP", "MP", "TP"];
/// Text size that fits the longest line, the item level line, in the panel
/// width with room between label and value.
const TEXT_SIZE: style::Length = style::Length::points(11.0);
/// The job line's size, in the narrow proportional menu face. The reference
/// keeps "Lv99 White Mage" on one line of the panel width; the monospaced
/// HUD face wrapped it, and the menu face at [`TEXT_SIZE`] still did.
const JOB_TEXT_SIZE: style::Length = style::Length::points(10.0);
/// The name's size. At [`TEXT_SIZE`] the narrow menu face draws it under 0.9 of
/// the reference width (predicted from font advances, unverified on screen); it
/// keeps the value lines' pitch.
const NAME_TEXT_SIZE: style::Length = style::Length::points(12.0);
/// The width of a TP or attribute line. It ends the values 72 points into the
/// window, as the reference does, after the frame border and
/// [`IDENTITY_PADDING`]
/// (docs/ui-check-fixed-pitch-surfaces-implement-084c-w336-20261225.json).
const STAT_COLUMN_WIDTH: style::Length = style::Length::points(68.0);
/// The M.Level line colour while s2c 0x061 flag bit 1 is set. Sampled from the
/// reference highlight frame (docs/master-levels-paired-impl-ml-w24-20261205.json),
/// where the line matches the blue of the locked panel's "Level" line.
const MASTER_HIGHLIGHT: Color = theme::PANEL_HIGHLIGHT;
/// Line pitch beyond the text size. The reference draws the 11 point value
/// lines at a 13 point pitch
/// (docs/ui-size-alignment-paired-implement-084c-w87-20261224.json).
const LINE_LEADING: style::Length = style::Length::points(2.0);
/// Padding inside the identity frames of the Status and Equipment windows, so
/// that their rows start on the reference's left edge.
pub(super) const IDENTITY_PADDING: style::Length = style::Length::points(3.0);

/// The height of one line of `size` text in an identity frame.
fn line_pitch(size: f32) -> style::Length {
    style::Length::points(size).plus(LINE_LEADING)
}

/// [`line_pitch`] as a text line height, which follows the HUD scale.
pub(super) fn value_line_height(size: f32) -> LineHeight {
    LineHeight::RelativeToFont(line_pitch(size).pt() / size)
}

/// The face, size, pitch and outline of a value line in a Status column. The
/// automaton and Blue Magic set Status columns draw the same lines.
pub(super) fn status_text_style() -> impl Bundle {
    (
        style::text_font(TEXT_SIZE),
        value_line_height(TEXT_SIZE.pt()),
        style::text_outline(),
        TRACKING,
        super::typography::MenuLabelFace,
    )
}

/// The name line of a Status column, on the value lines' pitch.
pub(super) fn status_name_style() -> impl Bundle {
    (
        style::text_font(NAME_TEXT_SIZE),
        LineHeight::RelativeToFont(line_pitch(TEXT_SIZE.pt()).pt() / NAME_TEXT_SIZE.pt()),
        style::text_outline(),
        TRACKING,
        super::typography::MenuLabelFace,
    )
}

/// A job line of a Status column.
pub(super) fn status_job_style() -> impl Bundle {
    (
        style::text_font(JOB_TEXT_SIZE),
        value_line_height(JOB_TEXT_SIZE.pt()),
        style::text_outline(),
        TRACKING,
        super::typography::MenuLabelFace,
    )
}

/// The width of the line labelled `label`: the TP and attribute values end
/// mid-window, and every other value ends at the window's edge.
fn value_row_width(label: &str) -> Val {
    if label == VITAL_LABELS[3] || PRIMARY_ATTRS.contains(&label) {
        STAT_COLUMN_WIDTH.val()
    } else {
        Val::Auto
    }
}

/// The reference sets the HP line apart from the lines above it.
pub(super) fn value_row_margin(label: &str) -> UiRect {
    if label == VITAL_LABELS[1] {
        UiRect::top(space::GUTTER.val())
    } else {
        UiRect::ZERO
    }
}

/// A label as runs of one letter spacing each, and the room before its first
/// letter. Only an all-capital label gives a capital I its side bearings.
fn label_runs(label: &str) -> (f32, Vec<(String, f32)>) {
    let bearing = if label.chars().all(|c| c.is_ascii_uppercase()) {
        TEXT_SIZE.pt() * CAPITAL_I_BEARING_EM
    } else {
        0.0
    };
    let room = |c: Option<char>| if c == Some('I') { bearing } else { 0.0 };
    let mut runs: Vec<(String, f32)> = Vec::new();
    let mut chars = label.chars().peekable();
    while let Some(c) = chars.next() {
        // Letter spacing follows its letter, so the room before an I sits on the
        // letter ahead of it.
        let spacing = TRACKING_PX + room(Some(c)) + room(chars.peek().copied());
        match runs.last_mut() {
            Some((run, last)) if *last == spacing => run.push(c),
            _ => runs.push((c.to_string(), spacing)),
        }
    }
    (room(label.chars().next()), runs)
}

/// Writes `label` into a label text entity, one span for each further run of
/// [`label_runs`].
fn set_label(entity: &mut EntityCommands, label: &str) {
    let (lead, runs) = label_runs(label);
    let mut runs = runs.into_iter();
    let (first, spacing) = runs.next().unwrap_or_else(|| (String::new(), TRACKING_PX));
    entity.despawn_related::<Children>().insert((
        Text::new(first),
        LetterSpacing::Px(spacing),
        Node {
            padding: UiRect::left(style::Length::points(lead).val()),
            ..default()
        },
    ));
    entity.with_children(|text| {
        for (run, spacing) in runs {
            text.spawn((
                TextSpan::new(run),
                status_text_style(),
                TextColor(theme::TEXT),
            ))
            .insert(LetterSpacing::Px(spacing));
        }
    });
}

/// The label a sidebar value line shows.
#[derive(Component, Default)]
struct LineLabel(&'static str);

fn spell_labels(mut commands: Commands, labels: Query<(Entity, &LineLabel), Changed<LineLabel>>) {
    for (entity, label) in &labels {
        set_label(&mut commands.entity(entity), label.0);
    }
}

/// One label and value line of a Status column that is drawn once, with the
/// value's gear or buff bonus in [`theme::GOOD`].
pub(super) fn spawn_value_line(
    column: &mut ChildSpawnerCommands,
    label: &str,
    value: &str,
    margin: UiRect,
) {
    let (base, bonus) = split_raise(value);
    column
        .spawn(Node {
            width: value_row_width(label),
            margin,
            ..line(JustifyContent::SpaceBetween)
        })
        .with_children(|row| {
            set_label(
                &mut row.spawn((status_text_style(), TextColor(theme::TEXT))),
                label,
            );
            let mut text = row.spawn((
                Text::new(base),
                status_text_style(),
                TextColor(theme::TEXT),
                TextLayout::no_wrap(),
            ));
            if let Some(bonus) = bonus {
                text.with_child((
                    TextSpan::new(format!(" {bonus}")),
                    status_text_style(),
                    TextColor(theme::GOOD),
                ));
            }
        });
}

/// The emphasis of the main job line and the Level readout. The reference
/// draws them blue, and the EXP and NEXT Level lines grey, while the merit word
/// reports capped experience. Otherwise all of them are white, at any level
/// (docs/status-gates-and-job-line-colour-paired-implement-1462-w38-20261222.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobLineEmphasis {
    Highlight,
    Normal,
}

impl JobLineEmphasis {
    fn of(snap: &kuluu_snapshot::SceneSnapshot) -> Self {
        match snap.progression.merit {
            Some(merit) if merit.exp_capped => Self::Highlight,
            _ => Self::Normal,
        }
    }

    pub fn colour(self) -> Color {
        match self {
            Self::Highlight => theme::PANEL_HIGHLIGHT,
            Self::Normal => theme::TEXT,
        }
    }

    fn exp_colour(self) -> Color {
        match self {
            Self::Highlight => theme::NEUTRAL_GREY,
            Self::Normal => theme::TEXT,
        }
    }
}

/// Shows the sidebar while the Status list is the current menu level.
pub struct StatusSidebarPlugin {
    spawn_schedule: InternedScheduleLabel,
}

impl StatusSidebarPlugin {
    /// `schedule` spawns the sidebar; the host despawns `InGameEntity` roots.
    pub fn new(schedule: impl ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

impl Plugin for StatusSidebarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<super::monster_grid::MonsterGrid>()
            .add_systems(self.spawn_schedule, spawn_status_sidebar)
            .add_systems(
                Update,
                (
                    (
                        update_status_sidebar,
                        arrange_value_rows,
                        spell_labels,
                        fit_identity_lines,
                    )
                        .chain(),
                    update_cost_block,
                    update_covered_name_box,
                ),
            );
    }
}

/// What the sidebar shows, as text.
#[derive(Debug, Clone, PartialEq)]
pub struct StatusSidebarModel {
    pub name: String,
    pub job: String,
    /// The support job line, empty when no support job is set.
    pub sub_job: String,
    pub job_emphasis: JobLineEmphasis,
    /// Label and value of each line under the job line.
    pub lines: Vec<(&'static str, String)>,
    pub level: String,
    pub exp: String,
    pub next: String,
    /// Share of the experience bar that is full, from 0 to 1.
    pub exp_fill: f32,
    /// M. Level, Exemplar Points and Next M. Level, once s2c 0x061 unlocks them.
    pub master: Option<[(String, String); 3]>,
    /// Share of the exemplar gauge that is full, from 0 to 1.
    pub master_fill: f32,
    /// The M.Level line is drawn in [`MASTER_HIGHLIGHT`].
    pub master_highlight: bool,
}

pub fn status_sidebar_model(
    snap: &kuluu_snapshot::SceneSnapshot,
    text: &super::status_text::StatusText,
) -> StatusSidebarModel {
    let summary = super::character_summary::character_summary(snap, text);
    let jobs = kuluu_render_core::snapshot::self_jobs(snap);
    let me = kuluu_render_core::snapshot::resolve_self(&snap.party, snap.self_char_id);
    let stats = snap.stats.as_ref();
    let of_max = |now: Option<u32>, max: Option<u32>| match (now, max) {
        (Some(now), Some(max)) => format!("{now}/{max}"),
        (Some(now), None) => now.to_string(),
        _ => "—".to_string(),
    };
    let mut lines: [(&'static str, String); VALUE_LINES] = Default::default();
    lines[0] = ("ILv", summary.item_level_value());
    lines[1] = (
        "HP",
        of_max(me.map(|me| me.hp), stats.map(|stats| stats.hp_max)),
    );
    lines[2] = (
        "MP",
        of_max(me.map(|me| me.mp), stats.map(|stats| stats.mp_max)),
    );
    lines[3] = (
        "TP",
        me.map_or_else(|| "—".to_string(), |me| me.tp.to_string()),
    );
    for (index, label) in PRIMARY_ATTRS.iter().enumerate() {
        let value = match stats {
            Some(stats) => {
                let base = [
                    stats.str_, stats.dex, stats.vit, stats.agi, stats.int_, stats.mnd, stats.chr,
                ][index];
                match stats.bonus[index] {
                    0 => base.to_string(),
                    bonus => format!("{base} {bonus:+}"),
                }
            }
            None => "—".to_string(),
        };
        lines[VITAL_LABELS.len() + index] = (label, value);
    }
    let (exp, next) = stats.map_or((0, 0), |stats| (stats.exp, stats.exp_next));
    let master = stats
        .filter(|stats| stats.master_levels_unlocked())
        .map(|stats| {
            [
                (
                    super::status_text::MASTER_LEVEL_LABEL,
                    stats.master_level.to_string(),
                ),
                (
                    super::status_text::EXEMPLAR_POINTS_LABEL,
                    super::format_grouped_u32(stats.exemplar_points),
                ),
                (
                    super::status_text::NEXT_MASTER_LEVEL_LABEL,
                    super::format_grouped_u32(stats.exemplar_next),
                ),
            ]
            .map(|(label, value)| (text.master_label(label).to_string(), value))
        });
    let master_fill = stats.map_or(0.0, |stats| {
        if stats.exemplar_next == 0 {
            0.0
        } else {
            (stats.exemplar_points as f32 / stats.exemplar_next as f32).clamp(0.0, 1.0)
        }
    });
    let master_highlight = stats.is_some_and(|stats| {
        stats.mastery_flags & kuluu_snapshot::CharStats::MASTERY_HIGHLIGHT != 0
    });
    StatusSidebarModel {
        master,
        master_fill,
        master_highlight,
        name: summary.name,
        job: summary.job,
        sub_job: summary.sub_job,
        job_emphasis: JobLineEmphasis::of(snap),
        lines: lines.into(),
        level: jobs.map_or_else(
            || "Level —".to_string(),
            |jobs| format!("Level {}", jobs.main_level),
        ),
        exp: stats.map_or_else(
            || "—".to_string(),
            |_| super::format_grouped_u32(u32::from(exp)),
        ),
        next: stats.map_or_else(
            || "—".to_string(),
            |_| super::format_grouped_u32(u32::from(next)),
        ),
        exp_fill: if next == 0 {
            0.0
        } else {
            (f32::from(exp) / f32::from(next)).clamp(0.0, 1.0)
        },
    }
}

/// True when the Status list is the current menu level, or only the Unity
/// submenu or the Trust Ascension type list opened above it. The reference
/// keeps the sidebar beside both. A list that opens over Status, such as
/// Currencies or a Celestite editor, hides it.
pub fn status_list_is_current(mode: &InputMode) -> bool {
    let InputMode::Menu(stack) = mode.menu_presentation() else {
        return false;
    };
    let Some(status) = stack
        .levels
        .iter()
        .rposition(|level| level.kind == MenuKind::Status)
    else {
        return false;
    };
    stack.levels[status + 1..].iter().all(|level| {
        matches!(
            level.kind,
            MenuKind::Provided {
                route: MenuRoute::Unity,
                ..
            } | MenuKind::Provided {
                route: MenuRoute::TrustAscension,
                page: MenuPageId::ROOT,
            }
        )
    })
}

/// The Customization windows of a monipulator keep the status panel beside them.
pub fn customization_is_open(mode: &InputMode) -> bool {
    let InputMode::Menu(stack) = mode.menu_presentation() else {
        return false;
    };
    stack.levels.iter().any(|level| {
        matches!(
            level.kind,
            MenuKind::Provided {
                route: crate::hud::menu_navigation::MenuRoute::Customization,
                ..
            }
        )
    })
}

/// True while the status panel is on screen.
pub(super) fn sidebar_is_shown(
    mode: Option<&InputMode>,
    progression: Option<&super::progression_panel::ProgressionPanelView>,
) -> bool {
    progression_is_open(progression)
        || mode.is_some_and(|mode| customization_is_open(mode) || status_list_is_current(mode))
}

fn progression_is_open(
    progression: Option<&super::progression_panel::ProgressionPanelView>,
) -> bool {
    progression.is_some_and(|view| !view.is_empty() && !view.list)
}

#[derive(Component)]
pub struct StatusSidebar;

/// One text of the sidebar. Each also carries
/// [`MenuLabelFace`](super::typography::MenuLabelFace): the reference draws the
/// window in a proportional italic face.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSidebarText {
    Name,
    Job,
    SubJob,
    Label(usize),
    Value(usize),
    Level,
    ExpLabel,
    Exp,
    NextLabel,
    Next,
    MasterLabel(usize),
    MasterValue(usize),
}

#[derive(Component)]
struct ExpFill;

/// One label and value line of the identity frame, by its index in
/// [`StatusSidebarModel::lines`].
#[derive(Component)]
struct ValueRow(usize);

/// The bonus that follows the value of a line, in its own colour.
#[derive(Component)]
pub(super) struct ValueRaise(usize);

/// A value line's base, and the gear or buff bonus that raises it, which is
/// drawn in [`theme::GOOD`]. A value that nothing raises has no bonus part.
pub(super) fn split_raise(value: &str) -> (&str, Option<&str>) {
    match value.split_once(' ') {
        Some((base, bonus)) if bonus.starts_with('+') => (base, Some(bonus)),
        _ => (value, None),
    }
}

/// The level and experience frame, hidden while a progression readout takes
/// its place under the identity panel.
#[derive(Component)]
struct LevelFrame;

/// The experience lines and bar, which the monster cost replaces.
#[derive(Component)]
struct ProgressBlock;

/// The "Cost" lines of the monster Faculties pages.
#[derive(Component)]
struct CostBlock;

#[derive(Component)]
struct CostValue;

/// The master level lines; shown only while the unlock bit is set. They
/// replace the [`LevelBlock`].
#[derive(Component)]
struct MasterBlock;

/// The Level, EXP and NEXT lines; hidden while the master level lines show.
#[derive(Component)]
struct LevelBlock;

fn text(parent: &mut ChildSpawnerCommands, role: StatusSidebarText, initial: &str) {
    parent.spawn((
        role,
        Text::new(initial),
        status_text_style(),
        TextColor(theme::TEXT),
    ));
}

fn text_colour(role: StatusSidebarText, model: &StatusSidebarModel) -> Color {
    match role {
        StatusSidebarText::Job | StatusSidebarText::Level => model.job_emphasis.colour(),
        StatusSidebarText::ExpLabel
        | StatusSidebarText::Exp
        | StatusSidebarText::NextLabel
        | StatusSidebarText::Next => model.job_emphasis.exp_colour(),
        // While highlighted, the reference turns the M.Level line blue and
        // dims the Exemplar Points and Next M.Level lines.
        StatusSidebarText::MasterLabel(index) | StatusSidebarText::MasterValue(index) => {
            match (model.master_highlight, index) {
                (true, 0) => MASTER_HIGHLIGHT,
                (true, _) => theme::MUTED,
                (false, _) => theme::TEXT,
            }
        }
        _ => theme::TEXT,
    }
}

/// The spacing of a name or job line: [`TRACKING`], reduced where the full spacing
/// would push a long line past [`IDENTITY_LINE_WIDTH`] and wrap it.
fn fitted_tracking(line: &str, size: f32) -> f32 {
    let chars = line.chars().count();
    if chars == 0 {
        return TRACKING_PX;
    }
    let room = IDENTITY_LINE_WIDTH.pt() - kuluu_render_ui::ui_font::menu_text_width_px(line, size);
    (room / chars as f32).clamp(0.0, TRACKING_PX)
}

fn fit_identity_lines(
    mut lines: Query<(&StatusSidebarText, &Text, &mut LetterSpacing), Changed<Text>>,
) {
    for (role, text, mut spacing) in &mut lines {
        let size = match role {
            StatusSidebarText::Name => NAME_TEXT_SIZE,
            StatusSidebarText::Job | StatusSidebarText::SubJob => JOB_TEXT_SIZE,
            _ => continue,
        };
        let want = LetterSpacing::Px(fitted_tracking(&text.0, size.pt()));
        if *spacing != want {
            *spacing = want;
        }
    }
}

fn line(justify: JustifyContent) -> Node {
    Node {
        justify_content: justify,
        align_self: AlignSelf::Stretch,
        ..default()
    }
}

/// The sidebar's offset from the other windows of its row. It stands level
/// with the help bar, except in Customization, where the reference keeps the
/// help bar's window title above it
/// (docs/monstrosity-naming-and-faculties-filters-reference-implement-084c-w77-20261224.json,
/// `naming.windows`).
fn sidebar_top(customization: bool) -> Val {
    if customization {
        Val::ZERO
    } else {
        (-space::TOP_ROW.plus(space::GUTTER)).val()
    }
}

fn spawn_status_sidebar(mut commands: Commands) {
    let frame = || {
        let (mut node, chrome) = super::chrome::hud_frame();
        node.width = space::PANEL_WIDTH.val();
        node.row_gap = Val::ZERO;
        (node, chrome, GlobalZIndex(style::WINDOW_Z))
    };
    commands
        .spawn((
            kuluu_render_core::components::InGameEntity,
            StatusSidebar,
            crate::hud::item_screen::CoversCompassClock,
            // The identity frame stands where the help bar's name box is.
            super::menu_help_bar::CoversHelpName,
            // Before the Status page panel in the same row.
            HudPlace::at(HudRegion::LeftStack).order(-1),
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: space::GUTTER.val(),
                display: Display::None,
                margin: UiRect::top(sidebar_top(false)),
                ..default()
            },
        ))
        .with_children(|sidebar| {
            let (mut node, chrome, layer) = frame();
            node.padding = UiRect::all(IDENTITY_PADDING.val());
            let identity = (node, chrome, layer);
            sidebar.spawn(identity).with_children(|panel| {
                super::chrome::spawn_title_row(panel, |row| {
                    style::spawn_title(row, (), "Status");
                });
                panel.spawn((
                    StatusSidebarText::Name,
                    Text::new(""),
                    status_name_style(),
                    TextColor(theme::TEXT),
                ));
                for role in [StatusSidebarText::Job, StatusSidebarText::SubJob] {
                    panel.spawn((
                        role,
                        Text::new(""),
                        status_job_style(),
                        TextColor(theme::TEXT),
                        // Without a support job the line stays as a blank one.
                        Node {
                            min_height: line_pitch(JOB_TEXT_SIZE.pt()).val(),
                            ..default()
                        },
                    ));
                }
                for index in 0..VALUE_ROWS {
                    panel
                        .spawn((ValueRow(index), line(JustifyContent::SpaceBetween)))
                        .with_children(|row| {
                            row.spawn((
                                StatusSidebarText::Label(index),
                                LineLabel::default(),
                                Text::new(""),
                                status_text_style(),
                                TextColor(theme::TEXT),
                            ));
                            row.spawn((
                                StatusSidebarText::Value(index),
                                Text::new(""),
                                style::text_font(TEXT_SIZE),
                                value_line_height(TEXT_SIZE.pt()),
                                TextColor(theme::TEXT),
                                style::text_outline(),
                                super::typography::MenuLabelFace,
                                TRACKING,
                                TextLayout::no_wrap(),
                            ))
                            .with_child((
                                ValueRaise(index),
                                TextSpan::new(""),
                                style::text_font(TEXT_SIZE),
                                value_line_height(TEXT_SIZE.pt()),
                                TextColor(theme::GOOD),
                                super::typography::MenuLabelFace,
                                TRACKING,
                            ));
                        });
                }
            });
            sidebar.spawn((frame(), LevelFrame)).with_children(|panel| {
                panel
                    .spawn((
                        CostBlock,
                        Node {
                            flex_direction: FlexDirection::Column,
                            align_self: AlignSelf::Stretch,
                            display: Display::None,
                            ..default()
                        },
                    ))
                    .with_children(|block| {
                        block.spawn((
                            Text::new("Cost"),
                            style::text_font(TEXT_SIZE),
                            TextColor(theme::TEXT),
                            style::text_outline(),
                        ));
                        block
                            .spawn(line(JustifyContent::FlexEnd))
                            .with_children(|row| {
                                row.spawn((
                                    CostValue,
                                    Text::new(""),
                                    style::text_font(TEXT_SIZE),
                                    TextColor(theme::TEXT),
                                    style::text_outline(),
                                ));
                            });
                    });
                panel
                    .spawn((
                        ProgressBlock,
                        Node {
                            flex_direction: FlexDirection::Column,
                            align_self: AlignSelf::Stretch,
                            ..default()
                        },
                    ))
                    .with_children(|panel| {
                        panel
                            .spawn((
                                LevelBlock,
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    align_self: AlignSelf::Stretch,
                                    ..default()
                                },
                            ))
                            .with_children(|block| {
                                block.spawn((
                                    StatusSidebarText::Level,
                                    Text::new(""),
                                    TRACKING,
                                    style::text_font(TEXT_SIZE),
                                    TextColor(theme::TEXT),
                                    style::text_outline(),
                                    super::typography::MenuLabelFace,
                                ));
                                text(block, StatusSidebarText::ExpLabel, "EXP");
                                block
                                    .spawn(line(JustifyContent::FlexEnd))
                                    .with_children(|row| {
                                        text(row, StatusSidebarText::Exp, "");
                                    });
                                text(block, StatusSidebarText::NextLabel, "NEXT Level");
                                block
                                    .spawn(line(JustifyContent::FlexEnd))
                                    .with_children(|row| {
                                        text(row, StatusSidebarText::Next, "");
                                    });
                            });
                        panel
                            .spawn((
                                MasterBlock,
                                Node {
                                    flex_direction: FlexDirection::Column,
                                    align_self: AlignSelf::Stretch,
                                    display: Display::None,
                                    ..default()
                                },
                            ))
                            .with_children(|block| {
                                // The reference puts the M.Level value on its label's line.
                                block
                                    .spawn(line(JustifyContent::SpaceBetween))
                                    .with_children(|row| {
                                        text(row, StatusSidebarText::MasterLabel(0), "");
                                        text(row, StatusSidebarText::MasterValue(0), "");
                                    });
                                for index in 1..3 {
                                    text(block, StatusSidebarText::MasterLabel(index), "");
                                    block.spawn(line(JustifyContent::FlexEnd)).with_children(
                                        |row| {
                                            text(row, StatusSidebarText::MasterValue(index), "");
                                        },
                                    );
                                }
                            });
                        panel
                            .spawn((
                                Node {
                                    align_self: AlignSelf::Stretch,
                                    height: space::GUTTER.times(2.0).val(),
                                    margin: UiRect::top(space::GUTTER.val()),
                                    ..default()
                                },
                                BackgroundColor(bar::MP_TRACK),
                            ))
                            .with_child((
                                ExpFill,
                                Node {
                                    width: Val::Percent(0.0),
                                    height: Val::Percent(100.0),
                                    ..default()
                                },
                                BackgroundColor(bar::HP_FILL),
                            ));
                    });
            });
        });
}

fn update_status_sidebar(
    mode: Option<Res<InputMode>>,
    state: Res<SceneState>,
    mut sidebar: Query<&mut Node, (With<StatusSidebar>, Without<ExpFill>)>,
    mut texts: Query<(&StatusSidebarText, &mut Text, &mut TextColor)>,
    mut raises: Query<(&ValueRaise, &mut TextSpan)>,
    mut labels: Query<(&StatusSidebarText, &mut LineLabel)>,
    mut fill: Query<&mut Node, (With<ExpFill>, Without<StatusSidebar>)>,
    mut master: Query<
        &mut Node,
        (
            With<MasterBlock>,
            Without<StatusSidebar>,
            Without<ExpFill>,
            Without<LevelBlock>,
        ),
    >,
    mut level_block: Query<
        &mut Node,
        (
            With<LevelBlock>,
            Without<StatusSidebar>,
            Without<ExpFill>,
            Without<MasterBlock>,
        ),
    >,
    status_text: Option<Res<super::status_text::StatusText>>,
    progression: Option<Res<super::progression_panel::ProgressionPanelView>>,
    command_text: Option<Res<crate::command_text::OriginalCommandText>>,
    mut level_frame: Query<
        &mut Node,
        (
            With<LevelFrame>,
            Without<StatusSidebar>,
            Without<ExpFill>,
            Without<MasterBlock>,
            Without<LevelBlock>,
        ),
    >,
) {
    let Ok(mut node) = sidebar.single_mut() else {
        return;
    };
    let progression_open = progression_is_open(progression.as_deref());
    if let Ok(mut frame) = level_frame.single_mut() {
        let display = if progression_open {
            Display::None
        } else {
            Display::Flex
        };
        if frame.display != display {
            frame.display = display;
        }
    }
    let customization = mode.as_deref().is_some_and(customization_is_open);
    let display = if sidebar_is_shown(mode.as_deref(), progression.as_deref()) {
        Display::Flex
    } else {
        Display::None
    };
    if node.display != display {
        node.display = display;
    }
    let top = sidebar_top(customization);
    if node.margin.top != top {
        node.margin.top = top;
    }
    if display == Display::None {
        return;
    }
    let fallback = super::status_text::StatusText::default();
    let mut model =
        status_sidebar_model(&state.snapshot, status_text.as_deref().unwrap_or(&fallback));
    let live = state.snapshot.is_monipulator();
    let monipulator = mode
        .as_deref()
        .map_or(live, |mode| mode.window_monipulator(MenuKind::Status, live));
    super::monster_sidebar::apply_monster(&mut model, &state.snapshot, monipulator, |species| {
        let text = command_text.as_deref()?;
        let name = text.monster_species(species)?.name;
        let tokens = state.snapshot.self_monster?.name_tokens;
        Some(ffxi_dat::monipulator::monster_short_name(
            text.monster_name_words(),
            tokens,
            &name,
        ))
    });
    if let Ok(mut block) = master.single_mut() {
        let display = if model.master.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        if block.display != display {
            block.display = display;
        }
    }
    if let Ok(mut block) = level_block.single_mut() {
        let display = if model.master.is_some() {
            Display::None
        } else {
            Display::Flex
        };
        if block.display != display {
            block.display = display;
        }
    }
    for (role, mut text, mut color) in &mut texts {
        let want_color = text_colour(*role, &model);
        if color.0 != want_color {
            color.0 = want_color;
        }
        if let StatusSidebarText::Value(index) = *role {
            let value = model.lines.get(index).map_or("", |line| line.1.as_str());
            let (base, bonus) = split_raise(value);
            // The space stays with the base, so the bonus span is the number.
            let want = bonus.map_or_else(|| base.to_string(), |_| format!("{base} "));
            if **text != want {
                **text = want;
            }
            continue;
        }
        let want = match *role {
            StatusSidebarText::MasterLabel(index) => {
                model.master.as_ref().map_or("", |m| m[index].0.as_str())
            }
            StatusSidebarText::MasterValue(index) => {
                model.master.as_ref().map_or("", |m| m[index].1.as_str())
            }
            StatusSidebarText::Name => model.name.as_str(),
            StatusSidebarText::Job => model.job.as_str(),
            StatusSidebarText::SubJob => model.sub_job.as_str(),
            StatusSidebarText::Level => model.level.as_str(),
            StatusSidebarText::Exp => model.exp.as_str(),
            StatusSidebarText::Next => model.next.as_str(),
            StatusSidebarText::Value(_)
            | StatusSidebarText::Label(_)
            | StatusSidebarText::ExpLabel
            | StatusSidebarText::NextLabel => continue,
        };
        if **text != want {
            **text = want.to_string();
        }
    }
    for (role, mut label) in &mut labels {
        let StatusSidebarText::Label(index) = *role else {
            continue;
        };
        let want = model.lines.get(index).map_or("", |line| line.0);
        if label.0 != want {
            label.0 = want;
        }
    }
    for (raise, mut span) in &mut raises {
        let value = model.lines.get(raise.0).map_or("", |line| line.1.as_str());
        let want = split_raise(value).1.unwrap_or_default();
        if span.0 != want {
            span.0 = want.to_string();
        }
    }
    if let Ok(mut fill) = fill.single_mut() {
        let share = if model.master.is_some() {
            model.master_fill
        } else {
            model.exp_fill
        };
        let width = Val::Percent(share * 100.0);
        if fill.width != width {
            fill.width = width;
        }
    }
}

/// Swaps the experience lines for the monster cost on the Faculties pages.
fn update_cost_block(
    grid: Res<super::monster_grid::MonsterGrid>,
    mut progress: Query<&mut Node, (With<ProgressBlock>, Without<CostBlock>)>,
    mut cost: Query<&mut Node, (With<CostBlock>, Without<ProgressBlock>)>,
    mut values: Query<&mut Text, With<CostValue>>,
) {
    let model = grid.0.filter(|model| model.show_cost);
    let shown = |visible| {
        if visible {
            Display::Flex
        } else {
            Display::None
        }
    };
    for mut node in &mut progress {
        let want = shown(model.is_none());
        if node.display != want {
            node.display = want;
        }
    }
    for mut node in &mut cost {
        let want = shown(model.is_some());
        if node.display != want {
            node.display = want;
        }
    }
    let Some(model) = model else {
        return;
    };
    for mut text in &mut values {
        let want = model.cost_value();
        if text.0 != want {
            text.0 = want;
        }
    }
}

/// The panel covers the help bar's name box, except in Customization, where the
/// bar keeps its window title above the panel.
fn update_covered_name_box(
    mode: Option<Res<InputMode>>,
    sidebar: Query<(Entity, Has<super::menu_help_bar::CoversHelpName>), With<StatusSidebar>>,
    mut commands: Commands,
) {
    let covers = !mode.as_deref().is_some_and(customization_is_open);
    for (entity, has) in &sidebar {
        if covers && !has {
            commands
                .entity(entity)
                .insert(super::menu_help_bar::CoversHelpName);
        } else if !covers && has {
            commands
                .entity(entity)
                .remove::<super::menu_help_bar::CoversHelpName>();
        }
    }
}

/// Drops the rows past the model's lines, sets the HP line apart from the
/// level lines above it, and narrows the TP and attribute lines to
/// [`STAT_COLUMN_WIDTH`], as the reference does.
fn arrange_value_rows(
    labels: Query<(&StatusSidebarText, &LineLabel)>,
    mut rows: Query<(&ValueRow, &mut Node)>,
) {
    for (row, mut node) in &mut rows {
        let label = labels
            .iter()
            .find(|(role, _)| **role == StatusSidebarText::Label(row.0))
            .map_or("", |(_, label)| label.0);
        let display = if label.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        let margin = value_row_margin(label);
        let width = value_row_width(label);
        if node.width != width {
            node.width = width;
        }
        if node.display != display {
            node.display = display;
        }
        if node.margin != margin {
            node.margin = margin;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_render_ui::input_mode::MenuStack;

    #[test]
    fn the_window_covers_the_compass_and_clock() {
        crate::hud::item_screen::assert_covers_compass_clock::<super::StatusSidebar, _>(
            super::spawn_status_sidebar,
        );
    }

    #[test]
    fn the_sidebar_frames_take_the_plain_panel_chrome() {
        let mut app = App::new();
        app.add_systems(Startup, spawn_status_sidebar);
        app.update();
        let world = app.world_mut();
        let mut frames = world.query::<(&super::super::chrome::PanelChrome, &BorderColor)>();
        let frames: Vec<_> = frames.iter(world).collect();
        assert!(!frames.is_empty());
        for (_, border) in frames {
            assert_eq!(*border, BorderColor::all(super::super::chrome::PANEL_EDGE));
        }
    }

    fn snapshot() -> kuluu_snapshot::SceneSnapshot {
        kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(7),
            party: vec![kuluu_snapshot::PartyMember {
                id: 7,
                act_index: 0,
                name: Some("Surveyref".into()),
                hp: 52,
                mp: 0,
                tp: 0,
                hp_pct: 100,
                mp_pct: 0,
                zone_no: 0,
                main_job: 2,
                main_job_lv: 2,
                sub_job: 0,
                sub_job_lv: 0,
                is_party_leader: false,
                is_alliance_leader: false,
                party_no: 0,
                is_level_sync: false,
                in_mog_house: false,
            }],
            stats: Some(kuluu_snapshot::CharStats {
                str_: 7,
                dex: 7,
                vit: 8,
                agi: 5,
                int_: 5,
                mnd: 6,
                chr: 6,
                hp_max: 52,
                exp: 280,
                exp_next: 750,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn capped_experience_turns_the_job_lines_blue_and_the_exp_lines_grey() {
        use StatusSidebarText::*;
        let mut snap = snapshot();
        for (merit, job, exp) in [
            (None, theme::TEXT, theme::TEXT),
            (Some(false), theme::TEXT, theme::TEXT),
            (Some(true), theme::PANEL_HIGHLIGHT, theme::NEUTRAL_GREY),
        ] {
            snap.progression.merit = merit.map(|exp_capped| kuluu_snapshot::MeritValues {
                exp_capped,
                ..Default::default()
            });
            let model = status_sidebar_model(&snap, &Default::default());
            for role in [Job, Level] {
                assert_eq!(text_colour(role, &model), job, "{merit:?} {role:?}");
            }
            for role in [ExpLabel, Exp, NextLabel, Next] {
                assert_eq!(text_colour(role, &model), exp, "{merit:?} {role:?}");
            }
            assert_eq!(text_colour(SubJob, &model), theme::TEXT);
        }
    }

    /// kuluu-next-f6s0.64: fixture master-level-unlocked-0x061.
    #[test]
    fn unlocked_master_levels_replace_the_level_lines() {
        let mut snap = snapshot();
        assert!(status_sidebar_model(&snap, &Default::default())
            .master
            .is_none());
        let stats = snap.stats.as_mut().unwrap();
        stats.mastery_flags = 1;
        stats.master_level = 10;
        stats.exemplar_points = 1234;
        stats.exemplar_next = 5000;
        let model = status_sidebar_model(&snap, &Default::default());
        assert!(!model.master_highlight);
        assert!((model.master_fill - 1234.0 / 5000.0).abs() < 1e-6);
        let master = model.master.unwrap();
        assert_eq!(
            master,
            [
                ("M. Level".to_string(), "10".to_string()),
                ("Exemplar Points".to_string(), "1,234".to_string()),
                ("Next M. Level".to_string(), "5,000".to_string()),
            ]
        );
    }

    /// The reported case: the party list carries zeros for the player while
    /// CLISTATUS names Blue Mage 99 / White Mage 49.
    #[test]
    fn the_jobs_come_from_clistatus_when_the_party_entry_is_empty() {
        let mut snap = snapshot();
        snap.party[0].main_job = 0;
        snap.party[0].main_job_lv = 0;
        snap.received_clistatus_jobs = Some(kuluu_snapshot::CliStatusJobContext {
            main_job: 16,
            main_level: 99,
            sub_job: 3,
            sub_level: 49,
        });
        let model = status_sidebar_model(&snap, &Default::default());
        assert_eq!(model.job, "Lv99 Blue Mage");
        assert_eq!(model.sub_job, "Lv49 White Mage");
        assert_eq!(model.level, "Level 99");
    }

    #[test]
    fn unknown_jobs_show_no_job_name() {
        let mut snap = snapshot();
        snap.party[0].main_job = 0;
        snap.party[0].main_job_lv = 0;
        let model = status_sidebar_model(&snap, &Default::default());
        assert_eq!(model.job, "Lv —");
        assert_eq!(model.level, "Level —");
    }

    #[test]
    fn the_model_reads_as_the_reference_sidebar() {
        let model = status_sidebar_model(&snapshot(), &Default::default());
        assert_eq!(model.name, "Surveyref");
        assert_eq!(model.job, "Lv 2 Monk");
        let lines: Vec<_> = model
            .lines
            .iter()
            .map(|(label, value)| format!("{label} {value}"))
            .collect();
        assert_eq!(
            lines,
            [
                "ILv ---/ Su 0",
                "HP 52/52",
                "MP 0/0",
                "TP 0",
                "STR 7",
                "DEX 7",
                "VIT 8",
                "AGI 5",
                "INT 5",
                "MND 6",
                "CHR 6"
            ]
        );
        assert_eq!(
            (
                model.level.as_str(),
                model.exp.as_str(),
                model.next.as_str()
            ),
            ("Level 2", "280", "750")
        );
        assert!((model.exp_fill - 280.0 / 750.0).abs() < 1e-6);
    }

    #[test]
    fn a_raising_bonus_is_drawn_green_after_its_base_value() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(InputMode::World)
            .add_plugins(StatusSidebarPlugin::new(Startup));
        let mut snap = snapshot();
        if let Some(stats) = snap.stats.as_mut() {
            stats.bonus[3] = 5;
            stats.bonus[4] = -5;
        }
        app.world_mut().resource_mut::<SceneState>().snapshot = snap;
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        let world = app.world_mut();
        let spans: Vec<(usize, String, Color)> = world
            .query::<(&ValueRaise, &TextSpan, &TextColor)>()
            .iter(world)
            .filter(|(_, span, _)| !span.0.is_empty())
            .map(|(raise, span, colour)| (raise.0, span.0.clone(), colour.0))
            .collect();
        // AGI follows the four vital lines and three attributes.
        let agi = VITAL_LABELS.len() + 3;
        assert_eq!(spans, [(agi, "+5".to_string(), theme::GOOD)]);
        let values: Vec<(StatusSidebarText, String)> = world
            .query::<(&StatusSidebarText, &Text)>()
            .iter(world)
            .map(|(role, text)| (*role, text.0.clone()))
            .collect();
        for (line, want) in [(agi, "5 "), (agi + 1, "5 -5")] {
            assert!(values.contains(&(StatusSidebarText::Value(line), want.to_string())));
        }
    }

    #[test]
    fn missing_stats_show_dashes_and_an_empty_bar() {
        let mut snap = snapshot();
        snap.stats = None;
        let model = status_sidebar_model(&snap, &Default::default());
        assert_eq!(model.lines[0].1, "---/ Su 0");
        assert_eq!(model.lines[1].1, "52");
        assert_eq!(model.lines[4].1, "—");
        assert_eq!((model.exp.as_str(), model.exp_fill), ("—", 0.0));
    }

    fn sidebar_display(app: &mut App) -> Display {
        app.world_mut()
            .query_filtered::<&Node, With<StatusSidebar>>()
            .single(app.world())
            .unwrap()
            .display
    }

    #[test]
    fn the_identity_frame_takes_the_help_bar_name_box() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(InputMode::World)
            .add_plugins(StatusSidebarPlugin::new(Startup));
        app.update();
        let world = app.world_mut();
        let root = world
            .query_filtered::<&Node, With<StatusSidebar>>()
            .single(world)
            .unwrap();
        assert_eq!(root.margin.top, (-space::TOP_ROW.plus(space::GUTTER)).val());
        let covers = world
            .query_filtered::<(), (
                With<StatusSidebar>,
                With<super::super::menu_help_bar::CoversHelpName>,
            )>()
            .iter(world)
            .count();
        assert_eq!(covers, 1);
    }

    #[test]
    fn a_customization_page_leaves_the_help_bar_title_box_clear() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(InputMode::Menu(MenuStack::direct(MenuKind::Provided {
                route: MenuRoute::Customization,
                page: MenuPageId::ROOT,
            })))
            .add_plugins(StatusSidebarPlugin::new(Startup));
        app.update();
        let world = app.world_mut();
        let root = world
            .query_filtered::<&Node, With<StatusSidebar>>()
            .single(world)
            .unwrap();
        assert_eq!(root.margin.top, Val::ZERO);
        let covers = world
            .query_filtered::<(), With<super::super::menu_help_bar::CoversHelpName>>()
            .iter(world)
            .count();
        assert_eq!(covers, 0, "the bar keeps its window title");
    }

    #[test]
    fn the_monster_cost_takes_the_place_of_the_experience_lines() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(InputMode::World)
            .add_plugins(StatusSidebarPlugin::new(Startup));
        app.update();
        let shown = |app: &mut App| {
            let world = app.world_mut();
            let cost = world
                .query_filtered::<&Node, With<CostBlock>>()
                .single(world)
                .unwrap()
                .display;
            let progress = world
                .query_filtered::<&Node, With<ProgressBlock>>()
                .single(world)
                .unwrap()
                .display;
            (cost, progress)
        };
        assert_eq!(shown(&mut app), (Display::None, Display::Flex));
        app.world_mut()
            .resource_mut::<super::super::monster_grid::MonsterGrid>()
            .0 = Some(super::super::monster_grid::MonsterGridModel {
            cost: 2,
            limit: 109,
            show_cost: true,
            ..Default::default()
        });
        app.update();
        assert_eq!(shown(&mut app), (Display::Flex, Display::None));
        let world = app.world_mut();
        let value = world
            .query_filtered::<&Text, With<CostValue>>()
            .single(world)
            .unwrap();
        assert_eq!(value.0, "2/109");
    }

    #[test]
    fn value_rows_follow_the_lines_and_set_hp_apart() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(InputMode::World)
            .add_plugins(StatusSidebarPlugin::new(Startup));
        app.world_mut().resource_mut::<SceneState>().snapshot = snapshot();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        let world = app.world_mut();
        let mut rows: Vec<(usize, Display, Val)> = world
            .query::<(&ValueRow, &Node)>()
            .iter(world)
            .map(|(row, node)| (row.0, node.display, node.margin.top))
            .collect();
        rows.sort_by_key(|row| row.0);
        assert_eq!(rows.len(), VALUE_ROWS);
        for (index, display, margin) in rows {
            let shown = index < VALUE_LINES;
            assert_eq!(display == Display::Flex, shown, "row {index}");
            let apart = index == 1;
            assert_eq!(margin == space::GUTTER.val(), apart, "row {index}");
        }
    }

    #[test]
    fn a_long_job_line_gives_up_spacing_to_stay_on_one_line() {
        let size = JOB_TEXT_SIZE.pt();
        assert_eq!(fitted_tracking("Lv37 White Mage", size), TRACKING_PX);
        let long = "Lv99 Puppetmaster";
        let spacing = fitted_tracking(long, size);
        assert!(spacing < TRACKING_PX, "{spacing}");
        let width =
            kuluu_render_ui::ui_font::menu_text_width_px(long, size) + spacing * long.len() as f32;
        assert!(width <= IDENTITY_LINE_WIDTH.pt() + 0.01, "{width}");
    }

    /// The reference draws the whole Status window in a proportional italic
    /// face (docs/ui-check-fixed-pitch-surfaces-implement-084c-w336-20261225.json).
    #[test]
    fn every_sidebar_text_takes_the_proportional_menu_face() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(InputMode::World)
            .add_plugins(StatusSidebarPlugin::new(Startup));
        app.update();
        let world = app.world_mut();
        let plain: Vec<StatusSidebarText> = world
            .query_filtered::<&StatusSidebarText, Without<super::super::typography::MenuLabelFace>>(
            )
            .iter(world)
            .copied()
            .collect();
        assert_eq!(plain, []);
        let plain_raises = world
            .query_filtered::<(), (
                With<ValueRaise>,
                Without<super::super::typography::MenuLabelFace>,
            )>()
            .iter(world)
            .count();
        assert_eq!(plain_raises, 0);
        let untracked = world
            .query_filtered::<&LetterSpacing, Or<(With<StatusSidebarText>, With<ValueRaise>)>>()
            .iter(world)
            .filter(|spacing| **spacing != TRACKING)
            .count();
        assert_eq!(untracked, 0);
    }

    #[test]
    fn a_capital_i_takes_the_room_of_the_other_capitals() {
        let bearing = TEXT_SIZE.pt() * CAPITAL_I_BEARING_EM;
        let (plain, wide) = (TRACKING_PX, TRACKING_PX + bearing);
        let runs = |runs: &[(&str, f32)]| -> Vec<(String, f32)> {
            runs.iter().map(|(t, s)| (t.to_string(), *s)).collect()
        };
        assert_eq!(label_runs("STR"), (0.0, runs(&[("STR", plain)])));
        assert_eq!(
            label_runs("VIT"),
            (0.0, runs(&[("VI", wide), ("T", plain)]))
        );
        assert_eq!(
            label_runs("INT"),
            (bearing, runs(&[("I", wide), ("NT", plain)]))
        );
        assert_eq!(
            label_runs("AGI"),
            (0.0, runs(&[("A", plain), ("GI", wide)]))
        );
        assert_eq!(label_runs("ILv"), (0.0, runs(&[("ILv", plain)])));
    }

    #[test]
    fn a_status_label_with_an_i_is_drawn_in_spaced_runs() {
        let mut app = App::new();
        app.add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|column| {
                spawn_value_line(column, "VIT", "8", UiRect::ZERO);
            });
        });
        app.update();
        let world = app.world_mut();
        let mut spans = world.query::<(&TextSpan, &LetterSpacing, &ChildOf)>();
        let (span, spacing, parent) = spans.single(world).expect("one further run");
        assert_eq!(span.0, "T");
        assert_eq!(*spacing, TRACKING);
        let root = parent.parent();
        assert_eq!(world.get::<Text>(root).expect("text").0, "VI");
        assert_ne!(
            *world.get::<LetterSpacing>(root).expect("spacing"),
            TRACKING
        );
    }

    /// TP and the attributes end in a column inside the window; ILv and the
    /// vitals keep the full width.
    #[test]
    fn the_stat_values_end_mid_window() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(InputMode::World)
            .add_plugins(StatusSidebarPlugin::new(Startup));
        app.world_mut().resource_mut::<SceneState>().snapshot = snapshot();
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        let world = app.world_mut();
        let widths: Vec<(usize, Val)> = world
            .query::<(&ValueRow, &Node)>()
            .iter(world)
            .map(|(row, node)| (row.0, node.width))
            .collect();
        for (index, width) in widths {
            if index >= VALUE_LINES {
                continue;
            }
            // Lines 0 to 2 are ILv, HP and MP; TP starts the column.
            let want = if index < 3 {
                Val::Auto
            } else {
                style::pt(68.0)
            };
            assert_eq!(width, want, "row {index}");
        }
    }

    #[test]
    fn the_value_lines_keep_the_reference_pitch() {
        assert_eq!(line_pitch(TEXT_SIZE.pt()).pt(), 13.0);
        assert_eq!(
            value_line_height(TEXT_SIZE.pt()),
            LineHeight::RelativeToFont(13.0 / 11.0)
        );
    }

    #[test]
    fn the_sidebar_shows_only_while_the_status_list_is_current() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .insert_resource(InputMode::World)
            .add_plugins(StatusSidebarPlugin::new(Startup));
        app.world_mut().resource_mut::<SceneState>().snapshot = snapshot();
        app.update();
        assert_eq!(sidebar_display(&mut app), Display::None);

        let mut stack = MenuStack::root();
        app.insert_resource(InputMode::Menu(stack.clone()));
        app.update();
        assert_eq!(sidebar_display(&mut app), Display::None, "Commands list");

        stack.push(MenuKind::Status);
        app.insert_resource(InputMode::Menu(stack.clone()));
        app.update();
        assert_eq!(sidebar_display(&mut app), Display::Flex);
        let exp = app
            .world_mut()
            .query::<(&StatusSidebarText, &Text)>()
            .iter(app.world())
            .find(|(role, _)| **role == StatusSidebarText::Exp)
            .map(|(_, text)| text.0.clone());
        assert_eq!(exp.as_deref(), Some("280"));
        stack.push(MenuKind::Provided {
            route: crate::hud::menu_navigation::MenuRoute::Unity,
            page: crate::hud::menu_navigation::MenuPageId::ROOT,
        });
        app.insert_resource(InputMode::Menu(stack.clone()));
        app.update();
        assert_eq!(sidebar_display(&mut app), Display::Flex, "Unity submenu");

        stack.push(MenuKind::Currencies { page: 1 });
        app.insert_resource(InputMode::Menu(stack));
        app.update();
        assert_eq!(sidebar_display(&mut app), Display::None, "Currencies");
    }

    #[test]
    fn the_sidebar_stays_beside_the_trust_ascension_type_list() {
        let mut stack = MenuStack::root();
        stack.push(MenuKind::Status);
        stack.push(MenuKind::Provided {
            route: MenuRoute::TrustAscension,
            page: MenuPageId::ROOT,
        });
        assert!(status_list_is_current(&InputMode::Menu(stack.clone())));

        stack.push(MenuKind::Provided {
            route: MenuRoute::TrustAscension,
            page: MenuPageId(1),
        });
        assert!(
            !status_list_is_current(&InputMode::Menu(stack)),
            "a Celestite editor takes the sidebar's place"
        );
    }

    #[test]
    fn the_status_panel_stays_drawn_under_a_chat_line() {
        let mut stack = kuluu_render_ui::input_mode::MenuStack::root();
        stack.push(MenuKind::Status);
        let mut line = kuluu_render_ui::input_mode::ChatBuffer::from_world();
        line.under_menu = Some(Box::new(InputMode::Menu(stack)));
        assert!(status_list_is_current(&InputMode::Chat(line)));
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use crate::hud::row_budget_probe::{app, assert_fixed, cases};
    use kuluu_render_ui::input_mode::MenuStack;

    /// A level 99 player with a support job, four-figure vitals and raised
    /// attributes, with and without master levels.
    fn snapshot(master: bool) -> kuluu_snapshot::SceneSnapshot {
        kuluu_snapshot::SceneSnapshot {
            self_char_id: Some(7),
            party: vec![kuluu_snapshot::PartyMember {
                id: 7,
                act_index: 0,
                name: Some("Surveythrr".into()),
                hp: 1888,
                mp: 1234,
                tp: 3000,
                hp_pct: 100,
                mp_pct: 100,
                zone_no: 0,
                main_job: 16,
                main_job_lv: 99,
                sub_job: 3,
                sub_job_lv: 59,
                is_party_leader: false,
                is_alliance_leader: false,
                party_no: 0,
                is_level_sync: false,
                in_mog_house: false,
            }],
            stats: Some(kuluu_snapshot::CharStats {
                str_: 120,
                dex: 120,
                vit: 120,
                agi: 120,
                int_: 120,
                mnd: 120,
                chr: 120,
                bonus: [115; 7],
                hp_max: 1888,
                exp: 43_999,
                exp_next: 44_000,
                mastery_flags: u8::from(master),
                master_level: 50,
                exemplar_points: 123_456,
                exemplar_next: 200_000,
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn the_window_is_clear_of_the_log_or_may_cover_it() {
        let from = crate::hud::left_stack_table::may_cover_from("status_sidebar.rs");
        for (window, scale) in cases() {
            for master in [false, true] {
                let mut laid = app(window, scale);
                let mut stack = MenuStack::root();
                stack.push(MenuKind::Status);
                laid.insert_resource(InputMode::Menu(stack))
                    .insert_resource(SceneState {
                        snapshot: snapshot(master),
                        ..Default::default()
                    })
                    .add_plugins(StatusSidebarPlugin::new(Startup));
                let case = format!("{window} x{scale} master {master}");
                assert_fixed::<StatusSidebar>(&mut laid, window, scale, Some(from), &case);
            }
        }
    }
}
