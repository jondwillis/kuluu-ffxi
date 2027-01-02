use crate::hud::style::pt;
use bevy::input::mouse::{MouseScrollUnit, MouseWheel};
use bevy::picking::events::PointerPress;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::text::{LetterSpacing, LineHeight, TextLayoutInfo};
use bevy::ui::RelativeCursorPosition;
use bevy::ui_widgets::Button;
use kuluu_snapshot::{ChatChannel, ChatLine, ChatSpanKind, SceneSnapshot, Stage};

use crate::hud::chat_log_settings::{
    is_multi_window, row_hide_secs, ChatLogSettings, LogWindowSettings, PanelView,
    DEFAULT_RESIZE_LEVEL, WIDTH_LEVELS,
};
use crate::hud::chrome::{
    apply_panel_chrome, fade_paint, set_log_focus, spawn_focus_mark, sync_top_rule_gap,
    ChromeLayer, FadePaint, FocusMark, PanelChrome,
};
use crate::hud::info_icon::INFO_SEGMENT;
use crate::hud::layout::{HudPlace, HudRegion};
use crate::hud::list_view::{
    apply_wheel_delta, list_bar_colors, scrollbar_dock, spawn_still_page_scrollbar,
};
use crate::hud::menu_cell_art::{spawn_unclipped_list_pointer_anchor, MenuCellCursor};
use crate::hud::style::{self, theme};
use kuluu_render_core::hud_settings::{ChatLayout, HudSettings};
use kuluu_render_core::pointer_state::MousePointer;
use kuluu_render_core::snapshot::{rendered_chat, ChatArrivals, SceneState};
use kuluu_render_ui::byte_space_ui::{ByteSpaceGlyphTint, ByteSpaceUiAvailable, ByteSpaceUiText};
use kuluu_render_ui::input_mode::{InputMode, PassiveCursorFocus, PassiveCursorState};

pub use super::style::CHAT_LOG_Z;

pub const VISIBLE_ROWS: usize = 12;

/// Rows shown when the focused log is expanded to the full-screen window
/// (reference: 40 single-line rows on a 720-line frame). Also the number of rows
/// pre-spawned per panel, since the extra rows above the compact viewport are
/// simply clipped until an expand reveals them.
pub const EXPANDED_ROWS: usize = 40;

/// Rows the compact log holds before older lines scroll away: the default
/// Maximum lines displayed. The reference baseline shows 10 rows at a 16 px
/// pitch with default settings.
pub const COMPACT_ROWS: usize = 10;

/// Full compact chat log height: [`COMPACT_ROWS`] rows plus the frame chrome.
pub const PANEL_MAX_HEIGHT_PX: f32 = panel_max_height_px(COMPACT_ROWS as u16);
/// Full-screen log height: [`EXPANDED_ROWS`] rows and the frame chrome. The tab
/// strip sits above the panel and is not part of it.
pub const PANEL_EXPANDED_HEIGHT_PX: f32 = panel_max_height_px(EXPANDED_ROWS as u16);

/// The full-screen log's panel top, as a fraction of the frame height
/// (reference: 7%).
const FULL_LOG_TOP_FRACTION: f32 = 0.07;

/// Reference idle hide at the default Resize Time: the oldest shown row goes
/// this long after the last line, then again at each further interval, until
/// the log is hidden. See [`row_hide_secs`] for the other levels.
pub const ROW_HIDE_SECS: f32 = row_hide_secs(DEFAULT_RESIZE_LEVEL);
/// Duration of one row's slide, out or in: the reference moved a 16 px row
/// 2 px on each of 8 frames at 30 FPS
/// (docs/chat-row-slide-timing-paired-implement-d433-w3-20261225.json).
pub const ROW_STEP_SECS: f32 = 8.0 / 30.0;
/// The wait between two lines that arrive together: each added line costs the log this
/// long (docs/charts/combat-level-up-line-spacing.md#the-scroll-step).
pub const LINE_SCROLL_SECS: f32 = 20.0 / 60.0;
/// The log frame's fade out after its last row left, and its fade in with the next row
/// (docs/charts/hud-animation-timing.md#chat-log-frame).
pub const FRAME_FADE_SECS: f32 = 20.0 / 60.0;
/// Past this many waiting lines the log enters them [`QUEUE_HURRY_RATE`] times faster.
const QUEUE_HURRY_LINES: usize = 4;
const QUEUE_HURRY_RATE: f32 = 20.0;
/// Past this many waiting lines they all enter at once.
const QUEUE_FLUSH_LINES: usize = 64;
/// Float slack on the entry test, so a line enters only once the scroll time is below its
/// share.
const QUEUE_SLACK_SECS: f32 = 1e-4;
/// Padding plus border, top and bottom.
const PANEL_CHROME_PX: f32 = 6.0;
/// Row height before the first layout pass.
const FALLBACK_ROW_PX: f32 = 16.0;

/// A compact log's height at `max_lines` one-line rows plus the frame chrome.
pub const fn panel_max_height_px(max_lines: u16) -> f32 {
    max_lines as f32 * FALLBACK_ROW_PX + PANEL_CHROME_PX
}

/// Owns the chat log windows: their entities, tab and unread state, wheel
/// scrolling, the layout region, and the row and idle-hide presentation.
///
/// It adds the windows and the tab bar to the HUD's bottom-left stack, above
/// the chat input line that the stack spawns. The host resets session state
/// with [`reset_chat_session`]. The HUD's shared state also initialises the
/// active tab and the scroll offsets, because the chat input owner writes
/// them whether or not the windows draw.
pub struct ChatPanelPlugin {
    spawn_schedule: bevy::ecs::schedule::InternedScheduleLabel,
}

impl ChatPanelPlugin {
    /// `schedule` must be the one that runs `spawn_bottom_left_stack`; the
    /// windows join that stack in the same run.
    pub fn new(schedule: impl bevy::ecs::schedule::ScheduleLabel) -> Self {
        Self {
            spawn_schedule: schedule.intern(),
        }
    }
}

/// Adds the log windows, then the tab bar, above the stack's input line.
pub(crate) fn fill_chat_stack(
    mut commands: Commands,
    stacks: Query<Entity, Added<crate::hud::BottomLeftStack>>,
) {
    for stack in &stacks {
        commands.entity(stack).with_children(|p| {
            spawn_chat_panels_as_children(p);
            spawn_chat_tab_bar_as_child(p);
        });
    }
}

impl Plugin for ChatPanelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            self.spawn_schedule,
            fill_chat_stack.after(crate::hud::spawn_bottom_left_stack),
        );
        #[cfg(not(target_arch = "wasm32"))]
        app.add_message::<kuluu_render_core::audio_state::SfxEvent>();
        crate::hud::icon_cell::add_icon_cells(app);
        app.add_message::<DismissLogRow>()
            .init_resource::<ActiveChatTab>()
            .init_resource::<ChatLogSettings>()
            .init_resource::<ChatAutoSwitch>()
            .init_resource::<ChatUnread>()
            .init_resource::<ChatActivityTracker>()
            .init_resource::<ChatScroll>()
            .init_resource::<BattleScroll>()
            .init_resource::<DebugScroll>()
            .init_resource::<ChatScrollAccum>()
            .init_resource::<BattleScrollAccum>()
            .init_resource::<DebugScrollAccum>()
            .init_resource::<super::speaker_panel::SpeakerHolds>()
            .add_systems(
                bevy::app::PreUpdate,
                // Claim the wheel over the log before the camera zoom spends it.
                chat_wheel_scroll_system
                    .after(kuluu_render_core::schedule_sets::PointerSet::Collect)
                    .after(bevy::ui::UiSystems::Focus)
                    .before(kuluu_render_core::schedule_sets::PointerSet::WheelZoom),
            )
            .add_systems(
                Update,
                (
                    chat_tab_click_system,
                    chat_auto_switch_click_system,
                    chat_auto_switch_and_unread_system
                        .in_set(kuluu_render_core::schedule_sets::ChatFeedSet::Sink)
                        .after(chat_tab_click_system)
                        .before(update_chat_tab_visuals_system),
                    update_chat_tab_visuals_system,
                    apply_chat_layout.before(update_chat_panel),
                    dismiss_log_rows.before(update_chat_panel),
                    release_log_scroll.before(update_chat_panel),
                    update_chat_panel.in_set(kuluu_render_core::schedule_sets::ChatFeedSet::Sink),
                    trace_log_holds.after(update_chat_panel),
                    point_at_log_cursor_row.after(update_chat_panel),
                    draw_full_log_bar.after(update_chat_panel),
                    point_at_hovered_log_line.before(update_chat_panel),
                    fade_log_frames
                        .after(update_chat_panel)
                        .after(apply_panel_chrome)
                        .after(sync_top_rule_gap),
                    (
                        super::speaker_panel::follow_speaker_holds,
                        super::speaker_panel::update_speaker_panel
                            .in_set(kuluu_render_core::schedule_sets::ChatFeedSet::Sink),
                        super::speaker_panel::present_speaker_panel,
                    )
                        .chain()
                        .before(update_chat_panel),
                ),
            )
            .add_systems(
                PostUpdate,
                show_page_marker
                    .after(bevy::ui::widget::text_system)
                    .after(kuluu_render_ui::entity_typography::indent_continuation_lines),
            );
    }
}

/// One arrival in a zone: login, a zone change, or re-entry to the same zone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZoneEntry {
    generation: u64,
    zone_id: u16,
}

impl ZoneEntry {
    /// The entry `snapshot` is in. `None` until the player is in the zone,
    /// because the generation changes when the previous zone is left.
    pub fn current(snapshot: &SceneSnapshot) -> Option<Self> {
        (snapshot.stage == Stage::InZone).then_some(Self {
            generation: snapshot.zone_generation,
            zone_id: snapshot.zone_id?,
        })
    }
}

/// The player dismissed the log: a cancel press in the world with no target to
/// clear. The reference then hid the oldest shown line at once and the next one
/// an idle interval later; a press that cleared a target hid none
/// (docs/chat-log-escape-observations-20261222.json).
#[derive(Message, Debug, Clone, Copy, Default)]
pub struct DismissLogRow;

fn dismiss_log_rows(
    mut presses: MessageReader<DismissLogRow>,
    time: Res<Time>,
    mut panels: Query<(&ChatPanel, &mut ChatPanelDecay)>,
) {
    if presses.read().count() == 0 {
        return;
    }
    for (panel, mut decay) in &mut panels {
        if panel.kind == ChatKind::Social {
            decay.dismiss_oldest(time.elapsed_secs());
        }
    }
}

/// Drops every scroll-back when the full log closes or the Log Window cursor leaves. A
/// position left behind kept [`LogInteraction::scrolled`] set, so the compact log never
/// hid again, in this zone or the next. The reference's compact log has no scroll position
/// (docs/chat-log-wheel-static-research-20261213.md#rule).
fn release_log_scroll(
    mode: Res<InputMode>,
    mut was: Local<(bool, bool)>,
    (mut social, mut battle, mut debug): (
        ResMut<ChatScroll>,
        ResMut<BattleScroll>,
        ResMut<DebugScroll>,
    ),
    (mut social_accum, mut battle_accum, mut debug_accum): (
        ResMut<ChatScrollAccum>,
        ResMut<BattleScrollAccum>,
        ResMut<DebugScrollAccum>,
    ),
) {
    let chat = mode
        .passive_cursor()
        .filter(|s| s.focus == PassiveCursorFocus::Chat);
    let now = (chat.is_some(), chat.is_some_and(|s| s.chat_expanded));
    if (was.0 && !now.0) || (was.1 && !now.1) {
        *social = default();
        *battle = default();
        *debug = default();
        *social_accum = default();
        *battle_accum = default();
        *debug_accum = default();
    }
    *was = now;
}

/// The player's own holds on one log window. Any of them shows every row that fits and
/// restarts the idle timer. A pointer over the panel is no hold: the reference's rows leave
/// under it, at rest or moving.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LogInteraction {
    /// The Log Window cursor is on this window.
    pub log_window: bool,
    pub scrolled: bool,
    pub expanded: bool,
}

impl LogInteraction {
    pub fn holds(self) -> bool {
        self.log_window || self.scrolled || self.expanded
    }
}

/// Per-panel idle hide: lines add shown rows, and an idle panel hides one
/// text line of its oldest row every [`LogWindowSettings::secs_per_row`] down
/// to its Minimum lines. A wrapped row therefore takes one interval per text
/// line, as the reference's two-line Home Point message went from two lines
/// to one and then none. A panel without reactive sizing always shows every row that fits.
#[derive(Component, Debug, Default, Clone, Copy)]
pub struct ChatPanelDecay {
    /// The chat lines already counted.
    pub seen: ChatArrivals,
    /// Rows the idle hide keeps, newest first.
    pub shown_rows: usize,
    /// Rows from the newest back to the message an event waits on; 0 while no message is
    /// waited on. The idle hide stops while that message is the oldest shown row. Rows that
    /// arrive after it can push it out of the window, and it then holds none of them.
    pub protected_rows: usize,
    /// The waited message that new rows pushed to the top of a full log. It draws in its own
    /// box, and the idle hide stops while it does.
    pub pinned: Option<PinnedMessage>,
    /// Leading text lines of the oldest shown row already hidden.
    pub hidden_lines: usize,
    /// When the next text line is hidden.
    pub next_drop_secs: f32,
    /// Text lines drawn now; eases to the shown lines one line per
    /// [`ROW_STEP_SECS`], also from a hidden log. A gain of more than one line
    /// applies at once: the reference is not observed there.
    pub drawn_lines: f32,
    /// Opacity of the log's frame, which fades over [`FRAME_FADE_SECS`].
    pub frame_level: f32,
    /// Bottom rows permitted to draw ink; other rows retain text for measurement.
    pub filled_rows: usize,
    /// Zone entry this panel last opened for.
    pub seen_zone_entry: Option<ZoneEntry>,
    /// The log window settings the idle hide follows.
    pub window: LogWindowSettings,
    /// The view this panel last drew under; a change redraws it.
    pub seen_view: Option<PanelView>,
    /// Counted lines that have not entered the log yet, newest last.
    pub waiting: usize,
    /// Scroll time still owed to the lines added so far.
    pub scroll_secs: f32,
    /// A waiting line is on a Hold channel.
    pub waiting_held: bool,
    /// What the player holds this window with, as of the last update.
    pub interaction: LogInteraction,
}

impl ChatPanelDecay {
    /// Takes the waited message of this frame, as its session history index and text line
    /// count. `pushed` is whether this frame's new rows moved it to the top of a full log. A
    /// confirm, the event's end or a later waited message drops the pin.
    pub fn follow_waited(&mut self, waited: Option<(u64, usize)>, pushed: bool) {
        if self
            .pinned
            .is_some_and(|pin| waited.map(|(seq, _)| seq) != Some(pin.seq))
        {
            self.pinned = None;
        }
        if pushed && self.pinned.is_none() {
            self.pinned = waited.map(|(seq, lines)| PinnedMessage {
                seq,
                lines: lines.min(PAGE_LINES),
            });
        }
    }

    /// Counts every line and toast received so far as seen.
    fn count_seen(&mut self, state: &SceneState) {
        self.seen = state.chat_arrivals();
    }

    /// Queues `arrived` new lines and advances the queue by `dt`. Returns how many lines
    /// enter the log now: lines added together enter one at a time,
    /// [`LINE_SCROLL_SECS`] apart. `at_once` takes them all, as does a panel that has not
    /// drawn yet, whose lines are its history.
    pub fn queue_lines(&mut self, arrived: usize, dt: f32, at_once: bool) -> usize {
        self.waiting += arrived;
        self.scroll_secs += arrived as f32 * LINE_SCROLL_SECS;
        if at_once || self.seen_view.is_none() || self.waiting > QUEUE_FLUSH_LINES {
            self.scroll_secs = 0.0;
            return std::mem::take(&mut self.waiting);
        }
        let rate = if self.waiting > QUEUE_HURRY_LINES {
            QUEUE_HURRY_RATE
        } else {
            1.0
        };
        self.scroll_secs = (self.scroll_secs - dt * rate).max(0.0);
        let before = self.waiting;
        while self.waiting > 0
            && self.scroll_secs < self.waiting as f32 * LINE_SCROLL_SECS - QUEUE_SLACK_SECS
        {
            self.waiting -= 1;
        }
        before - self.waiting
    }

    /// Queues one frame's arrivals, a line count and whether one is on a Hold channel, and
    /// returns how many lines enter the log now.
    fn take_arrivals(&mut self, arrived: Option<(usize, bool)>, dt: f32, at_once: bool) -> usize {
        let (lines, held) = arrived.unwrap_or_default();
        self.waiting_held |= held;
        self.queue_lines(lines, dt, at_once)
    }

    /// Shows the rows of the lines that just entered.
    fn enter_lines(&mut self, entered: usize, cap: usize, now: f32) {
        if entered > 0 {
            self.lines_arrived(entered, self.waiting_held, cap, now);
            self.waiting_held &= self.waiting > 0;
        }
    }

    /// New lines show one more row each, up to `cap`, and wait at least one
    /// interval for the next removal. A line of a Hold channel that opens an
    /// empty window waits two intervals. A later line of any channel never
    /// shortens a wait that is already running
    /// (docs/window2-hold-lifetime-rule-observations-20261223.json).
    pub fn lines_arrived(&mut self, lines: usize, held: bool, cap: usize, now: f32) {
        if lines == 0 {
            return;
        }
        if self.shown_rows + lines > cap {
            // The oldest shown row is a different, older one now.
            self.hidden_lines = 0;
        }
        let interval = self.window.secs_per_row();
        self.next_drop_secs = if self.shown_rows == 0 && held {
            now + 2.0 * interval
        } else {
            self.next_drop_secs.max(now + interval)
        };
        self.shown_rows = (self.shown_rows + lines).min(cap);
    }

    /// Interaction shows every row that fits and restarts the timer.
    pub fn hold(&mut self, cap: usize, now: f32) {
        self.shown_rows = cap;
        self.hidden_lines = 0;
        self.next_drop_secs = now + self.window.secs_per_row();
    }

    /// Takes the panel's current view. A change of the window's settings or
    /// route redraws it at its maximum and restarts the timer, as the
    /// reference does for any value change on a Window page. Switching
    /// Reactive ON therefore starts the shrink. A Multi-window switch
    /// redraws the windows too: the reference showed them at once after
    /// Vertical, Horizontal and OFF.
    pub fn view(&mut self, view: PanelView, cap: usize, now: f32) {
        self.window = view.settings;
        let changed = self.seen_view.is_some_and(|seen| {
            let switched = seen.multi_window != view.multi_window;
            let edited = seen.window == view.window && seen != view;
            switched || edited
        });
        self.seen_view = Some(view);
        if changed {
            self.pinned = None;
            self.hold(cap, now);
        }
    }

    /// Records the player's holds, which restart the window. With none, an open event frame
    /// keeps the rows: the reference kept a Home Point message and its selection, two rows, for
    /// 8 s, then dropped one row 5 s after the close and the other 5 s later.
    pub fn apply_holds(
        &mut self,
        interaction: LogInteraction,
        event_keeps: bool,
        cap: usize,
        now: f32,
    ) {
        self.interaction = interaction;
        if interaction.holds() {
            self.hold(cap, now);
        } else if event_keeps {
            self.keep(now);
        }
    }

    /// A zone entry opens the whole window once, as the reference does at
    /// login and after a zone change.
    pub fn zone_entered(&mut self, entry: ZoneEntry, cap: usize, now: f32) {
        if self.seen_zone_entry != Some(entry) {
            self.seen_zone_entry = Some(entry);
            self.pinned = None;
            self.hold(cap, now);
        }
    }

    /// Makes the next idle hide due now. A panel without reactive sizing keeps
    /// every row.
    pub fn dismiss_oldest(&mut self, now: f32) {
        if self.window.reactive {
            self.next_drop_secs = now;
        }
    }

    /// Keeps the rows that show now and restarts the timer.
    pub fn keep(&mut self, now: f32) {
        self.next_drop_secs = now + self.window.secs_per_row();
    }

    /// Hides due text lines and advances the drawn height. `lines_of(slot)`
    /// is the text line count of the row `slot` places from the newest.
    pub fn tick(&mut self, cap: usize, now: f32, dt: f32, lines_of: impl Fn(usize) -> usize) {
        if self.window.reactive {
            // The reference stops its countdown only while the oldest shown row belongs to
            // the waited message
            // (docs/autorun-clears-and-compact-log-idle-timer-static-read-implement-2d89-w122-20261228.json).
            let waited = if self.protected_rows <= self.shown_rows.min(cap) {
                self.protected_rows
            } else {
                0
            };
            let floor = usize::from(self.window.min_lines).max(waited).min(cap);
            if self.shown_rows > cap || self.shown_rows < floor {
                self.hidden_lines = 0;
            }
            self.shown_rows = self.shown_rows.clamp(floor, cap);
            let pinned = self.pinned.is_some();
            while !pinned && self.shown_rows > floor && now >= self.next_drop_secs {
                if self.hidden_lines + 1 < lines_of(self.shown_rows - 1) {
                    self.hidden_lines += 1;
                } else {
                    self.shown_rows -= 1;
                    self.hidden_lines = 0;
                }
                self.next_drop_secs += self.window.secs_per_row();
            }
            // With only the waited message left to hide, its idle time does not run: the
            // confirm starts a full interval, as the reference does after a 6 s or a 29 s
            // wait.
            if pinned || (waited > 0 && self.shown_rows <= floor) {
                self.next_drop_secs = now + self.window.secs_per_row();
            }
        } else {
            self.shown_rows = cap;
            self.hidden_lines = 0;
        }
        let shown: usize = (0..self.shown_rows).map(&lines_of).sum();
        let target = shown.saturating_sub(self.hidden_lines) as f32;
        // Rows that no longer fit leave at once; only the idle hide eases.
        let fit: usize = (0..cap).map(&lines_of).sum();
        self.drawn_lines = self.drawn_lines.min(fit as f32);
        let step = dt / ROW_STEP_SECS;
        self.drawn_lines = if self.drawn_lines > target {
            (self.drawn_lines - step).max(target)
        } else if target - self.drawn_lines <= 1.0 {
            (self.drawn_lines + step).min(target)
        } else {
            target
        };
        let frame_step = dt / FRAME_FADE_SECS;
        self.frame_level = if fit == 0 {
            // A log with no room for a row leaves at once.
            0.0
        } else if self.drawn_lines > 0.0 {
            (self.frame_level + frame_step).min(1.0)
        } else {
            (self.frame_level - frame_step).max(0.0)
        };
    }
}

