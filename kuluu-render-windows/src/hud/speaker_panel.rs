//! The speaker panel of the chat log: a Chat Filters Hold line that scrolls
//! out of a full log reappears at the top of the log frame, above a rule.
//!
//! Observed in the reference (docs/speaker-panel-paired-observations-20261202.json):
//! - Only a channel whose Chat Filters row is Hold promotes. The line shows
//!   in the log as usual and is promoted when a full log would scroll it out.
//! - A pinned row keeps the channel colour and sender format of the log row.
//! - The pinned rows sit between the log window's top rule and one lower rule,
//!   with no side borders and no fill of their own
//!   (docs/ui-flat-box-observations-implement-084c-w136-20261224.json).
//! - The panel covers log rows: pinned and log rows together stay at the window's maximum lines,
//!   and the log shows its own row count again when the last pinned row expires
//!   (docs/stale-different-rows-recheck-implement-b978-w12-20261222.json, Window 2 idle shrink).
//! - At most [`SPEAKER_MAX_ROWS`] rows show, newest at the bottom; the oldest
//!   is dropped. The cap was observed at a 10-line window only. Whether it
//!   scales with the window lines is unobserved.
//! - A line lives one Resize Time interval from its arrival, also while it is
//!   still in the log. A line that outlives the log window shows no panel row.
//! - While a row shows, the log's idle shrink does not run.
//! - The full log and a zone entry close the panel.
//!
//! The same node holds a waited message that new rows pushed to the top of a
//! full log, above any speaker rows, as a window of its own; the log's chrome
//! starts below it (docs/charts/chat-waited-message-box.md). Its order among
//! speaker rows is not observed.
//!
//! [`SpeakerPanel`] holds the per-panel state. Its systems run before
//! [`update_chat_panel`](super::chat_panel::update_chat_panel), which reads
//! [`SpeakerPanel::reserved_px`] to take the rows from the log.

use bevy::prelude::*;
use bevy::text::LineHeight;
use kuluu_snapshot::{ChatChannel, ChatLine};

use super::chat_log_settings::ChatLogSettings;
use super::chat_panel::{
    continuation_indent_px, line_runs, page_row, row_reserve_px, sync_row_spans, ActiveChatTab,
    ChatPaint, ChatPanel, ChatPanelDecay, ChatRowSpan, ChatSpanItem, ZoneEntry,
};
use super::chrome::{panel_frame, ChromeTopInset, PanelChrome};
use super::config_page::ConfigFieldValuesExt;
use super::config_page::{ConfigFieldValues, ConfigKey, STATE_HOLD, STATE_MASK};
use super::style::{self, theme};
use kuluu_render_core::hud_settings::HudSettings;
use kuluu_render_core::snapshot::{ChatArrivals, SceneState};
use kuluu_render_ui::entity_typography::ContinuationLineIndent;
use kuluu_render_ui::input_mode::{InputMode, PassiveCursorFocus};

/// Most pinned rows the panel shows.
pub const SPEAKER_MAX_ROWS: usize = 4;

const ROW_PX: f32 = 16.0;
/// Puts a pinned row's text in the column of the log rows below it.
const FRAME_PADDING: style::Length = style::Length::points(4.0);
/// The waited message's window reaches over the frame's padding and the panel's border, so
/// its edges meet the log window's.
const WAITED_BLEED: style::Length = style::Length::points(-5.0);
/// Panel chrome inside the waited message's window above its text, and its shared rule.
const WAITED_CHROME_PX: f32 = 3.0;

/// The Chat Filters row key of each channel that has a Hold state.
const HOLD_KEYS: [(ChatChannel, ConfigKey); 10] = [
    (ChatChannel::Say, ConfigKey::new("chat_filter_say")),
    (ChatChannel::Shout, ConfigKey::new("chat_filter_shout")),
    (ChatChannel::Tell, ConfigKey::CHAT_FILTER_TELL),
    (ChatChannel::Party, ConfigKey::new("chat_filter_party")),
    (
        ChatChannel::Linkshell,
        ConfigKey::new("chat_filter_linkshell"),
    ),
    (
        ChatChannel::Linkshell2,
        ConfigKey::new("chat_filter_linkshell_2"),
    ),
    (ChatChannel::Emote, ConfigKey::new("chat_filter_emotes")),
    (ChatChannel::Unity, ConfigKey::new("chat_filter_unity")),
    (ChatChannel::AssistJ, ConfigKey::new("chat_filter_assist_j")),
    (ChatChannel::AssistE, ConfigKey::new("chat_filter_assist_e")),
];

/// The channels whose Chat Filters row is Hold.
#[derive(Resource, Debug, Default, Clone, PartialEq, Eq)]
pub struct SpeakerHolds(Vec<ChatChannel>);