/// A waited message that draws in its own box above the log's rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PinnedMessage {
    /// Its index in the session chat history, counted from the snapshot's `chat_base_seq`.
    pub seq: u64,
    /// The text lines it takes from the log.
    pub lines: usize,
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ChatScroll {
    pub rows: usize,
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct BattleScroll {
    pub rows: usize,
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct DebugScroll {
    pub rows: usize,
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ChatScrollAccum {
    pub frac: f32,
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct BattleScrollAccum {
    pub frac: f32,
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct DebugScrollAccum {
    pub frac: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChatKind {
    #[default]
    Social,
    Battle,
    Debug,
}

#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ActiveChatTab(pub ChatKind);

#[derive(Component)]
pub struct ChatTabBar;

#[derive(Component)]
pub struct ChatPanelGroup;

#[derive(Component, Default, PartialEq)]
pub struct ChatArea {
    pub horizontal: bool,
    pub panel_height: f32,
}

const CHAT_SPLIT_MIN_WIDTH_PX: f32 = 960.0;
pub(super) const CHAT_WINDOW_GAP_PX: f32 = 4.0;
/// Border of a log window.
pub(super) const PANEL_BORDER: style::Length = style::Length::points(1.0);
const CHAT_TAB_HEIGHT_PX: f32 = 20.0;
/// Leave breathing room above the log controls at large text scales.
const CHAT_TOP_CLEARANCE_PX: f32 = 16.0;

#[derive(Component, Debug, Clone, Copy)]
pub struct ChatTabButton {
    pub kind: ChatKind,
}

#[derive(Component)]
pub struct ChatTabButtonLabel;

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ChatAutoSwitch(pub bool);

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ChatUnread {
    pub social: bool,
    pub battle: bool,
    pub debug: bool,
}

impl ChatUnread {
    pub fn get(&self, kind: ChatKind) -> bool {
        match kind {
            ChatKind::Social => self.social,
            ChatKind::Battle => self.battle,
            ChatKind::Debug => self.debug,
        }
    }
    pub fn set(&mut self, kind: ChatKind, value: bool) {
        match kind {
            ChatKind::Social => self.social = value,
            ChatKind::Battle => self.battle = value,
            ChatKind::Debug => self.debug = value,
        }
    }
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ChatActivityTracker {
    pub social: usize,
    pub battle: usize,
    pub debug: usize,
}

pub fn reset_chat_session(
    mut active: ResMut<ActiveChatTab>,
    mut unread: ResMut<ChatUnread>,
    mut tracker: ResMut<ChatActivityTracker>,
    mut social: ResMut<ChatScroll>,
    mut battle: ResMut<BattleScroll>,
    mut debug: ResMut<DebugScroll>,
    mut social_accum: ResMut<ChatScrollAccum>,
    mut battle_accum: ResMut<BattleScrollAccum>,
    mut debug_accum: ResMut<DebugScrollAccum>,
) {
    *active = default();
    *unread = default();
    *tracker = default();
    *social = default();
    *battle = default();
    *debug = default();
    *social_accum = default();
    *battle_accum = default();
    *debug_accum = default();
}

#[derive(Component)]
pub struct ChatAutoSwitchToggle;

#[derive(Component)]
pub struct ChatAutoSwitchLabel;

impl ChatKind {
    pub const TAB_ORDER: [ChatKind; 3] = [ChatKind::Social, ChatKind::Battle, ChatKind::Debug];

    pub fn cycle_next(self) -> ChatKind {
        let pos = Self::TAB_ORDER.iter().position(|&k| k == self).unwrap_or(0);
        Self::TAB_ORDER[(pos + 1) % Self::TAB_ORDER.len()]
    }

    pub fn cycle_prev(self) -> ChatKind {
        let n = Self::TAB_ORDER.len();
        let pos = Self::TAB_ORDER.iter().position(|&k| k == self).unwrap_or(0);
        Self::TAB_ORDER[(pos + n - 1) % n]
    }

    pub fn tab_label(self) -> &'static str {
        match self {
            ChatKind::Social => "Chat",
            ChatKind::Battle => "Log",
            ChatKind::Debug => "Debug",
        }
    }

    pub fn accepts(self, c: ChatChannel) -> bool {
        match self {
            ChatKind::Battle => matches!(
                c,
                ChatChannel::Battle | ChatChannel::System | ChatChannel::GameMessage { .. }
            ),
            ChatKind::Debug => matches!(c, ChatChannel::Debug),
            ChatKind::Social => !matches!(
                c,
                ChatChannel::Battle
                    | ChatChannel::System
                    | ChatChannel::GameMessage { .. }
                    | ChatChannel::Debug
            ),
        }
    }

    pub fn accepts_in_layout(self, channel: ChatChannel, layout: ChatLayout) -> bool {
        if layout == ChatLayout::Unified {
            self == Self::Social
        } else {
            self.accepts(channel)
        }
    }

    pub fn available_in_layout(layout: ChatLayout, debug_chat: bool) -> &'static [Self] {
        if layout == ChatLayout::Unified {
            &[Self::Social]
        } else {
            Self::available(debug_chat)
        }
    }

    pub fn available(debug_chat: bool) -> &'static [Self] {
        if debug_chat {
            &Self::TAB_ORDER
        } else {
            &Self::TAB_ORDER[..2]
        }
    }

    pub fn step(self, forward: bool, debug_chat: bool) -> Self {
        let kinds = Self::available(debug_chat);
        let pos = kinds.iter().position(|&kind| kind == self).unwrap_or(0);
        let offset = if forward { 1 } else { kinds.len() - 1 };
        kinds[(pos + offset) % kinds.len()]
    }
}

#[derive(Component)]
#[require(FullLogExtent)]
pub struct ChatPanel {
    pub kind: ChatKind,
}

/// The first line drawn, counted from the oldest, and the lines the open tab holds, while this
/// panel draws a full-screen log with more lines than rows.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FullLogExtent(Option<(usize, usize)>);

/// The dock on the panel's right edge that holds the full-screen log's scroll bar.
#[derive(Component)]
struct FullLogBar;

impl FullLogExtent {
    /// `offset` is the view's distance back from the newest of `total` lines.
    fn of(total: usize, offset: usize) -> Self {
        let oldest = total.saturating_sub(EXPANDED_ROWS);
        Self((oldest > 0).then(|| (oldest.saturating_sub(offset), total)))
    }
}

/// Draws the full-screen log's scroll bar with the shared list bar. The thumb takes no drag:
/// the pointer on the reference's bar is not observed.
fn draw_full_log_bar(
    mut commands: Commands,
    panels: Query<(Entity, &FullLogExtent, Option<&Children>), Changed<FullLogExtent>>,
    bars: Query<(), With<FullLogBar>>,
) {
    for (panel, extent, children) in &panels {
        for child in children.into_iter().flat_map(|children| children.iter()) {
            if bars.contains(child) {
                commands.entity(child).despawn();
            }
        }
        let Some((start, total)) = extent.0 else {
            continue;
        };
        commands.entity(panel).with_children(|panel| {
            panel
                .spawn((FullLogBar, scrollbar_dock(), ZIndex(1)))
                .with_children(|strip| {
                    spawn_still_page_scrollbar(
                        strip,
                        Node {
                            width: style::space::SCROLL_BAR_WIDTH.val(),
                            align_self: AlignSelf::Stretch,
                            ..default()
                        },
                        list_bar_colors(),
                        start,
                        total,
                        EXPANDED_ROWS,
                    );
                });
        });
    }
}

pub fn advance_split_focus(active: &mut ChatKind, layout: ChatLayout, debug_chat: bool) -> bool {
    if matches!(layout, ChatLayout::Unified | ChatLayout::Tabbed) {
        return false;
    }
    let kinds = ChatKind::available(debug_chat);
    if let Some(next) = kinds
        .iter()
        .position(|kind| kind == active)
        .and_then(|pos| kinds.get(pos + 1))
    {
        *active = *next;
        true
    } else {
        false
    }
}

#[derive(Component)]
pub struct ChatRow {
    pub slot: usize,
}

/// Whether the full-screen log's line cursor is on this row.
#[derive(Component, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LogCursorRow(pub bool);

/// Room between the pointer's tip and the text of its line: the tip stands on
/// the panel's left rule, and the pointer in the margin beside the panel.
const LINE_POINTER_CLEARANCE: style::Length = style::Length::points(3.0);

/// A chat row's text root. Its Font Colors runs draw on the byte-space path.
#[derive(Component)]
#[require(ByteSpaceUiText)]
pub struct ChatRowBody;

#[derive(Component, Clone)]
pub struct ChatRowSpan;

// untracked note 2026-09-14-chat-windows.md Observed
const AUTOTRANSLATE_OPEN_COLOR: Color = Color::srgb(0.35, 0.90, 0.35);
const AUTOTRANSLATE_CLOSE_COLOR: Color = Color::srgb(1.00, 0.35, 0.35);
const LOG_TEXT_COLOR: Color = Color::srgb(0.95, 0.95, 0.55);
const ACTION_TEXT_COLOR: Color = Color::srgb(1.00, 1.00, 0.20);
const YELL_TEXT_COLOR: Color = Color::srgb_u8(255, 128, 96);
const SHOUT_TEXT_COLOR: Color = Color::srgb_u8(255, 160, 128);
/// Channel colours before any Font Colors edit. Each is eight times the
/// reference default level, clamped to 255, as the config rows draw it.
/// Defaults read from the reference editors after Font Colors Default
/// (docs/font-color-defaults-live-survey-w49-20261219.json): Party bright
/// cyan, Linkshell 1 pale cyan, Linkshell 2 green, Assist azure, Tell pastel
/// pink, Unity pale yellow, Emote lavender, Yell salmon.
const ASSIST_J_TEXT_COLOR: Color = Color::srgb_u8(0, 160, 255);
const ASSIST_E_TEXT_COLOR: Color = Color::srgb_u8(0, 224, 255);
const TELL_TEXT_COLOR: Color = Color::srgb_u8(255, 128, 255);
const PARTY_TEXT_COLOR: Color = Color::srgb_u8(64, 255, 255);
const LINKSHELL1_TEXT_COLOR: Color = Color::srgb_u8(160, 255, 192);
const LINKSHELL2_TEXT_COLOR: Color = Color::srgb_u8(0, 255, 0);
const UNITY_TEXT_COLOR: Color = Color::srgb_u8(255, 255, 120);
// The reference shades /echo and mode 121 glyphs from about (255,255,240) at
// the top to (255,255,170) at the base. Their bright pixels average about
// (255,255,218); a flat (255,255,235) read as white beside them
// (docs/slash-command-november-retrial-observations.json, mode_121_colour).
// Mode 131 regime reward lines measure the same, (255,255,209) to (255,255,221).
const ECHO_TEXT_COLOR: Color = Color::srgb_u8(255, 255, 218);
// Baseline reference server message glyph cores measure about (206,108,255)
// over the outdoor log.
const SERVER_MESSAGE_TEXT_COLOR: Color = Color::srgb_u8(206, 108, 255);
// Baseline reference say line glyph cores measure (255,255,255).
const SAY_TEXT_COLOR: Color = Color::WHITE;
// Baseline reference area line glyph cores measure (255,255,255).
const AREA_LINE_TEXT_COLOR: Color = Color::WHITE;
/// The reference colour of a game-table line by its log mode. `None` in
/// the result marks a mode that was not observed.
///
/// Zone dialog entries 3, 43 and 70 of Bastok Markets give the absent mode
/// and A1. One system message per mode gives the others. The reference shades each glyph from
/// top to bottom; these are mid-glyph values.
fn game_message_color(log_mode: Option<u8>) -> Option<Color> {
    Some(match log_mode {
        // Mode 142 (a shop greeting) reads white.
        // Mode 157, the command error echo and error, reads white
        // (docs/slash-command-november-retrial-observations.json).
        // Status gain lines (101 self, 111 other) and status end lines (191)
        // read pure white (docs/status-message-observations.json). So does a
        // monster skill's status on the player (102) and on a party member (107)
        // (docs/monster-skill-chat-modes-implement-b978-w21-20261222.json).
        // The player's own resist line, "No effect on <player>." (59), reads
        // white; another's reads cream with its row, below.
        // Event dialogue (152) and narration (190) keep the white of a Say line.
        // Narration of mode 151 has the same row
        // (docs/charts/chat-text-control-codes-dropped.md).
        // The Abyssea visitant light rows and zone-in notice (146) read white
        // (docs/assist-ko-lights-paired-implement-1462-w73-20261222.json).
        None | Some(9 | 59 | 101 | 102 | 107 | 111 | 142 | 146 | 151 | 152 | 157 | 190 | 191) => {
            Color::WHITE
        }
        Some(10) => Color::srgb_u8(255, 184, 201),
        // Skill-up lines (129) share the option-line cream; the reward and
        // experience lines (131) are a shade paler, as sampled from the paired kill frames.
        // Current Time and `/clock` lines (140) draw cream-white; the pinned
        // reference's glyph peaks read (255,255,214) to (255,255,243) over the
        // chat backdrop.
        Some(121 | 127 | 129 | 136 | 138 | 140) => ECHO_TEXT_COLOR,
        Some(131) => REWARD_MESSAGE_COLOR,
        // Modes 124 to 126 share the colour entry of the refusal line (123)
        // (docs/charts/chat-text-control-codes-dropped.md).
        Some(123..=126) => REFUSAL_MESSAGE_COLOR,
        Some(122 | 141) => Color::srgb_u8(255, 255, 114),
        Some(200 | 209) => SERVER_MESSAGE_TEXT_COLOR,
        // The fighter's own view: a monster's miss on the player (29) is white, a
        // monster's hit on the player (28) is salmon, and the player's own miss (21)
        // is white.
        Some(21 | 29) => Color::WHITE,
        Some(28) => MONSTER_HIT_ON_PLAYER_COLOR,
        // The "Effects others resist" row, measured on mode 69.
        Some(63 | 67..=69 | 170 | 189) => OTHERS_RESIST_COLOR,
        // The player's own defeat line: bright glyph samples (255,255,94) to
        // (255,255,105) in the solo melee loop, paler than the battle yellow.
        Some(36) => OWN_DEFEAT_COLOR,
        // The player's own "was defeated by" line: pink glyph samples
        // (255,132,187) in the paired trial of kuluu-next-f6s0.19.7.
        Some(kuluu_snapshot::OWN_DEATH_LOG_MODE) => DEFEATED_BY_COLOR,
        // Another player's "was defeated by" line: white glyph samples
        // (255,255,255) in the paired trial of kuluu-next-f6s0.19.8.
        Some(44) => Color::WHITE,
        // Damage to anyone but the player shares the "HP/MP others lose" row:
        // by the player (20), by a party member (25), to a member (32) and
        // between outsiders (40).
        Some(20 | 25 | 32 | 40) => OTHERS_DAMAGE_COLOR,
        // The misses beside them (26, 33, 41) read white
        // (docs/combat-gm-paired-observations-20261201.json).
        Some(26 | 33 | 41) => Color::WHITE,
        // A party member's defeat line, a mid-glyph sample of the reference's
        // top-to-bottom shading.
        Some(37) => MEMBER_DEFEAT_COLOR,
        // Another player's search comment: dominant glyph samples in
        // docs/search-result-options-observations-20261223.json.
        Some(204) => Color::srgb_u8(35, 255, 68),
        // The party invitation line: dominant bright pixels (240,240,224) in
        // docs/party-trade-nov-retrial-survey-131d-w470a-20261208.json.
        Some(135) => Color::srgb_u8(240, 240, 224),
        Some(208) => Color::srgb_u8(224, 183, 255),
        // A trust's own line; mid-glyph sample of the reference's cyan.
        Some(210) => Color::srgb_u8(142, 255, 255),
        Some(GAME_MESSAGE_FAINT_LOG_MODE) => FAINT_GAME_MESSAGE_COLOR,
        Some(_) => return None,
    })
}
const GAME_MESSAGE_FAINT_LOG_MODE: u8 = 0xA1;

// Mid-glyph colours of the observed game-message modes in `game_message_color`.
const REFUSAL_MESSAGE_COLOR: Color = Color::srgb_u8(255, 127, 177);
// Averages of the bright glyph pixels, red 250 or more, in one paired frame
// (docs/stale-different-rows-recheck-implement-b978-w12-20261222.json, r3_ref.png).
const MONSTER_HIT_ON_PLAYER_COLOR: Color = Color::srgb_u8(255, 150, 163);
const REWARD_MESSAGE_COLOR: Color = Color::srgb_u8(255, 255, 231);
const OWN_DEFEAT_COLOR: Color = Color::srgb_u8(255, 255, 97);
const DEFEATED_BY_COLOR: Color = Color::srgb_u8(255, 132, 187);
// The same average over the lowest log rows of several frames, where the scene behind the
// log is darkest: modes 25 and 40 both read this, against (254,253,255) for a miss
// (docs/monster-skill-chat-modes-implement-b978-w21-20261222.json).
const OTHERS_DAMAGE_COLOR: Color = Color::srgb_u8(255, 241, 253);
// The same average for "No effect on <outsider>."
// (docs/config-window2-chat-colour-observations-implement-b978-20261223.json).
const OTHERS_RESIST_COLOR: Color = Color::srgb_u8(255, 246, 198);
const MEMBER_DEFEAT_COLOR: Color = Color::srgb_u8(240, 231, 199);

/// The glyph level of mode 161, which the reference adds to the log
/// background, inferred as 128. Its glyph cores less the background beside
/// them measure 130 to 139 in each channel, centred near 135, over backgrounds
/// from (25,23,31) to (46,43,75). The same measurement reads about 6 above the level Kuluu adds.
const FAINT_GAME_MESSAGE_COLOR: Color = Color::srgb_u8(128, 128, 128);

/// The event message segment the log waits on, for input or its own timer. Its
/// newest matching log line ends with [`PROMPT_MARKER`]; the chat log is the
/// marker's only owner. The event presentation owner writes this resource and
/// clears it when the hold ends. Without the resource no line is marked.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct ChatPromptLine(pub Option<HeldChatLine>);

/// Identifies a held message by the fields the session logs it with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldChatLine {
    pub sender: String,
    pub text: String,
    /// The segment advances on its own clock, so its row is never cut to a page.
    pub timed: bool,
}

impl HeldChatLine {
    /// Whether the log line holds the message, or the segment last added to it.
    /// The session logs an added segment alone, while [`Self::text`] keeps the
    /// rows before it.
    fn matches(&self, line: &ChatLine) -> bool {
        let is_segment = |text: &str| {
            self.text.strip_suffix(text).is_some_and(|before| {
                before.is_empty() || (!text.is_empty() && before.ends_with('\n'))
            })
        };
        matches!(
            line.channel,
            ChatChannel::Say | ChatChannel::GameMessage { .. }
        ) && line.sender == self.sender
            && (is_segment(&line.text)
                || line
                    .text
                    .strip_prefix(&self.sender)
                    .and_then(|rest| rest.strip_prefix(" : "))
                    .is_some_and(is_segment))
    }
}

/// The reference draws a small down-pointing arrowhead directly after the last
/// character. This glyph stands in for that art.
pub const PROMPT_MARKER: &str = "\u{25BC}";
/// Mean of the reference arrowhead's body pixels in the same frame.
const PROMPT_MARKER_COLOR: Color = Color::srgb_u8(158, 139, 144);

/// Lines of a held message the log shows before the confirm. The confirm that ends the hold
/// shows the rest, with no second wait
/// (docs/w653-observations-implement-084c-w653-20261226.json).
const PAGE_LINES: usize = 4;

/// The row of the held message stops after [`PAGE_LINES`] lines; every other row is whole.
pub(super) fn page_row(node: &mut Mut<Node>, held: bool) {
    let (max_height, overflow) = if held {
        (pt(PAGE_LINES as f32 * FALLBACK_ROW_PX), Overflow::clip_y())
    } else {
        (Val::Auto, Overflow::visible())
    };
    if node.max_height != max_height {
        node.max_height = max_height;
        node.overflow = overflow;
    }
}

/// Moves the marker, the last glyph of a held line, from a line the row clips to the end of
/// the last line the row shows. `width` is the row's physical width: the text node is only as
/// wide as its widest line before the continuation shift.
fn keep_marker_on_page(info: &mut TextLayoutInfo, width: f32) {
    let line_px = FALLBACK_ROW_PX * info.scale_factor;
    let Some(marker) = info.glyphs.last() else {
        return;
    };
    if (marker.line_index as usize) < PAGE_LINES {
        return;
    }
    let glyph_width = marker.atlas_info.rect.width();
    let runs = || {
        info.run_geometry.iter().map(|run| {
            let line = (run.bounds.min.y / line_px).round() as usize;
            (line, run.bounds.max.x)
        })
    };
    let Some(last) = runs()
        .map(|(line, _)| line)
        .filter(|&line| line < PAGE_LINES)
        .max()
    else {
        return;
    };
    let right = runs()
        .filter(|&(line, _)| line == last)
        .fold(0.0_f32, |right, (_, x)| right.max(x));
    let lifted = (marker.line_index as usize - last) as f32 * line_px;
    let x = right.min(width - glyph_width).max(0.0) + glyph_width / 2.0;
    if let Some(marker) = info.glyphs.last_mut() {
        marker.position = Vec2::new(x, marker.position.y - lifted);
        marker.line_index = last as u32;
    }
}

/// The write bypasses change detection: the continuation indent reapplies on a changed layout.
fn show_page_marker(
    rows: Query<(&Node, &ComputedNode), With<ChatRow>>,
    mut bodies: Query<(&ChildOf, &mut TextLayoutInfo), Changed<TextLayoutInfo>>,
) {
    for (parent, mut info) in &mut bodies {
        let Ok((row, computed)) = rows.get(parent.parent()) else {
            continue;
        };
        if row.max_height != Val::Auto {
            keep_marker_on_page(info.bypass_change_detection(), computed.size().x);
        }
    }
}

pub fn spawn_chat_panels_as_children(p: &mut ChildSpawnerCommands) {
    p.spawn((
        ChatPanelGroup,
        ChatArea::default(),
        // Above the full-screen map, below windows: the reference draws its
        // chat log over the map. Below the target and party panels too: a
        // second log window that runs into the right column passes under
        // them in the reference.
        GlobalZIndex(CHAT_LOG_Z),
        Node {
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::FlexEnd,
            column_gap: pt(CHAT_WINDOW_GAP_PX),
            row_gap: pt(CHAT_WINDOW_GAP_PX),
            ..default()
        },
    ))
    .with_children(|p| {
        super::log_view::spawn_tab_strip(p);
        spawn_panel(p, ChatKind::Social, Display::Flex);
        spawn_panel(p, ChatKind::Battle, Display::None);
        spawn_panel(p, ChatKind::Debug, Display::None);
    });
}

pub fn spawn_chat_tab_bar_as_child(p: &mut ChildSpawnerCommands) {
    p.spawn((
        ChatTabBar,
        Node {
            height: pt(CHAT_TAB_HEIGHT_PX),
            flex_shrink: 0.0,
            flex_direction: FlexDirection::Row,
            column_gap: pt(2.0),
            ..default()
        },
    ))
    .with_children(|p| {
        for kind in ChatKind::TAB_ORDER {
            spawn_tab_button(p, kind, kind.tab_label(), kind == ChatKind::default());
        }
        spawn_auto_switch_toggle(p);
    });
}

/// The fill and edge of a tab of the tabbed layout, a shared grid cell which the cursor
/// colours mark while it is selected or switched on.
fn tab_cell_colors(selected: bool) -> (BackgroundColor, BorderColor) {
    crate::hud::chrome::grid_cell_colors(selected, selected)
}

fn spawn_auto_switch_toggle(p: &mut ChildSpawnerCommands) {
    p.spawn((
        Button,
        Hovered::default(),
        ChatAutoSwitchToggle,
        Node {
            padding: UiRect::axes(pt(8.0), pt(2.0)),
            border: UiRect::all(pt(1.0)),

            margin: UiRect::left(pt(6.0)),
            ..default()
        },
        tab_cell_colors(false),
    ))
    .with_children(|btn| {
        btn.spawn((
            ChatAutoSwitchLabel,
            Text::new("Auto: off"),
            style::text_font(12.0),
            TextColor(theme::CURSOR),
        ));
    });
}

fn spawn_tab_button(p: &mut ChildSpawnerCommands, kind: ChatKind, label: &str, is_active: bool) {
    let fg = if is_active {
        theme::CURSOR
    } else {
        theme::MUTED
    };
    p.spawn((
        Button,
        Hovered::default(),
        ChatTabButton { kind },
        Node {
            padding: UiRect::axes(pt(8.0), pt(2.0)),
            border: UiRect::all(pt(1.0)),
            ..default()
        },
        tab_cell_colors(is_active),
    ))
    .with_children(|btn| {
        btn.spawn((
            ChatTabButtonLabel,
            Text::new(label.to_string()),
            style::text_font(12.0),
            TextColor(fg),
        ));
    });
}

fn spawn_panel(parent: &mut ChildSpawnerCommands, kind: ChatKind, initial_display: Display) {
    parent
        .spawn((
            ChatPanel { kind },
            crate::hud::chrome::panel_frame(crate::hud::chrome::PanelChrome::CHAT_LOG),
            crate::hud::chrome::TopRuleGap::default(),
            crate::hud::chrome::ChromeTopInset::default(),
            ChatPanelDecay::default(),
            super::speaker_panel::SpeakerPanel::default(),
            RelativeCursorPosition::default(),
            Node {
                width: Val::Percent(100.0),
                min_width: pt(0.0),
                min_height: pt(0.0),
                flex_basis: Val::Auto,
                flex_grow: 0.0,
                flex_shrink: 1.0,
                height: pt(0.0),
                padding: UiRect::axes(pt(4.0), pt(2.0)),
                border: UiRect::all(PANEL_BORDER.val()),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexEnd,
                // Lines stack at the reference 16 px pitch.
                row_gap: pt(0.0),
                display: initial_display,

                overflow: Overflow::clip(),
                ..default()
            },
            Visibility::Hidden,
        ))
        .with_children(|p| {
            super::speaker_panel::spawn_frame(p);
            for slot in 0..EXPANDED_ROWS {
                p.spawn((
                    ChatRow { slot },
                    LogCursorRow::default(),
                    MenuCellCursor::default(),
                    Node {
                        flex_direction: FlexDirection::Row,
                        flex_shrink: 0.0,
                        width: Val::Percent(100.0),
                        min_width: pt(0.0),
                        // Room for the shifted later lines of an indented
                        // message, set per line in `update_chat_panel`. Padding
                        // on the text node itself makes one-line rows measure
                        // two lines high.
                        ..default()
                    },
                ))
                .with_children(|row| {
                    row.spawn((
                        ChatRowBody,
                        Text::new(""),
                        TextLayout {
                            linebreak: LineBreak::WordOrCharacter,
                            ..default()
                        },
                        Node {
                            max_width: Val::Percent(100.0),
                            ..default()
                        },
                        kuluu_render_ui::entity_typography::ContinuationLineIndent(0.0),
                        style::text_font(style::text_size::BODY),
                        crate::hud::typography::ProportionalFace,
                        LineHeight::Px(FALLBACK_ROW_PX),
                        chat_letter_spacing(),
                        TextColor(theme::TEXT),
                    ));
                    spawn_unclipped_list_pointer_anchor(row, LINE_POINTER_CLEARANCE);
                });
            }
            spawn_focus_mark(p);
        });
}

/// The line each pre-spawned row shows, newest at slot 0, with the view
/// `scroll_offset` lines back from the newest.
fn visible_row_lines<'a>(
    filtered: &[&'a ChatLine],
    scroll_offset: usize,
) -> Vec<Option<&'a ChatLine>> {
    let newest_visible = filtered.len().checked_sub(1 + scroll_offset);
    (0..EXPANDED_ROWS)
        .rev()
        .map(|i| {
            let top = newest_visible?;
            (i <= top).then(|| filtered[top - i])
        })
        .collect()
}

/// The open tab of the full-screen log and the panel that draws it.
fn full_log_view(mode: &InputMode, layout: ChatLayout, active: ChatKind) -> (usize, ChatKind) {
    let tab = match mode.passive_cursor() {
        Some(s) if s.chat_expanded => s.full_log_tab,
        _ => 0,
    };
    (tab, super::log_view::full_log_kind(tab, layout, active))
}

/// The lines of `all`, the drawn chat, that `accepts` takes, oldest first. Fills `all` on
/// first use.
fn listed_lines<'a, 'b>(
    all: &'b mut Option<Vec<&'a ChatLine>>,
    state: &'a SceneState,
    accepts: impl Fn(&ChatLine) -> bool + 'b,
) -> impl DoubleEndedIterator<Item = &'a ChatLine> + 'b {
    all.get_or_insert_with(|| rendered_chat(state))
        .iter()
        .copied()
        .filter(move |line| accepts(line))
}

/// The lines of the full-screen log's open tab, oldest first.
fn open_log_lines<'a>(
    state: &'a SceneState,
    log: &ChatLogSettings,
    active: ChatKind,
    hud: &HudSettings,
    open: &PassiveCursorState,
) -> Vec<&'a ChatLine> {
    let layout = hud.chat_layout;
    crate::hud::link_menu::full_log_lines(state, log, active, layout, hud.debug_chat, open)
}

/// Whether panel `kind` lists a line of `channel`. `full` holds the active log
/// and the open tab while the panel draws the full-screen log.
fn panel_lists(
    log: &ChatLogSettings,
    kind: ChatKind,
    full: Option<(ChatKind, usize)>,
    layout: ChatLayout,
    channel: ChatChannel,
) -> bool {
    match full {
        Some((active, tab)) => super::log_view::full_log_accepts(log, active, tab, layout, channel),
        None => log.panel_accepts(kind, channel, layout),
    }
}

/// Returns whether `kind` is the expanded panel `full` and whether it is held.
/// Log Window mode (F) holds every displayed window, not only the active
/// panel.
fn log_window_focus(mode: &InputMode, kind: ChatKind, full: ChatKind) -> (bool, bool) {
    let chat = mode
        .passive_cursor()
        .filter(|s| s.focus == PassiveCursorFocus::Chat);
    let expanded = chat
        .filter(|_| kind == full)
        .is_some_and(|s| s.chat_expanded);
    (expanded, chat.is_some() && kind != ChatKind::Debug)
}

/// Whether an event frame holds the log's rows: only a frame that waits for a
/// selection or for text does.
///
/// A message that waits for its confirm does not: the reference removed one
/// older line about every 5 s under it and kept the waited message itself
/// ([`ChatPanelDecay::protected_rows`]), while a selection open for 45 s
/// removed none
/// (docs/event-message-log-idle-hide-observations-implement-084c-w789-20261227.json).
/// The Layout levels of the Mog House menu do not hold the log: the
/// reference showed one row on entering Layout and none a little later
/// (Layout frames s04a and s12a on Bead kuluu-next-f6s0.24.3). An event with
/// no frame does not hold it either: in the Selbina arrival cutscene the
/// reference log lost a row about every 5 s, from 10 rows at the load to 5
/// when control returned
/// (docs/ferry-arrival-log-idle-hide-observations-20261221.json).
fn event_frame_holds_log(snapshot: &SceneSnapshot) -> bool {
    snapshot.dialog.as_ref().is_some_and(|dialog| {
        let selects = !dialog.choices.is_empty()
            || dialog.text_entry
            || dialog.grid.is_some()
            || dialog.concierge_list
            || dialog.area_picker.is_some();
        selects
            && !dialog
                .mog_house_menu_level()
                .is_some_and(|level| level.is_layout_view())
    })
}

/// Over the Map window and the Region Info maps the reference keeps the log's usual idle
/// hide: a new line shows it and it idles out again (kuluu-next-zdd.23.22).
fn log_visibility(input_bar_open: bool, shown: bool) -> Visibility {
    if !input_bar_open && shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Paints each log's frame at its [`ChatPanelDecay::frame_level`]. The rows keep their
/// strength. The frame is solid as the full-screen log and behind pinned speaker rows, which
/// have no fill of their own.
fn fade_log_frames(
    mut commands: Commands,
    panels: Query<(
        &ChatPanelDecay,
        &super::speaker_panel::SpeakerPanel,
        &Visibility,
        &Children,
    )>,
    layers: Query<(), With<ChromeLayer>>,
    children: Query<&Children>,
    mut paints: Query<FadePaint>,
) {
    for (decay, speaker, visibility, parts) in &panels {
        if *visibility == Visibility::Hidden {
            continue;
        }
        let alpha = if decay.interaction.expanded || speaker.reserved_px > 0.0 {
            1.0
        } else {
            decay.frame_level
        };
        let nodes = parts
            .iter()
            .filter(|part| layers.contains(*part))
            .flat_map(|root| std::iter::once(root).chain(children.iter_descendants(root)));
        fade_paint(&mut commands, nodes, &mut paints, alpha);
    }
}

type FocusMarks<'w, 's> =
    Query<'w, 's, &'static mut Visibility, (With<FocusMark>, Without<ChatPanel>, Without<ChatRow>)>;

/// Gives a log window the fill and corner mark of a held log, or takes them
/// back. The full-screen log holds the input whichever window it draws, so it
/// takes the fill until the Link menu opens over it and takes the input; the
/// reference shows no corner mark on it.
fn show_log_focus(
    held: bool,
    full_screen: bool,
    link_menu_open: bool,
    border: &mut Mut<BorderColor>,
    chrome: Option<Mut<PanelChrome>>,
    panel_children: &Children,
    marks: &mut FocusMarks,
) {
    // A held log takes no outline.
    let edge = crate::hud::chrome::PANEL_EDGE;
    if border.left != edge {
        **border = BorderColor::all(edge);
    }
    if let Some(mut chrome) = chrome {
        set_log_focus(&mut chrome, (held || full_screen) && !link_menu_open);
    }
    let want = if held && !full_screen {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for child in panel_children.iter() {
        if let Ok(mut mark) = marks.get_mut(child) {
            mark.set_if_neq(want);
        }
    }
}

/// Everything that can restart or stop one log window's idle hide, as the `chat_log` debug
/// trace compares it. Idle time is left out, so a restart shows only through its cause.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LogHoldTrace {
    kind: ChatKind,
    event_open: bool,
    protected_rows: usize,
    pinned: Option<PinnedMessage>,
    shown_rows: usize,
    interaction: LogInteraction,
    /// Lines and toasts counted so far: a change is an arrival.
    seen: ChatArrivals,
    /// A change opens the whole window again.
    zone_entry: Option<ZoneEntry>,
    view: Option<PanelView>,
}

/// Writes a [`LogHoldTrace`] to the `chat_log` debug trace for each log window, when it changes.
fn trace_log_holds(
    state: Res<SceneState>,
    panels: Query<(&ChatPanel, &ChatPanelDecay)>,
    mut traced: Local<Vec<LogHoldTrace>>,
) {
    let event_open = event_frame_holds_log(&state.snapshot);
    for (panel, decay) in &panels {
        let hold = LogHoldTrace {
            kind: panel.kind,
            event_open,
            protected_rows: decay.protected_rows,
            pinned: decay.pinned,
            shown_rows: decay.shown_rows,
            interaction: decay.interaction,
            seen: decay.seen,
            zone_entry: decay.seen_zone_entry,
            view: decay.seen_view,
        };
        match traced.iter_mut().find(|row| row.kind == panel.kind) {
            Some(row) if *row == hold => continue,
            Some(row) => *row = hold,
            None => traced.push(hold),
        }
        debug!(target: "chat_log", ?hold, "log hold");
    }
}

pub fn update_chat_panel(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<SceneState>,
    mode: Res<InputMode>,
    active: Res<ActiveChatTab>,
    scroll: Res<ChatScroll>,
    battle_scroll: Res<BattleScroll>,
    debug_scroll: Res<DebugScroll>,
    mut panel_q: Query<(
        &ChatPanel,
        &mut BorderColor,
        &mut Node,
        &mut ChatPanelDecay,
        &mut Visibility,
        &Children,
        &super::speaker_panel::SpeakerPanel,
        Option<&mut PanelChrome>,
        &mut FullLogExtent,
    )>,
    mut rows: Query<
        (
            &ChatRow,
            &Children,
            &ComputedNode,
            &mut Visibility,
            &mut Node,
            &mut LogCursorRow,
        ),
        Without<ChatPanel>,
    >,
    mut focus_marks: FocusMarks,
    mut body_q: Query<
        (
            Option<&Children>,
            &mut kuluu_render_ui::entity_typography::ContinuationLineIndent,
        ),
        With<ChatRowBody>,
    >,
    mut span_q: Query<ChatSpanItem, With<ChatRowSpan>>,
    (hud, paint, log_settings, holds): (
        Res<HudSettings>,
        ChatPaint,
        Option<Res<ChatLogSettings>>,
        Option<Res<super::speaker_panel::SpeakerHolds>>,
    ),
    area: Query<&ChatArea>,
    (prompt, input_bar, mode_details): (
        Option<Res<ChatPromptLine>>,
        Option<Res<crate::hud::event_input_bar::EventInputBarOpen>>,
        Option<Res<super::world_commands::ChatModeDetails>>,
    ),
) {
    let log = log_settings.as_deref().copied().unwrap_or_default();
    let no_holds = Default::default();
    let holds = holds.as_deref().unwrap_or(&no_holds);
    let now = time.elapsed_secs();
    let dt = time.delta_secs();
    let height_limit = area
        .single()
        .map(|area| area.panel_height)
        .unwrap_or(PANEL_MAX_HEIGHT_PX);

    let refill = state.is_changed()
        || mode.is_changed()
        || scroll.is_changed()
        || battle_scroll.is_changed()
        || debug_scroll.is_changed()
        || hud.is_changed()
        || paint.palette_changed()
        || log_settings.as_ref().is_some_and(|log| log.is_changed())
        || prompt.as_ref().is_some_and(|prompt| prompt.is_changed());
    let held = prompt.as_ref().and_then(|prompt| prompt.0.as_ref());
    let event_open = event_frame_holds_log(&state.snapshot);
    // The event input bar takes the log's place: the log is hidden and gives
    // up its height.
    let input_bar_open = input_bar.is_some_and(|bar| bar.0);
    let input_line_px = super::chat_input::input_line_height_px(&mode, mode_details.as_deref());
    let horizontal = area.single().is_ok_and(|area| area.horizontal);

    let mut all = refill.then(|| rendered_chat(&state));

    let (full_log_tab, full_kind) = full_log_view(&mode, hud.chat_layout, active.0);

    for (
        panel,
        mut border,
        mut node,
        mut decay,
        mut visibility,
        panel_children,
        speaker,
        chrome,
        mut extent,
    ) in &mut panel_q
    {
        let (chat_expanded, log_window_held) = log_window_focus(&mode, panel.kind, full_kind);
        // The full-screen log's cursor scrolls the active log, whichever panel
        // the open tab draws.
        let scrolled = if chat_expanded { active.0 } else { panel.kind };
        let scroll_offset = match scrolled {
            ChatKind::Social => scroll.rows,
            ChatKind::Battle => battle_scroll.rows,
            ChatKind::Debug => debug_scroll.rows,
        };

        show_log_focus(
            log_window_held,
            chat_expanded,
            crate::hud::link_menu::open_row(&mode).is_some(),
            &mut border,
            chrome,
            panel_children,
            &mut focus_marks,
        );

        // Bottom-up logical row heights: the newest line is the last slot.
        let mut row_px = [FALLBACK_ROW_PX; EXPANDED_ROWS];
        for child in panel_children.iter() {
            if let Ok((row, _, computed, _, _, _)) = rows.get(child) {
                let h = computed.size().y * computed.inverse_scale_factor();
                if h > 0.0 {
                    row_px[EXPANDED_ROWS - 1 - row.slot] = h;
                }
            }
        }
        let full = chat_expanded.then_some((active.0, full_log_tab));
        let accepts = |l: &ChatLine| {
            panel_lists(&log, panel.kind, full, hud.chat_layout, l.channel)
                && kuluu_render_core::snapshot::chat_line_visible(l.channel, hud.debug_chat)
        };
        let arrived = refill.then(|| new_panel_lines(&state, &decay, holds, accepts));
        let entered = decay.take_arrivals(arrived, dt, chat_expanded || scroll_offset != 0);
        shift_measured_rows(&mut row_px, entered);
        let view = log.panel_view(panel.kind, hud.chat_layout);
        let compact_height_limit =
            height_limit.clamp(0.0, panel_max_height_px(view.settings.max_lines));
        let compact_limit = compact_height_limit - PANEL_CHROME_PX;
        let mut cap = rows_that_fit(&row_px, compact_limit);

        // A positive viewport can clip the newest line when no complete row fits.
        if cap == 0
            && compact_limit > 0.0
            && listed_lines(&mut all, &state, accepts)
                .rev()
                .nth(scroll_offset)
                .is_some()
        {
            cap = 1;
        }
        let waited = waited_rows(&mut all, &state, held, accepts).saturating_sub(decay.waiting);
        // The reference runs this test as a row is added, against the rows the last drawn
        // frame showed (docs/charts/chat-waited-message-box.md), so it precedes every change
        // to the shown rows.
        let pushed = !chat_expanded && entered > 0 && waited > 0 && {
            let listed = listed_lines(&mut all, &state, accepts).count();
            entry_pushes_waited_row_out(&decay, listed, entered, waited - 1, &row_px, compact_limit)
        };
        decay.view(view, cap, now);
        if arrived.is_some() {
            decay.count_seen(&state);
        }
        decay.enter_lines(entered, cap, now);
        let shows_say = log.panel_accepts(panel.kind, ChatChannel::Say, hud.chat_layout);
        if let Some(entry) = ZoneEntry::current(&state.snapshot).filter(|_| shows_say) {
            decay.zone_entered(entry, cap, now);
        }
        let interaction = LogInteraction {
            log_window: log_window_held,
            scrolled: scroll_offset != 0,
            expanded: chat_expanded,
        };
        decay.apply_holds(interaction, event_open && shows_say, cap, now);
        decay.protected_rows = waited;
        let lines_of = |slot: usize| row_px.get(slot).map_or(1, |h| text_lines(*h));
        if !chat_expanded {
            let seq = waited_seq(&mut all, &state, held, accepts, waited, decay.waiting);
            decay.follow_waited(seq.map(|seq| (seq, lines_of(waited - 1))), pushed);
        }
        decay.tick(cap, now, dt, lines_of);
        let (speaker_px, speaker_rows_px) = covered_px(&decay, speaker, chat_expanded);
        let uncovered: usize = (0..rows_that_fit(&row_px, compact_limit - speaker_rows_px).max(1))
            .map(lines_of)
            .sum();
        let (rows_h, drawn_slots) = drawn_extent(&row_px, decay.drawn_lines.min(uncovered as f32));
        let shared_px = if shares_input_line(panel.kind, hud.chat_layout, horizontal) {
            input_line_px
        } else {
            0.0
        };
        let max_h = shared_max_height_px(compact_height_limit, view.settings.max_lines, shared_px);
        let target_h = if input_bar_open {
            0.0
        } else if chat_expanded {
            PANEL_EXPANDED_HEIGHT_PX.min(height_limit)
        } else {
            (PANEL_CHROME_PX + rows_h + speaker_px).min(max_h + speaker_px - speaker_rows_px)
        };
        let want_h = pt(target_h);
        if node.height != want_h {
            node.height = want_h;
        }
        let shown =
            chat_expanded || decay.drawn_lines > 0.0 || decay.frame_level > 0.0 || speaker_px > 0.0;
        visibility.set_if_neq(log_visibility(input_bar_open, shown));

        // Hidden rows retain their intrinsic text height so clipping cannot change the next capacity calculation.
        let filled_rows = if chat_expanded {
            EXPANDED_ROWS
        } else {
            drawn_slots
        };
        if !refill && entered == 0 && decay.filled_rows == filled_rows {
            continue;
        }
        decay.filled_rows = filled_rows;
        let open_log = mode.passive_cursor().filter(|_| chat_expanded);
        let mut filtered = match open_log {
            Some(s) => open_log_lines(&state, &log, active.0, &hud, s),
            None => listed_lines(&mut all, &state, accepts).collect(),
        };
        filtered.truncate(filtered.len().saturating_sub(decay.waiting));
        extent.set_if_neq(if chat_expanded {
            FullLogExtent::of(filtered.len(), scroll_offset)
        } else {
            FullLogExtent::default()
        });
        let marked: Option<&ChatLine> = held.and_then(|held| {
            filtered
                .iter()
                .rev()
                .copied()
                .find(|line| held.matches(line))
        });

        // Fill the pre-spawned rows newest at the bottom; the panel height and
        // overflow clip window the drawn rows, and expand reveals the rest.
        let row_lines = visible_row_lines(&filtered, scroll_offset);

        for child in panel_children.iter() {
            let Ok((row, row_children, _, mut row_visibility, mut row_node, mut row_cursor)) =
                rows.get_mut(child)
            else {
                continue;
            };
            row_visibility.set_if_neq(if EXPANDED_ROWS - 1 - row.slot < filled_rows {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            });
            let line = row_lines.get(row.slot).copied().flatten();
            row_cursor.set_if_neq(LogCursorRow(
                chat_expanded && line.is_some() && line_cursor_on(&mode, row.slot, scroll_offset),
            ));
            let held_row = line.zip(marked).is_some_and(|(l, m)| std::ptr::eq(l, m));
            page_row(
                &mut row_node,
                held_row && !held.is_some_and(|held| held.timed),
            );
            let want_indent = line.map_or(0.0, continuation_indent_px);
            let want_reserve = pt(line.map_or(0.0, row_reserve_px));
            if row_node.padding.right != want_reserve {
                row_node.padding.right = want_reserve;
            }

            for body_child in row_children.iter() {
                let Ok((span_children, mut indent)) = body_q.get_mut(body_child) else {
                    continue;
                };
                if indent.0 != want_indent {
                    indent.0 = want_indent;
                }

                let mut segments: Vec<(String, Color)> = match line {
                    Some(l) => line_runs(l, paint.palette()),
                    None => Vec::new(),
                };
                if let Some(l) = line.filter(|l| state.is_term_replaced(l)) {
                    insert_replaced_icon(&mut segments, l);
                }
                if held_row {
                    segments.push((PROMPT_MARKER.to_string(), PROMPT_MARKER_COLOR));
                }
                sync_row_spans(
                    &mut commands,
                    body_child,
                    span_children,
                    &segments,
                    line.and_then(|l| paint.lit(l)),
                    &mut span_q,
                );
            }
        }
    }
}

/// Whether the input line sits directly under the window of `kind`. Windows
/// side by side both stand on it; of stacked windows only Window 1 does.
fn shares_input_line(kind: ChatKind, layout: ChatLayout, horizontal: bool) -> bool {
    horizontal || !is_multi_window(layout) || kind == ChatKind::Battle
}

/// The height a log window may take. A window on the input line shares its maximum with that line:
/// a full log keeps its top edge and clips its oldest rows, a shorter one grows upward.
fn shared_max_height_px(limit_px: f32, max_lines: u16, input_line_px: f32) -> f32 {
    limit_px
        .min(panel_max_height_px(max_lines) - input_line_px)
        .max(0.0)
}

/// The spacing of every chat log and chat input text, root and span.
pub(crate) fn chat_letter_spacing() -> LetterSpacing {
    LetterSpacing::Px(style::text_size::PROSE_TRACKING_PX)
}

/// The span query that [`sync_row_spans`] writes through.
pub(crate) type ChatSpanItem = crate::hud::icon_cell::RunChild;

/// Writes `segments` into the body's children through
/// [`crate::hud::icon_cell::sync_line_runs`]. A segment that is one element
/// icon cell becomes an icon box, so the value after it sits against it.
/// With `lit`, the segments drawn in its shown colour become additive runs.
pub(crate) fn sync_row_spans(
    commands: &mut Commands,
    body_child: Entity,
    span_children: Option<&Children>,
    segments: &[(String, Color)],
    lit: Option<LitBase>,
    span_q: &mut Query<ChatSpanItem, With<ChatRowSpan>>,
) {
    use crate::hud::icon_cell::{sync_line_runs, LineRun, RunStyle};
    let runs: Vec<LineRun> = segments
        .iter()
        .map(
            |(text, color)| match (LineRun::from_segment(text, *color), lit) {
                (LineRun::Text(text, _), Some(lit)) if *color == lit.shown => {
                    LineRun::Lit(text, lit.tint)
                }
                (run, _) => run,
            },
        )
        .collect();
    let style = RunStyle {
        font: style::text_font(style::text_size::BODY),
        line_height: LineHeight::Px(FALLBACK_ROW_PX),
        letter_spacing: chat_letter_spacing(),
    };
    sync_line_runs(
        commands,
        body_child,
        span_children,
        &runs,
        true,
        ChatRowSpan,
        &style,
        span_q,
    );
}

/// Counts lines the panel accepts among those that arrived since `decay`
/// last counted. Absolute counts keep working after the history caps evict
/// old lines; a reset history counts nothing.
/// Text lines in a chat row `height_px` tall. Each line takes one line box.
fn text_lines(height_px: f32) -> usize {
    (height_px / FALLBACK_ROW_PX).round().max(1.0) as usize
}

/// Moves the measured heights of `row_px`, newest first, up by the `arrived` new rows. The
/// layout measures a new row one frame later, so until then it counts as one text line.
fn shift_measured_rows(row_px: &mut [f32], arrived: usize) {
    let arrived = arrived.min(row_px.len());
    row_px.rotate_right(arrived);
    row_px[..arrived].fill(FALLBACK_ROW_PX);
}

/// How many of the newest rows fit whole in `limit_px`.
fn rows_that_fit(row_px: &[f32], limit_px: f32) -> usize {
    row_px
        .iter()
        .scan(0.0, |used, h| {
            *used += h;
            (*used <= limit_px).then_some(())
        })
        .count()
}

/// Height of the newest `drawn_lines` text lines of rows `row_px` tall, newest
/// first, and the number of rows they touch.
fn drawn_extent(row_px: &[f32], drawn_lines: f32) -> (f32, usize) {
    let mut height = 0.0;
    let mut slots = 0;
    let mut lines_left = drawn_lines;
    for &h in row_px {
        if lines_left <= 0.0 {
            break;
        }
        let lines = text_lines(h) as f32;
        height += h * (lines_left / lines).min(1.0);
        lines_left -= lines;
        slots += 1;
    }
    (height, slots)
}

/// The rows from the newest back to the waited message's, among those the panel lists; 0 when
/// no message is waited on or the panel does not list it. `all` is filled only when one is.
fn waited_rows<'a>(
    all: &mut Option<Vec<&'a ChatLine>>,
    state: &'a SceneState,
    held: Option<&HeldChatLine>,
    accepts: impl Fn(&ChatLine) -> bool,
) -> usize {
    held.and_then(|held| {
        listed_lines(all, state, accepts)
            .rev()
            .position(|line| held.matches(line))
    })
    .map_or(0, |newer| newer + 1)
}

/// The whole text lines a log `limit_px` tall holds.
fn text_lines_within(limit_px: f32) -> usize {
    (limit_px / FALLBACK_ROW_PX).max(0.0) as usize
}

/// The session history index of the message an event waits on for a key, `waited` rows
/// back from the newest that entered the panel. `None` for a timed message, which waits for
/// no key, and while `waited` is 0.
fn waited_seq<'a>(
    all: &mut Option<Vec<&'a ChatLine>>,
    state: &'a SceneState,
    held: Option<&HeldChatLine>,
    accepts: impl Fn(&ChatLine) -> bool,
    waited: usize,
    queued: usize,
) -> Option<u64> {
    if waited == 0 || held.is_none_or(|held| held.timed) {
        return None;
    }
    let line = listed_lines(all, state, accepts)
        .rev()
        .nth(waited - 1 + queued)?;
    session_seq(state, line)
}

/// The index of `line` in the session chat history; `None` for a client toast.
fn session_seq(state: &SceneState, line: &ChatLine) -> Option<u64> {
    state
        .snapshot
        .chat
        .iter()
        .position(|kept| std::ptr::eq(kept, line))
        .map(|index| state.snapshot.chat_base_seq + index as u64)
}

/// The text lines the last drawn frame showed, at most `max_lines`, before `entered` rows
/// joined `older` rows. `lines_of(slot)` counts from the newest row after they joined, and
/// `prior_cap` is the rows that fitted without them. A log that left an older row out for
/// room counts as full.
fn last_shown_lines(
    decay: &ChatPanelDecay,
    entered: usize,
    older: usize,
    prior_cap: usize,
    max_lines: usize,
    lines_of: impl Fn(usize) -> usize,
) -> usize {
    let rows = decay.shown_rows.min(older);
    if rows > 0 && rows == prior_cap && older > rows {
        return max_lines;
    }
    let lines: usize = (entered..entered + rows).map(lines_of).sum();
    lines.saturating_sub(decay.hidden_lines).min(max_lines)
}

/// Whether one of the `entered` new rows moved the waited row, `slot` places from the newest
/// after them, to the top of a full log: a row of it is then the `max_lines`-th newest text
/// line and the last drawn frame showed `max_lines` lines. The test runs once per added row,
/// so a message that a row moves past that line gets no box
/// (docs/charts/chat-waited-message-box.md).
fn pushes_waited_row_out(
    slot: usize,
    entered: usize,
    shown_lines: usize,
    max_lines: usize,
    lines_of: impl Fn(usize) -> usize,
) -> bool {
    shown_lines >= max_lines
        && (0..entered.min(slot)).any(|newest| {
            let newer: usize = (newest..slot).map(&lines_of).sum();
            newer < max_lines && max_lines <= newer + lines_of(slot)
        })
}

/// [`pushes_waited_row_out`] for the `entered` rows of this frame, among `listed` rows the
/// panel lists. `row_px` is their heights, newest first, and `slot` the waited row's place.
fn entry_pushes_waited_row_out(
    decay: &ChatPanelDecay,
    listed: usize,
    entered: usize,
    slot: usize,
    row_px: &[f32],
    limit_px: f32,
) -> bool {
    let max_lines = text_lines_within(limit_px);
    let lines_of = |slot: usize| row_px.get(slot).map_or(1, |h| text_lines(*h));
    let older = listed.saturating_sub(decay.waiting + entered);
    let prior_cap = rows_that_fit(row_px.get(entered..).unwrap_or_default(), limit_px);
    let shown = last_shown_lines(decay, entered, older, prior_cap, max_lines, lines_of);
    pushes_waited_row_out(slot, entered, shown, max_lines, lines_of)
}

/// The height pinned rows take from the log frame, with and without their rule. Pinned
/// speaker rows and a pinned waited message cover the oldest log rows. The log keeps its own
/// row count under them, so it shows every row again when they leave. The rule adds to the
/// panel height; it takes no log row. The frame is laid out a frame after a pin, so a new
/// pin counts its text lines here.
fn covered_px(
    decay: &ChatPanelDecay,
    speaker: &super::speaker_panel::SpeakerPanel,
    full_log: bool,
) -> (f32, f32) {
    if full_log {
        return (0.0, 0.0);
    }
    let waited_px = decay
        .pinned
        .map_or(0.0, |pin| pin.lines as f32 * FALLBACK_ROW_PX);
    let waited_frame_px = if waited_px > 0.0 {
        waited_px + style::space::LOG_DIVIDER.pt()
    } else {
        0.0
    };
    (
        speaker.reserved_px.max(waited_frame_px),
        speaker.rows_px().max(waited_px),
    )
}

fn new_panel_lines(
    state: &SceneState,
    decay: &ChatPanelDecay,
    holds: &super::speaker_panel::SpeakerHolds,
    accepts: impl Fn(&ChatLine) -> bool,
) -> (usize, bool) {
    let accepted: Vec<&ChatLine> = state
        .lines_since(decay.seen)
        .filter(|l| accepts(l))
        .collect();
    let held = accepted.iter().any(|l| holds.holds(l.channel));
    (accepted.len(), held)
}

pub fn format_chat_line(channel: ChatChannel, sender: &str, text: &str) -> String {
    // A blank sender is the "No speaker object displayed" (NS_*) case: unverified lead, the reference
    // renders the text with no name prefix, keeping the channel's color.
    if sender.is_empty()
        && matches!(
            channel,
            ChatChannel::Say
                | ChatChannel::Shout
                | ChatChannel::Party
                | ChatChannel::Linkshell
                | ChatChannel::Linkshell2
                | ChatChannel::AssistJ
                | ChatChannel::AssistE
                | ChatChannel::Yell
                | ChatChannel::Unity
                | ChatChannel::Other
                | ChatChannel::Tell
        )
    {
        return text.to_string();
    }
    match channel {
        ChatChannel::Say | ChatChannel::Shout | ChatChannel::Other => {
            format!("{sender} : {text}")
        }

        ChatChannel::Tell => format!("{sender}>> {text}"),

        ChatChannel::Party => format!("({sender}) {text}"),

        ChatChannel::Linkshell => format!("[1]<{sender}> {text}"),

        ChatChannel::Linkshell2 => format!("[2]<{sender}> {text}"),

        ChatChannel::AssistJ => format!("{sender}(J) : {text}"),

        ChatChannel::AssistE => format!("{sender}(E) : {text}"),

        // The sender carries its area: "Name[SSandOria]: text".
        ChatChannel::Yell => format!("{sender}: {text}"),

        ChatChannel::Unity => format!("{{{sender}}} {text}"),

        // The reference prints an echo as bare text (kuluu-next-55j).
        ChatChannel::System
        | ChatChannel::Battle
        | ChatChannel::Echo
        | ChatChannel::ServerMessage
        | ChatChannel::Area
        | ChatChannel::GameMessage { .. } => text.to_string(),

        // Canned emotes arrive fully composed (empty sender); /em free text
        // arrives as (sender, body) and the reference renders (unverified lead) "Name body".
        ChatChannel::Emote => {
            if sender.is_empty() {
                text.to_string()
            } else {
                format!("{sender} {text}")
            }
        }

        ChatChannel::Debug => format!("[dbg] {text}"),
    }
}

const BLANK_ROW: &str = " ";

/// Split one chat line into coloured runs. A line that carries the reference client's (unverified lead)
/// per-substitution spans keeps them (the item name in a treasure line renders
/// green against the channel colour); anything else takes the channel colour
/// with autotranslate phrases picked out.
pub fn segment_line(l: &ChatLine) -> Vec<(String, Color)> {
    line_runs(l, None)
}

/// Chat colours set in Config > Font Colors, by channel. A channel without an
/// entry keeps [`channel_color`]. The host writes it; the log redraws when it
/// changes.
#[derive(bevy::prelude::Resource, Debug, Clone, Default, PartialEq)]
pub struct ChatPalette(pub Vec<(ChatChannel, Color)>);

impl ChatPalette {
    pub fn color(&self, channel: ChatChannel) -> Color {
        self.0
            .iter()
            .find(|(c, _)| *c == channel)
            .map_or_else(|| lit_default(channel), |(_, color)| *color)
    }
}

/// The indent the reference gives every line of one message after the first,
/// for a break inside the message and for a wrapped line: two cells.
const CONTINUATION_INDENT_PX: f32 = 2.0 * style::text_size::CHAT_CELL_PX;

/// The log mode of a zone dialog message, such as a shop greeting.
const ZONE_MESSAGE_LOG_MODE: u8 = 142;

/// The log mode of event dialogue with a speaker, drawn as "Name : text".
const EVENT_DIALOGUE_LOG_MODE: u8 = 152;

/// Later-line indent for `line`. The reference indents the later lines of
/// attributed player chat, of zone messages and of event dialogue with a
/// speaker by two cells. Other unattributed lines (echo, server text,
/// speakerless event text, system messages, a blank sender) start at the left
/// edge, and
/// they get no right reserve either, so their break falls where the
/// reference's does (docs/chat-log-reveal-observations.md).
pub(super) fn continuation_indent_px(line: &ChatLine) -> f32 {
    let attributed_channel = matches!(
        line.channel,
        ChatChannel::Say
            | ChatChannel::Shout
            | ChatChannel::Yell
            | ChatChannel::Tell
            | ChatChannel::Party
            | ChatChannel::Linkshell
            | ChatChannel::Unity
            | ChatChannel::Emote
            | ChatChannel::Other
    );
    // The reference indents the second row of a zone message (log mode 142,
    // `messageSpecial`) by two cells and leaves speakerless event text (mode
    // 151) flush left (docs/element-icon-text-observations.json,
    // message_special_layout). Dialogue lines that open "Name : " (mode 152)
    // indent like a zone message.
    let indented_game_message = matches!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(ZONE_MESSAGE_LOG_MODE | EVENT_DIALOGUE_LOG_MODE)
        }
    );
    if (attributed_channel && !line.sender.is_empty()) || indented_game_message {
        CONTINUATION_INDENT_PX
    } else {
        0.0
    }
}

/// Width to take off a row's wrap width for what is drawn past it: the shift of the later
/// lines, and on event dialogue one em for [`PROMPT_MARKER`] after the last line of a page.
pub(super) fn row_reserve_px(line: &ChatLine) -> f32 {
    let event_dialogue = matches!(
        line.channel,
        ChatChannel::GameMessage {
            log_mode: Some(EVENT_DIALOGUE_LOG_MODE)
        }
    );
    let marker = if event_dialogue {
        style::text_size::BODY.pt()
    } else {
        0.0
    };
    continuation_indent_px(line) + marker
}

/// The reference draws the arrival stamp in the colour of its option lines,
/// whatever the line's channel (docs/option-command-observations.json).
const STAMP_COLOR: Color = ECHO_TEXT_COLOR;

pub(crate) fn line_runs(l: &ChatLine, palette: Option<&ChatPalette>) -> Vec<(String, Color)> {
    let runs = unstamped_line_runs(l, palette);
    if l.stamp.is_empty() {
        return runs;
    }
    std::iter::once((format!("{} ", l.stamp), STAMP_COLOR))
        .chain(runs)
        .collect()
}

/// Puts the info icon of a Term Filter replaced line in front of its sender,
/// after any arrival stamp. `segments` are the [`line_runs`] of `line`.
fn insert_replaced_icon(segments: &mut Vec<(String, Color)>, line: &ChatLine) {
    let at = usize::from(!line.stamp.is_empty());
    segments.insert(at, (INFO_SEGMENT.to_string(), Color::WHITE));
}

/// The channel whose Font Colors row colours a line. A game message whose mode
/// a Chat row lists draws as that row's own chat, as the reference draws a
/// linkshell message, mode 205
/// (docs/chat-moogle-macro-paired-observations-20261222.json). A mode with a
/// colour of its own in [`game_message_color`] keeps it.
fn colour_channel(channel: ChatChannel) -> ChatChannel {
    use crate::hud::config_submenu::CHAT_ROWS;
    let ChatChannel::GameMessage { log_mode } = channel else {
        return channel;
    };
    if game_message_color(log_mode).is_some() {
        return channel;
    }
    CHAT_ROWS
        .iter()
        .find(|row| row.channels.contains(&channel))
        .and_then(|row| {
            row.channels
                .iter()
                .find(|c| !matches!(c, ChatChannel::GameMessage { .. }))
        })
        .copied()
        .unwrap_or(channel)
}

/// The colour a line's own text takes before its spans and phrase markers.
fn line_base(l: &ChatLine, palette: Option<&ChatPalette>) -> Color {
    let channel = colour_channel(l.channel);
    lit_over_log(channel, line_level_color(channel, palette))
}

/// The Font Colors colour of `channel`: an edited row's colour from the
/// palette, otherwise the channel default.
fn line_level_color(channel: ChatChannel, palette: Option<&ChatPalette>) -> Color {
    palette.map_or_else(|| lit_default(channel), |p| p.color(channel))
}

/// The additive form of a line's base colour, for an additive channel while
/// the byte-space path is installed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LitBase {
    /// The colour [`line_runs`] gives the runs that take the base colour.
    shown: Color,
    /// What the byte-space pass adds instead, unclamped.
    tint: ByteSpaceGlyphTint,
}

/// The chat colour state a log draws its lines with.
#[derive(bevy::ecs::system::SystemParam)]
pub struct ChatPaint<'w> {
    palette: Option<Res<'w, ChatPalette>>,
    byte_space: Option<Res<'w, ByteSpaceUiAvailable>>,
}

impl ChatPaint<'_> {
    pub(crate) fn palette(&self) -> Option<&ChatPalette> {
        self.palette.as_deref()
    }

    pub(crate) fn palette_changed(&self) -> bool {
        self.palette
            .as_ref()
            .is_some_and(|palette| palette.is_changed())
    }

    /// See [`lit_base`].
    pub(crate) fn lit(&self, l: &ChatLine) -> Option<LitBase> {
        lit_base(l, self.palette(), self.byte_space.is_some())
    }
}

/// The additive base of `l`, or None when `l` is not on an additive channel
/// ([`is_additive_channel`]) or the byte-space path is missing.
pub(crate) fn lit_base(
    l: &ChatLine,
    palette: Option<&ChatPalette>,
    byte_space: bool,
) -> Option<LitBase> {
    let channel = colour_channel(l.channel);
    if !byte_space || !is_additive_channel(channel) {
        return None;
    }
    let c = line_level_color(channel, palette).to_srgba();
    let byte = |v: f32| (v * 255.0).round().clamp(0.0, f32::from(u16::MAX)) as u16;
    Some(LitBase {
        shown: line_base(l, palette),
        tint: ByteSpaceGlyphTint([byte(c.red), byte(c.green), byte(c.blue)]),
    })
}

fn unstamped_line_runs(l: &ChatLine, palette: Option<&ChatPalette>) -> Vec<(String, Color)> {
    let base = line_base(l, palette);
    if l.spans.is_empty() {
        let formatted = format_chat_line(l.channel, &l.sender, &l.text);
        if formatted.trim().is_empty() {
            // A blank message line still takes a log row. An empty text node
            // has no height.
            return vec![(BLANK_ROW.to_string(), base)];
        }
        return drawable_segments(&formatted, base);
    }
    // The channel's name prefix still belongs in front of the spans; it is
    // empty for the unattributed channels the spanned lines actually use.
    let prefix = format_chat_line(l.channel, &l.sender, "");
    std::iter::once((prefix, base))
        .chain(
            l.spans
                .iter()
                .flat_map(|s| drawable_segments(&s.text, span_color(s.kind, base))),
        )
        .filter(|(t, _)| !t.is_empty())
        .collect()
}

/// Coloured segments of decoded game text: auto-translate phrases as
/// [`segment_chat_line`] splits them, each element icon in its own element
/// colour, and each mark or rank flag as its character.
fn drawable_segments(text: &str, base: Color) -> Vec<(String, Color)> {
    use kuluu_render_ui::ui_font::TextRun;
    kuluu_render_ui::ui_font::drawable_runs(text)
        .into_iter()
        .flat_map(|run| match run {
            TextRun::Text(text) => segment_chat_line(&text, base),
            TextRun::Element(icon) => vec![(icon.cell(), theme::element_icon(icon))],
            TextRun::Mark(mark) => vec![(mark.ch().to_string(), base)],
            TextRun::Rank(rank) => vec![(rank.marker().to_string(), base)],
        })
        .collect()
}

// untracked note 2026-09-14-chat-windows.md Observed
const ITEM_NAME_COLOR: Color = Color::srgb(0.65, 1.00, 0.15);

/// Key-item names in log lines: the modal text-body pixel of the reference's
/// pale violet name run, measured across several baseline-profile frames.
const KEY_ITEM_NAME_COLOR: Color = Color::srgb_u8(158, 151, 255);

/// Another player's name in a system line: the yellow the reference draws.
const PLAYER_NAME_COLOR: Color = Color::srgb_u8(255, 255, 80);

/// A Records of Eminence objective name in a battle line: the orange the
/// reference draws (frames ro13.png and rbp1.png, name glyph cores).
const OBJECTIVE_NAME_COLOR: Color = Color::srgb_u8(255, 160, 128);

pub fn span_color(kind: ChatSpanKind, base: Color) -> Color {
    match kind {
        ChatSpanKind::Text => base,
        ChatSpanKind::Item => ITEM_NAME_COLOR,
        ChatSpanKind::KeyItem => KEY_ITEM_NAME_COLOR,
        ChatSpanKind::Highlight => theme::TEXT_HIGHLIGHT,
        ChatSpanKind::PlayerName => PLAYER_NAME_COLOR,
        ChatSpanKind::Objective => OBJECTIVE_NAME_COLOR,
    }
}

/// `line` split at its marked auto-translate phrases. Only the two brackets
/// of a phrase take their own colours; braces a player typed do not.
pub fn segment_chat_line(line: &str, base: Color) -> Vec<(String, Color)> {
    use ffxi_proto::autotranslate::{PHRASE_CLOSE, PHRASE_OPEN, SHOWN_CLOSE, SHOWN_OPEN};
    let mut out: Vec<(String, Color)> = ffxi_proto::autotranslate::split_phrases(line)
        .into_iter()
        .flat_map(|span| {
            if !span.is_phrase {
                return vec![(span.text, base)];
            }
            let body = span.text.strip_prefix(PHRASE_OPEN).unwrap_or(&span.text);
            let closed = body.ends_with(PHRASE_CLOSE);
            let body = body.strip_suffix(PHRASE_CLOSE).unwrap_or(body);
            let mut segments = vec![
                (SHOWN_OPEN.to_string(), AUTOTRANSLATE_OPEN_COLOR),
                (body.to_string(), base),
            ];
            if closed {
                segments.push((SHOWN_CLOSE.to_string(), AUTOTRANSLATE_CLOSE_COLOR));
            }
            segments
        })
        .collect();
    if out.is_empty() {
        out.push((String::new(), base));
    }
    out
}

/// Median colour of the reference log window under its glyphs, measured over
/// the outdoor scene (implement-3471-w93, Bead kuluu-next-0x8c.20).
const REFERENCE_LOG_BACKDROP: [u8; 3] = [40, 39, 53];

/// The chat channels whose colour is a Font Colors level that the reference
/// adds to the log background.
fn is_font_colors_channel(channel: ChatChannel) -> bool {
    use ChatChannel::*;
    matches!(
        channel,
        Say | Shout | Tell | Party | Linkshell | Linkshell2 | AssistJ | AssistE | Yell | Unity
    )
}

/// The channels whose glyphs the reference adds to the log background.
fn is_additive_channel(channel: ChatChannel) -> bool {
    is_font_colors_channel(channel)
        || is_recover_channel(channel)
        || matches!(
            channel,
            ChatChannel::GameMessage {
                log_mode: Some(GAME_MESSAGE_FAINT_LOG_MODE)
            }
        )
}

/// The HP/MP recovery lines, the first row of the For Self and For Others lists. At
/// their default levels the reference draws a near-white core with blue edges, which
/// is the row's unclamped colour added to the log
/// (docs/target-expressions-and-font-colour-paired-observations-implement-0e8f-w68-20261224.json).
fn is_recover_channel(channel: ChatChannel) -> bool {
    use crate::hud::config_submenu::{RowGroup, RowGroupExt};
    [RowGroup::ForSelf, RowGroup::ForOthers]
        .into_iter()
        .filter_map(|group| group.rows().first())
        .any(|row| row.channels.contains(&channel))
}

/// A Font Colors channel's unclamped default: eight sRGB bytes per default
/// level of the Chat row that colours it. A channel with no row keeps its
/// drawn default, and so does a game message, whose modes were measured as drawn.
fn lit_default(channel: ChatChannel) -> Color {
    use crate::hud::config_submenu::{unclamped_level_color, RowGroup, RowGroupExt};
    if matches!(channel, ChatChannel::GameMessage { .. }) {
        return channel_color(channel);
    }
    RowGroup::Chat
        .rows()
        .iter()
        .find(|row| row.channels.contains(&channel))
        .map_or_else(
            || channel_color(channel),
            |row| unclamped_level_color(row.initial),
        )
}

/// The colour the reference draws an additive channel's glyph core in. The
/// reference adds the glyph to the log background under it, so a core pixel is
/// the channel colour plus the backdrop, clamped per channel. Other channels
/// hold colours measured as drawn, so they pass through clamped.
///
/// The fallback when the byte-space path is missing: Bevy UI text has no
/// additive blend, and Kuluu's own panel is darker than the reference's, so
/// one resolved colour stands in for the blend.
fn lit_over_log(channel: ChatChannel, color: Color) -> Color {
    if !is_additive_channel(channel) {
        let c = color.to_srgba();
        if c.red <= 1.0 && c.green <= 1.0 && c.blue <= 1.0 {
            return color;
        }
        return Color::Srgba(Srgba::from_f32_array(c.to_f32_array().map(|v| v.min(1.0))));
    }
    let c = color.to_srgba();
    let lit = |v: f32, bg: u8| ((v * 255.0).round() as u16 + u16::from(bg)).min(255) as u8;
    Color::srgb_u8(
        lit(c.red, REFERENCE_LOG_BACKDROP[0]),
        lit(c.green, REFERENCE_LOG_BACKDROP[1]),
        lit(c.blue, REFERENCE_LOG_BACKDROP[2]),
    )
}

/// The default colour of the Font Colors row that lists `channel`,
/// for the log modes with no measured colour.
fn message_row_default(channel: ChatChannel) -> Option<Color> {
    use crate::hud::config_submenu::{all_rows, row_of, unclamped_level_color};
    all_rows()
        .nth(row_of(channel)?)
        .map(|row| unclamped_level_color(row.initial))
}

pub fn channel_color(c: ChatChannel) -> Color {
    match c {
        ChatChannel::Say => SAY_TEXT_COLOR,
        ChatChannel::Shout => SHOUT_TEXT_COLOR,
        ChatChannel::Tell => TELL_TEXT_COLOR,
        ChatChannel::Party => PARTY_TEXT_COLOR,
        ChatChannel::Linkshell => LINKSHELL1_TEXT_COLOR,
        ChatChannel::Linkshell2 => LINKSHELL2_TEXT_COLOR,
        ChatChannel::AssistJ => ASSIST_J_TEXT_COLOR,
        ChatChannel::AssistE => ASSIST_E_TEXT_COLOR,
        ChatChannel::Yell => YELL_TEXT_COLOR,
        ChatChannel::Unity => UNITY_TEXT_COLOR,
        ChatChannel::System => LOG_TEXT_COLOR,
        ChatChannel::Other => theme::FAINT,

        ChatChannel::Battle => ACTION_TEXT_COLOR,

        ChatChannel::Debug => Color::srgb(0.55, 0.75, 0.80),

        ChatChannel::Emote => Color::srgb_u8(192, 160, 255),

        ChatChannel::Echo => ECHO_TEXT_COLOR,
        ChatChannel::ServerMessage => SERVER_MESSAGE_TEXT_COLOR,
        ChatChannel::Area => AREA_LINE_TEXT_COLOR,
        ChatChannel::GameMessage { log_mode } => game_message_color(log_mode)
            .or_else(|| message_row_default(c))
            .unwrap_or(LOG_TEXT_COLOR),
    }
}

/// Wheel steps one Line-unit notch sends to the active menu.
const WHEEL_STEPS_PER_NOTCH: f32 = 2.0;

/// Trackpad pixels that count as one notch. The reference has no pixel stream;
/// this is a Kuluu choice that keeps half a notch at one row.
const WHEEL_PIXELS_PER_NOTCH: f32 = 32.0;

/// Whole wheel steps in a frame's events, and the fraction to carry on.
/// Positive steps scroll toward older lines. A Line unit is exactly 2 steps;
/// a Pixel unit is the same rate with the fraction carried across frames.
fn wheel_steps(carry: f32, events: impl IntoIterator<Item = (MouseScrollUnit, f32)>) -> (i32, f32) {
    let mut total = carry;
    for (unit, y) in events {
        total += match unit {
            MouseScrollUnit::Line => y * WHEEL_STEPS_PER_NOTCH,
            MouseScrollUnit::Pixel => y / WHEEL_PIXELS_PER_NOTCH * WHEEL_STEPS_PER_NOTCH,
        };
    }
    let whole = total.trunc();
    (whole as i32, total - whole)
}