impl SpeakerHolds {
    pub fn from_values(values: &ConfigFieldValues) -> Self {
        Self(
            HOLD_KEYS
                .iter()
                .filter(|(_, key)| values.get(*key) & STATE_MASK == STATE_HOLD)
                .map(|(channel, _)| *channel)
                .collect(),
        )
    }

    pub fn holds(&self, channel: ChatChannel) -> bool {
        self.0.contains(&channel)
    }
}

#[derive(Debug, Clone)]
struct Entry {
    line: ChatLine,
    expires: f32,
    /// Accepted lines that arrived after this one.
    newer: usize,
}

/// A panel's held lines. Pure state: the systems feed it arrivals and time.
#[derive(Debug, Default, Clone)]
pub struct SpeakerLog {
    pending: Vec<Entry>,
    shown: Vec<Entry>,
}

impl SpeakerLog {
    /// A line the panel's log printed. Every held line still in the log ages by
    /// one row; a held line becomes pending with `lifetime` seconds to live.
    pub fn arrive(&mut self, line: &ChatLine, held: bool, now: f32, lifetime: f32) {
        for entry in &mut self.pending {
            entry.newer += 1;
        }
        if held {
            self.pending.push(Entry {
                line: line.clone(),
                expires: now + lifetime,
                newer: 0,
            });
        }
    }

    /// Drops expired lines, then promotes each pending line that a full log of
    /// `log_rows` rows, less the rows the panel holds, no longer shows.
    pub fn tick(&mut self, now: f32, log_rows: usize) {
        self.pending.retain(|e| now < e.expires);
        self.shown.retain(|e| now < e.expires);
        while let Some(first) = self.pending.first() {
            let visible = log_rows.saturating_sub(self.shown.len());
            if first.newer < visible {
                break;
            }
            let entry = self.pending.remove(0);
            self.shown.push(entry);
            if self.shown.len() > SPEAKER_MAX_ROWS {
                self.shown.remove(0);
            }
        }
    }

    /// Pinned rows, oldest first.
    pub fn rows(&self) -> impl Iterator<Item = &ChatLine> {
        self.shown.iter().map(|e| &e.line)
    }

    pub fn is_live(&self) -> bool {
        !self.shown.is_empty()
    }

    pub fn clear(&mut self) {
        self.pending.clear();
        self.shown.clear();
    }
}

/// A chat panel's speaker panel state. [`reserved_px`](Self::reserved_px) is
/// the height the pinned rows take from the log frame.
#[derive(Component, Debug, Default, Clone)]
pub struct SpeakerPanel {
    log: SpeakerLog,
    seen: ChatArrivals,
    seen_zone_entry: Option<ZoneEntry>,
    /// Height of the pinned rows and their rule as laid out; zero while none show.
    pub reserved_px: f32,
}

impl SpeakerPanel {
    /// The height of the pinned rows without their rule.
    pub fn rows_px(&self) -> f32 {
        (self.reserved_px - style::space::LOG_DIVIDER.pt()).max(0.0)
    }
}

/// The ruled frame that holds the pinned rows, absolute at the top of the
/// chat panel.
#[derive(Component)]
pub(crate) struct SpeakerFrame;

#[derive(Component)]
pub(crate) struct SpeakerRow {
    slot: usize,
}

/// The window of a pinned waited message.
#[derive(Component)]
pub(crate) struct WaitedRow;

/// A pinned row's text root. Its Font Colors runs draw on the byte-space path.
#[derive(Component)]
#[require(kuluu_render_ui::byte_space_ui::ByteSpaceUiText)]
pub(crate) struct SpeakerRowBody;