/// Walks the full log's view one row per step, up toward older lines. Returns
/// the new offset and how many steps moved it. A step past either end is a
/// no-op, and a step at a limit drops the carry so it cannot bank travel.
fn full_log_wheel_walk(scroll: usize, steps: i32, lines: usize) -> (usize, usize) {
    let oldest = lines.saturating_sub(EXPANDED_ROWS);
    let mut at = scroll.min(oldest);
    let mut moved = 0;
    for _ in 0..steps.unsigned_abs() {
        let next = if steps > 0 {
            (at < oldest).then(|| at + 1)
        } else {
            at.checked_sub(1)
        };
        match next {
            Some(n) => {
                at = n;
                moved += 1;
            }
            None => break,
        }
    }
    (at, moved)
}

/// The wheel scrolls the open full-screen log, two rows a notch. The reference
/// sends each wheel step to the active menu, not the window under the pointer,
/// and its compact log windows ignore the step. So outside the full log this
/// system leaves the wheel alone for the camera zoom.
pub fn chat_wheel_scroll_system(
    mut wheel: MessageReader<MouseWheel>,
    mode: Res<InputMode>,
    active: Res<ActiveChatTab>,
    state: Res<SceneState>,
    (mut scroll, mut battle_scroll, mut debug_scroll): (
        ResMut<ChatScroll>,
        ResMut<BattleScroll>,
        ResMut<DebugScroll>,
    ),
    (mut accum, mut battle_accum, mut debug_accum): (
        ResMut<ChatScrollAccum>,
        ResMut<BattleScrollAccum>,
        ResMut<DebugScrollAccum>,
    ),
    mut pointer: ResMut<MousePointer>,
    (hud, log): (Res<HudSettings>, Option<Res<ChatLogSettings>>),
    #[cfg(not(target_arch = "wasm32"))] (table, mut sfx): (
        Option<Res<kuluu_render_core::audio_state::SystemSfxTable>>,
        MessageWriter<kuluu_render_core::audio_state::SfxEvent>,
    ),
) {
    let events: Vec<(MouseScrollUnit, f32)> = wheel.read().map(|ev| (ev.unit, ev.y)).collect();
    let Some(open) = mode
        .passive_cursor()
        .filter(|s| s.focus == PassiveCursorFocus::Chat && s.chat_expanded)
    else {
        return;
    };
    if events.is_empty() {
        return;
    }
    let kind = active.0;
    let log = log.as_deref().copied().unwrap_or_default();
    let lines = open_log_lines(&state, &log, kind, &hud, open).len();
    let (rows, frac) = match kind {
        ChatKind::Social => (&mut scroll.rows, &mut accum.frac),
        ChatKind::Battle => (&mut battle_scroll.rows, &mut battle_accum.frac),
        ChatKind::Debug => (&mut debug_scroll.rows, &mut debug_accum.frac),
    };
    let (steps, carry) = wheel_steps(*frac, events);
    let (next, moved) = full_log_wheel_walk(*rows, steps, lines);
    *rows = next;
    *frac = if moved < steps.unsigned_abs() as usize {
        0.0
    } else {
        carry
    };
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(se_id) = table.as_deref().and_then(|t| t.ui_menu_move) {
        for _ in 0..moved {
            sfx.write(kuluu_render_core::audio_state::SfxEvent::new(se_id));
        }
    }
    pointer.wheel = 0.0;
}

/// Optional compact-log wheel scrolling under the pointer. The reference
/// compact log ignores the wheel, so the baseline omits this plugin. Intent:
/// `port-addition`.
pub struct EnhancedChatHoverScrollPlugin;

impl Plugin for EnhancedChatHoverScrollPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            bevy::app::PreUpdate,
            chat_hover_wheel_scroll_system
                .after(chat_wheel_scroll_system)
                .before(kuluu_render_core::schedule_sets::PointerSet::WheelZoom),
        );
    }
}

fn chat_hover_wheel_scroll_system(
    mut wheel: MessageReader<MouseWheel>,
    mode: Res<InputMode>,
    panel_q: Query<(&ChatPanel, &Node, &RelativeCursorPosition)>,
    state: Res<SceneState>,
    mut scroll: ResMut<ChatScroll>,
    mut battle_scroll: ResMut<BattleScroll>,
    mut debug_scroll: ResMut<DebugScroll>,
    mut accum: ResMut<ChatScrollAccum>,
    mut battle_accum: ResMut<BattleScrollAccum>,
    mut debug_accum: ResMut<DebugScrollAccum>,
    mut pointer: ResMut<MousePointer>,
    (hud, log): (Res<HudSettings>, Option<Res<ChatLogSettings>>),
) {
    // The open full log owns the wheel; its own system consumed it.
    if matches!(mode.passive_cursor(), Some(s) if s.chat_expanded) {
        wheel.clear();
        return;
    }
    let mut delta: f32 = 0.0;
    for ev in wheel.read() {
        delta += ev.y;
    }
    if delta == 0.0 {
        return;
    }

    let mut hovered: Option<ChatKind> = None;
    for (panel, node, rel) in &panel_q {
        if node.display != Display::None && rel.cursor_over() {
            hovered = Some(panel.kind);
            break;
        }
    }
    let Some(kind) = hovered else {
        return;
    };

    let all = rendered_chat(&state);
    let buffer_len = all
        .iter()
        .filter(|l| {
            log.as_deref().copied().unwrap_or_default().panel_accepts(
                kind,
                l.channel,
                hud.chat_layout,
            ) && kuluu_render_core::snapshot::chat_line_visible(l.channel, hud.debug_chat)
        })
        .count();
    match kind {
        ChatKind::Social => {
            let (rows, frac) = apply_wheel_delta(scroll.rows, accum.frac, delta, buffer_len);
            scroll.rows = rows;
            accum.frac = frac;
        }
        ChatKind::Battle => {
            let (rows, frac) =
                apply_wheel_delta(battle_scroll.rows, battle_accum.frac, delta, buffer_len);
            battle_scroll.rows = rows;
            battle_accum.frac = frac;
        }
        ChatKind::Debug => {
            let (rows, frac) =
                apply_wheel_delta(debug_scroll.rows, debug_accum.frac, delta, buffer_len);
            debug_scroll.rows = rows;
            debug_accum.frac = frac;
        }
    }

    pointer.wheel = 0.0;
}

pub fn chat_tab_click_system(
    interactions: Query<&ChatTabButton>,
    mut active: ResMut<ActiveChatTab>,
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_pressed_rows(&mut presses, &interactions, &parents);
    for button in pressed_rows {
        if active.0 != button.kind {
            active.0 = button.kind;
        }
    }
}

pub fn apply_chat_layout(
    (hud, log): (Res<HudSettings>, Option<Res<ChatLogSettings>>),
    ui_scale: Res<UiScale>,
    mode: Res<InputMode>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    obstacles: Query<
        (
            &Node,
            &ComputedNode,
            &UiGlobalTransform,
            Option<&InheritedVisibility>,
            &HudPlace,
        ),
        (
            Without<super::catalogue_layout::CataloguePanel>,
            Without<super::BottomLeftStack>,
            Without<ChatPanelGroup>,
            Without<ChatTabBar>,
            Without<ChatPanel>,
        ),
    >,
    tools: Query<&ComputedNode, With<super::ChatTools>>,
    input: Query<
        &ComputedNode,
        Or<(
            With<super::chat_input::ChatInputBar>,
            With<super::chat_input::ChatInputTab>,
        )>,
    >,
    mut nodes: Query<
        (&mut Node, Option<&mut ChatArea>, Has<ChatTabBar>),
        (
            Or<(
                With<super::BottomLeftStack>,
                With<ChatPanelGroup>,
                With<ChatTabBar>,
            )>,
        ),
    >,
    mut panels: Query<
        (&ChatPanel, &mut Node),
        (
            Without<super::BottomLeftStack>,
            Without<ChatPanelGroup>,
            Without<ChatTabBar>,
        ),
    >,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let log = log.as_deref().copied().unwrap_or_default();
    let viewport = Vec2::new(window.width(), window.height()) / ui_scale.0;
    let obstacles: Vec<Rect> = obstacles
        .iter()
        .filter_map(|(node, computed, transform, visibility, place)| {
            // The chat stack gives way to the surfaces of the right column.
            if !matches!(place.region, HudRegion::RightColumn | HudRegion::RightMenus)
                || node.display == Display::None
                || visibility.is_some_and(|v| !v.get())
                || computed.size().min_element() <= 0.0
            {
                return None;
            }
            let scale = computed.inverse_scale_factor();
            Some(Rect::from_center_size(
                transform.translation * scale,
                computed.size() * scale,
            ))
        })
        .collect();
    let cluster_height = tools
        .iter()
        .map(|node| node.size().y * node.inverse_scale_factor())
        .fold(0.0_f32, f32::max);
    // A shown input row and its mode tab sit inside the stack under the log
    // (kuluu-next-q7y.4).
    let tools_height = cluster_height
        + input
            .iter()
            .map(|node| node.size().y * node.inverse_scale_factor())
            .sum::<f32>();
    let expanded = matches!(mode.passive_cursor(), Some(state) if state.chat_expanded);
    // The full-screen log replaces the tab bar with its own strip and covers
    // the tools, so neither takes room from its rows.
    let tabbed = hud.chat_layout == ChatLayout::Tabbed && !expanded;
    let tools_height = if expanded { 0.0 } else { tools_height };
    let cluster_height = if expanded { 0.0 } else { cluster_height };
    // Each window's preferred height follows its Maximum lines.
    let preferred: Vec<f32> = ChatKind::available_in_layout(hud.chat_layout, hud.debug_chat)
        .iter()
        .map(|&kind| {
            if expanded {
                PANEL_EXPANDED_HEIGHT_PX
            } else {
                let view = log.panel_view(kind, hud.chat_layout);
                panel_max_height_px(view.settings.max_lines)
            }
        })
        .collect();
    let tallest = preferred.iter().copied().fold(0.0_f32, f32::max);
    // The full-screen log is one panel in every layout.
    let mut horizontal = !expanded && horizontal_chat_layout(hud.chat_layout, viewport.x);
    let layout_region = |horizontal: bool| {
        let rows = if tabbed || horizontal || expanded {
            1
        } else {
            preferred.len()
        };
        let reserved = tools_height
            + if tabbed {
                CHAT_TAB_HEIGHT_PX + CHAT_WINDOW_GAP_PX
            } else {
                0.0
            }
            + CHAT_WINDOW_GAP_PX * rows as f32
            // The strip rests on the panel's rule, so it has no gap or border.
            + if expanded {
                super::log_view::FULL_LOG_STRIP_PX - CHAT_WINDOW_GAP_PX - PANEL_BORDER.pt()
            } else {
                0.0
            };
        let stacked = if rows == 1 {
            tallest
        } else {
            preferred.iter().sum()
        };
        let mut region = available_chat_region(viewport, stacked + reserved, reserved, &obstacles);
        if expanded {
            region = full_log_region(region, viewport.y);
        }
        // The compass and clock stand on the log and take no row from it: in a
        // short window the log keeps its rows and they rise off the screen, as
        // on the reference
        // (docs/menu-weather-reference-check-implement-d433-w86-20261225.json).
        let room = region.height() - (reserved - cluster_height);
        // Stacked windows of different heights each clamp to their own
        // maximum when all fit; otherwise they share the room equally.
        let panel_height = if rows > 1 && room + 0.5 >= stacked {
            tallest
        } else {
            room.min(stacked) / rows as f32
        };
        (region, panel_height.max(0.0))
    };
    let (mut region, mut panel_height) = layout_region(horizontal);
    if horizontal && !horizontal_chat_layout(hud.chat_layout, region.width()) {
        horizontal = false;
        (region, panel_height) = layout_region(horizontal);
    }
    // Runs every frame: write only differing values so layout stays clean.
    for (mut node, area, tab_bar) in &mut nodes {
        let mut want = node.clone();
        if let Some(mut area) = area {
            area.set_if_neq(ChatArea {
                horizontal,
                panel_height,
            });
            want.flex_direction = if horizontal {
                FlexDirection::Row
            } else {
                FlexDirection::Column
            };
        } else if tab_bar {
            want.display = if tabbed { Display::Flex } else { Display::None };
        } else {
            want.width = pt(region.width());
            want.max_width = Val::Auto;
        }
        node.set_if_neq(want);
    }
    let width_percent = |kind: ChatKind| {
        let level = log.panel_view(kind, hud.chat_layout).settings.width_level;
        panel_width_percent(level, viewport.x, region.width())
    };
    let first_width = width_percent(ChatKind::Battle);
    for (panel, mut node) in &mut panels {
        let routed = panel.kind != ChatKind::Debug;
        // Horizontal: Window 1 at the left at its own width, Window 2 from
        // Window 1's right edge, also where that runs past the screen.
        let second = horizontal && panel.kind == ChatKind::Social;
        let mut want = node.clone();
        let full_width = expanded && is_multi_window(hud.chat_layout);
        want.width = Val::Percent(if routed && !full_width {
            width_percent(panel.kind)
        } else {
            100.0
        });
        want.flex_shrink = if horizontal && routed { 0.0 } else { 1.0 };
        // The left edge stays fixed when Window Width narrows a window.
        want.align_self = if horizontal {
            AlignSelf::Auto
        } else {
            AlignSelf::FlexStart
        };
        (want.position_type, want.left, want.bottom) = if second {
            (
                PositionType::Absolute,
                Val::Percent(first_width),
                Val::Percent(0.0),
            )
        } else {
            (PositionType::Relative, Val::Auto, Val::Auto)
        };
        node.set_if_neq(want);
    }
}

/// A log window's width as a percentage of the chat stack, from its
/// Window Width level. The full level keeps the whole stack, which the HUD
/// grid already ends short of the right column.
pub fn panel_width_percent(width_level: u16, viewport_width: f32, stack_width: f32) -> f32 {
    if width_level >= WIDTH_LEVELS || stack_width <= 0.0 {
        return 100.0;
    }
    let width = crate::hud::chat_log_settings::width_fraction(width_level) * viewport_width;
    (width / stack_width * 100.0).min(100.0)
}

fn available_chat_region(
    viewport: Vec2,
    wanted_height: f32,
    reserved: f32,
    obstacles: &[Rect],
) -> Rect {
    let bottom = (viewport.y - super::BOTTOM_LEFT_INSET_PX).max(0.0);
    let top = (bottom - wanted_height)
        .max(CHAT_TOP_CLEARANCE_PX)
        .min(bottom);
    // The stack starts at the left margin and stops one gutter short of the
    // right column or the right margin (style.rs HUD grid, kuluu-next-q7y.3).
    let left = style::space::MARGIN.pt().min(viewport.x);
    let widths = std::iter::once((viewport.x - style::space::MARGIN.pt()).max(left)).chain(
        obstacles
            .iter()
            .map(|rect| (rect.min.x - style::space::GUTTER.pt()).clamp(left, viewport.x)),
    );
    widths
        .map(|width| {
            let mut candidate_top = top;
            for obstacle in obstacles {
                if obstacle.min.x < width
                    && obstacle.max.x > left
                    && obstacle.min.y < bottom
                    && obstacle.max.y > candidate_top
                {
                    candidate_top = candidate_top
                        .max(obstacle.max.y + CHAT_WINDOW_GAP_PX)
                        .min(bottom);
                }
            }
            Rect::from_corners(Vec2::new(left, candidate_top), Vec2::new(width, bottom))
        })
        .max_by(|a, b| {
            let usable = |rect: &Rect| rect.width() * (rect.height() - reserved).max(0.0);
            usable(a)
                .total_cmp(&usable(b))
                .then_with(|| a.width().total_cmp(&b.width()))
        })
        .unwrap_or_default()
}

/// The scroll offset that keeps the full-screen log's line cursor in view.
/// `cursor` and `scroll` count lines back from the newest; the view holds
/// [`EXPANDED_ROWS`] lines from `scroll`. It stays put while the cursor is inside.
pub fn follow_full_log_cursor(cursor: usize, scroll: usize) -> usize {
    if cursor < scroll {
        cursor
    } else if cursor >= scroll + EXPANDED_ROWS {
        cursor + 1 - EXPANDED_ROWS
    } else {
        scroll
    }
}

/// Whether the full-screen log's line cursor points at the row in `slot`.
/// `scroll` is the view's offset from the newest line. The Link character menu
/// takes the pointer while it is open.
fn line_cursor_on(mode: &InputMode, slot: usize, scroll: usize) -> bool {
    mode.passive_cursor().is_some_and(|s| {
        s.chat_expanded
            && s.link_menu.is_none()
            && s.full_log_cursor.checked_sub(scroll) == Some(EXPANDED_ROWS - 1 - slot)
    })
}

/// Asks for the shared row pointer at the full-screen log's current line. The
/// reference marks that line with the pointer alone and fills no row.
fn point_at_log_cursor_row(
    mut rows: Query<(&LogCursorRow, &mut MenuCellCursor), Changed<LogCursorRow>>,
) {
    for (current, mut cursor) in &mut rows {
        cursor.set_if_neq(if current.0 {
            MenuCellCursor::Answer
        } else {
            MenuCellCursor::Hidden
        });
    }
}

/// The line cursor of the full-screen log goes to the line that a moving pointer is on, with no
/// sound (docs/charts/input-window-pointer.md#windows-with-panes).
fn point_at_hovered_log_line(
    pointer: Option<Res<MousePointer>>,
    mut mode: ResMut<InputMode>,
    rows: Query<(
        &ChatRow,
        &LogCursorRow,
        &ChildOf,
        &ComputedNode,
        &bevy::ui::UiGlobalTransform,
        &InheritedVisibility,
        &Children,
    )>,
    bodies: Query<&Text, With<ChatRowBody>>,
    mut last_place: Local<Option<Vec2>>,
) {
    let place = pointer.and_then(|pointer| pointer.cursor_pos);
    if std::mem::replace(&mut *last_place, place) == place {
        return;
    }
    let Some(at) = place else {
        return;
    };
    let full = |state: &PassiveCursorState| state.chat_expanded && state.link_menu.is_none();
    if !mode.passive_cursor().is_some_and(full) {
        return;
    }
    let Some((current, panel)) = rows
        .iter()
        .find(|row| row.1 .0)
        .map(|(row, _, panel, ..)| (row.slot, panel.parent()))
    else {
        return;
    };
    let pointed = rows
        .iter()
        .find(|(_, _, parent, node, origin, visible, children)| {
            parent.parent() == panel
                && super::window_pane::pane_holds(at, node, origin, visible)
                && children
                    .iter()
                    .any(|child| bodies.get(child).is_ok_and(|text| !text.0.is_empty()))
        })
        .map(|(row, ..)| row.slot);
    let Some(slot) = pointed.filter(|slot| *slot != current) else {
        return;
    };
    // Slots count up toward the newest line, and the cursor counts back from it.
    let state = match &mut *mode {
        InputMode::PassiveCursor(state) => Some(state),
        InputMode::Menu(stack) => stack.log_focus.as_deref_mut(),
        _ => None,
    };
    if let Some(state) = state {
        state.full_log_cursor = (state.full_log_cursor + current).saturating_sub(slot);
    }
}

/// The chat region of the full-screen log. It covers the HUD: the panel top sits
/// at a fixed fraction of the frame and the tab strip rests on it.
fn full_log_region(region: Rect, viewport_height: f32) -> Rect {
    // The strip stands at the help bar's lower rule, as in the reference, and never higher.
    let below_bar = style::space::MARGIN.pt() + style::space::TOP_ROW.pt() - 4.0;
    let top = (viewport_height * FULL_LOG_TOP_FRACTION - super::log_view::FULL_LOG_STRIP_PX)
        .max(below_bar)
        .clamp(0.0, region.max.y);
    Rect::from_corners(Vec2::new(region.min.x, top), region.max)
}

fn horizontal_chat_layout(layout: ChatLayout, width: f32) -> bool {
    layout == ChatLayout::SideBySide && width >= CHAT_SPLIT_MIN_WIDTH_PX
}

pub fn chat_auto_switch_click_system(
    interactions: Query<&ChatAutoSwitchToggle>,
    mut auto: ResMut<ChatAutoSwitch>,
    mut presses: MessageReader<PointerPress>,
    parents: Query<&ChildOf>,
) {
    let pressed_rows = super::primary_pressed_rows(&mut presses, &interactions, &parents);
    for _ in pressed_rows {
        {
            auto.0 = !auto.0;
        }
    }
}

pub fn chat_auto_switch_and_unread_system(
    state: Res<SceneState>,
    auto: Res<ChatAutoSwitch>,
    mut active: ResMut<ActiveChatTab>,
    mut unread: ResMut<ChatUnread>,
    mut tracker: ResMut<ChatActivityTracker>,
    hud: Res<HudSettings>,
    mode: Res<InputMode>,
) {
    if !ChatKind::available_in_layout(hud.chat_layout, hud.debug_chat).contains(&active.0) {
        active.0 = ChatKind::Social;
    }
    let all = rendered_chat(&state);
    let count = |kind: ChatKind| {
        all.iter()
            .filter(|l| {
                kind.accepts(l.channel)
                    && kuluu_render_core::snapshot::chat_line_visible(l.channel, hud.debug_chat)
            })
            .count()
    };
    let kinds = [
        (ChatKind::Social, count(ChatKind::Social), tracker.social),
        (ChatKind::Battle, count(ChatKind::Battle), tracker.battle),
        (ChatKind::Debug, count(ChatKind::Debug), tracker.debug),
    ];
    let mut to_switch: Option<ChatKind> = None;
    for (kind, now_count, prev_count) in kinds {
        if now_count > prev_count
            && kind != active.0
            && ChatKind::available_in_layout(hud.chat_layout, hud.debug_chat).contains(&kind)
        {
            if !unread.get(kind) {
                unread.set(kind, true);
            }
            to_switch = Some(kind);
        }
    }
    tracker.social = kinds[0].1;
    tracker.battle = kinds[1].1;
    tracker.debug = kinds[2].1;
    if auto.0 && hud.chat_layout == ChatLayout::Tabbed && matches!(*mode, InputMode::World) {
        if let Some(kind) = to_switch {
            if active.0 != kind {
                active.0 = kind;
            }
        }
    }

    for &kind in ChatKind::available(hud.debug_chat) {
        if (hud.chat_layout != ChatLayout::Tabbed || kind == active.0) && unread.get(kind) {
            unread.set(kind, false);
        }
    }
}