/// Spawns the pinned-row frame as a child of a chat panel.
pub(crate) fn spawn_frame(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            SpeakerFrame,
            Node {
                position_type: PositionType::Absolute,
                top: Val::ZERO,
                left: Val::ZERO,
                right: Val::ZERO,
                display: Display::None,
                flex_direction: FlexDirection::Column,
                border: UiRect::bottom(style::space::LOG_DIVIDER.val()),
                padding: UiRect::horizontal(FRAME_PADDING.val()),
                overflow: Overflow::clip(),
                ..default()
            },
            BorderColor::all(theme::LOG_DIVIDER),
        ))
        .with_children(|frame| {
            frame
                .spawn((
                    WaitedRow,
                    panel_frame(PanelChrome::CHAT_LOG),
                    Node {
                        flex_shrink: 0.0,
                        display: Display::None,
                        // The log window's border and padding, without its bottom padding.
                        border: UiRect::all(super::chat_panel::PANEL_BORDER.val()),
                        padding: UiRect::new(
                            FRAME_PADDING.val(),
                            FRAME_PADDING.val(),
                            style::Length::points(2.0).val(),
                            Val::ZERO,
                        ),
                        margin: UiRect::new(
                            WAITED_BLEED.val(),
                            WAITED_BLEED.val(),
                            style::Length::points(-1.0).val(),
                            style::Length::points(-2.0).val(),
                        ),
                        ..default()
                    },
                ))
                .with_children(|row| {
                    row.spawn((
                        SpeakerRowBody,
                        Text::new(""),
                        TextLayout {
                            linebreak: LineBreak::WordOrCharacter,
                            ..default()
                        },
                        Node {
                            max_width: Val::Percent(100.0),
                            ..default()
                        },
                        ContinuationLineIndent(0.0),
                        style::text_font(style::text_size::BODY),
                        crate::hud::typography::ProportionalFace,
                        LineHeight::Px(ROW_PX),
                        super::chat_panel::chat_letter_spacing(),
                        TextColor(theme::TEXT),
                    ));
                });
            for slot in 0..SPEAKER_MAX_ROWS {
                frame
                    .spawn((
                        SpeakerRow { slot },
                        Node {
                            width: Val::Percent(100.0),
                            flex_shrink: 0.0,
                            display: Display::None,
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        row.spawn((
                            SpeakerRowBody,
                            Text::new(""),
                            TextLayout {
                                linebreak: LineBreak::WordOrCharacter,
                                ..default()
                            },
                            Node {
                                max_width: Val::Percent(100.0),
                                ..default()
                            },
                            style::text_font(style::text_size::BODY),
                            crate::hud::typography::ProportionalFace,
                            LineHeight::Px(ROW_PX),
                            super::chat_panel::chat_letter_spacing(),
                            TextColor(theme::TEXT),
                        ));
                    });
            }
        });
}

/// Follows the Chat Filters rows into [`SpeakerHolds`].
pub fn follow_speaker_holds(
    values: Option<Res<ConfigFieldValues>>,
    mut holds: ResMut<SpeakerHolds>,
) {
    if let Some(values) = values.filter(|v| v.is_changed()) {
        holds.set_if_neq(SpeakerHolds::from_values(&values));
    }
}

/// Feeds each panel its arrivals, clears it on the full log or a zone entry,
/// promotes lines, and keeps the log's idle shrink off while rows show.
pub fn update_speaker_panel(
    time: Res<Time>,
    state: Res<SceneState>,
    mode: Res<InputMode>,
    active: Res<ActiveChatTab>,
    holds: Res<SpeakerHolds>,
    (hud, log_settings): (Res<HudSettings>, Option<Res<ChatLogSettings>>),
    mut panels: Query<(&ChatPanel, &mut SpeakerPanel, &mut ChatPanelDecay)>,
) {
    let now = time.elapsed_secs();
    let log = log_settings.as_deref().copied().unwrap_or_default();
    for (panel, mut speaker, mut decay) in &mut panels {
        let view = log.panel_view(panel.kind, hud.chat_layout);
        let lifetime = view.settings.secs_per_row();
        let full_log = mode.passive_cursor().is_some_and(|s| {
            s.chat_expanded
                && matches!(s.focus, PassiveCursorFocus::Chat)
                && panel.kind
                    == super::log_view::full_log_kind(s.full_log_tab, hud.chat_layout, active.0)
        });
        let entry = ZoneEntry::current(&state.snapshot);
        if full_log || (entry.is_some() && entry != speaker.seen_zone_entry) {
            speaker.log.clear();
        }
        if entry.is_some() {
            speaker.seen_zone_entry = entry;
        }

        for line in state.lines_since(speaker.seen) {
            let accepted = log.panel_accepts(panel.kind, line.channel, hud.chat_layout)
                && kuluu_render_core::snapshot::chat_line_visible(line.channel, hud.debug_chat);
            if accepted && !full_log {
                speaker
                    .log
                    .arrive(line, holds.holds(line.channel), now, lifetime);
            }
        }
        speaker.seen = state.chat_arrivals();

        if full_log {
            speaker.log.clear();
        } else {
            let waited_lines = decay.pinned.map_or(0, |pin| pin.lines);
            let log_rows = usize::from(view.settings.max_lines).saturating_sub(waited_lines);
            speaker.log.tick(now, log_rows);
        }
        if speaker.log.is_live() {
            decay.keep(now);
        }
    }
}

/// The text of a pinned waited message's row.
type WaitedBodies<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static Children>,
        &'static mut ContinuationLineIndent,
        &'static mut Node,
    ),
    (
        With<SpeakerRowBody>,
        Without<WaitedRow>,
        Without<SpeakerRow>,
        Without<SpeakerFrame>,
    ),
>;

/// Draws the pinned rows and measures the height they take.
pub(crate) fn present_speaker_panel(
    mut commands: Commands,
    paint: ChatPaint,
    state: Res<SceneState>,
    mut panels: Query<
        (
            &mut SpeakerPanel,
            &ChatPanelDecay,
            &mut ChromeTopInset,
            &Children,
        ),
        With<ChatPanel>,
    >,
    mut frames: Query<(&ComputedNode, &mut Node, &Children), With<SpeakerFrame>>,
    mut rows: Query<(&SpeakerRow, &Children, &mut Node), Without<SpeakerFrame>>,
    bodies: Query<Option<&Children>, With<SpeakerRowBody>>,
    mut waited_rows: Query<
        (&Children, &mut Node),
        (With<WaitedRow>, Without<SpeakerRow>, Without<SpeakerFrame>),
    >,
    mut waited_bodies: WaitedBodies,
    mut spans: Query<ChatSpanItem, With<ChatRowSpan>>,
) {
    for (mut speaker, decay, mut inset, panel_children) in &mut panels {
        let Some(frame) = panel_children.iter().find(|child| frames.contains(*child)) else {
            continue;
        };
        let Ok((computed, mut frame_node, frame_children)) = frames.get_mut(frame) else {
            continue;
        };
        let lines: Vec<&ChatLine> = speaker.log.rows().collect();
        // The full log draws the message in place.
        let pin = decay.pinned.filter(|_| !decay.interaction.expanded);
        let waited = pin.and_then(|pin| {
            let index = pin.seq.checked_sub(state.snapshot.chat_base_seq)?;
            let line = state.snapshot.chat.get(usize::try_from(index).ok()?)?;
            Some((line, pin.lines))
        });
        let want_display = if lines.is_empty() && waited.is_none() {
            Display::None
        } else {
            Display::Flex
        };
        if frame_node.display != want_display {
            frame_node.display = want_display;
        }
        inset.set_if_neq(ChromeTopInset(
            waited.map_or(0.0, |(_, lines)| lines as f32 * ROW_PX + WAITED_CHROME_PX),
        ));
        // The waited message's window draws past the frame, and has its own bottom rule.
        let overflow = if waited.is_some() {
            Overflow::visible()
        } else {
            Overflow::clip()
        };
        if frame_node.overflow != overflow {
            frame_node.overflow = overflow;
        }
        let rule = if lines.is_empty() {
            Val::ZERO
        } else {
            style::space::LOG_DIVIDER.val()
        };
        if frame_node.border.bottom != rule {
            frame_node.border.bottom = rule;
        }
        for row_entity in frame_children.iter() {
            if let Ok((row_children, mut row_node)) = waited_rows.get_mut(row_entity) {
                let line = waited.map(|(line, _)| line);
                let want = if line.is_some() {
                    Display::Flex
                } else {
                    Display::None
                };
                if row_node.display != want {
                    row_node.display = want;
                }
                let want_reserve =
                    crate::hud::style::pt(FRAME_PADDING.pt() + line.map_or(0.0, row_reserve_px));
                if row_node.padding.right != want_reserve {
                    row_node.padding.right = want_reserve;
                }
                for body in row_children.iter() {
                    let Ok((span_children, mut indent, mut body_node)) =
                        waited_bodies.get_mut(body)
                    else {
                        continue;
                    };
                    page_row(&mut body_node, line.is_some());
                    let want_indent = line.map_or(0.0, continuation_indent_px);
                    if indent.0 != want_indent {
                        indent.0 = want_indent;
                    }
                    let segments = line.map_or_else(Vec::new, |l| line_runs(l, paint.palette()));
                    sync_row_spans(
                        &mut commands,
                        body,
                        span_children,
                        &segments,
                        line.and_then(|l| paint.lit(l)),
                        &mut spans,
                    );
                }
                continue;
            }
            let Ok((row, row_children, mut row_node)) = rows.get_mut(row_entity) else {
                continue;
            };
            let line = lines.get(row.slot).copied();
            let want = if line.is_some() {
                Display::Flex
            } else {
                Display::None
            };
            if row_node.display != want {
                row_node.display = want;
            }
            for body in row_children.iter() {
                let Ok(span_children) = bodies.get(body) else {
                    continue;
                };
                let segments = line.map_or_else(Vec::new, |l| line_runs(l, paint.palette()));
                sync_row_spans(
                    &mut commands,
                    body,
                    span_children,
                    &segments,
                    line.and_then(|l| paint.lit(l)),
                    &mut spans,
                );
            }
        }
        let measured = computed.size().y * computed.inverse_scale_factor();
        let text_lines = lines.len() + waited.map_or(0, |(_, lines)| lines);
        let want_px = if text_lines == 0 {
            0.0
        } else if measured > 0.0 {
            measured
        } else {
            text_lines as f32 * ROW_PX + style::space::LOG_DIVIDER.pt()
        };
        if speaker.reserved_px != want_px {
            speaker.reserved_px = want_px;
        }
    }
}

#[cfg(test)]
mod tests;