pub fn update_chat_tab_visuals_system(
    active: Res<ActiveChatTab>,
    unread: Res<ChatUnread>,
    auto: Res<ChatAutoSwitch>,
    hud: Res<HudSettings>,
    mode: Option<Res<InputMode>>,
    mut panel_q: Query<(&ChatPanel, &mut Node), Without<ChatTabButton>>,
    mut tab_q: Query<
        (
            &ChatTabButton,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut Node,
            &Children,
        ),
        (
            Without<ChatPanel>,
            Without<ChatTabButtonLabel>,
            Without<ChatAutoSwitchToggle>,
        ),
    >,
    mut tab_label_q: Query<
        &mut TextColor,
        (With<ChatTabButtonLabel>, Without<ChatAutoSwitchLabel>),
    >,
    mut toggle_label_q: Query<
        (&mut Text, &mut TextColor),
        (With<ChatAutoSwitchLabel>, Without<ChatTabButtonLabel>),
    >,
    mut toggle_q: Query<
        (&mut BackgroundColor, &mut BorderColor, &Children),
        (
            With<ChatAutoSwitchToggle>,
            Without<ChatTabButton>,
            Without<ChatPanel>,
        ),
    >,
) {
    // The one panel of two log windows that the full-screen log draws.
    let full_window = mode
        .as_deref()
        .and_then(InputMode::passive_cursor)
        .filter(|s| s.focus == PassiveCursorFocus::Chat && s.chat_expanded)
        .filter(|_| is_multi_window(hud.chat_layout))
        .map(|s| super::log_view::full_log_kind(s.full_log_tab, hud.chat_layout, active.0));
    for (panel, mut node) in &mut panel_q {
        let want = if ChatKind::available_in_layout(hud.chat_layout, hud.debug_chat)
            .contains(&panel.kind)
            && (hud.chat_layout != ChatLayout::Tabbed || panel.kind == active.0)
            && full_window.is_none_or(|full| panel.kind == full)
        {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != want {
            node.display = want;
        }
    }

    for (button, mut fill, mut border, mut node, children) in &mut tab_q {
        let shown =
            ChatKind::available_in_layout(hud.chat_layout, hud.debug_chat).contains(&button.kind);
        super::item_screen::set_display(&mut node, shown);
        let is_active = button.kind == active.0;
        let is_unread = !is_active && unread.get(button.kind);
        let label_c = if is_active {
            theme::CURSOR
        } else if is_unread {
            theme::TEXT
        } else {
            theme::MUTED
        };
        let (cell_fill, cell_edge) = tab_cell_colors(is_active);
        fill.set_if_neq(cell_fill);
        border.set_if_neq(cell_edge);
        for child in children.iter() {
            if let Ok(mut tc) = tab_label_q.get_mut(child) {
                if tc.0 != label_c {
                    tc.0 = label_c;
                }
            }
        }
    }

    let (want_text, want_color) = if auto.0 {
        ("Auto: on", theme::CURSOR)
    } else {
        ("Auto: off", theme::MUTED)
    };
    let (want_fill, want_edge) = tab_cell_colors(auto.0);
    for (mut fill, mut border, children) in &mut toggle_q {
        fill.set_if_neq(want_fill);
        border.set_if_neq(want_edge);
        for child in children.iter() {
            if let Ok((mut text, mut color)) = toggle_label_q.get_mut(child) {
                if text.as_str() != want_text {
                    **text = want_text.to_string();
                }
                if color.0 != want_color {
                    color.0 = want_color;
                }
            }
        }
    }
}

#[cfg(test)]
mod plugin_tests {
    use super::*;
    use crate::hud::chat_input::ChatInputBar;

    #[derive(bevy::ecs::schedule::ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
    struct EnterGame;

    /// The stack's children from the bottom row up, as marker names.
    fn stack_rows(app: &mut App) -> Vec<&'static str> {
        let world = app.world_mut();
        let stack = world
            .query_filtered::<&Children, With<crate::hud::BottomLeftStack>>()
            .single(world)
            .map(|children| children.to_vec())
            .unwrap_or_default();
        stack
            .into_iter()
            .map(|child| {
                let entity = world.entity(child);
                if entity.contains::<ChatInputBar>() {
                    "input"
                } else if entity.contains::<ChatPanelGroup>() {
                    "windows"
                } else if entity.contains::<ChatTabBar>() {
                    "tabs"
                } else {
                    "other"
                }
            })
            .collect()
    }

    fn app(with_plugin: bool) -> App {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>();
        app.init_schedule(EnterGame);
        app.add_systems(EnterGame, crate::hud::spawn_bottom_left_stack);
        if with_plugin {
            app.add_plugins(ChatPanelPlugin::new(EnterGame));
        }
        app
    }

    /// The windows and tab bar stand above the input line, bottom row first.
    #[test]
    fn the_plugin_adds_the_windows_and_tabs_above_the_input_line() {
        let mut app = app(true);
        app.world_mut().run_schedule(EnterGame);
        assert_eq!(stack_rows(&mut app), ["input", "windows", "tabs"]);
    }

    /// Without the plugin the stack keeps only the input line.
    #[test]
    fn omitting_the_plugin_keeps_only_the_input_line() {
        let mut app = app(false);
        app.world_mut().run_schedule(EnterGame);
        assert_eq!(stack_rows(&mut app), ["input"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Six lines at twice the logical size: the marker leaves the sixth line for the end of
    /// the fourth, and a marker already on the page stays.
    #[test]
    fn a_long_layout_shows_the_marker_at_the_end_of_its_fourth_line() {
        use bevy::text::{GlyphAtlasInfo, PositionedGlyph, RunGeometry};
        let layout = |lines: u16| {
            let mut info = TextLayoutInfo {
                scale_factor: 2.0,
                ..default()
            };
            for line in 0..lines {
                let top = f32::from(line) * FALLBACK_ROW_PX * 2.0;
                info.run_geometry.push(RunGeometry {
                    bounds: Rect::new(0.0, top, 200.0 + f32::from(line), top + 32.0),
                    ..default()
                });
            }
            let last = lines - 1;
            info.glyphs.push(PositionedGlyph {
                position: Vec2::new(50.0, f32::from(last) * 32.0 + 20.0),
                atlas_info: GlyphAtlasInfo {
                    texture: default(),
                    rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                    offset: Vec2::ZERO,
                    is_alpha_mask: true,
                },
                section_index: 0,
                line_index: u32::from(last),
            });
            info
        };
        let marker = |lines| {
            let mut info = layout(lines);
            keep_marker_on_page(&mut info, 800.0);
            (info.glyphs[0].position, info.glyphs[0].line_index)
        };
        assert_eq!(marker(4), (Vec2::new(50.0, 116.0), 3));
        assert_eq!(marker(6), (Vec2::new(208.0, 116.0), 3));
    }

    #[test]
    fn log_windows_take_the_hud_chrome_and_tabs_the_shared_cells() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .init_resource::<ActiveChatTab>()
            .init_resource::<ChatUnread>()
            .init_resource::<ChatAutoSwitch>()
            .insert_resource(HudSettings {
                chat_layout: ChatLayout::Tabbed,
                ..Default::default()
            })
            .add_systems(Startup, |mut commands: Commands| {
                commands.spawn(Node::default()).with_children(|p| {
                    spawn_chat_tab_bar_as_child(p);
                    spawn_panel(p, ChatKind::Social, Display::Flex);
                });
            })
            .add_systems(Update, update_chat_tab_visuals_system);
        app.update();

        let world = app.world_mut();
        let fill = world
            .query_filtered::<&BackgroundColor, (With<ChatPanel>, With<crate::hud::chrome::PanelChrome>)>()
            .single(world)
            .unwrap();
        assert_eq!(fill.0, Color::NONE);
        let chrome = world
            .query_filtered::<&crate::hud::chrome::PanelChrome, With<ChatPanel>>()
            .single(world)
            .unwrap();
        assert!(chrome.draws_like(&crate::hud::chrome::PanelChrome::CHAT_LOG));

        for auto in [false, true] {
            app.insert_resource(ChatAutoSwitch(auto));
            app.update();
            let world = app.world_mut();
            let tabs: Vec<_> = world
                .query::<(&ChatTabButton, &BackgroundColor, &BorderColor)>()
                .iter(world)
                .map(|(tab, fill, edge)| (tab.kind, *fill, *edge))
                .collect();
            assert!(!tabs.is_empty());
            for (kind, fill, edge) in tabs {
                let selected = kind == ChatKind::default();
                assert_eq!((fill, edge), tab_cell_colors(selected));
            }
            let toggle = world
                .query_filtered::<(&BackgroundColor, &BorderColor), With<ChatAutoSwitchToggle>>()
                .single(world)
                .unwrap();
            assert_eq!((*toggle.0, *toggle.1), tab_cell_colors(auto));
        }
    }

    fn core(channel: ChatChannel) -> [u8; 3] {
        let l = ChatLine {
            channel,
            sender: String::new(),
            text: "x".into(),
            ..Default::default()
        };
        let c = unstamped_line_runs(&l, None)[0].1.to_srgba();
        [c.red, c.green, c.blue].map(|v| (v * 255.0).round() as u8)
    }

    #[test]
    fn font_colour_channels_draw_their_core_over_the_reference_log_backdrop() {
        // Brightest interior pixels measured in the reference (w93).
        let table = [
            (ChatChannel::Say, [255, 255, 255]),
            (ChatChannel::Tell, [255, 169, 255]),
            (ChatChannel::Party, [108, 255, 255]),
            // w93 read B 255; the fitted rule gives 192 + 53 = 245.
            (ChatChannel::Linkshell, [199, 255, 245]),
            (ChatChannel::Shout, [255, 199, 181]),
            (ChatChannel::Yell, [255, 167, 149]),
        ];
        for (channel, want) in table {
            let got = core(channel);
            for i in 0..3 {
                assert!(
                    got[i].abs_diff(want[i]) <= 5,
                    "{channel:?} {got:?} {want:?}"
                );
            }
        }
    }

    #[test]
    fn party_invitation_line_draws_cream_white() {
        assert_eq!(
            game_message_color(Some(135)),
            Some(Color::srgb_u8(240, 240, 224))
        );
    }

    #[test]
    fn event_narration_and_visitant_light_lines_draw_white() {
        assert_eq!(game_message_color(Some(190)), Some(Color::WHITE));
        assert_eq!(game_message_color(Some(146)), Some(Color::WHITE));
    }

    #[test]
    fn modes_of_zone_text_draw_in_the_colour_of_their_row() {
        let game = |mode| ChatChannel::GameMessage {
            log_mode: Some(mode),
        };
        let base = |channel, palette: Option<&ChatPalette>| {
            let line = ChatLine {
                channel,
                ..Default::default()
            };
            line_base(&line, palette)
        };
        let edited = Color::srgb_u8(1, 2, 3);
        for (mode, channel) in [
            (13, ChatChannel::Party),
            (14, ChatChannel::Linkshell),
            (15, ChatChannel::Emote),
            (205, ChatChannel::Linkshell),
            (214, ChatChannel::Linkshell2),
            (217, ChatChannel::Linkshell2),
        ] {
            assert_eq!(base(game(mode), None), base(channel, None), "mode {mode}");
            let palette = ChatPalette(vec![(channel, edited)]);
            assert_eq!(
                base(game(mode), Some(&palette)),
                base(channel, Some(&palette)),
                "mode {mode} follows an edit of its row"
            );
        }
        assert_eq!(game_message_color(Some(151)), Some(Color::WHITE));
        for mode in 124..=126 {
            assert_eq!(game_message_color(Some(mode)), Some(REFUSAL_MESSAGE_COLOR));
        }
    }

    #[test]
    fn command_error_lines_draw_white() {
        assert_eq!(game_message_color(Some(157)), Some(Color::WHITE));
    }

    #[test]
    fn party_member_combat_lines_draw_by_observed_mode() {
        for mode in [20, 25, 32, 40] {
            assert_eq!(game_message_color(Some(mode)), Some(OTHERS_DAMAGE_COLOR));
        }
        assert_eq!(game_message_color(Some(37)), Some(MEMBER_DEFEAT_COLOR));
        for mode in [26, 33, 41, 102, 107] {
            assert_eq!(game_message_color(Some(mode)), Some(Color::WHITE));
        }
        // No measured colour: the Font Colors row decides.
        for mode in [100, 105, 110, 112] {
            assert_eq!(game_message_color(Some(mode)), None);
        }
    }

    #[test]
    fn fighter_combat_lines_draw_by_observed_mode() {
        for mode in [21, 29] {
            assert_eq!(game_message_color(Some(mode)), Some(Color::WHITE));
        }
        assert_eq!(
            game_message_color(Some(28)),
            Some(MONSTER_HIT_ON_PLAYER_COLOR)
        );
        assert_eq!(game_message_color(Some(36)), Some(OWN_DEFEAT_COLOR));
        assert_eq!(
            game_message_color(Some(kuluu_snapshot::OWN_DEATH_LOG_MODE)),
            Some(DEFEATED_BY_COLOR)
        );
        for mode in [121, 129, 140] {
            assert_eq!(game_message_color(Some(mode)), Some(ECHO_TEXT_COLOR));
        }
        assert_eq!(game_message_color(Some(131)), Some(REWARD_MESSAGE_COLOR));
    }

    #[test]
    fn system_result_modes_map_to_their_palette_entries() {
        for (mode, want) in [
            (121, ECHO_TEXT_COLOR),
            (122, Color::srgb_u8(255, 255, 114)),
            (123, REFUSAL_MESSAGE_COLOR),
        ] {
            assert_eq!(game_message_color(Some(mode)), Some(want), "mode {mode}");
            assert_eq!(
                channel_color(ChatChannel::GameMessage {
                    log_mode: Some(mode)
                }),
                want,
                "mode {mode}"
            );
        }
        assert_eq!(game_message_color(Some(250)), None);
        assert_eq!(
            channel_color(ChatChannel::GameMessage {
                log_mode: Some(250)
            }),
            LOG_TEXT_COLOR
        );
    }

    #[test]
    fn an_enhanced_palette_overrides_or_inherits_the_baseline_colours() {
        let refusal = ChatLine {
            channel: ChatChannel::GameMessage {
                log_mode: Some(123),
            },
            text: "Unable to use the toolbag (uchitake). Surveythrr's inventory is full.".into(),
            spans: vec![
                ChatSpan {
                    text: "Unable to use the ".into(),
                    kind: ChatSpanKind::Text,
                },
                ChatSpan {
                    text: "toolbag (uchitake)".into(),
                    kind: ChatSpanKind::Item,
                },
                ChatSpan {
                    text: ". Surveythrr's inventory is full.".into(),
                    kind: ChatSpanKind::Text,
                },
            ],
            ..Default::default()
        };
        let baseline = line_runs(&refusal, None);
        assert_eq!(baseline[0].1, REFUSAL_MESSAGE_COLOR);
        assert_eq!(baseline[1].1, ITEM_NAME_COLOR);
        assert_eq!(baseline[2].1, REFUSAL_MESSAGE_COLOR);
        assert_eq!(line_runs(&refusal, Some(&ChatPalette::default())), baseline);
        let custom = Color::srgb_u8(1, 2, 3);
        let palette = ChatPalette(vec![(
            ChatChannel::GameMessage {
                log_mode: Some(123),
            },
            custom,
        )]);
        let overridden = line_runs(&refusal, Some(&palette));
        assert_eq!(overridden[0].1, custom);
        assert_eq!(overridden[1].1, ITEM_NAME_COLOR);
        assert_eq!(overridden[2].1, custom);
        let other_channel = ChatPalette(vec![(ChatChannel::Say, custom)]);
        assert_eq!(line_runs(&refusal, Some(&other_channel)), baseline);
    }

    #[test]
    fn status_gain_and_end_lines_draw_white() {
        for mode in [101, 111, 191] {
            assert_eq!(
                game_message_color(Some(mode)),
                Some(Color::WHITE),
                "mode {mode}"
            );
        }
    }

    #[test]
    fn lines_after_the_first_line_of_a_message_are_indented() {
        let line = ChatLine {
            channel: ChatChannel::Say,
            sender: "Gumbah".into(),
            text: "Is there anything you want to do?\nMaybe I can help.".into(),
            ..Default::default()
        };
        let text: String = segment_line(&line).into_iter().map(|(t, _)| t).collect();
        assert_eq!(
            text,
            "Gumbah : Is there anything you want to do?\nMaybe I can help."
        );
        assert_eq!(continuation_indent_px(&line), CONTINUATION_INDENT_PX);
        let unattributed = |channel, sender: &str| ChatLine {
            channel,
            sender: sender.into(),
            ..Default::default()
        };
        assert_eq!(
            continuation_indent_px(&unattributed(ChatChannel::Echo, "")),
            0.0
        );
        assert_eq!(
            continuation_indent_px(&unattributed(ChatChannel::Say, "")),
            0.0
        );
        assert_eq!(
            continuation_indent_px(&unattributed(ChatChannel::ServerMessage, "")),
            0.0
        );
        assert_eq!(
            continuation_indent_px(&unattributed(ChatChannel::System, "")),
            0.0
        );
        let game = |log_mode| unattributed(ChatChannel::GameMessage { log_mode }, "");
        assert_eq!(
            continuation_indent_px(&game(Some(ZONE_MESSAGE_LOG_MODE))),
            CONTINUATION_INDENT_PX
        );
        assert_eq!(
            continuation_indent_px(&game(Some(EVENT_DIALOGUE_LOG_MODE))),
            CONTINUATION_INDENT_PX
        );
        assert_eq!(
            row_reserve_px(&game(Some(EVENT_DIALOGUE_LOG_MODE))),
            CONTINUATION_INDENT_PX + style::text_size::BODY.pt()
        );
        assert_eq!(continuation_indent_px(&game(Some(151))), 0.0);
        assert_eq!(continuation_indent_px(&game(None)), 0.0);
    }

    /// Offset in device pixels of the second row of a two-line game message
    /// from the first row, and the layout scale factor.
    fn second_row_offset(log_mode: u8) -> (f32, f32) {
        let mut app = chat_layout_app();
        app.world_mut().spawn(ChatArea {
            panel_height: 600.0,
            horizontal: false,
        });
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = vec![ChatLine {
            channel: ChatChannel::GameMessage {
                log_mode: Some(log_mode),
            },
            text: "You cannot obtain the .\nCome back after sorting your inventory.".into(),
            ..default()
        }]
        .into();
        for _ in 0..60 {
            app.update();
        }
        let world = app.world_mut();
        let mut bodies = world.query_filtered::<&bevy::text::TextLayoutInfo, With<ChatRowBody>>();
        let info = bodies
            .iter(world)
            .find(|info| !info.glyphs.is_empty())
            .expect("row text");
        let mut bounds: Vec<bevy::math::Rect> =
            info.run_geometry.iter().map(|run| run.bounds).collect();
        bounds.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
        let first = bounds.first().expect("first line bounds");
        let second = bounds
            .iter()
            .find(|rect| rect.min.y > first.min.y + 0.5)
            .expect("second line bounds");
        (second.min.x - first.min.x, info.scale_factor)
    }

    #[test]
    fn a_mode_142_message_indents_the_row_after_an_embedded_newline() {
        let (indent, scale) = second_row_offset(ZONE_MESSAGE_LOG_MODE);
        let expected = CONTINUATION_INDENT_PX * scale;
        assert!(
            (indent - expected).abs() < 0.5,
            "second row starts {indent} px after the first, expected {expected}"
        );
    }

    #[test]
    fn a_mode_146_message_starts_the_row_after_an_embedded_newline_at_the_margin() {
        let (indent, _) = second_row_offset(146);
        assert!(
            indent.abs() < 0.5,
            "second row starts {indent} px after the first, expected 0"
        );
    }

    #[test]
    fn the_full_log_cursor_pulls_the_view_only_when_it_leaves_it() {
        assert_eq!(follow_full_log_cursor(0, 0), 0);
        assert_eq!(follow_full_log_cursor(39, 0), 0);
        assert_eq!(follow_full_log_cursor(40, 0), 1);
        // Left jumps to the oldest of 55 lines: the view ends on it.
        assert_eq!(follow_full_log_cursor(54, 0), 15);
        assert_eq!(follow_full_log_cursor(54, 15) + EXPANDED_ROWS - 1, 54);
        assert_eq!(follow_full_log_cursor(0, 15), 0);
        assert_eq!(follow_full_log_cursor(20, 15), 15);
    }

    #[test]
    fn the_full_log_region_leaves_room_for_forty_rows_at_720p() {
        let region = full_log_region(
            Rect::from_corners(Vec2::new(16.0, 300.0), Vec2::new(900.0, 703.0)),
            720.0,
        );
        assert!(
            region.min.y >= style::space::MARGIN.pt() + style::space::TOP_ROW.pt() - 4.0 - 0.01
        );
        let room = region.height() - super::super::log_view::FULL_LOG_STRIP_PX;
        assert!(room >= PANEL_EXPANDED_HEIGHT_PX, "room {room}");
    }

    #[test]
    fn the_full_screen_log_is_one_full_width_panel_with_two_windows() {
        let mut app = App::new();
        app.insert_resource(HudSettings {
            chat_layout: ChatLayout::SideBySide,
            ..Default::default()
        })
        .insert_resource(UiScale(1.0))
        .init_resource::<ActiveChatTab>()
        .init_resource::<ChatUnread>()
        .init_resource::<ChatAutoSwitch>()
        .add_systems(Update, (apply_chat_layout, update_chat_tab_visuals_system));
        app.world_mut().spawn((
            Window {
                resolution: bevy::window::WindowResolution::new(1280, 720)
                    .with_scale_factor_override(1.0),
                ..default()
            },
            bevy::window::PrimaryWindow,
        ));
        app.world_mut()
            .commands()
            .spawn(Node::default())
            .with_children(spawn_chat_panels_as_children);
        for (tab, shown) in [(0, ChatKind::Battle), (1, ChatKind::Social)] {
            app.insert_resource(InputMode::PassiveCursor(
                kuluu_render_ui::input_mode::PassiveCursorState {
                    chat_expanded: true,
                    full_log_tab: tab,
                    ..kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat()
                },
            ));
            app.update();
            let world = app.world_mut();
            assert!(!world.query::<&ChatArea>().single(world).unwrap().horizontal);
            for (panel, node) in world.query::<(&ChatPanel, &Node)>().iter(world) {
                if panel.kind == shown {
                    assert_eq!(node.display, Display::Flex, "tab {tab}");
                    assert_eq!(node.width, Val::Percent(100.0), "tab {tab}");
                    assert_eq!(node.position_type, PositionType::Relative, "tab {tab}");
                } else {
                    assert_eq!(node.display, Display::None, "tab {tab}");
                }
            }
        }
    }

    #[test]
    fn a_short_window_keeps_the_logs_rows_over_the_compass_and_clock() {
        const CLUSTER_PX: f32 = 70.0;
        for (width, height) in [(640, 240), (800, 600), (1280, 720)] {
            let mut app = App::new();
            app.insert_resource(HudSettings::default())
                .insert_resource(UiScale(1.0))
                .insert_resource(InputMode::World)
                .add_systems(Update, apply_chat_layout);
            app.world_mut().spawn((
                Window {
                    resolution: bevy::window::WindowResolution::new(width, height)
                        .with_scale_factor_override(1.0),
                    ..default()
                },
                bevy::window::PrimaryWindow,
            ));
            app.world_mut().spawn((
                super::super::ChatTools,
                ComputedNode {
                    size: Vec2::new(120.0, CLUSTER_PX),
                    inverse_scale_factor: 1.0,
                    ..default()
                },
            ));
            app.world_mut()
                .commands()
                .spawn(Node::default())
                .with_children(spawn_chat_panels_as_children);
            app.update();
            let world = app.world_mut();
            let area = world.query::<&ChatArea>().single(world).unwrap();
            assert_eq!(area.panel_height, PANEL_MAX_HEIGHT_PX, "{width}x{height}");
        }
    }

    #[test]
    fn the_full_log_panel_top_is_the_strip_bottom() {
        let height = 1440.0;
        let region = full_log_region(
            Rect::from_corners(Vec2::new(16.0, 600.0), Vec2::new(900.0, 1400.0)),
            height,
        );
        let panel_top = region.min.y + super::super::log_view::FULL_LOG_STRIP_PX;
        assert!((panel_top - height * FULL_LOG_TOP_FRACTION).abs() < 0.01);
    }

    #[test]
    fn the_line_cursor_row_follows_the_view_offset() {
        let mode = InputMode::PassiveCursor(kuluu_render_ui::input_mode::PassiveCursorState {
            chat_expanded: true,
            full_log_cursor: 54,
            ..kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat()
        });
        // Scrolled to 15, the oldest line (54) sits in the top slot.
        assert!(line_cursor_on(&mode, 0, 15));
        assert!(!line_cursor_on(&mode, 0, 0));
    }

    #[test]
    fn the_full_logs_current_line_takes_the_pointer_and_no_fill() {
        let mut app = chat_layout_app_with(|app| {
            app.add_systems(Update, point_at_log_cursor_row.after(update_chat_panel));
        });
        let pointed =
            |app: &mut App, state: Option<kuluu_render_ui::input_mode::PassiveCursorState>| {
                app.insert_resource(state.map_or(InputMode::World, InputMode::PassiveCursor));
                app.update();
                let world = app.world_mut();
                let rows: Vec<(usize, MenuCellCursor, Color)> = world
                    .query::<(&ChatRow, &MenuCellCursor, &BackgroundColor)>()
                    .iter(world)
                    .map(|(row, cursor, fill)| (row.slot, *cursor, fill.0))
                    .collect();
                assert!(rows.iter().all(|(_, _, fill)| *fill == Color::NONE));
                rows.into_iter()
                    .filter(|(_, cursor, _)| *cursor != MenuCellCursor::Hidden)
                    .map(|(slot, _, _)| slot)
                    .collect::<Vec<_>>()
            };
        let compact = kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat();
        let full = |line| kuluu_render_ui::input_mode::PassiveCursorState {
            chat_expanded: true,
            full_log_cursor: line,
            ..compact
        };
        assert!(pointed(&mut app, Some(compact)).is_empty());
        assert_eq!(pointed(&mut app, Some(full(0))), [EXPANDED_ROWS - 1]);
        assert_eq!(pointed(&mut app, Some(full(2))), [EXPANDED_ROWS - 3]);
        let mut link = full(2);
        link.link_menu = Some(0);
        assert!(pointed(&mut app, Some(link)).is_empty());
        assert!(pointed(&mut app, None).is_empty());
    }

    /// The top and height of each drawn full-screen log thumb, in percent of its track.
    fn full_log_thumbs(app: &mut App) -> Vec<(f32, f32)> {
        app.update();
        let world = app.world_mut();
        let strips: Vec<Entity> = world
            .query_filtered::<Entity, With<FullLogBar>>()
            .iter(world)
            .collect();
        strips
            .into_iter()
            .map(|strip| {
                let track = world.get::<Children>(strip).unwrap()[0];
                let thumb = world.get::<Children>(track).unwrap()[0];
                let node = world.get::<Node>(thumb).unwrap();
                let (Val::Percent(top), Val::Percent(height)) = (node.top, node.height) else {
                    panic!("thumb {:?} {:?}", node.top, node.height);
                };
                (top, height)
            })
            .collect()
    }

    #[test]
    fn the_full_logs_scroll_bar_follows_the_view() {
        let mut app = chat_layout_app_with(|app| {
            app.add_systems(Update, draw_full_log_bar.after(update_chat_panel));
        });
        let fill = |app: &mut App, lines: usize| {
            app.world_mut().resource_mut::<SceneState>().snapshot.chat = (0..lines)
                .map(|_| ChatLine {
                    channel: ChatChannel::Say,
                    text: "line".into(),
                    ..default()
                })
                .collect();
        };
        let compact = kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat();
        let full = kuluu_render_ui::input_mode::PassiveCursorState {
            chat_expanded: true,
            ..compact
        };
        let near = |thumbs: Vec<(f32, f32)>, top: f32, height: f32| matches!(thumbs[..], [(t, h)] if (t - top).abs() < 0.01 && (h - height).abs() < 0.01);

        fill(&mut app, 100);
        app.insert_resource(InputMode::PassiveCursor(compact));
        assert!(full_log_thumbs(&mut app).is_empty());

        app.insert_resource(InputMode::PassiveCursor(full));
        assert!(near(full_log_thumbs(&mut app), 60.0, 40.0), "newest page");

        app.world_mut().resource_mut::<ChatScroll>().rows = 10;
        assert!(near(full_log_thumbs(&mut app), 50.0, 40.0), "scrolled back");

        app.insert_resource(InputMode::PassiveCursor(compact));
        assert!(full_log_thumbs(&mut app).is_empty());

        app.world_mut().resource_mut::<ChatScroll>().rows = 0;
        app.insert_resource(InputMode::PassiveCursor(full));
        fill(&mut app, EXPANDED_ROWS);
        assert!(full_log_thumbs(&mut app).is_empty(), "the lines fit");
    }

    #[test]
    fn a_stamped_line_draws_its_stamp_first_in_the_stamp_colour() {
        let line = ChatLine {
            channel: ChatChannel::Party,
            sender: "Shadecheck".into(),
            text: "hi".into(),
            stamp: "[04:57]".into(),
            ..Default::default()
        };
        let runs = segment_line(&line);
        assert_eq!(runs[0], ("[04:57] ".to_string(), STAMP_COLOR));
        let text: String = runs.into_iter().map(|(t, _)| t).collect();
        assert_eq!(text, "[04:57] (Shadecheck) hi");
    }

    use kuluu_snapshot::ChatSpan;

    fn configure_chat_layout_fixture(app: &mut App) {
        configure_chat_layout_fixture_panels(app, &[ChatKind::Social]);
    }

    fn configure_chat_layout_fixture_panels(app: &mut App, kinds: &'static [ChatKind]) {
        use std::time::Duration;
        crate::hud::icon_cell::add_icon_cells(app);
        app.init_resource::<SceneState>()
            .init_resource::<HudSettings>()
            .init_resource::<ActiveChatTab>()
            .init_resource::<ChatScroll>()
            .init_resource::<BattleScroll>()
            .init_resource::<DebugScroll>()
            .init_resource::<crate::hud::party_frame::PartyFrameSettings>()
            .init_resource::<kuluu_render_ui::ui_font::UiFont>()
            .insert_resource(InputMode::PassiveCursor(
                kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat(),
            ))
            .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
                Duration::from_secs_f32(1.0 / 60.0),
            ))
            .add_systems(
                Startup,
                (
                    kuluu_render_ui::ui_font::load_ui_font,
                    move |mut commands: Commands| {
                        commands
                            .spawn(Node {
                                width: pt(320.0),
                                height: pt(800.0),
                                flex_direction: FlexDirection::Column,
                                justify_content: JustifyContent::FlexEnd,
                                ..default()
                            })
                            .with_children(|parent| {
                                for &kind in kinds {
                                    spawn_panel(parent, kind, Display::Flex);
                                }
                            });
                    },
                ),
            )
            .add_systems(Update, update_chat_panel)
            .add_systems(
                PostUpdate,
                kuluu_render_ui::ui_font::apply_ui_font.before(bevy::ui::UiSystems::Prepare),
            )
            .add_systems(
                PostUpdate,
                kuluu_render_ui::entity_typography::indent_continuation_lines
                    .after(bevy::ui::widget::text_system),
            );
        let line = |text: &str| ChatLine {
            channel: ChatChannel::System,
            sender: String::new(),
            text: text.into(),
            server_ts: 0,
            local_seq: 0,
            spans: vec![],
            stamp: String::new(),
            relation: None,
            result: None,
            battle: None,
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = std::iter::once(line(
            "A fixed older message wraps across several text lines in this narrow chat panel and must remain measured while clipped."))
            .chain((0..9).map(|_| line("short"))).collect();
    }

    fn chat_layout_app() -> App {
        chat_layout_app_with(|_| {})
    }

    /// The layout fixture with `setup` run before the app finishes building.
    fn chat_layout_app_with(setup: impl FnOnce(&mut App)) -> App {
        chat_layout_app_with_panels(&[ChatKind::Social], setup)
    }

    fn chat_layout_app_with_panels(
        kinds: &'static [ChatKind],
        setup: impl FnOnce(&mut App),
    ) -> App {
        use bevy::camera::{ComputedCameraValues, RenderTargetInfo, Viewport};
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::input::InputPlugin,
            bevy::picking::PickingPlugin,
            bevy::picking::InteractionPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::image::ImagePlugin::default(),
            bevy::image::TextureAtlasPlugin,
            bevy::text::TextPlugin,
            bevy::ui::UiPlugin,
        ));
        configure_chat_layout_fixture_panels(&mut app, kinds);
        let physical = UVec2::new(1280, 720);
        app.world_mut().spawn((
            Camera2d,
            Camera {
                computed: ComputedCameraValues {
                    target_info: Some(RenderTargetInfo {
                        physical_size: physical,
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                viewport: Some(Viewport {
                    physical_size: physical,
                    ..default()
                }),
                ..default()
            },
            bevy::ui::IsDefaultUiCamera,
        ));
        setup(&mut app);
        app.finish();
        app.cleanup();
        assert!(app.get_sub_app(bevy::render::RenderApp).is_none());
        app
    }

    /// The wheel scrolls the log only while the panel reports the cursor
    /// over it, so a laid-out panel must report a window cursor inside it.
    #[test]
    fn a_laid_out_panel_reports_the_window_cursor_over_it() {
        use bevy::window::{PrimaryWindow, WindowResolution};
        // Focus treats a node without propagated visibility as hidden.
        let mut app = chat_layout_app_with(|app| {
            app.init_asset::<bevy::mesh::Mesh>()
                .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
                .add_plugins(bevy::camera::visibility::VisibilityPlugin);
        });
        let mut window = Window {
            resolution: WindowResolution::new(1280, 720).with_scale_factor_override(1.0),
            ..default()
        };
        window.set_cursor_position(Some(Vec2::new(100.0, 700.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        for _ in 0..4 {
            app.update();
        }
        let world = app.world_mut();
        let mut panels = world.query::<(
            &ChatPanel,
            &RelativeCursorPosition,
            &bevy::ui::ComputedNode,
            &bevy::ui::UiGlobalTransform,
        )>();
        let (_, position, node, transform) = panels
            .iter(world)
            .find(|(panel, ..)| panel.kind == ChatKind::Social)
            .expect("social panel");
        assert!(
            position.cursor_over(),
            "panel size {:?} centre {:?} normalized {:?}",
            node.size(),
            transform.translation,
            position.normalized
        );
    }

    #[test]
    #[ignore = "requires an explicit account-free Metal capture directory"]
    fn focused_chat_layout_gpu_capture() {
        use bevy::camera::RenderTarget;
        use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
        use bevy::render::render_resource::{TextureFormat, TextureUsages};
        use bevy::render::renderer::RenderDevice;
        use bevy::render::settings::{RenderCreation, WgpuSettings};
        use bevy::render::view::screenshot::{save_to_disk, Screenshot};
        let output = std::path::PathBuf::from(
            std::env::var_os("KULUU_CHAT_CAPTURE_DIR").expect("explicit capture directory"),
        );
        std::fs::create_dir_all(&output).unwrap();
        let mut app = App::new();
        app.add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: bevy::window::ExitCondition::DontExit,
                    ..default()
                })
                .set(bevy::render::RenderPlugin {
                    render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                        backends: Some(wgpu::Backends::METAL),
                        ..default()
                    })),
                    synchronous_pipeline_compilation: true,
                    ..default()
                })
                .disable::<bevy::winit::WinitPlugin>()
                .disable::<bevy::audio::AudioPlugin>()
                .disable::<PipelinedRenderingPlugin>(),
        );
        configure_chat_layout_fixture(&mut app);
        if std::env::var_os("KULUU_CHAT_CAPTURE_OVERSIZED").is_some() {
            app.world_mut().resource_mut::<SceneState>().snapshot.chat = vec![ChatLine {
                channel: ChatChannel::System,
                text: "x".repeat(127),
                ..default()
            }]
            .into();
            app.add_systems(
                Update,
                (|panels: Query<&ChildOf, With<ChatPanel>>, mut nodes: Query<&mut Node>| {
                    let root = panels.single().unwrap().parent();
                    nodes.get_mut(root).unwrap().width = pt(90.0);
                })
                .before(update_chat_panel),
            );
        }
        if std::env::var_os("KULUU_CHAT_CAPTURE_EXPANDED").is_some() {
            *app.world_mut().resource_mut::<InputMode>() =
                InputMode::PassiveCursor(kuluu_render_ui::input_mode::PassiveCursorState {
                    chat_expanded: true,
                    ..kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat()
                });
            app.world_mut().spawn(ChatArea {
                panel_height: 600.0,
                horizontal: false,
            });
        }
        app.insert_resource(UiScale(1.0));
        app.finish();
        app.cleanup();
        let target = {
            let mut image =
                Image::new_target_texture(1280, 720, TextureFormat::Rgba8UnormSrgb, None);
            image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
            app.world_mut().resource_mut::<Assets<Image>>().add(image)
        };
        app.world_mut().spawn((
            Camera2d,
            IsDefaultUiCamera,
            Camera {
                clear_color: Color::srgb(0.08, 0.09, 0.10).into(),
                ..default()
            },
            RenderTarget::Image(target.clone().into()),
            Msaa::Off,
        ));
        let captures = [40, 48, 56, 64, 72, 80];
        let mut metrics = String::from("frame,height,bottom,filled_rows\n");
        for frame in 0..100 {
            if captures.contains(&frame) {
                app.world_mut()
                    .spawn(Screenshot::image(target.clone()))
                    .observe(save_to_disk(output.join(format!("frame-{frame:03}.png"))));
            }
            app.update();
            app.world()
                .resource::<RenderDevice>()
                .wgpu_device()
                .poll(wgpu::PollType::Wait {
                    submission_index: None,
                    timeout: Some(std::time::Duration::from_secs(10)),
                })
                .unwrap();
            let world = app.world_mut();
            let mut panels = world.query_filtered::<(&ComputedNode, &ChatPanelDecay, &UiGlobalTransform), With<ChatPanel>>();
            let (node, decay, transform) = panels.single(world).unwrap();
            metrics.push_str(&format!(
                "{frame},{},{},{}\n",
                node.size().y,
                transform.translation.y + node.size().y / 2.0,
                decay.filled_rows
            ));
        }
        std::fs::write(output.join("metrics.csv"), metrics).unwrap();
        for frame in captures {
            assert!(output.join(format!("frame-{frame:03}.png")).exists());
        }
    }

    #[test]
    fn the_full_screen_log_lists_only_the_selected_tab_channel() {
        let mut app = chat_layout_app();
        app.world_mut().spawn(ChatArea {
            panel_height: 800.0,
            horizontal: false,
        });
        {
            let chat = &mut app.world_mut().resource_mut::<SceneState>().snapshot.chat;
            for (channel, text) in [
                (ChatChannel::Say, "said-line"),
                (ChatChannel::Tell, "told-line"),
            ] {
                chat.push(ChatLine {
                    channel,
                    text: text.into(),
                    ..default()
                });
            }
        }
        let open = |tab| {
            InputMode::PassiveCursor(kuluu_render_ui::input_mode::PassiveCursorState {
                chat_expanded: true,
                full_log_tab: tab,
                ..kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat()
            })
        };
        let shown = |app: &mut App| {
            settle_chat(app);
            let world = app.world_mut();
            let mut spans = world.query_filtered::<&TextSpan, With<ChatRowSpan>>();
            let all: String = spans.iter(world).map(|s| s.0.as_str()).collect();
            (all.contains("said-line"), all.contains("told-line"))
        };
        // A row whose spans are now empty must not keep the old line's layout.
        let stale_glyphs = |app: &mut App| {
            settle_chat(app);
            let world = app.world_mut();
            let mut bodies = world.query::<(
                &ChatRowBody,
                Option<&Children>,
                Option<&bevy::text::TextLayoutInfo>,
            )>();
            bodies
                .iter(world)
                .filter(|(_, children, layout)| {
                    let empty = children.is_none_or(|children| {
                        children.iter().all(|child| {
                            world
                                .get::<TextSpan>(child)
                                .is_none_or(|span| span.0.is_empty())
                        })
                    });
                    empty && layout.is_some_and(|layout| !layout.glyphs.is_empty())
                })
                .count()
        };
        *app.world_mut().resource_mut::<InputMode>() = open(0);
        assert_eq!(shown(&mut app), (true, true));
        assert_eq!(stale_glyphs(&mut app), 0);
        *app.world_mut().resource_mut::<InputMode>() = open(1);
        assert_eq!(shown(&mut app), (true, false));
        assert_eq!(stale_glyphs(&mut app), 0);
        *app.world_mut().resource_mut::<InputMode>() = open(2);
        assert_eq!(shown(&mut app), (false, true));
        assert_eq!(stale_glyphs(&mut app), 0);
    }

    #[test]
    fn hidden_wrapped_chat_text_keeps_measuring_content_and_width_changes() {
        let mut app = chat_layout_app();
        let text = "A fixed hidden message must keep measuring and wrapping as its available width changes.";
        let witness = app
            .world_mut()
            .spawn((
                Text::new(text),
                style::text_font(style::text_size::BODY),
                LineHeight::Px(16.0),
                Node {
                    width: pt(180.0),
                    ..default()
                },
                Visibility::Hidden,
            ))
            .id();
        for _ in 0..10 {
            app.update();
        }
        let wide = app.world().get::<ComputedNode>(witness).unwrap().size().y;
        assert!(wide > 16.0, "hidden text must have real multiline layout");
        app.world_mut().get_mut::<Node>(witness).unwrap().width = pt(90.0);
        for _ in 0..10 {
            app.update();
        }
        let narrow = app.world().get::<ComputedNode>(witness).unwrap().size().y;
        assert!(
            narrow > wide,
            "hidden text must reflow after narrowing: {wide} -> {narrow}"
        );
        app.world_mut().get_mut::<Text>(witness).unwrap().0 = "short".into();
        for _ in 0..10 {
            app.update();
        }
        let short = app.world().get::<ComputedNode>(witness).unwrap().size().y;
        assert!(short < narrow, "hidden text must remeasure changed content");
        assert_eq!(
            *app.world().get::<Visibility>(witness).unwrap(),
            Visibility::Hidden
        );
    }

    #[test]
    fn a_blank_row_measures_one_text_line() {
        let mut app = chat_layout_app();
        let mut spawn = |text: &str| {
            app.world_mut()
                .spawn((
                    Text::new(text),
                    style::text_font(style::text_size::BODY),
                    LineHeight::Px(16.0),
                    Node::default(),
                ))
                .id()
        };
        let (empty, blank, word) = (spawn(""), spawn(BLANK_ROW), spawn("short"));
        for _ in 0..10 {
            app.update();
        }
        let height = |entity| app.world().get::<ComputedNode>(entity).unwrap().size().y;
        eprintln!(
            "heights {} {} {}",
            height(empty),
            height(blank),
            height(word)
        );
        assert!(height(word) > 0.0);
        assert_eq!(height(blank), height(word));
    }

    #[test]
    fn a_blank_newest_line_takes_the_bottom_row() {
        let mut app = chat_layout_app();
        app.update();
        {
            let mut state = app.world_mut().resource_mut::<SceneState>();
            let template = state.snapshot.chat[0].clone();
            for text in ["said", ""] {
                state.snapshot.chat.push(ChatLine {
                    channel: ChatChannel::Say,
                    text: text.into(),
                    ..template.clone()
                });
            }
        }
        for _ in 0..40 {
            app.update();
        }
        let world = app.world_mut();
        let mut rows = world.query_filtered::<(&ChatRow, &ComputedNode), Without<ChatPanel>>();
        let mut height = |slot: usize| {
            rows.iter(world)
                .find(|(row, _)| row.slot == slot)
                .unwrap()
                .1
                .size()
                .y
        };
        let (blank, said) = (height(EXPANDED_ROWS - 1), height(EXPANDED_ROWS - 2));
        assert!(said > 0.0);
        assert_eq!(blank, said);
    }

    fn assert_focused_chat_layout_settles(hz: u32) {
        let mut app = chat_layout_app();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f32(1.0 / hz as f32),
        ));
        let mut heights = Vec::new();
        let mut bottoms = Vec::new();
        for frame in 0..hz * 12 {
            app.update();
            let world = app.world_mut();
            let mut panels =
                world.query_filtered::<(&ComputedNode, &ChatPanelDecay, &UiGlobalTransform), With<ChatPanel>>();
            let (computed, decay, transform) = panels.single(world).unwrap();
            if frame > 30 {
                heights.push((computed.size().y, decay.filled_rows));
                bottoms.push(transform.translation.y + computed.size().y / 2.0);
            }
        }
        let bounds = heights
            .iter()
            .map(|(height, _)| *height)
            .fold((f32::INFINITY, 0.0_f32), |(min, max), height| {
                (min.min(height), max.max(height))
            });
        eprintln!(
            "cadence={hz}Hz settled bounds={bounds:?}, sample={:?}",
            &heights[..20]
        );
        let bottom_bounds = bottoms
            .iter()
            .copied()
            .fold((f32::INFINITY, 0.0_f32), |(min, max), value| {
                (min.min(value), max.max(value))
            });
        eprintln!("bottom bounds={bottom_bounds:?}");
        assert!(
            bottom_bounds.1 - bottom_bounds.0 <= 1.0,
            "bottom anchor must remain fixed"
        );
        assert!(bounds.0 > 0.0, "actual UI layout must run");
        assert!(
            bounds.1 - bounds.0 <= 1.0,
            "fixed focused content must settle: {bounds:?}"
        );
    }

    /// Multi-window Horizontal at 1280x720 with the mode labels and `lines` new lines in each
    /// window of at most `rows` lines.
    fn horizontal_log_app(rows: u16, lines: u32) -> App {
        use bevy::ecs::schedule::ScheduleLabel;
        #[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
        struct Spawn;
        let mut app = chat_layout_app_with_panels(&[], |app| {
            app.insert_resource(HudSettings {
                chat_layout: ChatLayout::SideBySide,
                ..Default::default()
            })
            .insert_resource(UiScale(1.0))
            .insert_resource(InputMode::World)
            .init_resource::<ChatLogSettings>()
            .init_schedule(Spawn)
            .add_plugins(crate::hud::chat_mode_label::ChatModeLabelPlugin::new(Spawn))
            .init_resource::<ChatUnread>()
            .init_resource::<ChatAutoSwitch>()
            .add_systems(
                Update,
                (apply_chat_layout, update_chat_tab_visuals_system).before(update_chat_panel),
            )
            // The label follows only a panel with propagated visibility.
            .init_asset::<bevy::mesh::Mesh>()
            .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
            .add_plugins(bevy::camera::visibility::VisibilityPlugin);
        });
        {
            let mut log = app.world_mut().resource_mut::<ChatLogSettings>();
            for window in &mut log.windows {
                window.max_lines = rows;
            }
        }
        app.world_mut().run_schedule(Spawn);
        app.world_mut().spawn((
            Window {
                resolution: bevy::window::WindowResolution::new(1280, 720)
                    .with_scale_factor_override(1.0),
                ..default()
            },
            bevy::window::PrimaryWindow,
        ));
        app.world_mut()
            .commands()
            .spawn(Node {
                position_type: PositionType::Absolute,
                left: pt(16.0),
                bottom: pt(17.0),
                width: Val::Percent(50.0),
                flex_direction: FlexDirection::ColumnReverse,
                align_items: AlignItems::FlexStart,
                ..default()
            })
            .with_children(spawn_chat_panels_as_children);
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = Default::default();
        app.update();
        app.update();
        {
            let mut scene = app.world_mut().resource_mut::<SceneState>();
            // The lines arrive now, so the windows open for them. Window 2 lists chat, Window 1
            // game messages.
            scene.snapshot.chat = [
                ChatChannel::Say,
                ChatChannel::GameMessage { log_mode: None },
            ]
            .into_iter()
            .flat_map(|channel| {
                (0..lines).map(move |n| ChatLine {
                    channel,
                    text: format!("line {n}"),
                    ..default()
                })
            })
            .collect();
        }
        // Long enough for the lines to enter one at a time.
        for _ in 0..240 {
            app.update();
        }
        app
    }

    /// The vertical centre of the Window 1 label and the top of its window.
    fn window_one_label_and_top(app: &mut App) -> (f32, f32) {
        let world = app.world_mut();
        let label = world
            .query::<(&Text, &UiGlobalTransform)>()
            .iter(world)
            .find(|(text, _)| text.0.starts_with("Window1"))
            .map(|(_, transform)| transform.translation.y)
            .expect("window 1 label");
        let top = world
            .query::<(&ChatPanel, &ComputedNode, &UiGlobalTransform)>()
            .iter(world)
            .find(|(panel, ..)| panel.kind == ChatKind::Battle)
            .map(|(_, node, transform)| transform.translation.y - node.size().y / 2.0)
            .expect("window 1");
        (label, top)
    }

    #[test]
    fn the_window_one_label_sits_on_its_rule_at_every_row_count() {
        for rows in [10, 8, 3] {
            let mut app = horizontal_log_app(rows, 12);
            let (label, top) = window_one_label_and_top(&mut app);
            let want = top + 2.0;
            assert!(
                (label - want).abs() <= 2.0,
                "{rows} rows: label centre {label}, window top {top}"
            );
        }
    }

    fn window_heights(app: &mut App) -> Vec<(ChatKind, f32)> {
        let world = app.world_mut();
        world
            .query::<(&ChatPanel, &ComputedNode)>()
            .iter(world)
            .filter(|(panel, _)| panel.kind != ChatKind::Debug)
            .map(|(panel, node)| (panel.kind, node.size().y))
            .collect()
    }

    /// The reference keeps a full log's top edge when the input line opens and grows a shorter log
    /// upward (docs/chat-log-layout-leftovers-and-screenshot-name-observations-implement-0e8f-w84-20261225.json).
    #[test]
    fn the_input_line_shares_the_maximum_height_of_the_window_on_it() {
        let open_line = || {
            let mut buffer = kuluu_render_ui::input_mode::ChatBuffer::default();
            buffer.channel = Some(kuluu_render_ui::input_mode::ChatComposeChannel::Say);
            InputMode::Chat(buffer)
        };
        let line_px = crate::hud::chat_input::input_line_height_px(&open_line(), None);
        assert_eq!(line_px, 2.0 * FALLBACK_ROW_PX);
        let full = panel_max_height_px(10);
        for (lines, open) in [(12, full - line_px), (3, panel_max_height_px(3))] {
            let mut app = horizontal_log_app(10, lines);
            for (_, height) in window_heights(&mut app) {
                assert_eq!(
                    height,
                    panel_max_height_px(lines.min(10) as u16),
                    "{lines} lines closed"
                );
            }
            *app.world_mut().resource_mut::<InputMode>() = open_line();
            app.update();
            app.update();
            for (kind, height) in window_heights(&mut app) {
                assert_eq!(height, open, "{lines} lines open, {kind:?}");
            }
        }
    }

    #[test]
    fn of_stacked_windows_only_window_one_stands_on_the_input_line() {
        for (layout, horizontal, second_window) in [
            (ChatLayout::Vertical, false, false),
            (ChatLayout::SideBySide, true, true),
            (ChatLayout::Unified, false, true),
        ] {
            assert_eq!(
                shares_input_line(ChatKind::Social, layout, horizontal),
                second_window,
                "{layout:?}"
            );
            assert!(shares_input_line(ChatKind::Battle, layout, horizontal));
        }
    }

    #[test]
    fn focused_chat_layout_settles_with_fixed_wrapping_history() {
        for hz in [30, 60] {
            assert_focused_chat_layout_settles(hz);
        }
    }

    fn measured_chat_bounds(app: &mut App) -> (f32, f32) {
        let world = app.world_mut();
        let mut panels =
            world.query_filtered::<(&ComputedNode, &UiGlobalTransform), With<ChatPanel>>();
        let (node, transform) = panels.single(world).unwrap();
        (node.size().y, transform.translation.y + node.size().y / 2.0)
    }

    fn settle_chat(app: &mut App) -> (f32, f32) {
        for _ in 0..40 {
            app.update();
        }
        let expected = measured_chat_bounds(app);
        for _ in 0..30 {
            app.update();
            let measured = measured_chat_bounds(app);
            assert!(
                (measured.0 - expected.0).abs() <= 1.0,
                "height reversed after settling"
            );
            assert!(
                (measured.1 - expected.1).abs() <= 1.0,
                "bottom anchor moved"
            );
        }
        expected
    }

    #[test]
    fn focused_chat_layout_stays_stable_after_history_scroll_width_and_expansion_changes() {
        use bevy::ecs::system::RunSystemOnce;
        let mut app = chat_layout_app();
        app.world_mut().spawn(ChatArea {
            panel_height: 800.0,
            horizontal: false,
        });
        settle_chat(&mut app);
        app.world_mut().resource_mut::<SceneState>().snapshot.chat.push(ChatLine {
            channel: ChatChannel::System, text: "A newly arrived message also wraps across several lines while the focused log keeps a fixed viewport.".into(),
            ..default()
        });
        settle_chat(&mut app);
        app.world_mut().resource_mut::<ChatScroll>().rows = 2;
        settle_chat(&mut app);
        let root = {
            let world = app.world_mut();
            let mut panels = world.query_filtered::<&ChildOf, With<ChatPanel>>();
            panels.single(world).unwrap().parent()
        };
        app.world_mut().get_mut::<Node>(root).unwrap().width = pt(240.0);
        settle_chat(&mut app);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::PassiveCursor(kuluu_render_ui::input_mode::PassiveCursorState {
                chat_expanded: true,
                ..kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat()
            });
        assert_eq!(settle_chat(&mut app).0, PANEL_EXPANDED_HEIGHT_PX);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::PassiveCursor(kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat());
        app.world_mut().resource_mut::<ChatScroll>().rows = 0;
        settle_chat(&mut app);
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = Default::default();
        settle_chat(&mut app);
        app.world_mut().entity_mut(root).despawn();
        assert_eq!(
            app.world_mut()
                .query::<&ChatPanelDecay>()
                .iter(app.world())
                .count(),
            0
        );
        app.world_mut()
            .run_system_once(|mut commands: Commands| {
                commands
                    .spawn(Node {
                        width: pt(320.0),
                        height: pt(800.0),
                        flex_direction: FlexDirection::Column,
                        justify_content: JustifyContent::FlexEnd,
                        ..default()
                    })
                    .with_children(|parent| spawn_panel(parent, ChatKind::Social, Display::Flex));
            })
            .unwrap();
        settle_chat(&mut app);
        let world = app.world_mut();
        let mut spans = world.query::<&TextSpan>();
        assert!(
            spans.iter(world).all(|span| span.is_empty()),
            "disposed rows must not retain prior history"
        );
    }

    #[test]
    fn the_open_event_input_bar_hides_the_log_and_frees_its_height() {
        let mut app = chat_layout_app();
        app.init_resource::<crate::hud::event_input_bar::EventInputBarOpen>();
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = vec![ChatLine {
            channel: ChatChannel::System,
            text: "A line".into(),
            ..default()
        }]
        .into();
        settle_chat(&mut app);
        let shown = |app: &mut App| {
            let world = app.world_mut();
            let mut panels = world.query_filtered::<(&Visibility, &Node), With<ChatPanel>>();
            let (visibility, node) = panels.single(world).unwrap();
            (*visibility, node.height)
        };
        assert_ne!(shown(&mut app).0, Visibility::Hidden);
        app.world_mut()
            .resource_mut::<crate::hud::event_input_bar::EventInputBarOpen>()
            .0 = true;
        app.update();
        assert_eq!(shown(&mut app), (Visibility::Hidden, Val::ZERO));
        app.world_mut()
            .resource_mut::<crate::hud::event_input_bar::EventInputBarOpen>()
            .0 = false;
        app.update();
        assert_ne!(shown(&mut app).0, Visibility::Hidden);
    }

    #[test]
    fn the_log_stays_over_every_region_info_map_page() {
        use crate::hud::conquest_map::CONQUEST_PAGE;
        use crate::hud::menu_navigation::MenuRoute;
        use crate::hud::region_maps::RegionMap;
        use kuluu_render_ui::input_mode::{MenuKind, MenuStack};

        for page in RegionMap::ALL
            .map(RegionMap::page)
            .into_iter()
            .chain([CONQUEST_PAGE])
        {
            let mut app = chat_layout_app();
            app.world_mut().resource_mut::<SceneState>().snapshot.chat = vec![ChatLine {
                channel: ChatChannel::System,
                text: "A line".into(),
                ..default()
            }]
            .into();
            settle_chat(&mut app);
            *app.world_mut().resource_mut::<InputMode>() =
                InputMode::Menu(MenuStack::direct(MenuKind::Provided {
                    route: MenuRoute::RegionInfo,
                    page,
                }));
            app.update();
            let world = app.world_mut();
            let mut panels = world.query_filtered::<&Visibility, With<ChatPanel>>();
            assert_ne!(
                *panels.single(world).unwrap(),
                Visibility::Hidden,
                "{page:?}"
            );
        }
    }

    /// The draw-order key of each root that has `T`: global layer, then local
    /// order. A root with no component of its own is placed at 0.
    fn root_layers<T: Component>(world: &mut World) -> Vec<(i32, i32)> {
        world
            .query_filtered::<(Option<&GlobalZIndex>, Option<&ZIndex>), With<T>>()
            .iter(world)
            .map(|(global, local)| (global.map_or(0, |z| z.0), local.map_or(0, |z| z.0)))
            .collect()
    }

    /// The draw-order keys of the HUD surfaces that share the screen, as
    /// spawned.
    struct HudLayers {
        log: (i32, i32),
        help_bar: (i32, i32),
        target: (i32, i32),
        menu: (i32, i32),
        party: Vec<(i32, i32)>,
        dialog: (i32, i32),
    }

    fn hud_layers() -> HudLayers {
        use crate::hud::dialog::{spawn_dialog_panel, DialogPanel};
        use crate::hud::menu::{spawn_main_menu, MainMenu};
        use crate::hud::menu_help_bar::{spawn_menu_help_bar, MenuHelpBar};
        use crate::hud::party_frame::{spawn_party_frames, PartyFrameRoot};
        use crate::hud::target_panel::{spawn_target_panel, TargetPanel};
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world.run_system_once(spawn_menu_help_bar).unwrap();
        world.run_system_once(spawn_main_menu).unwrap();
        world.run_system_once(spawn_dialog_panel).unwrap();
        world.run_system_once(spawn_target_panel).unwrap();
        world.run_system_once(spawn_party_frames).unwrap();
        world
            .run_system_once(|mut commands: Commands| {
                commands
                    .spawn(Node::default())
                    .with_children(spawn_chat_panels_as_children);
            })
            .unwrap();
        HudLayers {
            log: root_layers::<ChatPanelGroup>(&mut world)[0],
            help_bar: root_layers::<MenuHelpBar>(&mut world)[0],
            target: root_layers::<TargetPanel>(&mut world)[0],
            menu: root_layers::<MainMenu>(&mut world)[0],
            party: root_layers::<PartyFrameRoot>(&mut world),
            dialog: root_layers::<DialogPanel>(&mut world)[0],
        }
    }

    /// A second log window that runs into the right column passes under the party windows.
    #[test]
    fn the_log_draws_under_the_party_panels() {
        let layers = hud_layers();
        assert_eq!(layers.log.0, CHAT_LOG_Z);
        assert_eq!(layers.party.len(), 3);
        assert!(layers.party.iter().all(|&party| layers.log < party));
    }

    /// The target panel covers the log.
    #[test]
    fn the_log_draws_under_the_target_panel() {
        let HudLayers { log, target, .. } = hud_layers();
        assert!(log < target, "log {log:?}, target {target:?}");
    }

    #[test]
    fn the_target_panel_draws_under_the_commands_menu() {
        let HudLayers { target, menu, .. } = hud_layers();
        assert!(target < menu, "target {target:?}, menu {menu:?}");
    }

    /// The root menu and its submenus are drawn in the one menu pane.
    #[test]
    fn the_commands_menu_and_its_submenus_draw_under_the_party_box() {
        let HudLayers { menu, party, .. } = hud_layers();
        assert!(
            party.iter().all(|&party| menu < party),
            "menu {menu:?}, party {party:?}"
        );
    }

    /// A command list covers the chat log and the help bar.
    #[test]
    fn a_command_menu_draws_over_the_log_and_the_help_bar() {
        let HudLayers {
            log,
            help_bar,
            menu,
            ..
        } = hud_layers();
        assert!(log < menu, "log {log:?}, menu {menu:?}");
        assert!(help_bar < menu, "help bar {help_bar:?}, menu {menu:?}");
    }

    /// A window, the dialog panel among them, covers the party box and the
    /// panels under it.
    #[test]
    fn the_dialog_panel_draws_over_the_party_box() {
        let HudLayers {
            target,
            menu,
            party,
            dialog,
            ..
        } = hud_layers();
        assert!(target < dialog && menu < dialog);
        assert!(party.iter().all(|&party| party < dialog));
    }

    /// Item, delivery, trade, macro and View House windows cover the HUD panels.
    #[test]
    fn the_item_and_exchange_windows_draw_over_the_target_panel() {
        use bevy::ecs::system::RunSystemOnce;

        let HudLayers { target, .. } = hud_layers();
        let mut world = World::new();
        world.init_resource::<Assets<Image>>();
        world
            .run_system_once(crate::hud::item_screen::spawn_item_screen)
            .unwrap();
        world
            .run_system_once(crate::hud::delivery::spawn_delivery_screen)
            .unwrap();
        world
            .run_system_once(crate::hud::trade::spawn_trade_window)
            .unwrap();
        world
            .run_system_once(crate::hud::macro_editor::spawn_macro_grid)
            .unwrap();
        world
            .run_system_once(crate::hud::view_house::spawn_surface)
            .unwrap();
        let mut roots = world.query_filtered::<(Option<&GlobalZIndex>, Option<&ZIndex>), (
            With<Node>,
            Without<ChildOf>,
        )>();
        let layers: Vec<(i32, i32)> = roots
            .iter(&world)
            .map(|(global, local)| (global.map_or(0, |z| z.0), local.map_or(0, |z| z.0)))
            .collect();
        assert!(!layers.is_empty());
        assert!(
            layers.iter().all(|&layer| layer > target),
            "target {target:?}, windows {layers:?}"
        );
    }

    #[test]
    fn oversized_newest_chat_row_stays_visible_within_existing_compact_bounds() {
        let mut app = chat_layout_app();
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = vec![ChatLine {
            channel: ChatChannel::System,
            text: "x".repeat(127),
            ..default()
        }]
        .into();
        app.update();
        let root = {
            let world = app.world_mut();
            let mut panels = world.query_filtered::<&ChildOf, With<ChatPanel>>();
            panels.single(world).unwrap().parent()
        };
        app.world_mut().get_mut::<Node>(root).unwrap().width = pt(90.0);
        let bounds = settle_chat(&mut app);
        assert_eq!(bounds.0, PANEL_MAX_HEIGHT_PX);
        for _ in 0..700 {
            app.update();
            let (height, bottom) = measured_chat_bounds(&mut app);
            assert!(height > PANEL_CHROME_PX && height <= PANEL_MAX_HEIGHT_PX);
            assert_eq!(bottom, bounds.1);
            let world = app.world_mut();
            let mut panels = world.query_filtered::<&Visibility, With<ChatPanel>>();
            assert_ne!(*panels.single(world).unwrap(), Visibility::Hidden);
        }
        let world = app.world_mut();
        let mut rows = world.query_filtered::<(&ChatRow, &ComputedNode), Without<ChatPanel>>();
        let newest = rows
            .iter(world)
            .find(|(row, _)| row.slot == EXPANDED_ROWS - 1)
            .unwrap()
            .1
            .size()
            .y;
        assert!(
            newest > PANEL_MAX_HEIGHT_PX,
            "the actual wrapped row must exceed the viewport"
        );
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        let mut previous = bounds.0;
        for _ in 0..700 {
            app.update();
            let (height, bottom) = measured_chat_bounds(&mut app);
            assert!(height <= previous + 1.0);
            assert_eq!(bottom, bounds.1);
            previous = height;
        }
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::PassiveCursor(kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat());
        assert_eq!(settle_chat(&mut app).0, PANEL_MAX_HEIGHT_PX);
        let area = app
            .world_mut()
            .spawn(ChatArea {
                panel_height: 50.0,
                horizontal: false,
            })
            .id();
        assert_eq!(settle_chat(&mut app).0, 50.0);
        app.world_mut()
            .get_mut::<ChatArea>(area)
            .unwrap()
            .panel_height = 800.0;
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::PassiveCursor(kuluu_render_ui::input_mode::PassiveCursorState {
                chat_expanded: true,
                ..kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat()
            });
        assert_eq!(settle_chat(&mut app).0, PANEL_EXPANDED_HEIGHT_PX);
        *app.world_mut().resource_mut::<InputMode>() =
            InputMode::PassiveCursor(kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat());
        app.world_mut()
            .get_mut::<ChatArea>(area)
            .unwrap()
            .panel_height = PANEL_CHROME_PX;
        assert_eq!(settle_chat(&mut app).0, PANEL_CHROME_PX);
        let world = app.world_mut();
        let mut panels = world.query_filtered::<&Visibility, With<ChatPanel>>();
        assert_eq!(*panels.single(world).unwrap(), Visibility::Hidden);
        app.world_mut()
            .get_mut::<ChatArea>(area)
            .unwrap()
            .panel_height = PANEL_CHROME_PX + 1.0;
        app.world_mut().resource_mut::<ChatScroll>().rows = 1;
        settle_chat(&mut app);
        let world = app.world_mut();
        let mut panels = world.query_filtered::<&Visibility, With<ChatPanel>>();
        assert_eq!(
            *panels.single(world).unwrap(),
            Visibility::Hidden,
            "no clipped row without a line at the scroll offset"
        );
        app.world_mut().resource_mut::<ChatScroll>().rows = 0;
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = Default::default();
        app.world_mut()
            .get_mut::<ChatArea>(area)
            .unwrap()
            .panel_height = PANEL_CHROME_PX + 1.0;
        settle_chat(&mut app);
        let world = app.world_mut();
        let mut panels = world.query_filtered::<&Visibility, With<ChatPanel>>();
        assert_eq!(
            *panels.single(world).unwrap(),
            Visibility::Hidden,
            "empty history must not admit a clipped row"
        );
    }

    #[test]
    fn unfocused_chat_layout_decays_without_height_reversals() {
        let mut app = chat_layout_app();
        let initial = settle_chat(&mut app);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        let mut previous = initial.0;
        for _ in 0..700 {
            app.update();
            let bounds = measured_chat_bounds(&mut app);
            assert!(
                bounds.0 <= previous + 1.0,
                "idle height must not regrow without new content"
            );
            assert!((bounds.1 - initial.1).abs() <= 1.0);
            previous = bounds.0;
        }
        assert!(previous < initial.0, "two idle intervals must remove rows");
    }

    #[test]
    fn a_pinned_row_covers_a_log_row_and_adds_only_its_border() {
        use crate::hud::speaker_panel::SpeakerPanel;
        fn reserve(app: &mut App, px: f32) -> f32 {
            let mut panels = app.world_mut().query::<&mut SpeakerPanel>();
            let mut speaker = panels.single_mut(app.world_mut()).unwrap();
            speaker.reserved_px = px;
            px - speaker.rows_px()
        }
        let mut app = chat_layout_app();
        let line = ChatLine {
            channel: ChatChannel::System,
            text: "short".into(),
            ..Default::default()
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.chat =
            std::iter::repeat_n(line, 12).collect();
        settle_chat(&mut app);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.update();
        app.update();
        let full = measured_chat_bounds(&mut app).0;
        let border = reserve(&mut app, FALLBACK_ROW_PX + 2.0);
        assert!(border > 0.0 && border < FALLBACK_ROW_PX);
        reserve(&mut app, FALLBACK_ROW_PX + border);
        app.update();
        app.update();
        let pinned = measured_chat_bounds(&mut app).0;
        assert!(
            (pinned - full - border).abs() <= 1.0,
            "the pin adds its border alone: {full} -> {pinned}"
        );
        reserve(&mut app, 0.0);
        app.update();
        app.update();
        let expired = measured_chat_bounds(&mut app).0;
        assert!(
            (expired - full).abs() <= 1.0,
            "the log shows every row again: {full} -> {expired}"
        );
    }

    #[test]
    fn an_open_event_keeps_the_rows_until_it_closes() {
        let mut app = chat_layout_app();
        let initial = settle_chat(&mut app);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            Some(kuluu_snapshot::DialogState {
                choices: vec!["Yes".into(), "No".into()],
                ..Default::default()
            });
        // Two idle intervals pass with the event open.
        for _ in 0..700 {
            app.update();
            let bounds = measured_chat_bounds(&mut app);
            assert!(
                (bounds.0 - initial.0).abs() <= 1.0,
                "an open event must keep every row"
            );
        }
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog = None;
        // Less than one interval after the close the rows still show.
        for _ in 0..240 {
            app.update();
        }
        assert!((measured_chat_bounds(&mut app).0 - initial.0).abs() <= 1.0);
        for _ in 0..460 {
            app.update();
        }
        assert!(
            measured_chat_bounds(&mut app).0 < initial.0,
            "the idle hide starts when the event closes"
        );
    }

    #[test]
    fn a_waited_message_keeps_its_row_while_older_rows_hide() {
        let mut decay = ChatPanelDecay::default();
        decay.window.reactive = true;
        decay.lines_arrived(4, false, 8, 0.0);
        decay.protected_rows = 2;
        run(&mut decay, 8, 0.0, 60.0);
        assert_eq!(decay.shown_rows, 2);

        // The confirm: the two rows leave one interval apart, not at once.
        decay.protected_rows = 0;
        run(&mut decay, 8, 60.0, 65.5);
        assert_eq!(decay.shown_rows, 1);
    }

    #[test]
    fn rows_after_the_waited_message_push_it_out_and_then_hide() {
        let interval = ChatPanelDecay::default().window.secs_per_row();
        let cap = 4;
        let mut decay = ChatPanelDecay::default();
        decay.window.reactive = true;
        decay.lines_arrived(1, false, cap, 0.0);
        decay.protected_rows = 1;
        run(&mut decay, cap, 0.0, 10.0);

        // Three later rows fill the window; the waited message is still its oldest row.
        decay.lines_arrived(3, false, cap, 10.0);
        decay.protected_rows = 4;
        run(&mut decay, cap, 10.0, 40.0);
        assert_eq!(decay.shown_rows, 4);

        // A fourth one pushes it out, and it holds no row from then on.
        decay.lines_arrived(1, false, cap, 40.0);
        decay.protected_rows = 5;
        run(&mut decay, cap, 40.0, 40.0 + interval + 0.2);
        assert_eq!(decay.shown_rows, 3);
        run(&mut decay, cap, 40.0 + interval + 0.2, 70.0);
        assert_eq!(decay.shown_rows, 0);
    }

    /// Adds `later` one-line rows, one at a time, after a waited message of `message_lines`
    /// that follows `before` rows, and returns the later row that pinned it.
    fn pinning_row(before: usize, message_lines: usize, later: usize) -> Option<usize> {
        let max_lines = 10;
        (1..=later).find(|&added| {
            let slot = added;
            let lines_of = |at: usize| if at == slot { message_lines } else { 1 };
            let older = before + added;
            // The rows that fitted whole without the new one.
            let mut used = 0;
            let prior_cap = (1..=older)
                .take_while(|&at| {
                    used += lines_of(at);
                    used <= max_lines
                })
                .count();
            let decay = ChatPanelDecay {
                shown_rows: prior_cap,
                ..default()
            };
            let shown = last_shown_lines(&decay, 1, older, prior_cap, max_lines, lines_of);
            pushes_waited_row_out(slot, 1, shown, max_lines, lines_of)
        })
    }

    #[test]
    fn a_two_row_waited_message_in_a_filling_log_is_pinned() {
        assert_eq!(pinning_row(0, 2, 13), Some(9));
    }

    #[test]
    fn a_one_row_waited_message_that_is_the_first_row_is_not_pinned() {
        assert_eq!(pinning_row(0, 1, 13), None);
    }

    #[test]
    fn a_one_row_waited_message_below_older_rows_of_a_part_filled_log_is_pinned() {
        assert_eq!(pinning_row(1, 1, 13), Some(9));
        assert_eq!(pinning_row(4, 1, 13), Some(9));
    }

    #[test]
    fn a_two_row_waited_message_in_a_full_log_is_pinned() {
        assert_eq!(pinning_row(20, 2, 13), Some(8));
    }

    #[test]
    fn a_one_row_waited_message_in_a_full_log_is_pinned() {
        assert_eq!(pinning_row(20, 1, 13), Some(9));
    }

    /// Two rows added in one frame are each tested.
    #[test]
    fn rows_added_together_are_each_tested() {
        assert!(pushes_waited_row_out(10, 2, 10, 10, |_| 1));
        assert!(!pushes_waited_row_out(11, 2, 10, 10, |_| 1));
    }

    #[test]
    fn a_pinned_message_stops_the_countdown_until_it_is_confirmed() {
        let mut decay = ChatPanelDecay::default();
        decay.window.reactive = true;
        decay.lines_arrived(8, false, 8, 0.0);
        decay.follow_waited(Some((3, 1)), true);
        decay.protected_rows = 9;
        run(&mut decay, 8, 0.0, 60.0);
        assert_eq!(decay.shown_rows, 8);

        // The confirm drops the pin, and the rows leave again.
        decay.follow_waited(None, false);
        decay.protected_rows = 0;
        run(&mut decay, 8, 60.0, 120.0);
        assert_eq!((decay.pinned, decay.shown_rows), (None, 0));
    }

    #[test]
    fn a_one_row_waited_message_in_a_full_log_takes_the_box() {
        let mut app = chat_layout_app();
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        let said = |sender: &str, text: &str| ChatLine {
            channel: ChatChannel::Say,
            sender: sender.into(),
            text: text.into(),
            ..Default::default()
        };
        let mut chat = vec![said("Other", "before"); 12];
        chat.push(said("Chenon", "results"));
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = chat.clone().into();
        app.insert_resource(ChatPromptLine(Some(HeldChatLine {
            sender: "Chenon".into(),
            text: "results".into(),
            timed: false,
        })));
        let full = settle_chat(&mut app).0;
        let pinned = |app: &mut App| {
            let world = app.world_mut();
            let mut decays = world.query::<&ChatPanelDecay>();
            decays.single(world).unwrap().pinned
        };

        for _ in 0..13 {
            chat.push(said("Other", "later"));
            app.world_mut().resource_mut::<SceneState>().snapshot.chat = chat.clone().into();
            for _ in 0..30 {
                app.update();
            }
        }
        assert_eq!(
            pinned(&mut app).map(|pin| (pin.seq, pin.lines)),
            Some((12, 1))
        );
        let boxed = settle_chat(&mut app).0;
        assert!(
            (boxed - full).abs() <= 2.0,
            "the box and the rows share the full log's height: {full} -> {boxed}"
        );

        app.insert_resource(ChatPromptLine(None));
        app.update();
        assert_eq!(pinned(&mut app), None);
    }

    #[test]
    fn older_rows_hide_down_to_a_waited_message_that_later_rows_follow() {
        let mut decay = ChatPanelDecay::default();
        decay.window.reactive = true;
        decay.lines_arrived(6, false, 8, 0.0);
        decay.protected_rows = 3;
        run(&mut decay, 8, 0.0, 60.0);
        assert_eq!(decay.shown_rows, 3);
    }

    #[test]
    fn a_wrapped_waited_message_keeps_every_text_line_until_pushed_out() {
        let cap = 3;
        // The third row back is the waited message, drawn on two text lines.
        let lines_of = |slot: usize| if slot == 2 { 2 } else { 1 };
        let dt = 1.0 / 60.0;
        let mut decay = ChatPanelDecay::default();
        decay.window.reactive = true;
        decay.lines_arrived(3, false, cap, 0.0);
        decay.protected_rows = 3;
        for step in 1..=1800 {
            decay.tick(cap, step as f32 * dt, dt, lines_of);
        }
        assert_eq!((decay.shown_rows, decay.hidden_lines), (3, 0));
        assert_eq!(decay.drawn_lines, 4.0);

        decay.lines_arrived(1, false, cap, 30.0);
        decay.protected_rows = 4;
        for step in 1801..=3600 {
            decay.tick(cap, step as f32 * dt, dt, |_| 1);
        }
        assert_eq!(decay.shown_rows, 0);
    }

    #[test]
    fn the_confirm_starts_a_full_interval_whatever_the_wait() {
        let interval = ChatPanelDecay::default().window.secs_per_row();
        for wait in [6.4_f32, 29.0] {
            let mut decay = ChatPanelDecay::default();
            decay.window.reactive = true;
            decay.lines_arrived(1, false, 8, 0.0);
            decay.protected_rows = 1;
            run(&mut decay, 8, 0.0, wait);

            decay.protected_rows = 0;
            run(&mut decay, 8, wait, wait + interval - 0.2);
            assert_eq!(decay.shown_rows, 1, "waited {wait} s");
            run(&mut decay, 8, wait + interval - 0.2, wait + interval + 0.2);
            assert_eq!(decay.shown_rows, 0, "waited {wait} s");
        }
    }

    #[test]
    fn a_message_prompt_does_not_hold_older_rows() {
        let mut app = chat_layout_app();
        let initial = settle_chat(&mut app);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            Some(kuluu_snapshot::DialogState {
                prompt: Some("Hello.".into()),
                ..Default::default()
            });
        for _ in 0..700 {
            app.update();
        }
        assert!(measured_chat_bounds(&mut app).0 < initial.0);
    }

    #[test]
    fn the_mog_house_layout_view_lets_the_rows_hide() {
        let mut app = chat_layout_app();
        let initial = settle_chat(&mut app);
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        let level = kuluu_snapshot::MogHouseMenuLevel::Layout;
        app.world_mut().resource_mut::<SceneState>().snapshot.dialog =
            Some(kuluu_snapshot::DialogState {
                npc_id: kuluu_snapshot::MOG_MENU_NPC_ID,
                prompt: Some(level.prompt().into()),
                ..Default::default()
            });
        for _ in 0..700 {
            app.update();
        }
        assert!(
            measured_chat_bounds(&mut app).0 < initial.0,
            "the Layout view does not hold the rows"
        );
    }

    #[test]
    fn unified_log_clears_hidden_selection_and_reads_combined_history() {
        let mut app = App::new();
        app.init_resource::<SceneState>()
            .init_resource::<ChatAutoSwitch>()
            .init_resource::<ChatUnread>()
            .init_resource::<ChatActivityTracker>()
            .init_resource::<HudSettings>()
            .init_resource::<InputMode>()
            .insert_resource(ActiveChatTab(ChatKind::Battle))
            .add_systems(Update, chat_auto_switch_and_unread_system);
        app.world_mut().resource_mut::<ChatUnread>().battle = true;
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .chat
            .push(drop_line());
        app.update();
        assert_eq!(app.world().resource::<ActiveChatTab>().0, ChatKind::Social);
        assert!(!app.world().resource::<ChatUnread>().battle);
        app.world_mut().resource_mut::<HudSettings>().chat_layout = ChatLayout::Tabbed;
        app.update();
        assert!(!app.world().resource::<ChatUnread>().battle);
    }

    #[test]
    fn unified_log_combines_channels_without_hidden_window_focus() {
        let layout = ChatLayout::default();
        assert_eq!(layout, ChatLayout::Unified);
        for debug_chat in [false, true] {
            assert_eq!(
                ChatKind::available_in_layout(layout, debug_chat),
                &[ChatKind::Social]
            );
            let mut active = ChatKind::Social;
            assert!(!advance_split_focus(&mut active, layout, debug_chat));
            assert_eq!(active, ChatKind::Social);
        }
        for channel in [
            ChatChannel::Say,
            ChatChannel::Battle,
            ChatChannel::System,
            ChatChannel::Debug,
        ] {
            assert!(ChatKind::Social.accepts_in_layout(channel, layout));
            assert!(!ChatKind::Battle.accepts_in_layout(channel, layout));
            assert!(!ChatKind::Debug.accepts_in_layout(channel, layout));
        }
    }

    #[test]
    fn chat_fills_the_viewport_until_a_visible_hud_obstructs_it() {
        let viewport = Vec2::new(1920.0, 1080.0);
        let clear = available_chat_region(viewport, 220.0, 0.0, &[]);
        let party = Rect::from_corners(Vec2::new(1600.0, 800.0), Vec2::new(1912.0, 1072.0));
        let region = available_chat_region(viewport, 220.0, 0.0, &[party]);
        assert_eq!(region.max.x, party.min.x - style::space::GUTTER.pt());
        assert_eq!(region.height(), clear.height());
        assert_eq!(region.min.x, style::space::MARGIN.pt());
        assert_eq!(clear.width(), viewport.x - 2.0 * style::space::MARGIN.pt());
    }

    #[test]
    fn menus_only_reserve_space_when_they_reach_the_chat_stack() {
        let viewport = Vec2::new(1920.0, 1080.0);
        let menu = Rect::from_corners(Vec2::new(1200.0, 48.0), Vec2::new(1912.0, 700.0));
        let compact = available_chat_region(viewport, 220.0, 0.0, &[menu]);
        assert_eq!(
            compact.width(),
            viewport.x - 2.0 * style::space::MARGIN.pt()
        );
        let expanded = available_chat_region(viewport, 700.0, 100.0, &[menu]);
        assert!(expanded.max.x <= menu.min.x || expanded.min.y >= menu.max.y);
        assert!(expanded.height() > 100.0);
    }

    #[test]
    fn toolbar_space_is_preserved_when_choosing_between_free_regions() {
        let viewport = Vec2::new(800.0, 450.0);
        let menu = Rect::from_corners(Vec2::new(500.0, 48.0), Vec2::new(792.0, 350.0));
        let region = available_chat_region(viewport, 400.0, 180.0, &[menu]);
        assert!(region.max.x < menu.min.x);
        assert!(region.height() > 180.0);
        assert!(region.min.y >= CHAT_TOP_CLEARANCE_PX);
    }

    fn drop_line() -> ChatLine {
        // What kuluu's treasure handler emits for s2c 0x0D2, composed
        // from the system-message table of the FFXiMain.dll build.
        ChatLine {
            channel: ChatChannel::System,
            sender: String::new(),
            text: "You find a Lizard Tail on the Rock Lizard.".into(),
            server_ts: 0,
            local_seq: 0,
            spans: vec![
                ChatSpan {
                    text: "You find a ".into(),
                    kind: ChatSpanKind::Text,
                },
                ChatSpan {
                    text: "Lizard Tail".into(),
                    kind: ChatSpanKind::Item,
                },
                ChatSpan {
                    text: " on the Rock Lizard.".into(),
                    kind: ChatSpanKind::Text,
                },
            ],
            stamp: String::new(),
            relation: None,
            result: None,
            battle: None,
        }
    }

    #[test]
    fn a_drop_line_colours_only_the_item_name() {
        let segs = segment_line(&drop_line());
        let texts: Vec<&str> = segs.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(
            texts,
            vec!["You find a ", "Lizard Tail", " on the Rock Lizard."]
        );
        assert_eq!(segs[1].1, ITEM_NAME_COLOR);
        assert_eq!(segs[0].1, segs[2].1, "the text around it shares one colour");
        assert_ne!(segs[0].1, ITEM_NAME_COLOR);
    }

    #[test]
    fn key_item_spans_use_their_own_colour() {
        let base = Color::WHITE;
        assert_eq!(span_color(ChatSpanKind::KeyItem, base), KEY_ITEM_NAME_COLOR);
        assert_ne!(KEY_ITEM_NAME_COLOR, ITEM_NAME_COLOR);
        assert_eq!(span_color(ChatSpanKind::Text, base), base);
    }

    #[test]
    fn highlight_spans_use_the_theme_highlight_colour() {
        assert_eq!(
            span_color(ChatSpanKind::Highlight, Color::WHITE),
            theme::TEXT_HIGHLIGHT
        );
    }

    #[test]
    fn joined_spans_reproduce_the_plain_text() {
        // The flat `text` is what headless/agent consumers read, so it must
        // stay the concatenation of what the panel draws.
        let l = drop_line();
        let joined: String = segment_line(&l).iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(joined, l.text);
    }

    #[test]
    fn autotranslate_still_splits_inside_a_span() {
        let mut l = drop_line();
        l.spans[2].text = " on the \u{E010}Rock Lizard\u{E011}.".into();
        let segs = segment_line(&l);
        assert!(
            segs.iter()
                .any(|(t, c)| t == "Rock Lizard" && *c == channel_color(l.channel)),
            "{segs:?}"
        );
    }

    #[test]
    fn a_line_without_spans_takes_the_old_path() {
        let l = ChatLine {
            channel: ChatChannel::Say,
            sender: "Daisy".into(),
            text: "hi".into(),
            server_ts: 0,
            local_seq: 0,
            spans: Vec::new(),
            stamp: String::new(),
            relation: None,
            result: None,
            battle: None,
        };
        let segs = segment_line(&l);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].0, "Daisy : hi");
    }

    #[test]
    fn a_spanned_line_on_an_attributed_channel_keeps_its_name_prefix() {
        let mut l = drop_line();
        l.channel = ChatChannel::Party;
        l.sender = "Daisy".into();
        let segs = segment_line(&l);
        assert_eq!(segs[0].0, "(Daisy) ");
        assert!(segs.iter().any(|(_, c)| *c == ITEM_NAME_COLOR));
    }

    #[test]
    fn cycle_next_steps_all_tabs_and_wraps() {
        assert_eq!(ChatKind::Social.cycle_next(), ChatKind::Battle);
        assert_eq!(ChatKind::Battle.cycle_next(), ChatKind::Debug);
        assert_eq!(ChatKind::Debug.cycle_next(), ChatKind::Social);
    }

    #[test]
    fn a_blank_message_line_keeps_a_row_and_wide_forms_fold() {
        let mut line = drop_line();
        line.spans.clear();
        line.sender.clear();
        line.channel = ChatChannel::Say;
        line.text = String::new();
        assert_eq!(segment_line(&line)[0].0, " ");
        line.text = "\u{3000}\u{3000}".into();
        assert_eq!(segment_line(&line)[0].0, " ");
        line.text = "Kupo\u{FF5E}".into();
        assert_eq!(segment_line(&line)[0].0, "Kupo~");
    }

    /// The fewell line of the Synergy furnace: each icon is its own segment
    /// in its element colour, and the values keep the line colour.
    #[test]
    fn element_icons_in_a_log_line_draw_in_their_element_colours() {
        use kuluu_render_ui::ui_font::ElementIcon;
        let icon = |i: u32| char::from_u32(ffxi_dat::dmsg::ELEMENT_ICON_BASE as u32 + i).unwrap();
        let mut line = drop_line();
        line.spans.clear();
        line.sender.clear();
        line.channel = ChatChannel::System;
        line.text = format!("{}99 {}12", icon(0), icon(5));
        let base = channel_color(ChatChannel::System);
        assert_eq!(
            segment_line(&line),
            vec![
                (
                    ElementIcon::Fire.cell(),
                    theme::element_icon(ElementIcon::Fire)
                ),
                ("99 ".to_string(), base),
                (
                    ElementIcon::Water.cell(),
                    theme::element_icon(ElementIcon::Water)
                ),
                ("12".to_string(), base),
            ]
        );
        line.spans = vec![ChatSpan {
            kind: ChatSpanKind::Text,
            text: format!("{}7", icon(7)),
        }];
        let segs = segment_line(&line);
        assert!(segs.contains(&(
            ElementIcon::Dark.cell(),
            theme::element_icon(ElementIcon::Dark)
        )));
    }

    #[test]
    fn segment_plain_text_is_single_base_span() {
        let segs = segment_chat_line("hello world", theme::TEXT);
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].0, "hello world");
        assert_eq!(segs[0].1, theme::TEXT);
    }

    #[test]
    fn auto_translate_colors_only_the_markers_and_preserves_text() {
        let line = "hello {x} {Looking for Party} {Experience points}";
        let marked =
            "hello {x} \u{E010}Looking for Party\u{E011} \u{E010}Experience points\u{E011}";
        let segments = segment_chat_line(marked, theme::TEXT);
        assert_eq!(
            segments
                .iter()
                .map(|(text, _)| text.as_str())
                .collect::<String>(),
            line
        );
        for (text, color) in segments {
            let expected = match text.as_str() {
                "{" => AUTOTRANSLATE_OPEN_COLOR,
                "}" => AUTOTRANSLATE_CLOSE_COLOR,
                _ => theme::TEXT,
            };
            assert_eq!(color, expected);
        }
    }

    #[test]
    fn segment_empty_input_yields_single_empty_segment() {
        let segs = segment_chat_line("", theme::TEXT);
        assert_eq!(segs.len(), 1);
        assert!(segs[0].0.is_empty());
    }

    #[test]
    fn segment_unclosed_brace_does_not_lose_tail() {
        let segs = segment_chat_line("foo \u{E010}open and never close", theme::TEXT);
        let joined: String = segs.iter().map(|(t, _)| t.as_str()).collect();
        assert!(joined.contains("open and never close"));
        assert!(joined.contains('{'));
    }

    #[test]
    fn heavily_formatted_shout_keeps_every_phrase_and_tail() {
        let line = "{a}{b}{c}{d}{e}{f}{g} tail";
        let marked = line.replace('{', "\u{E010}").replace('}', "\u{E011}");
        let segments = segment_chat_line(&marked, theme::TEXT);
        assert_eq!(
            segments
                .iter()
                .map(|(text, _)| text.as_str())
                .collect::<String>(),
            line
        );
    }

    #[test]
    fn say_format_is_name_colon_text() {
        assert_eq!(
            format_chat_line(ChatChannel::Say, "Daisy", "hi"),
            "Daisy : hi"
        );
    }

    #[test]
    fn shout_uses_same_format_as_say() {
        assert_eq!(
            format_chat_line(ChatChannel::Shout, "Daisy", "hi"),
            "Daisy : hi"
        );
    }

    #[test]
    fn the_replaced_icon_goes_after_the_stamp_and_before_the_sender() {
        let mut line = ChatLine {
            channel: ChatChannel::Shout,
            sender: "Daisy".into(),
            text: "hi".into(),
            ..Default::default()
        };
        let marked = |line: &ChatLine| {
            let mut segments = segment_line(line);
            insert_replaced_icon(&mut segments, line);
            segments
                .into_iter()
                .map(|(text, _)| text)
                .collect::<Vec<_>>()
        };
        assert_eq!(marked(&line), [INFO_SEGMENT, "Daisy : hi"]);
        line.stamp = "[04:57]".into();
        assert_eq!(marked(&line), ["[04:57] ", INFO_SEGMENT, "Daisy : hi"]);
        assert!(matches!(
            crate::hud::icon_cell::LineRun::from_segment(INFO_SEGMENT, Color::WHITE),
            crate::hud::icon_cell::LineRun::Info
        ));
    }

    #[test]
    fn a_rank_icon_in_a_sender_is_its_own_segment() {
        let icon = ffxi_proto::assist_channel::RankIcon::new(1, 1);
        let line = ChatLine {
            channel: ChatChannel::AssistJ,
            sender: format!("[GM]{}Daisy", icon.marker()),
            text: "hi".into(),
            ..Default::default()
        };
        let parts: Vec<String> = segment_line(&line).into_iter().map(|(t, _)| t).collect();
        assert_eq!(parts, ["[GM]", &icon.marker().to_string(), "Daisy(J) : hi"]);
    }

    #[test]
    fn assist_lines_carry_a_channel_tag() {
        assert_eq!(
            format_chat_line(ChatChannel::AssistJ, "Daisy", "hi"),
            "Daisy(J) : hi"
        );
        assert_eq!(
            format_chat_line(ChatChannel::AssistE, "Daisy", "hi"),
            "Daisy(E) : hi"
        );
    }

    #[test]
    fn tell_prepends_double_arrow() {
        assert_eq!(
            format_chat_line(ChatChannel::Tell, "Daisy", "hi"),
            "Daisy>> hi"
        );
    }

    #[test]
    fn a_sent_tell_echo_prints_bare_in_the_reference_form() {
        assert_eq!(
            format_chat_line(ChatChannel::Tell, "", ">>Daisy : hi"),
            ">>Daisy : hi"
        );
    }

    #[test]
    fn party_linkshell_and_assist_use_the_measured_reference_colours() {
        let rgb = |c: ChatChannel| channel_color(c).to_srgba().to_u8_array_no_alpha();
        assert_eq!(rgb(ChatChannel::Linkshell), [160, 255, 192]);
        assert_eq!(rgb(ChatChannel::Linkshell2), [0, 255, 0]);
        assert_eq!(rgb(ChatChannel::Party), [64, 255, 255]);
        assert_eq!(rgb(ChatChannel::AssistE), [0, 224, 255]);
        assert_eq!(rgb(ChatChannel::AssistJ), [0, 160, 255]);
        assert_eq!(rgb(ChatChannel::Tell), [255, 128, 255]);
        assert_eq!(rgb(ChatChannel::Shout), [255, 160, 128]);
        assert_eq!(rgb(ChatChannel::Yell), [255, 128, 96]);
        assert_eq!(rgb(ChatChannel::Unity), [255, 255, 120]);
        assert_eq!(rgb(ChatChannel::Emote), [192, 160, 255]);
    }

    #[test]
    fn party_uses_parens_no_colon() {
        assert_eq!(
            format_chat_line(ChatChannel::Party, "Daisy", "hi"),
            "(Daisy) hi"
        );
    }

    #[test]
    fn linkshell_uses_angle_brackets_no_colon() {
        assert_eq!(
            format_chat_line(ChatChannel::Linkshell, "Daisy", "hi"),
            "[1]<Daisy> hi"
        );
        assert_eq!(
            format_chat_line(ChatChannel::Linkshell2, "Daisy", "hi"),
            "[2]<Daisy> hi"
        );
    }

    #[test]
    fn unity_speaker_braces_keep_the_line_colour() {
        let line = ChatLine {
            channel: ChatChannel::Unity,
            sender: "Daisy".into(),
            text: "hi".into(),
            ..Default::default()
        };
        let runs = unstamped_line_runs(&line, None);
        let drawn: String = runs.iter().map(|(text, _)| text.as_str()).collect();
        assert_eq!(drawn, "{Daisy} hi");
        let want = lit_over_log(ChatChannel::Unity, UNITY_TEXT_COLOR);
        assert!(runs.iter().all(|(_, c)| *c == want));
    }

    #[test]
    fn unity_uses_braces_no_colon() {
        assert_eq!(
            format_chat_line(ChatChannel::Unity, "Daisy", "hi"),
            "{Daisy} hi"
        );
    }

    #[test]
    fn yell_names_the_sender_area_without_a_space() {
        assert_eq!(
            format_chat_line(ChatChannel::Yell, "Daisy[SSandOria]", "hi"),
            "Daisy[SSandOria]: hi"
        );
    }

    #[test]
    fn system_and_battle_omit_sender() {
        assert_eq!(
            format_chat_line(ChatChannel::System, "ignored", "Welcome to Vana'diel."),
            "Welcome to Vana'diel."
        );
        assert_eq!(
            format_chat_line(
                ChatChannel::Battle,
                "ignored",
                "Daisy hits the Mandragora for 12 points of damage."
            ),
            "Daisy hits the Mandragora for 12 points of damage."
        );
    }

    #[test]
    fn empty_text_still_renders_sender_layout() {
        assert_eq!(format_chat_line(ChatChannel::Say, "Daisy", ""), "Daisy : ");
    }

    #[test]
    fn log_groups_system_and_actions_separately_from_social() {
        for channel in [ChatChannel::System, ChatChannel::Battle] {
            assert!(ChatKind::Battle.accepts(channel));
            assert!(!ChatKind::Social.accepts(channel));
            assert!(!ChatKind::Debug.accepts(channel));
        }
        for channel in [
            ChatChannel::Say,
            ChatChannel::Yell,
            ChatChannel::Tell,
            ChatChannel::Party,
        ] {
            assert!(ChatKind::Social.accepts(channel));
            assert!(!ChatKind::Battle.accepts(channel));
        }
    }

    #[test]
    fn split_focus_visits_visible_windows_before_releasing() {
        for layout in [ChatLayout::Vertical, ChatLayout::SideBySide] {
            let mut active = ChatKind::Social;
            assert!(advance_split_focus(&mut active, layout, false));
            assert_eq!(active, ChatKind::Battle);
            assert!(!advance_split_focus(&mut active, layout, false));
            assert!(advance_split_focus(&mut active, layout, true));
            assert_eq!(active, ChatKind::Debug);
            assert!(!advance_split_focus(&mut active, layout, true));
        }
        let mut active = ChatKind::Social;
        assert!(!advance_split_focus(&mut active, ChatLayout::Tabbed, false));
        assert_eq!(ChatKind::Battle.step(true, false), ChatKind::Social);
    }

    #[test]
    fn blank_sender_renders_unattributed() {
        // NS_* ("No speaker object displayed") chat: text only, no prefix.
        assert_eq!(
            format_chat_line(
                ChatChannel::Say,
                "",
                "You can set this as your current home point."
            ),
            "You can set this as your current home point."
        );
        assert_eq!(format_chat_line(ChatChannel::Party, "", "hi"), "hi");
    }

    #[test]
    fn small_delta_accumulates_before_stepping() {
        let (rows, accum) = apply_wheel_delta(0, 0.0, 1.0, 100);
        assert_eq!(rows, 0);
        assert!(accum > 0.0 && accum < 1.0);
    }

    #[test]
    fn accumulator_eventually_spends_a_row() {
        let ticks = (1.0 / crate::hud::list_view::WHEEL_ROWS_PER_UNIT).ceil() as usize;
        let mut rows = 0;
        let mut accum = 0.0;
        for _ in 0..ticks {
            (rows, accum) = apply_wheel_delta(rows, accum, 1.0, 100);
        }
        let _ = accum;
        assert_eq!(rows, 1);
    }

    #[test]
    fn equal_total_delta_produces_equal_rows_regardless_of_frame_count() {
        let mut rows = 0usize;
        let mut accum = 0.0f32;
        for _ in 0..12 {
            let (r, a) = apply_wheel_delta(rows, accum, 1.0, 1000);
            rows = r;
            accum = a;
        }
        let high_fps_rows = rows;

        let (low_fps_rows, _) = apply_wheel_delta(0, 0.0, 12.0, 1000);
        assert_eq!(high_fps_rows, low_fps_rows);
    }

    #[test]
    fn wheel_down_at_bottom_stays_at_bottom() {
        let (rows, accum) = apply_wheel_delta(0, 0.0, -100.0, 100);
        assert_eq!(rows, 0);

        assert_eq!(accum, 0.0);
    }

    #[test]
    fn wheel_up_clamps_at_oldest() {
        let (rows, accum) = apply_wheel_delta(4, 0.0, 100.0, 5);
        assert_eq!(rows, 4);
        assert_eq!(accum, 0.0);
    }

    fn wheel_app(lines: usize, expanded: bool) -> App {
        let mut app = App::new();
        app.add_message::<MouseWheel>()
            .add_message::<kuluu_render_core::audio_state::SfxEvent>()
            .init_resource::<SceneState>()
            .init_resource::<HudSettings>()
            .init_resource::<ActiveChatTab>()
            .init_resource::<ChatScroll>()
            .init_resource::<BattleScroll>()
            .init_resource::<DebugScroll>()
            .init_resource::<ChatScrollAccum>()
            .init_resource::<BattleScrollAccum>()
            .init_resource::<DebugScrollAccum>()
            .init_resource::<MousePointer>()
            .insert_resource(kuluu_render_core::audio_state::SystemSfxTable::reference_baseline())
            .insert_resource(InputMode::PassiveCursor(
                kuluu_render_ui::input_mode::PassiveCursorState {
                    chat_expanded: expanded,
                    ..kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat()
                },
            ))
            .add_systems(Update, chat_wheel_scroll_system);
        for i in 0..lines {
            app.world_mut()
                .resource_mut::<SceneState>()
                .snapshot
                .chat
                .push(ChatLine {
                    channel: ChatChannel::Say,
                    text: format!("line {i}"),
                    ..default()
                });
        }
        app
    }

    fn notch(app: &mut App, unit: MouseScrollUnit, y: f32) -> usize {
        app.world_mut().write_message(MouseWheel {
            unit,
            x: 0.0,
            y,
            window: Entity::PLACEHOLDER,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
        app.update();
        app.world().resource::<ChatScroll>().rows
    }

    fn sounds(app: &mut App) -> usize {
        app.world_mut()
            .resource_mut::<Messages<kuluu_render_core::audio_state::SfxEvent>>()
            .drain()
            .count()
    }

    #[test]
    fn one_line_notch_moves_the_full_log_two_rows_and_three_move_six() {
        let mut app = wheel_app(60, true);
        assert_eq!(notch(&mut app, MouseScrollUnit::Line, 1.0), 2);
        assert_eq!(notch(&mut app, MouseScrollUnit::Line, -1.0), 0);
        assert_eq!(notch(&mut app, MouseScrollUnit::Line, 3.0), 6);
        assert_eq!(notch(&mut app, MouseScrollUnit::Line, -3.0), 0);
    }

    #[test]
    fn each_successful_step_plays_the_cursor_sound() {
        let mut app = wheel_app(60, true);
        notch(&mut app, MouseScrollUnit::Line, 1.0);
        assert_eq!(sounds(&mut app), 2);
    }

    #[test]
    fn a_down_notch_at_the_newest_row_is_silent() {
        let mut app = wheel_app(60, true);
        assert_eq!(notch(&mut app, MouseScrollUnit::Line, -1.0), 0);
        assert_eq!(sounds(&mut app), 0);
    }

    #[test]
    fn an_up_notch_at_the_oldest_row_is_a_silent_no_op() {
        let mut app = wheel_app(EXPANDED_ROWS + 1, true);
        assert_eq!(notch(&mut app, MouseScrollUnit::Line, 1.0), 1);
        sounds(&mut app);
        assert_eq!(notch(&mut app, MouseScrollUnit::Line, 1.0), 1);
        assert_eq!(sounds(&mut app), 0);
    }

    #[test]
    fn the_baseline_compact_log_ignores_the_wheel() {
        let mut app = wheel_app(60, false);
        assert_eq!(notch(&mut app, MouseScrollUnit::Line, 5.0), 0);
        assert_eq!(sounds(&mut app), 0);
    }

    #[test]
    fn a_pixel_stream_gives_one_row_per_half_notch_and_carries_fractions() {
        let step = WHEEL_PIXELS_PER_NOTCH / 2.0;
        let mut app = wheel_app(60, true);
        for _ in 0..4 {
            notch(&mut app, MouseScrollUnit::Pixel, step / 4.0);
        }
        assert_eq!(app.world().resource::<ChatScroll>().rows, 1);
        assert_eq!(notch(&mut app, MouseScrollUnit::Pixel, step * 3.0), 4);
    }

    #[test]
    fn the_walk_never_leaves_the_log() {
        assert_eq!(full_log_wheel_walk(0, 2, 100), (2, 2));
        assert_eq!(full_log_wheel_walk(1, -5, 100), (0, 1));
        assert_eq!(full_log_wheel_walk(0, 3, EXPANDED_ROWS), (0, 0));
    }

    #[test]
    fn empty_buffer_is_noop() {
        assert_eq!(apply_wheel_delta(0, 0.0, 1.0, 0), (0, 0.0));
        assert_eq!(apply_wheel_delta(0, 0.0, -1.0, 0), (0, 0.0));
    }

    /// Steps a decay at 60 Hz from `from` to `to` seconds.
    fn run(decay: &mut ChatPanelDecay, cap: usize, from: f32, to: f32) {
        let dt = 1.0 / 60.0;
        let mut now = from;
        while now < to {
            now += dt;
            decay.tick(cap, now, dt, |_| 1);
        }
    }

    /// The oldest row goes 5.1 s after the last line and then every 5.1 s;
    /// each removal takes 0.3 s; zero rows hides the log (kuluu-next-g54).
    #[test]
    fn a_dismissal_hides_the_oldest_line_and_restarts_the_interval() {
        let mut decay = ChatPanelDecay::default();
        decay.window.reactive = true;
        decay.lines_arrived(4, false, 8, 0.0);
        decay.tick(8, 1.0, 0.0, |_| 1);
        assert_eq!(decay.shown_rows, 4);
        decay.dismiss_oldest(1.0);
        decay.tick(8, 1.0, 0.0, |_| 1);
        assert_eq!(decay.shown_rows, 3);
        decay.tick(8, 1.1, 0.0, |_| 1);
        assert_eq!(decay.shown_rows, 3);

        decay.window.reactive = false;
        decay.dismiss_oldest(2.0);
        decay.tick(8, 2.0, 0.0, |_| 1);
        assert_eq!(decay.shown_rows, 8);
    }

    #[test]
    fn a_scroll_back_ends_with_the_full_log_and_with_the_log_cursor() {
        use kuluu_render_ui::input_mode::PassiveCursorState;
        let cursor = |chat_expanded| {
            InputMode::PassiveCursor(PassiveCursorState {
                chat_expanded,
                ..PassiveCursorState::fresh_chat()
            })
        };
        let mut app = App::new();
        app.init_resource::<ChatScroll>()
            .init_resource::<BattleScroll>()
            .init_resource::<DebugScroll>()
            .init_resource::<ChatScrollAccum>()
            .init_resource::<BattleScrollAccum>()
            .init_resource::<DebugScrollAccum>()
            .add_systems(Update, release_log_scroll);
        let mut step = |mode: InputMode, rows: Option<usize>| {
            app.insert_resource(mode);
            if let Some(rows) = rows {
                app.world_mut().resource_mut::<ChatScroll>().rows = rows;
            }
            app.update();
            app.world().resource::<ChatScroll>().rows
        };
        assert_eq!(step(cursor(true), Some(3)), 3, "the open full log keeps it");
        assert_eq!(step(cursor(false), None), 0, "closing the full log");
        assert_eq!(
            step(cursor(false), Some(2)),
            2,
            "the compact cursor keeps it"
        );
        assert_eq!(step(InputMode::World, None), 0, "the cursor leaves");
        assert_eq!(
            step(InputMode::World, Some(2)),
            2,
            "a scroll with no cursor, as the enhanced wheel makes, stays"
        );
    }

    #[test]
    fn each_interaction_alone_holds_the_log() {
        assert!(!LogInteraction::default().holds());
        for interaction in [
            LogInteraction {
                log_window: true,
                ..Default::default()
            },
            LogInteraction {
                scrolled: true,
                ..Default::default()
            },
            LogInteraction {
                expanded: true,
                ..Default::default()
            },
        ] {
            assert!(interaction.holds(), "{interaction:?}");
        }
    }

    #[test]
    fn the_log_frame_fades_after_the_last_row_and_with_the_next_one() {
        for steps in [5, 20] {
            let tick = |decay: &mut ChatPanelDecay, cap: usize, now: f32| {
                for _ in 0..steps {
                    decay.tick(cap, now, FRAME_FADE_SECS / 2.0 / steps as f32, |_| 1);
                }
                decay.frame_level
            };
            let near = |level: f32, want: f32| (level - want).abs() < 1e-3;
            let mut decay = ChatPanelDecay {
                frame_level: 1.0,
                ..ChatPanelDecay::default()
            };
            assert!(near(tick(&mut decay, 8, 0.0), 0.5), "{steps} steps");
            assert!(near(tick(&mut decay, 8, 0.0), 0.0));
            decay.lines_arrived(1, false, 8, 0.0);
            assert!(near(tick(&mut decay, 8, 0.0), 0.5));
            assert_eq!(tick(&mut decay, 0, 0.0), 0.0, "no room for a row");
        }
    }

    #[test]
    fn idle_log_drops_one_row_per_interval_until_hidden() {
        let mut decay = ChatPanelDecay::default();
        decay.lines_arrived(3, false, 8, 0.0);
        run(&mut decay, 8, 0.0, 5.0);
        assert_eq!((decay.shown_rows, decay.drawn_lines), (3, 3.0));
        run(&mut decay, 8, 5.0, 5.25);
        assert_eq!(decay.shown_rows, 2);
        assert!(decay.drawn_lines > 2.0 && decay.drawn_lines < 3.0);
        run(&mut decay, 8, 5.25, 5.5);
        assert_eq!(decay.drawn_lines, 2.0);
        run(&mut decay, 8, 5.5, 10.0);
        assert_eq!(decay.shown_rows, 2);
        run(&mut decay, 8, 10.0, 15.7);
        assert_eq!((decay.shown_rows, decay.drawn_lines), (0, 0.0));
    }

    #[test]
    fn zone_entry_opens_the_whole_window_once_then_rows_idle_out() {
        let mut decay = ChatPanelDecay::default();
        let entry = |generation| {
            ZoneEntry::current(&SceneSnapshot {
                stage: Stage::InZone,
                zone_id: Some(235),
                zone_generation: generation,
                ..Default::default()
            })
            .expect("in zone")
        };
        decay.zone_entered(entry(4), 10, 0.0);
        run(&mut decay, 10, 0.0, 5.0);
        assert_eq!(decay.shown_rows, 10, "an empty log still opens fully");
        decay.zone_entered(entry(4), 10, 5.0);
        run(&mut decay, 10, 5.0, 5.2);
        assert_eq!(decay.shown_rows, 9, "the same entry does not hold again");
        run(&mut decay, 10, 5.2, 30.0);
        decay.zone_entered(entry(5), 10, 30.0);
        assert_eq!(decay.shown_rows, 10);
    }

    /// A Hold line stays twice as long: the reference showed 10 s against 5 s.
    #[test]
    fn a_hold_line_waits_twice_as_long_for_its_first_drop() {
        let mut decay = ChatPanelDecay::default();
        decay.lines_arrived(1, true, 8, 0.0);
        run(&mut decay, 8, 0.0, 9.5);
        assert_eq!(decay.shown_rows, 1);
        run(&mut decay, 8, 9.5, 10.5);
        assert_eq!(decay.shown_rows, 0);
    }

    /// The row cap of the default collapsed bar keeps all of six Hold lines.
    #[test]
    fn six_hold_lines_keep_six_rows() {
        let row_px = [FALLBACK_ROW_PX; EXPANDED_ROWS];
        let max_lines = LogWindowSettings::default().max_lines;
        let cap = rows_that_fit(&row_px, panel_max_height_px(max_lines) - PANEL_CHROME_PX);
        let mut decay = ChatPanelDecay::default();
        decay.window.reactive = true;
        for line in 0..6 {
            decay.lines_arrived(1, true, cap, 0.1 * line as f32);
        }
        run(&mut decay, cap, 0.5, 9.5);
        assert_eq!((decay.shown_rows, decay.drawn_lines), (6, 6.0));
    }

    #[test]
    fn a_later_line_keeps_the_longer_wait_and_ignores_its_own_hold() {
        let first_drop = |first_held: bool, second_held: bool| {
            let mut decay = ChatPanelDecay::default();
            let interval = decay.window.secs_per_row();
            decay.lines_arrived(1, first_held, 8, 0.0);
            decay.lines_arrived(1, second_held, 8, 1.0);
            decay.next_drop_secs - interval
        };
        let interval = ChatPanelDecay::default().window.secs_per_row();
        assert_eq!(first_drop(false, true), 1.0);
        assert_eq!(first_drop(true, false), interval);
        assert_eq!(first_drop(true, true), interval);
    }

    #[test]
    fn a_new_line_restarts_the_timer_and_adds_a_row() {
        let mut decay = ChatPanelDecay::default();
        decay.lines_arrived(1, false, 8, 0.0);
        run(&mut decay, 8, 0.0, 4.0);
        decay.lines_arrived(1, false, 8, 4.0);
        run(&mut decay, 8, 4.0, 9.0);
        assert_eq!(
            decay.shown_rows, 2,
            "no removal until 5.1 s after the last line"
        );
        run(&mut decay, 8, 9.0, 9.2);
        assert_eq!(decay.shown_rows, 1);
    }

    #[test]
    fn one_new_line_slides_a_shown_log_open() {
        let mut decay = ChatPanelDecay::default();
        decay.lines_arrived(3, false, 8, 0.0);
        run(&mut decay, 8, 0.0, 0.1);
        decay.lines_arrived(1, false, 8, 0.1);
        decay.tick(8, 0.1, ROW_STEP_SECS / 2.0, |_| 1);
        assert!(decay.drawn_lines > 3.0 && decay.drawn_lines < 4.0);
        decay.tick(8, 0.1, ROW_STEP_SECS, |_| 1);
        assert_eq!(decay.drawn_lines, 4.0);
    }

    /// A panel that has drawn once, so later lines queue.
    fn drawn_panel() -> ChatPanelDecay {
        let settings = LogWindowSettings::default();
        let mut decay = ChatPanelDecay::default();
        decay.view(
            ChatLogSettings::default().panel_view(ChatKind::Social, ChatLayout::default()),
            8,
            0.0,
        );
        assert_eq!(decay.window, settings);
        decay
    }

    #[test]
    fn lines_added_together_enter_one_at_a_time() {
        let dt = 1.0 / 60.0;
        let mut decay = drawn_panel();
        assert_eq!(
            decay.queue_lines(2, dt, false),
            1,
            "the first enters at once"
        );
        let mut frames = 1;
        while decay.queue_lines(0, dt, false) == 0 {
            frames += 1;
        }
        assert!((19..=21).contains(&frames), "20/60 s later: {frames}");
        assert_eq!(decay.waiting, 0);
    }

    #[test]
    fn the_wait_between_lines_is_time_not_frames() {
        for fps in [15_u32, 30, 60, 144] {
            let dt = 1.0 / fps as f32;
            let mut decay = drawn_panel();
            assert_eq!(decay.queue_lines(2, dt, false), 1, "{fps}");
            let mut frames = 1;
            while decay.queue_lines(0, dt, false) == 0 {
                frames += 1;
            }
            let secs = frames as f32 * dt;
            assert!(
                (LINE_SCROLL_SECS - 1e-3..=LINE_SCROLL_SECS + dt + 1e-3).contains(&secs),
                "{fps} FPS waited {secs}"
            );
        }
    }

    #[test]
    fn a_single_line_enters_on_its_own_frame() {
        let mut decay = drawn_panel();
        assert_eq!(decay.queue_lines(1, 1.0 / 144.0, false), 1);
        assert_eq!(decay.queue_lines(1, 0.5, false), 1);
    }

    #[test]
    fn a_long_queue_hurries_and_a_very_long_one_enters_at_once() {
        let dt = 1.0 / 60.0;
        let mut decay = drawn_panel();
        let mut entered = decay.queue_lines(10, dt, false);
        for _ in 0..5 {
            entered += decay.queue_lines(0, dt, false);
        }
        assert_eq!(entered, 6, "one line a frame while more than four wait");
        assert_eq!(drawn_panel().queue_lines(65, dt, false), 65);
        assert_eq!(drawn_panel().queue_lines(3, dt, true), 3);
        assert_eq!(ChatPanelDecay::default().queue_lines(3, dt, false), 3);
    }

    #[test]
    fn a_wrapped_row_hides_one_text_line_per_interval() {
        let mut decay = ChatPanelDecay::default();
        let two_lines = |slot: usize| if slot == 0 { 2 } else { 1 };
        decay.lines_arrived(1, false, 8, 0.0);
        let at = |decay: &mut ChatPanelDecay, from: f32, to: f32| {
            let mut now = from;
            while now < to {
                now += 0.05;
                decay.tick(8, now, 0.05, two_lines);
            }
        };
        at(&mut decay, 0.0, 4.9);
        assert_eq!((decay.shown_rows, decay.drawn_lines), (1, 2.0));
        at(&mut decay, 4.9, 6.0);
        assert_eq!((decay.shown_rows, decay.hidden_lines), (1, 1));
        assert_eq!(decay.drawn_lines, 1.0, "one of the two lines stays");
        at(&mut decay, 6.0, 9.9);
        assert_eq!(decay.drawn_lines, 1.0);
        at(&mut decay, 9.9, 11.0);
        assert_eq!((decay.shown_rows, decay.drawn_lines), (0, 0.0));
    }

    #[test]
    fn a_new_line_does_not_take_the_height_of_the_wrapped_row_before_it() {
        let two_lines = 2.0 * FALLBACK_ROW_PX;
        let mut row_px = [two_lines, FALLBACK_ROW_PX, two_lines];
        shift_measured_rows(&mut row_px, 1);
        assert_eq!(row_px, [FALLBACK_ROW_PX, two_lines, FALLBACK_ROW_PX]);
        shift_measured_rows(&mut row_px, 5);
        assert_eq!(row_px, [FALLBACK_ROW_PX; 3]);
    }

    #[test]
    fn a_line_while_hidden_shows_one_row_and_a_burst_fills_to_the_cap() {
        let mut decay = ChatPanelDecay::default();
        decay.lines_arrived(1, false, 8, 0.0);
        run(&mut decay, 8, 0.0, 0.1);
        assert!(decay.drawn_lines > 0.0 && decay.drawn_lines < 1.0);
        run(&mut decay, 8, 0.1, 0.4);
        assert_eq!(decay.drawn_lines, 1.0);
        decay.lines_arrived(20, false, 8, 0.4);
        run(&mut decay, 8, 0.4, 0.5);
        assert_eq!(decay.drawn_lines, 8.0, "growth is immediate and capped");
    }

    #[test]
    fn interaction_shows_every_row_that_fits() {
        let mut decay = ChatPanelDecay::default();
        decay.hold(8, 0.0);
        run(&mut decay, 8, 0.0, 1.0);
        assert_eq!(decay.drawn_lines, 8.0);
        run(&mut decay, 8, 1.0, 5.2);
        assert_eq!(decay.shown_rows, 7);
    }

    /// Line counting uses absolute history positions, so a full history
    /// (oldest lines evicted as new ones arrive) still reports new lines.
    #[test]
    fn new_lines_count_after_the_history_cap_evicts() {
        let no_holds = super::super::speaker_panel::SpeakerHolds::default();
        let mut state = SceneState::default();
        state.snapshot.chat = vec![drop_line(); 4].into();
        state.snapshot.chat_base_seq = 100;
        let seen = |server, toasts| ChatArrivals { server, toasts };
        let decay = ChatPanelDecay {
            seen: seen(102, 0),
            ..default()
        };
        assert_eq!(new_panel_lines(&state, &decay, &no_holds, |_| true).0, 2);
        assert_eq!(new_panel_lines(&state, &decay, &no_holds, |_| false).0, 0);

        state.push_local_toast(drop_line());
        let caught_up = ChatPanelDecay {
            seen: seen(104, 0),
            ..default()
        };
        assert_eq!(
            new_panel_lines(&state, &caught_up, &no_holds, |_| true).0,
            1
        );

        // A reset history (reconnect) counts nothing.
        let ahead = ChatPanelDecay {
            seen: seen(500, 1),
            ..default()
        };
        assert_eq!(new_panel_lines(&state, &ahead, &no_holds, |_| true).0, 0);
    }

    /// The glyph advance of the layout fixture, which has no typography plugin
    /// and so draws chat in the body face.
    fn fixture_advance_px() -> f32 {
        style::MONO_ADVANCE_EM * crate::hud::icon_cell::tests::body_px()
            + style::text_size::PROSE_TRACKING_PX
    }

    /// Rightmost drawn edge of the first text line of every chat row body,
    /// with the width of its row, both in logical pixels.
    fn first_line_right_edges(app: &mut App) -> Vec<(usize, f32, f32)> {
        let world = app.world_mut();
        let mut rows = world.query::<(&ChatRow, &Children, &ComputedNode)>();
        let mut bodies = world.query_filtered::<&bevy::text::TextLayoutInfo, With<ChatRowBody>>();
        let cell = fixture_advance_px();
        let mut out = Vec::new();
        for (row, children, node) in rows.iter(world) {
            for child in children.iter() {
                let Ok(info) = bodies.get(world, child) else {
                    continue;
                };
                let edge = info
                    .glyphs
                    .iter()
                    .filter(|glyph| glyph.line_index == 0)
                    .map(|glyph| glyph.position.x + cell / 2.0)
                    .fold(0.0_f32, f32::max);
                out.push((
                    row.slot,
                    edge / info.scale_factor.max(1.0),
                    node.size().x * node.inverse_scale_factor(),
                ));
            }
        }
        out
    }

    /// The reference breaks an unattributed event line (Home Point text,
    /// ref-sh16 h5) at the full row width; Kuluu used to reserve two cells at
    /// the right edge, which moved the break one word early. Each variant adds
    /// one more leading cell, so some break lands inside the old reserve.
    #[test]
    fn unattributed_lines_break_at_the_full_row_width_and_attributed_ones_keep_the_reserve() {
        let sentence = "use a home point to teleport to other home points.";
        let variants = |channel: ChatChannel, sender: &str| -> Vec<ChatLine> {
            (0..12)
                .map(|pad| ChatLine {
                    channel,
                    sender: sender.into(),
                    text: format!("{}{sentence}", "l".repeat(pad)),
                    ..default()
                })
                .collect()
        };
        let edges = |channel: ChatChannel, sender: &str| {
            let mut app = chat_layout_app();
            app.world_mut().spawn(ChatArea {
                panel_height: 600.0,
                horizontal: false,
            });
            app.world_mut().resource_mut::<SceneState>().snapshot.chat =
                variants(channel, sender).into();
            for _ in 0..60 {
                app.update();
            }
            first_line_right_edges(&mut app)
        };
        let reserve = CONTINUATION_INDENT_PX;
        // The space that ends a broken line hangs one cell past the wrap edge.
        let cell = fixture_advance_px();

        let event = edges(ChatChannel::ServerMessage, "");
        assert!(event.len() >= 10, "{event:?}");
        assert!(
            event
                .iter()
                .any(|&(_, edge, row)| edge > row - reserve + 1.0),
            "an event line never broke inside the former reserve: {event:?}"
        );
        assert!(
            event.iter().all(|&(_, edge, row)| edge <= row + cell),
            "{event:?}"
        );

        let say = edges(ChatChannel::Say, "Shadecheck");
        assert!(say.len() >= 10, "{say:?}");
        assert!(
            say.iter()
                .all(|&(_, edge, row)| edge <= row - reserve + cell),
            "an attributed line broke inside the reserve: {say:?}"
        );
    }

    /// The server's longest welcome line spans 746 px in the reference at 1280x720.
    #[test]
    fn a_log_line_lays_out_near_the_reference_width() {
        let line =
            "Please visit https://github.com/LandSandBoat/server for the latest information \
                    on the project.";
        let width = kuluu_render_ui::ui_font::list_text_width_px(line, style::text_size::BODY.pt())
            + style::text_size::PROSE_TRACKING_PX * line.chars().count() as f32;
        assert!((0.95..=1.05).contains(&(width / 746.0)), "{width}");
    }

    #[test]
    fn chat_rows_take_the_proportional_face_and_the_prose_tracking() {
        let mut app = chat_layout_app();
        app.world_mut().spawn(ChatArea {
            panel_height: 600.0,
            horizontal: false,
        });
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = vec![ChatLine {
            channel: ChatChannel::ServerMessage,
            text: "0".repeat(40),
            ..default()
        }]
        .into();
        for _ in 0..60 {
            app.update();
        }
        let world = app.world_mut();
        let mut spans = world.query_filtered::<&LetterSpacing, With<ChatRowSpan>>();
        assert!(spans.iter(world).count() > 0);
        assert!(spans.iter(world).all(|s| *s == chat_letter_spacing()));
        let mut bodies = world.query_filtered::<(
            &LetterSpacing,
            Has<crate::hud::typography::ProportionalFace>,
        ), With<ChatRowBody>>();
        assert!(bodies.iter(world).count() > 0);
        assert!(bodies
            .iter(world)
            .all(|(spacing, proportional)| *spacing == chat_letter_spacing() && proportional));
    }

    #[test]
    fn the_indent_reserve_keeps_one_line_rows_one_line_high() {
        let mut app = chat_layout_app();
        app.world_mut().spawn(ChatArea {
            panel_height: 600.0,
            horizontal: false,
        });
        let line = |text: &str| ChatLine {
            channel: ChatChannel::Say,
            text: text.into(),
            ..default()
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = vec![
            line("short"),
            line("A message that wraps across several lines in this narrow chat panel width."),
            line("short"),
        ]
        .into();
        for _ in 0..60 {
            app.update();
        }
        let world = app.world_mut();
        let mut rows = world.query::<(&ChatRow, &ComputedNode)>();
        let mut heights: Vec<(usize, f32)> = rows
            .iter(world)
            .filter(|(_, node)| node.size().y > 0.0)
            .map(|(row, node)| (row.slot, node.size().y))
            .collect();
        heights.sort_by_key(|(slot, _)| *slot);
        let heights: Vec<f32> = heights.into_iter().map(|(_, h)| h).collect();
        assert_eq!(heights.len(), 3);
        assert_eq!(heights[0], heights[2]);
        assert!(heights[1] >= 2.0 * heights[0]);
        assert!(heights[0] < 1.5 * FALLBACK_ROW_PX, "{heights:?}");
    }

    #[test]
    fn wrapped_event_dialogue_stays_inside_its_row() {
        let mut app = chat_layout_app();
        app.world_mut().spawn(ChatArea {
            panel_height: 600.0,
            horizontal: false,
        });
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = vec![ChatLine {
            channel: ChatChannel::GameMessage {
                log_mode: Some(EVENT_DIALOGUE_LOG_MODE),
            },
            text: "a ".repeat(400),
            ..default()
        }]
        .into();
        for _ in 0..60 {
            app.update();
        }
        let world = app.world_mut();
        let mut rows = world.query::<(&Children, &ComputedNode, &ChatRow)>();
        let mut bodies = world.query_filtered::<&TextLayoutInfo, With<ChatRowBody>>();
        let (children, node, _) = rows
            .iter(world)
            .find(|(.., row)| row.slot == EXPANDED_ROWS - 1)
            .expect("the newest row");
        let info = children
            .iter()
            .find_map(|child| bodies.get(world, child).ok())
            .expect("the row's text");
        let right = info
            .run_geometry
            .iter()
            .fold(0.0_f32, |right, run| right.max(run.bounds.max.x));
        assert!(info.run_geometry.len() > 1, "the line wraps");
        assert!(right <= node.size().x, "{right} > {}", node.size().x);
    }

    /// A row lays an element icon out as one cell, 16/9 of a digit, with the
    /// value against it, and keeps the height and baseline of a plain row.
    #[test]
    fn an_icon_row_is_one_cell_wide_and_keeps_the_row_box() {
        use crate::hud::icon_cell::tests::glyph_cell_left;
        use kuluu_render_ui::ui_font::ElementIcon;
        let mut app = chat_layout_app();
        app.world_mut().spawn(ChatArea {
            panel_height: 600.0,
            horizontal: false,
        });
        let fire = char::from_u32(u32::from(ffxi_dat::dmsg::ELEMENT_ICON_BASE)).unwrap();
        let line = |text: String| ChatLine {
            channel: ChatChannel::Say,
            text,
            ..default()
        };
        app.world_mut().resource_mut::<SceneState>().snapshot.chat =
            vec![line(format!("{fire}99")), line("..99".into())].into();
        for _ in 0..60 {
            app.update();
        }
        let world = app.world_mut();
        let mut rows = world.query::<(&ChatRow, &Children, &ComputedNode)>();
        let mut bodies = world.query_filtered::<&bevy::text::TextLayoutInfo, With<ChatRowBody>>();
        let mut laid_out = Vec::new();
        for (row, children, node) in rows.iter(world) {
            for child in children.iter() {
                if let Ok(info) = bodies.get(world, child) {
                    if !info.glyphs.is_empty() {
                        laid_out.push((row.slot, info.clone(), node.size().y));
                    }
                }
            }
        }
        laid_out.sort_by_key(|(_, info, _)| info.inline_boxes.len());
        let [(_, plain, plain_height), (_, icon, icon_height)] = &laid_out[..] else {
            panic!("{} rows", laid_out.len());
        };
        assert_eq!(icon_height, plain_height, "the row grew");
        assert_eq!((plain.inline_boxes.len(), icon.inline_boxes.len()), (0, 1));
        let cell = icon.inline_boxes[0].2;
        let digit = style::MONO_ADVANCE_EM * crate::hud::icon_cell::tests::body_px();
        assert!(
            (cell.width() - digit * ElementIcon::CELL_DIGITS).abs() < 0.6,
            "cell {cell:?} digit {digit}"
        );
        let value = glyph_cell_left(icon, 0);
        assert!((value.x - cell.max.x).abs() < 0.6, "{value} {cell:?}");
        let plain_value = glyph_cell_left(plain, 2);
        assert!((value.y - plain_value.y).abs() < 0.01, "the baseline moved");
    }

    /// On a later line of an indented message the icon shifts with its text.
    #[test]
    fn an_icon_on_a_continuation_line_is_indented_with_its_value() {
        use crate::hud::icon_cell::tests::glyph_cell_left;
        let mut app = chat_layout_app();
        app.world_mut().spawn(ChatArea {
            panel_height: 600.0,
            horizontal: false,
        });
        let fire = char::from_u32(u32::from(ffxi_dat::dmsg::ELEMENT_ICON_BASE)).unwrap();
        app.world_mut().resource_mut::<SceneState>().snapshot.chat = vec![ChatLine {
            channel: ChatChannel::Say,
            sender: "A".into(),
            text: format!("Total:\n{fire}99"),
            ..default()
        }]
        .into();
        for _ in 0..60 {
            app.update();
        }
        let world = app.world_mut();
        let mut bodies = world.query_filtered::<&bevy::text::TextLayoutInfo, With<ChatRowBody>>();
        let info = bodies
            .iter(world)
            .find(|info| !info.inline_boxes.is_empty())
            .expect("the icon row");
        let cell = info.inline_boxes[0].2;
        let value = info
            .glyphs
            .iter()
            .position(|glyph| glyph.line_index == 1)
            .expect("the value is on the second line");
        let value = glyph_cell_left(info, value);
        assert!((value.x - cell.max.x).abs() < 0.6, "{value} {cell:?}");
        assert!(cell.min.x >= CONTINUATION_INDENT_PX - 0.6, "{cell:?}");
    }

    /// Window 1 keeps its routed Say/Shout history while Log Window mode (F)
    /// holds both displayed windows, at 2 s and 27 s after the last line.
    /// After F releases, the reactive shrink stops at the Minimum lines floor.
    #[test]
    fn log_window_mode_holds_every_displayed_window_with_its_routed_history() {
        use crate::hud::chat_log_settings::{ChatLogSettings, LogRoute, LogWindow};
        use kuluu_render_core::hud_settings::ChatLayout;
        let mut app = chat_layout_app_with_panels(&[ChatKind::Battle, ChatKind::Social], |app| {
            app.init_resource::<ChatLogSettings>();
        });
        app.world_mut().resource_mut::<HudSettings>().chat_layout = ChatLayout::Vertical;
        let say = ChatChannel::Say;
        let shout = ChatChannel::Shout;
        let emote = ChatChannel::Emote;
        let window1 = LogRoute::new(
            |row| row.channels.contains(&say) || row.channels.contains(&shout),
            true,
        );
        let window2 = LogRoute::new(|row| row.channels.contains(&emote), false);
        app.world_mut().resource_mut::<ChatLogSettings>().routes = [window1, window2];
        let line = |channel, text: &str| ChatLine {
            channel,
            text: text.into(),
            ..default()
        };
        {
            let chat = &mut app.world_mut().resource_mut::<SceneState>().snapshot.chat;
            for i in 0..8 {
                chat.push(line(say, &format!("say {i}")));
            }
            for i in 0..2 {
                chat.push(line(shout, &format!("shout {i}")));
            }
            chat.push(line(emote, "emotes"));
            chat.push(line(ChatChannel::Tell, "tell"));
        }
        let decays = |app: &mut App| {
            let world = app.world_mut();
            let mut query = world.query::<(&ChatPanel, &ChatPanelDecay)>();
            let mut battle = None;
            let mut social = None;
            for (panel, decay) in query.iter(world) {
                match panel.kind {
                    ChatKind::Battle => battle = Some(*decay),
                    ChatKind::Social => social = Some(*decay),
                    ChatKind::Debug => {}
                }
            }
            (battle.unwrap(), social.unwrap())
        };
        // F (Log Window mode) is active by default in this fixture, with the
        // Social panel selected; both windows must stay held.
        for _ in 0..120 {
            app.update();
        }
        let (battle, social) = decays(&mut app);
        assert_eq!(
            battle.shown_rows, 10,
            "Window 1 keeps its ten routed rows at 2 s"
        );
        assert_eq!(battle.drawn_lines, 10.0);
        assert_eq!(social.shown_rows, 10, "Window 2 keeps its rows at 2 s");
        for _ in 0..1500 {
            app.update();
        }
        let (battle, social) = decays(&mut app);
        assert_eq!(
            battle.shown_rows, 10,
            "Window 1 still holds ten rows at 27 s"
        );
        assert_eq!(battle.drawn_lines, 10.0);
        assert_eq!(
            social.shown_rows, 10,
            "Window 2 still holds its rows at 27 s"
        );
        // Releasing F lets the shrink run; Window 1 stops at Minimum lines.
        app.world_mut().resource_mut::<ChatLogSettings>().windows[LogWindow::One.index()]
            .min_lines = 4;
        *app.world_mut().resource_mut::<InputMode>() = InputMode::World;
        // The settings edit redraws the window, then six rows drop about
        // every 5.1 s at the default Resize Time.
        for _ in 0..2100 {
            app.update();
        }
        let (battle, _) = decays(&mut app);
        assert_eq!(
            battle.shown_rows, 4,
            "reactive shrink honours the Minimum lines floor"
        );
        assert_eq!(battle.drawn_lines, 4.0);
    }

    fn line_on(channel: ChatChannel) -> ChatLine {
        ChatLine {
            channel,
            ..default()
        }
    }

    #[test]
    fn linkshell_messages_follow_the_font_colour_of_their_shell() {
        let edited = Color::srgb_u8(10, 20, 30);
        let palette = ChatPalette(vec![(ChatChannel::Linkshell, edited)]);
        for (mode, shell) in [
            (205, ChatChannel::Linkshell),
            (217, ChatChannel::Linkshell2),
        ] {
            let message = line_on(ChatChannel::GameMessage {
                log_mode: Some(mode),
            });
            let line = line_on(shell);
            for palette in [None, Some(&palette)] {
                assert_eq!(line_base(&message, palette), line_base(&line, palette));
                assert_eq!(
                    lit_base(&message, palette, true).map(|base| base.tint.0),
                    lit_base(&line, palette, true).map(|base| base.tint.0)
                );
            }
        }
    }

    #[test]
    fn a_faint_message_adds_its_grey_to_the_log_background() {
        let line = line_on(ChatChannel::GameMessage {
            log_mode: Some(GAME_MESSAGE_FAINT_LOG_MODE),
        });
        assert_eq!(
            lit_base(&line, None, true).map(|base| base.tint.0),
            Some([128, 128, 128])
        );
        assert_eq!(line_base(&line, None), Color::srgb_u8(168, 167, 181));
        let white = line_on(ChatChannel::GameMessage { log_mode: None });
        assert!(lit_base(&white, None, true).is_none());
    }

    #[test]
    fn a_recovery_line_adds_its_unclamped_row_colour_to_the_log_background() {
        for (mode, tint) in [(31, [192, 288, 384]), (43, [288, 384, 480])] {
            let line = line_on(ChatChannel::GameMessage {
                log_mode: Some(mode),
            });
            assert_eq!(
                lit_base(&line, None, true).map(|base| base.tint.0),
                Some(tint),
                "{mode}"
            );
        }
    }

    #[test]
    fn game_messages_take_the_colour_of_their_log_mode() {
        let plain = ChatChannel::GameMessage { log_mode: None };
        let faint = ChatChannel::GameMessage {
            log_mode: Some(GAME_MESSAGE_FAINT_LOG_MODE),
        };
        let refusal = ChatChannel::GameMessage {
            log_mode: Some(123),
        };
        let unobserved = ChatChannel::GameMessage {
            log_mode: Some(250),
        };
        assert_eq!(channel_color(plain), Color::WHITE);
        let greeting = ChatChannel::GameMessage {
            log_mode: Some(142),
        };
        let time_left = ChatChannel::GameMessage {
            log_mode: Some(209),
        };
        assert_eq!(channel_color(greeting), Color::WHITE);
        let resist = |mode| {
            channel_color(ChatChannel::GameMessage {
                log_mode: Some(mode),
            })
        };
        assert_eq!(resist(59), Color::WHITE);
        assert_eq!(resist(69), OTHERS_RESIST_COLOR);
        // A mode with no measured colour takes its row's default levels.
        for (mode, levels) in [
            (31, [24, 36, 48]),
            (34, [36, 48, 60]),
            (65, [32, 32, 32]),
            (100, [32, 32, 4]),
            (105, [32, 32, 4]),
            (110, [32, 32, 4]),
            (112, [32, 32, 32]),
            (114, [28, 28, 28]),
        ] {
            assert_eq!(
                resist(mode),
                crate::hud::config_submenu::unclamped_level_color(levels),
                "{mode}"
            );
        }
        // The event overlap warning (mode 191) draws white like event dialogue.
        assert_eq!(
            channel_color(ChatChannel::GameMessage {
                log_mode: Some(191)
            }),
            Color::WHITE
        );
        assert_eq!(channel_color(time_left), SERVER_MESSAGE_TEXT_COLOR);
        assert_eq!(channel_color(faint), FAINT_GAME_MESSAGE_COLOR);
        assert_eq!(channel_color(refusal), REFUSAL_MESSAGE_COLOR);
        assert_eq!(
            channel_color(unobserved),
            channel_color(ChatChannel::System)
        );
        for channel in [plain, faint, refusal, unobserved] {
            assert_eq!(format_chat_line(channel, "", "text"), "text");
            assert_eq!(
                ChatKind::Social.accepts(channel),
                ChatKind::Social.accepts(ChatChannel::System)
            );
            assert_eq!(
                ChatKind::Battle.accepts(channel),
                ChatKind::Battle.accepts(ChatChannel::System)
            );
        }
    }

    #[test]
    fn the_full_screen_log_takes_the_focus_fill_without_the_mark() {
        let mut app = chat_layout_app();
        app.insert_resource(InputMode::PassiveCursor(
            kuluu_render_ui::input_mode::PassiveCursorState {
                chat_expanded: true,
                ..kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat()
            },
        ));
        app.update();
        let world = app.world_mut();
        let chrome = world
            .query_filtered::<&PanelChrome, With<ChatPanel>>()
            .single(world)
            .unwrap();
        assert!(chrome.draws_like(&PanelChrome::CHAT_LOG_FOCUSED));
        let mark = world
            .query_filtered::<&Visibility, With<FocusMark>>()
            .single(world)
            .unwrap();
        assert_eq!(*mark, Visibility::Hidden);
    }

    #[test]
    fn the_full_screen_log_loses_the_focus_fill_under_the_link_menu() {
        let mut app = chat_layout_app();
        let mut fill_with = |link_menu| {
            app.insert_resource(InputMode::PassiveCursor(
                kuluu_render_ui::input_mode::PassiveCursorState {
                    chat_expanded: true,
                    link_menu,
                    ..kuluu_render_ui::input_mode::PassiveCursorState::fresh_chat()
                },
            ));
            app.update();
            let world = app.world_mut();
            *world
                .query_filtered::<&PanelChrome, With<ChatPanel>>()
                .single(world)
                .unwrap()
        };
        assert!(fill_with(None).draws_like(&PanelChrome::CHAT_LOG_FOCUSED));
        assert!(fill_with(Some(0)).draws_like(&PanelChrome::CHAT_LOG));
        assert!(fill_with(None).draws_like(&PanelChrome::CHAT_LOG_FOCUSED));
    }

    /// Log Window mode gives the compact log the held fill and its corner mark,
    /// and both go when the mode ends.
    #[test]
    fn a_held_compact_log_takes_the_focus_fill_and_mark() {
        let mut app = chat_layout_app();
        let look = |app: &mut App| {
            let world = app.world_mut();
            let chrome = *world
                .query_filtered::<&PanelChrome, With<ChatPanel>>()
                .single(world)
                .unwrap();
            let mark = *world
                .query_filtered::<&Visibility, With<FocusMark>>()
                .single(world)
                .unwrap();
            (chrome, mark)
        };
        app.update();
        let (chrome, mark) = look(&mut app);
        assert!(chrome.draws_like(&PanelChrome::CHAT_LOG_FOCUSED));
        assert_eq!(mark, Visibility::Inherited);

        app.insert_resource(InputMode::World);
        app.update();
        let (chrome, mark) = look(&mut app);
        assert!(chrome.draws_like(&PanelChrome::CHAT_LOG));
        assert_eq!(mark, Visibility::Hidden);
    }
}
