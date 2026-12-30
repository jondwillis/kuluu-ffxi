use bevy::platform::time::Instant;

use bevy::prelude::*;
use kuluu_snapshot::{
    ChatChannel, ChatHistory, ChatLine, Entity, PartyMember, SceneDelta, SceneSnapshot, ViewerEvent,
};

use crate::entity_table::EntityTable;
use crate::source::{SceneSource, SourceEventUpdate};
use crate::source_receipts::{ActionReceiptFacts, ReceiptScope};

pub use kuluu_snapshot::CHAT_HISTORY_CAP;

/// Single render key for zone-keyed DAT resources: inside the Mog House LSB
/// keeps `zone_id` as the surrounding city, so `zone_id` edges miss the swap.
///
/// A running event's scene map (opcode 0x34) overrides both. Its number is a
/// scene selector ([`ffxi_dat::zone_dat::scene_map_dat_file_id`]).
pub fn effective_zone_file_id(snap: &SceneSnapshot) -> Option<u32> {
    if let Some(map) = snap.event_scene_zone {
        return Some(ffxi_dat::zone_dat::scene_map_dat_file_id(map));
    }
    ffxi_dat::zone_dat::effective_zone_dat_file_id(
        snap.area_zone.or(snap.zone_id),
        snap.myroom.map(|m| m.model),
    )
}

/// The player's own jobs and levels. A job of 0 means none is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelfJobs {
    pub main: u8,
    pub main_level: u8,
    pub sub: u8,
    pub sub_level: u8,
}

/// The player's own jobs from CLISTATUS (0x061) alone, which names the support job
/// and its level. None until that packet arrives, unlike `self_jobs`, whose
/// fallbacks leave the support job at 0.
pub fn self_jobs_with_support(snap: &SceneSnapshot) -> Option<SelfJobs> {
    snap.received_clistatus_jobs
        .filter(|jobs| jobs.main_job != 0)
        .map(|jobs| SelfJobs {
            main: jobs.main_job,
            main_level: jobs.main_level,
            sub: jobs.sub_job,
            sub_level: jobs.sub_level,
        })
}

/// The player's own jobs, or None until a source has named the main job.
///
/// CLISTATUS (0x061) carries all four fields on every zone-in. The party list
/// can lack a solo character or carry zeros for it (kuluu-next-u0c9), so it is
/// a fallback. JOB_INFO (0x01B) names the main job and its level only.
pub fn self_jobs(snap: &SceneSnapshot) -> Option<SelfJobs> {
    if let Some(jobs) = snap
        .received_clistatus_jobs
        .filter(|jobs| jobs.main_job != 0)
    {
        return Some(SelfJobs {
            main: jobs.main_job,
            main_level: jobs.main_level,
            sub: jobs.sub_job,
            sub_level: jobs.sub_level,
        });
    }
    if let Some(me) = snap
        .self_char_id
        .and_then(|id| snap.party.iter().find(|m| m.id == id))
        .filter(|me| me.main_job != 0)
    {
        return Some(SelfJobs {
            main: me.main_job,
            main_level: me.main_job_lv,
            sub: me.sub_job,
            sub_level: me.sub_job_lv,
        });
    }
    let main_level = *snap.job_levels.get(usize::from(snap.main_job))?;
    (snap.main_job != 0 && main_level != 0).then_some(SelfJobs {
        main: snap.main_job,
        main_level,
        sub: 0,
        sub_level: 0,
    })
}

/// Whether the player has left one zone and not reached the next.
pub fn between_zones(snapshot: &SceneSnapshot) -> bool {
    use kuluu_snapshot::Stage;
    snapshot.zone_generation > 0
        && snapshot.zone_id.is_none()
        && matches!(
            snapshot.stage,
            Stage::InZone | Stage::Zoning | Stage::MapBootstrap
        )
}

/// Whether the local player's K.O. is published.
///
/// The local player receives no 0x00D of its own, so its entity `hp_pct` changes only when
/// CHAR_PC carries UPDATE_HP and can stay stale through a K.O. This reads the home point
/// timer instead, which the CHAR_STATUS and LOGIN packets publish only at hpp 0
/// (ffxi-proto/src/map.rs), or a zero HP in the local player's party row.
pub fn self_knocked_out(snapshot: &SceneSnapshot) -> bool {
    !snapshot.event_ko_deferred
        && (snapshot.death_homepoint_secs.is_some()
            || resolve_self(&snapshot.party, snapshot.self_char_id).is_some_and(|m| m.hp_pct == 0))
}

pub fn resolve_self(party: &[PartyMember], self_char_id: Option<u32>) -> Option<&PartyMember> {
    if let Some(id) = self_char_id {
        if let Some(m) = party.iter().find(|m| m.id == id) {
            return Some(m);
        }
    }
    party.first()
}

pub use ffxi_proto::decode::animation::is_defeated as defeated_status;

/// Whether an actor that already read dead keeps the corpse pose. The reference holds the pose
/// until the server status byte leaves death, even when a script has given the actor HP again
/// (docs/death-orb-search-mount-paired-observations-survey-b64a-w63-20261227.json). The byte
/// alone admits no death: a monster carries it before its HP reads 0.
pub fn holds_corpse(was_dead: bool, animation: u8) -> bool {
    was_dead && animation == ffxi_proto::decode::animation::DEATH
}

pub fn is_dead(state: &SceneState) -> bool {
    let snap = &state.snapshot;
    !snap.event_ko_deferred
        && resolve_self(&snap.party, snap.self_char_id).is_some_and(|m| m.hp_pct == 0)
}

/// Whether a new chat line takes an arrival stamp. `/timestamp` steps it;
/// the observed forms are in docs/option-command-observations.json.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatTimestamp {
    #[default]
    Off,
    Minutes,
    Seconds,
}

impl ChatTimestamp {
    /// The reference steps off, minutes, seconds and back to off.
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::Minutes,
            Self::Minutes => Self::Seconds,
            Self::Seconds => Self::Off,
        }
    }

    /// The stamp a line on `channel` takes at `time`. The reference stamped
    /// talk and echo lines and left option, error and clock lines bare. Its
    /// minute form pads the hour; its second form does not.
    pub fn stamp(self, channel: ChatChannel, time: chrono::NaiveTime) -> Option<String> {
        use chrono::Timelike;
        if !matches!(
            channel,
            ChatChannel::Say
                | ChatChannel::Shout
                | ChatChannel::Yell
                | ChatChannel::Tell
                | ChatChannel::Party
                | ChatChannel::Linkshell
                | ChatChannel::Linkshell2
                | ChatChannel::Echo
        ) {
            return None;
        }
        let (h, m, s) = (time.hour(), time.minute(), time.second());
        match self {
            Self::Off => None,
            Self::Minutes => Some(format!("[{h:02}:{m:02}]")),
            Self::Seconds => Some(format!("[{h}:{m:02}:{s:02}]")),
        }
    }

    fn stamp_now(self, channel: ChatChannel) -> Option<String> {
        if self == Self::Off {
            return None;
        }
        self.stamp(channel, chrono::Local::now().time())
    }
}

#[derive(Resource, Default)]
pub struct SceneState {
    pub snapshot: SceneSnapshot,

    pub dirty: bool,

    /// A sub-target cursor is up, or a chat line is open over one. Typed
    /// `/attack` and `/lockon` refuse while it is set.
    pub sub_target_open: bool,

    /// Set by the Gardening plugin. Without it the Mog Menu's Gardening row and
    /// `/garden` do nothing.
    pub gardening_menu: bool,

    /// Set by the client option commands; every cursor selection reads it.
    pub cursor_ignores: crate::target_state::CursorIgnores,

    pub local_toasts: Vec<ChatLine>,

    /// Applies to lines as they arrive. A line already in the log keeps the
    /// stamp, or the lack of one, that it arrived with.
    pub chat_timestamp: ChatTimestamp,

    /// Stamps of session lines by absolute history index. A replaced snapshot
    /// carries the lines without them.
    pub server_stamps: std::collections::BTreeMap<u64, String>,

    /// Session chat lines seen so far, in absolute history indices. Stamped onto
    /// each local toast as the point in the server stream it follows.
    pub server_chat_seen: u64,

    /// The history the source last delivered, before stamps and filters.
    pub chat_source: ChatHistory,

    /// Local toasts pushed so far, including those evicted by
    /// [`LOCAL_TOAST_CAP`]; the chat log counts new lines from it.
    pub local_toasts_pushed: u64,

    /// Absolute history indices of session lines not drawn where they
    /// arrived: those the Chat Filters policy dropped on arrival, and battle
    /// results the battle-log hold redraws as local lines when it releases
    /// them. A line is judged once; a later toggle leaves the log as it is.
    pub chat_hidden: std::collections::BTreeSet<u64>,

    /// The members of [`Self::chat_hidden`] that the battle-log hold took. A released one is
    /// also in the log as its local copy.
    pub chat_held: std::collections::BTreeSet<u64>,

    /// Session chat lines already judged by the policy, in absolute history
    /// indices.
    pub chat_admitted: u64,

    /// Absolute history indices of session lines the Term Filter replaced
    /// with the deleted-message text. A new snapshot carries the original
    /// text again, so the replacement is applied after each one.
    pub chat_term_replaced: std::collections::BTreeSet<u64>,
    /// The Chat Language Filter dictionary that judges lines admitted now.
    pub chat_word_mask: crate::chat_mask::ChatWordMask,
    /// The lines that were masked when they arrived, by history index.
    pub chat_masked: std::collections::BTreeMap<u64, ChatLine>,

    /// When the player answered a dialog frame manually (Enter, or a click on a
    /// choice row). The auto-enter clock (view_native text_input
    /// auto_enter_cs_system) holds its fire while this timestamp is inside its
    /// guard window: the session round-trip takes a frame or two, so the
    /// snapshot still shows the pre-advance frame briefly after a manual
    /// advance, and an auto-enter fire in that window would make the session
    /// dismiss the frame the manual advance just opened.
    pub last_manual_dialog_advance: Option<Instant>,

    /// Wire heading the camera looks along, published each frame by the client.
    /// The sub-target cursor orders its candidates by bearing from it.
    pub camera_forward_heading: u8,

    /// Horizontal distance from the player back to the camera eye, published with
    /// [`Self::camera_forward_heading`]. The cursor measures bearings from the eye.
    pub camera_standoff: f32,

    /// The camera eye in world space, published each frame by the client
    /// without marking the state changed.
    pub camera_eye: Option<Vec3>,

    /// The actors the camera does not draw, published each frame by the client
    /// without marking the state changed. The `<stnpc>` Tab ring leaves them out.
    pub undrawn_actors: std::collections::HashSet<u32>,
}

pub const LOCAL_TOAST_CAP: usize = 256;

pub fn system_chat_line(text: String) -> ChatLine {
    ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::System,
        sender: "client".into(),
        text,
        server_ts: 0,
        local_seq: 0,
        stamp: String::new(),
        relation: None,
        result: None,
        battle: None,
    }
}

/// One chat line per log line of a composed install message, in the
/// message's chat mode, with its item and key-item spans kept.
pub fn sysmes_chat_lines(line: &ffxi_dat::sysmes::SysMesLine) -> Vec<ChatLine> {
    use ffxi_dat::sysmes::SpanKind;
    use kuluu_snapshot::{ChatSpan, ChatSpanKind};
    line.lines
        .iter()
        .map(|spans| ChatLine {
            channel: ChatChannel::GameMessage {
                log_mode: line.log_mode,
            },
            spans: spans
                .iter()
                .map(|s| ChatSpan {
                    text: s.text.clone(),
                    kind: match s.kind {
                        SpanKind::Text => ChatSpanKind::Text,
                        SpanKind::Item => ChatSpanKind::Item,
                        SpanKind::KeyItem => ChatSpanKind::KeyItem,
                        SpanKind::Objective => ChatSpanKind::Objective,
                    },
                })
                .collect(),
            ..system_chat_line(spans.iter().map(|s| s.text.as_str()).collect())
        })
        .collect()
}

/// Prefixes of Kuluu-only diagnostic lines. The reference prints nothing for
/// these rows, so they never reach the chat log.
pub const LOCAL_STUB_PREFIXES: [&str; 2] = ["[menu]", "[mog]"];

/// True for a client-authored system line that carries a stub prefix.
pub fn is_local_stub_line(line: &ChatLine) -> bool {
    line.channel == ChatChannel::System
        && line.sender == "client"
        && LOCAL_STUB_PREFIXES
            .iter()
            .any(|prefix| line.text.starts_with(prefix))
}

pub fn debug_chat_line(text: String) -> ChatLine {
    ChatLine {
        spans: Vec::new(),
        channel: ChatChannel::Debug,
        sender: "client".into(),
        text,
        server_ts: 0,
        local_seq: 0,
        stamp: String::new(),
        relation: None,
        result: None,
        battle: None,
    }
}

impl SceneState {
    /// Drops everything of the ended session. What a plugin set at startup stays.
    pub fn end_session(&mut self) {
        *self = Self {
            gardening_menu: self.gardening_menu,
            ..Self::default()
        };
    }

    pub fn push_local_toast(&mut self, mut line: ChatLine) {
        if is_local_stub_line(&line) {
            tracing::debug!(text = %line.text, "local stub line kept out of the chat log");
            return;
        }
        let system = crate::chat_filter::system_level(self.snapshot.config_word);
        if crate::chat_filter::ChatFilterPolicy::hides_local_notice(&line, system) {
            return;
        }
        line.local_seq = self.server_chat_seen;
        if let Some(stamp) = self.chat_timestamp.stamp_now(line.channel) {
            line.stamp = stamp;
        }
        self.local_toasts.push(line);
        self.local_toasts_pushed += 1;
        if self.local_toasts.len() > LOCAL_TOAST_CAP {
            let drop_n = self.local_toasts.len() - LOCAL_TOAST_CAP;
            self.local_toasts.drain(0..drop_n);
        }
        self.dirty = true;
    }

    /// Judges the session lines that arrived since the last call against the
    /// Chat Filters policy and the Damage Display policy, and remembers the ones they drop.
    pub fn admit_server_chat(
        &mut self,
        policy: &crate::chat_filter::ChatFilterPolicy,
        damage_display: crate::damage_display::DamageDisplayPolicy,
    ) {
        self.admit_server_chat_with_terms(
            policy,
            damage_display,
            &crate::term_filter::TermFilterRules::default(),
        );
    }

    /// [`Self::admit_server_chat`] with the Term Filter rules applied too.
    pub fn admit_server_chat_with_terms(
        &mut self,
        policy: &crate::chat_filter::ChatFilterPolicy,
        damage_display: crate::damage_display::DamageDisplayPolicy,
        terms: &crate::term_filter::TermFilterRules,
    ) {
        let base = self.snapshot.chat_base_seq;
        let total = base + self.snapshot.chat.len() as u64;
        if total < self.chat_admitted {
            // The history restarted; its indices name other lines now.
            self.chat_hidden.clear();
            self.chat_held.clear();
            self.chat_term_replaced.clear();
            self.chat_masked.clear();
            self.chat_admitted = base;
        }
        self.chat_hidden = self.chat_hidden.split_off(&base);
        self.chat_held = self.chat_held.split_off(&base);
        self.chat_term_replaced = self.chat_term_replaced.split_off(&base);
        for &seq in self.chat_term_replaced.range(base..total) {
            replace_with_deleted(&mut self.snapshot.chat[(seq - base) as usize]);
        }
        self.chat_masked = self.chat_masked.split_off(&base);
        for (&seq, masked) in self.chat_masked.range(base..total) {
            let line = &mut self.snapshot.chat[(seq - base) as usize];
            line.text.clone_from(&masked.text);
            line.spans.clone_from(&masked.spans);
        }
        let filter =
            crate::chat_filter::BattleMessageFilter::from_snapshot(policy.words, &self.snapshot);
        for seq in self.chat_admitted.max(base)..total {
            let index = (seq - base) as usize;
            let hidden = match self.snapshot.chat[index].battle {
                Some(meta) => filter.hides(&meta) || !damage_display.allows_line(&meta),
                None => {
                    policy.hides_with_filter(&self.snapshot.chat[index], &filter)
                        || damage_display.hides_legacy_line(&self.snapshot.chat[index])
                }
            };
            if hidden {
                self.chat_hidden.insert(seq);
                continue;
            }
            match terms.verdict(&self.snapshot.chat[index]) {
                crate::term_filter::TermVerdict::Keep => {
                    let masked = self.chat_word_mask.0.as_deref().and_then(|mask| {
                        crate::chat_mask::masked_line(mask, &self.snapshot.chat[index])
                    });
                    if let Some(masked) = masked {
                        self.snapshot.chat[index] = masked.clone();
                        self.chat_masked.insert(seq, masked);
                    }
                }
                crate::term_filter::TermVerdict::Drop => {
                    self.chat_hidden.insert(seq);
                }
                crate::term_filter::TermVerdict::Replace => {
                    replace_with_deleted(&mut self.snapshot.chat[index]);
                    self.chat_term_replaced.insert(seq);
                }
            }
        }
        self.chat_admitted = total;
    }

    /// Whether `line`, borrowed from this snapshot's session history, is one
    /// the Term Filter replaced. The log draws its info icon from this, so
    /// the stored text holds no icon character.
    pub fn is_term_replaced(&self, line: &ChatLine) -> bool {
        let base = self.snapshot.chat_base_seq;
        let total = base + self.snapshot.chat.len() as u64;
        self.chat_term_replaced
            .range(base..total)
            .any(|&seq| std::ptr::eq(&self.snapshot.chat[(seq - base) as usize], line))
    }

    /// Moves the stamped and filtered history into `snap` when its own is the
    /// one already judged, so an unchanged history is neither copied nor walked.
    fn keep_judged_chat(&mut self, snap: &mut SceneSnapshot) -> bool {
        let judged = snap.chat.ptr_eq(&self.chat_source)
            && snap.chat_base_seq == self.snapshot.chat_base_seq;
        if judged {
            snap.chat = std::mem::take(&mut self.snapshot.chat);
        } else {
            self.chat_source = snap.chat.clone();
        }
        judged
    }

    fn observe_server_chat(&mut self) {
        let base = self.snapshot.chat_base_seq;
        let total = base + self.snapshot.chat.len() as u64;
        if total < self.server_chat_seen {
            // The history restarted; its indices name other lines now.
            self.server_stamps.clear();
        } else if self.chat_timestamp != ChatTimestamp::Off || !self.server_stamps.is_empty() {
            self.server_stamps = self.server_stamps.split_off(&base);
            for (index, line) in self.snapshot.chat.iter_mut().enumerate() {
                let seq = base + index as u64;
                if seq >= self.server_chat_seen {
                    if let Some(stamp) = self.chat_timestamp.stamp_now(line.channel) {
                        self.server_stamps.insert(seq, stamp);
                    }
                }
                if let Some(stamp) = self.server_stamps.get(&seq) {
                    line.stamp.clone_from(stamp);
                }
            }
        }
        self.server_chat_seen = total;
    }
}

#[derive(Resource, Default)]
pub struct EventLog {
    pub recent: std::collections::VecDeque<ViewerEvent>,

    pub pushed_total: u64,
    action_receipts: std::collections::BTreeMap<u64, Box<ActionReceiptFacts>>,
    receipt_context: Option<(u64, u64)>,
    receipt_scope: Option<ReceiptScope>,
    receipt_revision: u64,
    /// Source updates that wait for a later frame. See [`EventLog::admit_source_updates`].
    pending: std::collections::VecDeque<SourceEventUpdate>,
}

pub const EVENT_LOG_CAP: usize = 64;

impl EventLog {
    /// Advances on source/context invalidation; ring eviction preserves it.
    pub fn receipt_revision(&self) -> u64 {
        self.receipt_revision
    }

    fn retire_receipt_facts(&mut self) {
        self.action_receipts.clear();
        self.receipt_revision = self
            .receipt_revision
            .checked_add(1)
            .expect("receipt revision exhausted");
    }

    /// The current receipt scope, if the source has published one.
    pub fn receipt_scope(&self) -> Option<crate::source_receipts::ReceiptScope> {
        self.receipt_scope
    }

    pub fn action_receipt(&self, index: u64) -> Option<&ActionReceiptFacts> {
        self.action_receipts.get(&index).map(Box::as_ref)
    }

    pub(crate) fn receipt_context(&self) -> Option<(u64, u64)> {
        self.receipt_context
    }

    pub fn set_receipt_context(&mut self, context: Option<(u64, u64)>) {
        if self.receipt_context != context {
            self.retire_receipt_facts();
            if self.receipt_scope.map(|scope| scope.source_id) != context.map(|(source, _)| source)
            {
                self.receipt_scope = None;
            }
            self.receipt_context = context;
        }
    }

    /// Clears retained events and facts without reusing global event indices.
    pub fn clear(&mut self) {
        self.recent.clear();
        self.pending.clear();
        self.invalidate_receipts();
        self.receipt_context = None;
    }

    pub fn invalidate_receipts(&mut self) {
        self.retire_receipt_facts();
        self.receipt_scope = None;
    }

    /// Queues the source's updates and pushes at most [`EVENT_LOG_CAP`] events of them.
    ///
    /// Each consumer reads the ring once per frame, so a frame that pushes more events
    /// than the ring holds loses the oldest ones for every consumer. A long frame, such
    /// as an event scene map load, can let the session queue more cues than that, and a
    /// lost show cue leaves an event actor hidden. The rest wait for the next frames, in
    /// their order.
    pub fn admit_source_updates(&mut self, updates: Vec<SourceEventUpdate>) {
        self.pending.extend(updates);
        let mut admitted = 0;
        while let Some(update) = self.pending.pop_front() {
            let is_event = matches!(update, SourceEventUpdate::Event(_));
            if is_event && admitted == EVENT_LOG_CAP {
                self.pending.push_front(update);
                break;
            }
            admitted += usize::from(is_event);
            self.push_source_update(update);
        }
        if !self.pending.is_empty() {
            tracing::debug!(
                target: "kuluu_render::snapshot",
                deferred = self.pending.len(),
                "event log defers source events to the next frame"
            );
        }
    }

    fn push_source_update(&mut self, update: SourceEventUpdate) {
        match update {
            SourceEventUpdate::Invalidate => self.invalidate_receipts(),
            SourceEventUpdate::Scope(scope) => {
                if !self
                    .receipt_scope
                    .is_some_and(|previous| previous.same_identity(&scope))
                {
                    self.retire_receipt_facts();
                }
                self.receipt_scope = Some(scope);
            }
            SourceEventUpdate::Event(envelope) => {
                let index = self.pushed_total;
                let is_action = matches!(&envelope.event, ViewerEvent::ActionStarted { .. });
                self.push(envelope.event);
                if let Some(facts) = envelope.action_receipt.filter(|facts| {
                    is_action
                        && self.receipt_context
                            == Some((facts.scope.source_id, facts.catalog_generation))
                        && self
                            .receipt_scope
                            .is_some_and(|scope| scope.same_identity(&facts.scope))
                }) {
                    self.action_receipts.insert(index, facts);
                }
            }
        }
    }

    /// The ring's entries paired with their `pushed_total`-based global index. Two consumers that each
    /// hold a private cursor and drain different numbers of entries still agree on which event an entry
    /// is, because the index comes from the log rather than from either reader — what lets one swing get
    /// one answer where it matters twice (the sound arm here and the pose pass in
    /// `ffxi_actor_render::dispatch_action_overlay`), without any shared state between them.
    pub fn recent_with_index(
        &self,
    ) -> impl DoubleEndedIterator<Item = (u64, &ViewerEvent)> + ExactSizeIterator {
        let base = self.pushed_total.saturating_sub(self.recent.len() as u64);
        self.recent
            .iter()
            .enumerate()
            .map(move |(i, ev)| (base + i as u64, ev))
    }

    // `pushed_total` is the global index every consumer's drain cursor is expressed in, so it
    // must advance for events the ring has already dropped. Pushing straight into `recent`
    // makes a reader skip the event entirely.
    pub fn push(&mut self, ev: ViewerEvent) {
        if self.recent.len() >= EVENT_LOG_CAP {
            self.recent.pop_front();
        }
        self.recent.push_back(ev);
        self.pushed_total += 1;
        let first = self.pushed_total.saturating_sub(self.recent.len() as u64);
        self.action_receipts.retain(|index, _| *index >= first);
    }
}

#[derive(Message, Debug, Clone)]
pub struct ToastEvent {
    pub line: ChatLine,
}

impl ToastEvent {
    pub fn system(text: String) -> Self {
        Self {
            line: system_chat_line(text),
        }
    }

    pub fn debug(text: String) -> Self {
        Self {
            line: debug_chat_line(text),
        }
    }
}

pub fn chat_line_visible(channel: ChatChannel, dev_hud: bool) -> bool {
    dev_hud || channel != ChatChannel::Debug
}

fn replace_with_deleted(line: &mut ChatLine) {
    line.text = crate::term_filter::DELETED_TEXT.to_owned();
    line.spans.clear();
}

pub fn drain_toast_events(mut state: ResMut<SceneState>, mut events: MessageReader<ToastEvent>) {
    for ev in events.read() {
        state.push_local_toast(ev.line.clone());
    }
}

// 0.19's resources-as-components: `ResMut` needs the resource's Component
// impl to be mutable, which generic bounds must now spell out.
pub fn ingest_system<
    S: SceneSource + Resource + Component<Mutability = bevy::ecs::component::Mutable>,
>(
    mut source: ResMut<S>,
    mut state: ResMut<SceneState>,
    mut events: ResMut<EventLog>,
    mut table: ResMut<EntityTable>,
    policy: Option<Res<crate::chat_filter::ChatFilterPolicy>>,
    damage_display: Option<Res<crate::damage_display::DamageDisplayPolicy>>,
    terms: Option<Res<crate::term_filter::TermFilterRules>>,
    word_mask: Option<Res<crate::chat_mask::ChatWordMask>>,
) {
    state.bypass_change_detection().chat_word_mask =
        word_mask.as_deref().cloned().unwrap_or_default();
    let no_terms = crate::term_filter::TermFilterRules::default();
    let terms = terms.as_deref().unwrap_or(&no_terms);
    let host_policy = policy.as_deref().copied().unwrap_or_default();
    // Omitting the Damage Display policy plugin leaves results at Both. Chat
    // Filters gate them either way.
    let damage_display = damage_display.as_deref().copied().unwrap_or_default();
    // Clearing through the tracked ResMut would tick SceneState every frame,
    // poisoning is_changed()/resource_changed gating for every consumer.
    state.bypass_change_detection().dirty = false;

    if let Some(mut snap) = source.poll_snapshot() {
        let judged = state.keep_judged_chat(&mut snap);
        state.snapshot = *snap;
        if !judged {
            state.observe_server_chat();
            let policy = crate::chat_filter::ChatFilterPolicy {
                words: state.snapshot.chat_filter_words.or(host_policy.words),
            };
            state.admit_server_chat_with_terms(&policy, damage_display, terms);
        }
        state.dirty = true;
        table.apply_snapshot(&state.snapshot);
        table.set_self_id(state.snapshot.self_char_id.filter(|&c| c != 0));
        table.set_event_scene(state.snapshot.event_scene_zone.is_some());
    }

    for delta in source.drain_deltas() {
        apply_delta(&mut state.snapshot, &delta);
        let appended = !delta.chat_appended.is_empty();
        if appended {
            // A repeat of the source's last snapshot no longer holds these lines.
            state.chat_source = ChatHistory::default();
        }
        let total = state.snapshot.chat_base_seq + state.snapshot.chat.len() as u64;
        if appended || total != state.chat_admitted {
            state.observe_server_chat();
            let policy = crate::chat_filter::ChatFilterPolicy {
                words: state.snapshot.chat_filter_words.or(host_policy.words),
            };
            state.admit_server_chat_with_terms(&policy, damage_display, terms);
        }
        state.dirty = true;
        table.apply_delta(&delta);
    }

    let admitted_from = events.pushed_total;
    events.admit_source_updates(source.drain_event_updates());
    place_committed_actors(&events, admitted_from, &mut state, &mut table);
    withhold_hidden_actors(&mut state, &mut table);
}

/// Applies `/hidetrust`. It runs every frame because the option changes with no snapshot.
fn withhold_hidden_actors(state: &mut ResMut<SceneState>, table: &mut ResMut<EntityTable>) {
    let hidden = state.cursor_ignores.hidden_ids(&state.snapshot).collect();
    if table.bypass_change_detection().set_withheld(&hidden) {
        table.set_changed();
        state.dirty = true;
    }
}

/// Applies each pose an ended event committed, so the event-end release does not restore
/// the pose of a snapshot that predates it.
fn place_committed_actors(
    events: &EventLog,
    admitted_from: u64,
    state: &mut ResMut<SceneState>,
    table: &mut ResMut<EntityTable>,
) {
    let mut delta = SceneDelta::default();
    for (index, event) in events.recent_with_index() {
        let ViewerEvent::EventActorPlaced { id, pos, heading } = event else {
            continue;
        };
        if index < admitted_from {
            continue;
        }
        let Some(entity) = state.snapshot.entities.iter().find(|e| e.id == *id) else {
            continue;
        };
        if entity.pos != *pos || entity.heading != *heading {
            let mut placed = entity.clone();
            placed.pos = *pos;
            placed.heading = *heading;
            delta.entities_upserted.push(placed);
        }
    }
    if delta.entities_upserted.is_empty() {
        return;
    }
    apply_delta(&mut state.snapshot, &delta);
    state.dirty = true;
    table.apply_delta(&delta);
}

/// How many chat lines of each producer have arrived: a mark to find later lines from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChatArrivals {
    pub server: u64,
    pub toasts: u64,
}

impl SceneState {
    pub fn chat_arrivals(&self) -> ChatArrivals {
        ChatArrivals {
            server: self.snapshot.chat_base_seq + self.snapshot.chat.len() as u64,
            toasts: self.local_toasts_pushed,
        }
    }

    /// The drawn lines that arrived after `mark` and are still kept: session lines, then
    /// toasts.
    pub fn lines_since(&self, mark: ChatArrivals) -> impl Iterator<Item = &ChatLine> {
        let now = self.chat_arrivals();
        let newest = |total: u64, seen: u64, kept: usize| {
            kept - total.saturating_sub(seen).min(kept as u64) as usize
        };
        let chat = &self.snapshot.chat;
        let first = newest(now.server, mark.server, chat.len());
        let first_seq = self.snapshot.chat_base_seq + first as u64;
        let toasts = &self.local_toasts;
        chat[first..]
            .iter()
            .zip(first_seq..)
            .filter(|(_, seq)| !self.chat_hidden.contains(seq))
            .map(|(line, _)| line)
            .chain(&toasts[newest(now.toasts, mark.toasts, toasts.len())..])
    }
}

/// Interleave the two chat producers — session lines carried in the snapshot and
/// renderer-local toasts — back into arrival order. They share no clock
/// (`server_ts` is 0 on every client-authored line), so the merge runs on
/// absolute history indices: session line `i` sits at `chat_base_seq + i`, and a
/// toast carries the count of session lines that preceded it. Strict `<` puts a
/// toast after every line it followed and before the next one to arrive.
pub fn rendered_chat(state: &SceneState) -> Vec<&ChatLine> {
    let s = &state.snapshot.chat;
    let base = state.snapshot.chat_base_seq;
    let t = &state.local_toasts;
    let mut out: Vec<&ChatLine> = Vec::with_capacity(s.len() + t.len());
    let (mut i, mut j) = (0usize, 0usize);
    while i < s.len() && j < t.len() {
        if base + (i as u64) < t[j].local_seq {
            if !state.chat_hidden.contains(&(base + i as u64)) {
                out.push(&s[i]);
            }
            i += 1;
        } else {
            out.push(&t[j]);
            j += 1;
        }
    }
    out.extend(
        s[i..]
            .iter()
            .enumerate()
            .filter(|(k, _)| !state.chat_hidden.contains(&(base + (i + k) as u64)))
            .map(|(_, line)| line),
    );
    out.extend(t[j..].iter());
    out
}

pub fn apply_delta(snap: &mut SceneSnapshot, delta: &SceneDelta) {
    if let Some(stage) = delta.stage {
        snap.stage = stage;
    }
    if let Some(zone) = delta.zone_id {
        snap.zone_id = Some(zone);
    }
    if let Some(pos) = delta.self_pos {
        snap.self_pos = pos;
        snap.self_drawn_pos = delta.self_drawn_pos;
    }

    upsert_entities(&mut snap.entities, &delta.entities_upserted);
    for &id in &delta.entities_removed {
        snap.entities.retain(|e| e.id != id);
    }

    upsert_party(&mut snap.party, &delta.party_upserted);

    for line in &delta.chat_appended {
        snap.chat.push(line.clone());
    }
    let drop_n = kuluu_snapshot::chat_history_excess(snap.chat.len());
    if drop_n > 0 {
        snap.chat.drop_oldest(drop_n);
        snap.chat_base_seq += drop_n as u64;
    }

    if let Some(d) = &delta.diagnostics {
        snap.diagnostics = d.clone();
    }
    if let Some(m) = delta.myroom {
        snap.myroom = Some(m);
    }
}

fn upsert_entities(list: &mut Vec<Entity>, ups: &[Entity]) {
    for e in ups {
        if let Some(existing) = list.iter_mut().find(|x| x.id == e.id) {
            *existing = e.clone();
        } else {
            list.push(e.clone());
        }
    }
}

fn upsert_party(list: &mut Vec<PartyMember>, ups: &[PartyMember]) {
    for m in ups {
        if let Some(existing) = list.iter_mut().find(|x| x.id == m.id) {
            let preserved_name = if m.name.is_some() {
                m.name.clone()
            } else {
                existing.name.clone()
            };
            let preserved_leader = if m.name.is_some() {
                m.is_party_leader
            } else {
                existing.is_party_leader
            };
            let preserved_alliance = if m.name.is_some() {
                m.is_alliance_leader
            } else {
                existing.is_alliance_leader
            };
            let preserved_party_no = if m.name.is_some() {
                m.party_no
            } else {
                existing.party_no
            };
            *existing = PartyMember {
                name: preserved_name,
                is_party_leader: preserved_leader,
                is_alliance_leader: preserved_alliance,
                party_no: preserved_party_no,
                ..m.clone()
            };
        } else {
            list.push(m.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kuluu_snapshot::{ChatChannel, ChatLine, EntityKind, Position, Stage, Vec3};

    #[test]
    fn a_deferred_knock_out_reads_as_standing() {
        let mut snapshot = SceneSnapshot {
            death_homepoint_secs: Some(3600),
            ..Default::default()
        };
        assert!(self_knocked_out(&snapshot));
        snapshot.event_ko_deferred = true;
        assert!(!self_knocked_out(&snapshot));
    }

    fn on(channel: ChatChannel) -> ChatLine {
        ChatLine {
            channel,
            text: "hello".into(),
            ..Default::default()
        }
    }

    #[test]
    fn system_level_keeps_the_equipment_removed_toast_out_of_the_chat_log() {
        let removed = || ChatLine {
            channel: ChatChannel::GameMessage {
                log_mode: Some(121),
            },
            text: "Equipment removed.".into(),
            ..Default::default()
        };
        let mut state = SceneState::default();
        state.push_local_toast(removed());
        assert_eq!(state.local_toasts.len(), 1);
        state.snapshot.config_word = Some(1 << crate::chat_filter::SYSTEM_LEVEL_SHIFT);
        state.push_local_toast(removed());
        assert_eq!(state.local_toasts.len(), 1);
    }

    #[test]
    fn stub_prefixed_client_lines_stay_out_of_the_chat_log() {
        let mut state = SceneState::default();
        for prefix in LOCAL_STUB_PREFIXES {
            state.push_local_toast(system_chat_line(format!("{prefix} Row - not implemented")));
        }
        assert!(state.local_toasts.is_empty());
        assert_eq!(state.local_toasts_pushed, 0);
        state.push_local_toast(system_chat_line("Unable to see the target.".into()));
        assert_eq!(state.local_toasts.len(), 1);
    }

    #[test]
    fn the_minute_stamp_pads_the_hour_and_the_second_stamp_does_not() {
        let time = chrono::NaiveTime::from_hms_opt(4, 52, 49).unwrap();
        let stamp = |mode: ChatTimestamp, channel| mode.stamp(channel, time);
        assert_eq!(
            stamp(ChatTimestamp::Minutes, ChatChannel::Say).as_deref(),
            Some("[04:52]")
        );
        assert_eq!(
            stamp(ChatTimestamp::Seconds, ChatChannel::Party).as_deref(),
            Some("[4:52:49]")
        );
        assert_eq!(stamp(ChatTimestamp::Off, ChatChannel::Echo), None);
        let option_line = ChatChannel::GameMessage {
            log_mode: Some(121),
        };
        assert_eq!(stamp(ChatTimestamp::Minutes, option_line), None);
        assert_eq!(ChatTimestamp::Off.next().next().next(), ChatTimestamp::Off);
    }

    #[test]
    fn a_local_line_keeps_the_stamp_it_arrived_with() {
        let mut state = SceneState {
            chat_timestamp: ChatTimestamp::Minutes,
            ..Default::default()
        };
        state.push_local_toast(on(ChatChannel::Say));
        state.push_local_toast(on(ChatChannel::System));
        state.chat_timestamp = ChatTimestamp::Off;
        state.push_local_toast(on(ChatChannel::Say));
        let stamped: Vec<bool> = state
            .local_toasts
            .iter()
            .map(|line| !line.stamp.is_empty())
            .collect();
        assert_eq!(stamped, [true, false, false]);
    }

    #[test]
    fn a_session_line_is_stamped_on_arrival_and_keeps_it_across_a_replaced_snapshot() {
        let mut state = SceneState::default();
        state.snapshot.chat = vec![on(ChatChannel::Say)].into();
        state.observe_server_chat();
        state.chat_timestamp = ChatTimestamp::Seconds;
        state.snapshot.chat.push(on(ChatChannel::Party));
        state.observe_server_chat();
        assert!(state.snapshot.chat[0].stamp.is_empty());
        let stamp = state.snapshot.chat[1].stamp.clone();
        assert!(stamp.starts_with('[') && stamp.ends_with(']'), "{stamp}");

        // The session republishes its lines without viewer-local stamps.
        state.chat_timestamp = ChatTimestamp::Off;
        state.snapshot.chat = vec![on(ChatChannel::Say), on(ChatChannel::Party)].into();
        state.observe_server_chat();
        assert!(state.snapshot.chat[0].stamp.is_empty());
        assert_eq!(state.snapshot.chat[1].stamp, stamp);

        // Eviction moves the base; the stamp follows its line.
        state.snapshot.chat.drop_oldest(1);
        state.snapshot.chat_base_seq = 1;
        state.snapshot.chat[0].stamp.clear();
        state.observe_server_chat();
        assert_eq!(state.snapshot.chat[0].stamp, stamp);
    }

    fn battle_line(log_mode: u8, text: &str) -> ChatLine {
        ChatLine {
            channel: ChatChannel::GameMessage {
                log_mode: Some(log_mode),
            },
            text: text.into(),
            ..on(ChatChannel::Say)
        }
    }

    fn texts(state: &SceneState) -> Vec<&str> {
        rendered_chat(state)
            .iter()
            .map(|line| line.text.as_str())
            .collect()
    }

    #[test]
    fn term_filter_drops_or_replaces_and_a_new_snapshot_keeps_the_replacement() {
        use crate::term_filter::{TermFilterMode, TermFilterRules};
        let line = |channel, text: &str| ChatLine {
            channel,
            text: text.into(),
            ..Default::default()
        };
        let lines = vec![
            line(ChatChannel::Shout, "a badterm b"),
            line(ChatChannel::Say, "a badterm b"),
        ];
        let admit = |mode| {
            let mut state = SceneState::default();
            state.snapshot.chat = lines.clone().into();
            let rules = TermFilterRules::new(mode, b"badterm\n", b"");
            state.admit_server_chat_with_terms(&Default::default(), Default::default(), &rules);
            (state, rules)
        };
        let (state, _) = admit(TermFilterMode::On);
        assert_eq!(texts(&state), ["a badterm b"]);
        let (mut state, rules) = admit(TermFilterMode::DisplayNameOnly);
        assert_eq!(
            texts(&state),
            [crate::term_filter::DELETED_TEXT, "a badterm b"]
        );
        state.snapshot.chat = lines.into();
        state.admit_server_chat_with_terms(&Default::default(), Default::default(), &rules);
        assert_eq!(
            texts(&state),
            [crate::term_filter::DELETED_TEXT, "a badterm b"]
        );
    }

    #[test]
    fn only_a_line_the_term_filter_replaced_carries_the_marker() {
        use crate::term_filter::{TermFilterMode, TermFilterRules};
        let line = |channel, text: &str| ChatLine {
            channel,
            text: text.into(),
            ..Default::default()
        };
        let mut state = SceneState::default();
        state.snapshot.chat_base_seq = 3;
        state.snapshot.chat = vec![
            line(ChatChannel::Shout, "a badterm b"),
            line(ChatChannel::Say, crate::term_filter::DELETED_TEXT),
            line(ChatChannel::Shout, "plain"),
        ]
        .into();
        let rules = TermFilterRules::new(TermFilterMode::DisplayNameOnly, b"badterm\n", b"");
        state.admit_server_chat_with_terms(&Default::default(), Default::default(), &rules);
        let marked: Vec<bool> = rendered_chat(&state)
            .into_iter()
            .map(|line| state.is_term_replaced(line))
            .collect();
        assert_eq!(marked, [true, false, false]);
    }

    #[test]
    fn screen_drops_battle_lines_on_arrival_and_log_keeps_them() {
        use crate::damage_display::{DamageDisplayMode, DamageDisplayPolicy};
        let off = crate::chat_filter::ChatFilterPolicy::default();
        let mut state = SceneState::default();
        state.snapshot.chat =
            vec![battle_line(20, "hit"), battle_line(52, "starts casting")].into();
        state.admit_server_chat(&off, DamageDisplayPolicy::from_mode(DamageDisplayMode::Log));
        assert_eq!(texts(&state), ["hit", "starts casting"]);
        state.snapshot.chat.push(battle_line(31, "recovers"));
        state.snapshot.chat.push(battle_line(52, "starts casting"));
        state.admit_server_chat(
            &off,
            DamageDisplayPolicy::from_mode(DamageDisplayMode::Screen),
        );
        assert_eq!(texts(&state), ["hit", "starts casting", "starts casting"]);
    }

    #[test]
    fn a_filtered_line_is_dropped_on_arrival_and_a_toggle_leaves_the_log_alone() {
        use crate::chat_filter::ChatFilterPolicy;
        let off = ChatFilterPolicy::default();
        let own_rows = ChatFilterPolicy {
            words: Some([0b111 << 6, 0]),
        };
        let mut state = SceneState::default();
        state.snapshot.chat = vec![battle_line(20, "hit before")].into();
        state.admit_server_chat(&off, Default::default());
        state.snapshot.chat.push(battle_line(20, "hit hidden"));
        state.snapshot.chat.push(battle_line(28, "mob hit"));
        state.snapshot.chat.push(battle_line(29, "mob miss hidden"));
        state.snapshot.chat.push(on(ChatChannel::Say));
        state.admit_server_chat(&own_rows, Default::default());
        assert_eq!(texts(&state).len(), 3);
        assert_eq!(texts(&state)[..2], ["hit before", "mob hit"]);

        // Switching the rows off again restores nothing and moves nothing.
        state.admit_server_chat(&off, Default::default());
        assert_eq!(texts(&state).len(), 3);
        state.snapshot.chat.push(battle_line(20, "hit after"));
        state.admit_server_chat(&off, Default::default());
        assert_eq!(texts(&state).len(), 4);
        assert_eq!(texts(&state)[2..], ["hello", "hit after"]);

        // A restarted history is judged afresh; eviction prunes the record.
        state.snapshot.chat = vec![battle_line(20, "new history")].into();
        state.snapshot.chat_base_seq = 0;
        state.admit_server_chat(&own_rows, Default::default());
        assert!(texts(&state).is_empty());
        state.snapshot.chat = vec![battle_line(28, "kept")].into();
        state.snapshot.chat_base_seq = 5;
        state.chat_admitted = 5;
        state.admit_server_chat(&off, Default::default());
        assert_eq!(texts(&state), ["kept"]);
        assert!(state.chat_hidden.is_empty());
    }

    /// The Emotes row hides canned emote lines that arrive while it is ON, and
    /// leaves Say lines and the lines already in the log.
    #[test]
    fn the_emotes_row_hides_canned_emote_lines_and_leaves_say() {
        use crate::chat_filter::ChatFilterPolicy;
        let emote = |sender: &str, text: &str| ChatLine {
            sender: sender.into(),
            text: text.into(),
            ..on(ChatChannel::Emote)
        };
        let emotes_on = ChatFilterPolicy {
            words: Some([1 << 3, 0]),
        };
        let mut state = SceneState::default();
        state.snapshot.chat = vec![emote("", "Lobbykone waves.")].into();
        state.admit_server_chat(&Default::default(), Default::default());
        state.snapshot.chat.extend([
            emote("", "Lobbykone bows."),
            on(ChatChannel::Say),
            emote("", "Trialmk waves."),
            emote("Trialmk", "stretches."),
        ]);
        state.admit_server_chat(&emotes_on, Default::default());
        assert_eq!(texts(&state), ["Lobbykone waves.", "hello", "stretches."]);
    }

    #[test]
    fn ingest_without_a_policy_resource_admits_every_line() {
        let mut state = SceneState::default();
        state.snapshot.chat = vec![battle_line(20, "own hit")].into();
        state.admit_server_chat(&Default::default(), Default::default());
        assert_eq!(texts(&state), ["own hit"]);
    }

    fn meta_line(
        log_mode: u8,
        text: &str,
        packet: kuluu_snapshot::BattlePacketKind,
        message_id: u16,
        source_id: u32,
        target_id: u32,
    ) -> ChatLine {
        ChatLine {
            battle: Some(kuluu_snapshot::BattleResultMeta {
                packet,
                message_id,
                source_id,
                target_id,
                slot: kuluu_snapshot::BattleResultSlot::Main,
            }),
            ..battle_line(log_mode, text)
        }
    }

    #[test]
    fn result_lines_use_the_eligibility_table_for_screen_and_chat_filters() {
        use crate::damage_display::{DamageDisplayMode, DamageDisplayPolicy};
        use kuluu_snapshot::BattlePacketKind;
        let own_hit = meta_line(20, "own hit", BattlePacketKind::Action, 1, 7, 0x0106);
        let readies = meta_line(110, "readies", BattlePacketKind::Action, 43, 7, 0x0106);
        let miss = meta_line(29, "miss", BattlePacketKind::Message, 15, 0x0106, 7);
        let start = meta_line(52, "starts", BattlePacketKind::Message2, 327, 7, 0x0106);
        let lines = vec![own_hit.clone(), readies.clone(), miss, start.clone()];

        let off = crate::chat_filter::ChatFilterPolicy::default();
        let mut screen = SceneState::default();
        screen.snapshot.chat = lines.clone().into();
        screen.admit_server_chat(
            &off,
            DamageDisplayPolicy::from_mode(DamageDisplayMode::Screen),
        );
        assert_eq!(texts(&screen), ["readies", "starts"]);

        let mut log = SceneState::default();
        log.snapshot.chat = lines.clone().into();
        log.admit_server_chat(&off, DamageDisplayPolicy::from_mode(DamageDisplayMode::Log));
        assert_eq!(texts(&log), ["own hit", "readies", "miss", "starts"]);

        let own_rows = crate::chat_filter::ChatFilterPolicy {
            words: Some([1 << 6, 0]),
        };
        let incoming = meta_line(28, "incoming", BattlePacketKind::Action, 1, 0x0106, 7);
        let mut filtered = SceneState::default();
        filtered.snapshot.self_char_id = Some(7);
        filtered.snapshot.chat = vec![own_hit, incoming].into();
        filtered.admit_server_chat(&own_rows, DamageDisplayPolicy::default());
        assert_eq!(texts(&filtered), ["incoming"]);
    }

    #[test]
    fn omitting_the_policy_plugin_falls_back_to_both_and_keeps_chat_filtering() {
        #[derive(Resource, Default)]
        struct TestSource {
            next_snapshot: Option<Box<SceneSnapshot>>,
        }
        impl SceneSource for TestSource {
            fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>> {
                self.next_snapshot.take()
            }
            fn drain_deltas(&mut self) -> Vec<SceneDelta> {
                vec![]
            }
            fn drain_events(&mut self) -> Vec<ViewerEvent> {
                vec![]
            }
        }
        let mut app = App::new();
        app.init_resource::<TestSource>();
        app.init_resource::<SceneState>();
        app.init_resource::<EventLog>();
        app.init_resource::<EntityTable>();
        app.insert_resource(crate::chat_filter::ChatFilterPolicy {
            words: Some([1 << 6, 0]),
        });
        app.add_systems(Update, ingest_system::<TestSource>);

        let mut snapshot = SceneSnapshot {
            self_char_id: Some(7),
            chat_filter_words: Some([1 << 6, 0]),
            ..Default::default()
        };
        snapshot.chat.push(meta_line(
            20,
            "own hit",
            kuluu_snapshot::BattlePacketKind::Action,
            1,
            7,
            0x0106,
        ));
        snapshot.chat.push(meta_line(
            28,
            "incoming",
            kuluu_snapshot::BattlePacketKind::Action,
            1,
            0x0106,
            7,
        ));
        app.world_mut().resource_mut::<TestSource>().next_snapshot = Some(Box::new(snapshot));
        app.update();
        assert_eq!(texts(app.world().resource::<SceneState>()), ["incoming"]);
    }

    fn ent(id: u32, x: f32) -> Entity {
        Entity {
            id,
            act_index: 1,
            kind: EntityKind::Pc,
            name: Some(format!("e{id}")),
            pos: Vec3 { x, y: 0.0, z: 0.0 },
            heading: 0,
            hp_pct: Some(100),
            bt_target_id: 0,
            face_target: 0,
            position_update: None,
            name_vis: None,
            claim_id: 0,
            speed: 0,
            speed_base: 0,
            look: None,
            animation: 0,
            animationsub: 0,
            mount: None,
            status: 0,
            char_flags: Default::default(),
            monstrosity: false,
            monster_name: None,
            costume: None,
        }
    }

    #[test]
    fn debug_lines_hidden_unless_dev_hud() {
        assert!(!chat_line_visible(ChatChannel::Debug, false));
        assert!(chat_line_visible(ChatChannel::Debug, true));
    }

    #[test]
    fn non_debug_lines_visible_regardless_of_dev_hud() {
        for channel in [ChatChannel::System, ChatChannel::Say, ChatChannel::Battle] {
            assert!(chat_line_visible(channel, false));
            assert!(chat_line_visible(channel, true));
        }
    }

    #[test]
    fn delta_upserts_and_removes_entities() {
        let mut snap = SceneSnapshot::default();
        snap.entities.push(ent(1, 0.0));
        snap.entities.push(ent(2, 5.0));

        let delta = SceneDelta {
            entities_upserted: vec![ent(1, 99.0), ent(3, 7.0)],
            entities_removed: vec![2],
            ..Default::default()
        };
        apply_delta(&mut snap, &delta);

        assert_eq!(snap.entities.len(), 2);
        let e1 = snap.entities.iter().find(|e| e.id == 1).unwrap();
        assert_eq!(e1.pos.x, 99.0, "id=1 must be updated, not duplicated");
        assert!(
            snap.entities.iter().any(|e| e.id == 3),
            "id=3 must be inserted"
        );
        assert!(
            !snap.entities.iter().any(|e| e.id == 2),
            "id=2 must be removed"
        );
    }

    #[test]
    fn delta_replaces_self_pos_and_stage() {
        let mut snap = SceneSnapshot::default();
        let delta = SceneDelta {
            stage: Some(Stage::InZone),
            self_pos: Some(Position {
                pos: Vec3 {
                    x: 1.0,
                    y: 2.0,
                    z: 3.0,
                },
                heading: 64,
                speed: 25,
                speed_base: 25,
            }),
            ..Default::default()
        };
        apply_delta(&mut snap, &delta);
        assert_eq!(snap.stage, Stage::InZone);
        assert_eq!(snap.self_pos.heading, 64);
        assert_eq!(snap.self_pos.pos.y, 2.0);
    }

    #[test]
    fn party_upsert_preserves_name_across_attr_only_update() {
        let mut snap = SceneSnapshot::default();
        let from_list = PartyMember {
            id: 42,
            act_index: 7,
            name: Some("Vanari".into()),
            hp: 2000,
            mp: 100,
            tp: 0,
            hp_pct: 100,
            mp_pct: 100,
            zone_no: 230,
            main_job: 1,
            main_job_lv: 75,
            sub_job: 6,
            sub_job_lv: 37,
            is_party_leader: true,
            is_alliance_leader: false,
            is_level_sync: false,
            in_mog_house: false,
            party_no: 0,
        };
        apply_delta(
            &mut snap,
            &SceneDelta {
                party_upserted: vec![from_list],
                ..Default::default()
            },
        );
        assert_eq!(snap.party.len(), 1);
        assert!(snap.party[0].is_party_leader);

        let from_attr = PartyMember {
            id: 42,
            act_index: 7,
            name: None,
            hp: 1500,
            mp: 100,
            tp: 1234,
            hp_pct: 75,
            mp_pct: 100,
            zone_no: 230,
            main_job: 1,
            main_job_lv: 75,
            sub_job: 6,
            sub_job_lv: 37,
            is_party_leader: false,
            is_alliance_leader: false,
            is_level_sync: false,
            in_mog_house: false,
            party_no: 0,
        };
        apply_delta(
            &mut snap,
            &SceneDelta {
                party_upserted: vec![from_attr],
                ..Default::default()
            },
        );
        assert_eq!(snap.party.len(), 1, "upsert by id");
        assert_eq!(snap.party[0].name.as_deref(), Some("Vanari"));
        assert!(snap.party[0].is_party_leader);
        assert_eq!(snap.party[0].hp, 1500, "HP overwritten");
    }

    #[test]
    fn delta_sets_myroom_and_none_is_no_change() {
        use kuluu_snapshot::MyRoom;
        let mut snap = SceneSnapshot::default();
        apply_delta(
            &mut snap,
            &SceneDelta {
                myroom: Some(MyRoom {
                    model: 256,
                    sub_map: 0,
                }),
                ..Default::default()
            },
        );
        assert_eq!(
            snap.myroom,
            Some(MyRoom {
                model: 256,
                sub_map: 0
            })
        );

        apply_delta(&mut snap, &SceneDelta::default());
        assert_eq!(
            snap.myroom,
            Some(MyRoom {
                model: 256,
                sub_map: 0
            }),
            "None delta must not clear myroom"
        );
    }

    #[test]
    fn event_scene_zone_overrides_zone_and_restores() {
        let mut snap = SceneSnapshot {
            zone_id: Some(236),
            ..Default::default()
        };
        let town = effective_zone_file_id(&snap);
        snap.event_scene_zone = Some(744);
        assert_eq!(effective_zone_file_id(&snap), Some(83935));
        snap.event_scene_zone = Some(230);
        assert_eq!(effective_zone_file_id(&snap), Some(330));
        snap.event_scene_zone = Some(540);
        assert_eq!(effective_zone_file_id(&snap), Some(640));
        snap.event_scene_zone = None;
        assert_eq!(effective_zone_file_id(&snap), town);
    }

    #[test]
    fn area_zone_draws_its_terrain_in_place_of_the_zone() {
        let mut snap = SceneSnapshot {
            zone_id: Some(286),
            ..Default::default()
        };
        snap.area_zone = Some(104);
        let area = effective_zone_file_id(&snap);
        snap.zone_id = Some(104);
        snap.area_zone = None;
        assert_eq!(area, effective_zone_file_id(&snap));
        assert!(area.is_some());
    }

    #[test]
    fn effective_zone_file_id_prefers_myroom_over_zone() {
        use kuluu_snapshot::MyRoom;
        let mut snap = SceneSnapshot {
            zone_id: Some(230),
            ..Default::default()
        };
        assert_eq!(effective_zone_file_id(&snap), Some(330));

        snap.myroom = Some(MyRoom {
            model: 257,
            sub_map: 0,
        });
        assert_eq!(
            effective_zone_file_id(&snap),
            Some(357),
            "myroom model must resolve via the MH table, not zone_id_to_mzb_file_id"
        );

        snap.myroom = None;
        assert_eq!(
            effective_zone_file_id(&snap),
            Some(330),
            "exit restores the town key"
        );
    }

    #[test]
    fn a_toast_renders_after_the_server_lines_it_followed() {
        let mut state = SceneState::default();
        arrive_server_line(&mut state, "echo");
        state.push_local_toast(chat_line("client", "/blarg"));

        let lines = rendered_chat(&state);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].sender, "mob");
        assert_eq!(lines[1].sender, "client");
    }

    fn chat_line(sender: &str, text: &str) -> ChatLine {
        ChatLine {
            spans: Vec::new(),
            channel: ChatChannel::System,
            sender: sender.into(),
            text: text.into(),
            server_ts: 0,
            local_seq: 0,
            stamp: String::new(),
            relation: None,
            result: None,
            battle: None,
        }
    }

    fn arrive_server_line(state: &mut SceneState, text: &str) {
        state.snapshot.chat.push(chat_line("mob", text));
        state.observe_server_chat();
    }

    fn rendered_texts(state: &SceneState) -> Vec<String> {
        rendered_chat(state)
            .iter()
            .map(|l| l.text.clone())
            .collect()
    }

    #[test]
    fn rendered_chat_interleaves_by_arrival_seq() {
        let mut state = SceneState::default();
        arrive_server_line(&mut state, "first");
        state.push_local_toast(chat_line("client", "middle"));
        arrive_server_line(&mut state, "last");

        assert_eq!(rendered_texts(&state), vec!["first", "middle", "last"]);
    }

    // The native viewer has no delta path (NativeSource::drain_deltas returns
    // empty), so every poll replaces the whole snapshot. A merge key derived from
    // array position is renumbered by that replacement and collapses to
    // all-server-then-all-toasts, which puts each newly arriving line above the
    // toast block instead of at the bottom (kuluu-zvc3).
    #[test]
    fn interleaving_survives_a_full_snapshot_resend() {
        let mut state = SceneState::default();
        arrive_server_line(&mut state, "first");
        state.push_local_toast(chat_line("client", "middle"));
        arrive_server_line(&mut state, "last");

        state.snapshot = state.snapshot.clone();
        state.observe_server_chat();
        assert_eq!(rendered_texts(&state), vec!["first", "middle", "last"]);

        arrive_server_line(&mut state, "newest");
        assert_eq!(
            rendered_texts(&state),
            vec!["first", "middle", "last", "newest"],
            "a line arriving after the toast must land at the bottom"
        );
    }

    // Absolute indices, not live positions: once the session evicts the oldest
    // lines, the survivors must keep their place relative to the toasts.
    #[test]
    fn eviction_from_session_history_does_not_reorder_survivors() {
        let mut state = SceneState::default();
        arrive_server_line(&mut state, "evicted");
        state.push_local_toast(chat_line("client", "toast"));
        arrive_server_line(&mut state, "kept");

        state.snapshot.chat.drop_oldest(1);
        state.snapshot.chat_base_seq += 1;
        state.observe_server_chat();

        assert_eq!(rendered_texts(&state), vec!["toast", "kept"]);
    }

    #[test]
    fn local_toast_cap_drops_oldest() {
        let mut state = SceneState::default();
        for i in 0..(LOCAL_TOAST_CAP + 5) {
            state.push_local_toast(ChatLine {
                spans: Vec::new(),
                channel: ChatChannel::System,
                sender: "client".into(),
                text: format!("toast {i}"),
                server_ts: 0,
                local_seq: 0,
                stamp: String::new(),
                relation: None,
                result: None,
                battle: None,
            });
        }
        assert_eq!(state.local_toasts.len(), LOCAL_TOAST_CAP);

        assert_eq!(state.local_toasts[0].text, "toast 5");
        assert!(state.dirty, "push must mark dirty for the panel");
    }

    #[test]
    fn a_repeated_history_keeps_its_judged_lines() {
        let mut state = SceneState::default();
        let source = ChatHistory::from(vec![ChatLine::default()]);
        let delivered = || SceneSnapshot {
            chat: source.clone(),
            ..Default::default()
        };
        let mut first = delivered();
        assert!(!state.keep_judged_chat(&mut first));
        state.snapshot = first;
        state.snapshot.chat[0].stamp = "[04:57]".into();
        let mut again = delivered();
        assert!(state.keep_judged_chat(&mut again));
        assert_eq!(again.chat[0].stamp, "[04:57]");
    }

    #[test]
    fn chat_appends_and_caps() {
        let mut snap = SceneSnapshot::default();
        let line = ChatLine {
            spans: Vec::new(),
            channel: ChatChannel::Say,
            sender: "x".into(),
            text: "hi".into(),
            server_ts: 0,
            local_seq: 0,
            stamp: String::new(),
            relation: None,
            result: None,
            battle: None,
        };
        let delta = SceneDelta {
            chat_appended: vec![line; CHAT_HISTORY_CAP + 5],
            ..Default::default()
        };
        apply_delta(&mut snap, &delta);
        assert_eq!(
            snap.chat.len(),
            CHAT_HISTORY_CAP + 5 - kuluu_snapshot::CHAT_HISTORY_DROP
        );
        assert_eq!(snap.chat_base_seq, kuluu_snapshot::CHAT_HISTORY_DROP as u64);
    }

    #[test]
    fn toasts_persist_through_snapshot_replacement() {
        #[derive(Resource, Default)]
        struct TestSource {
            next_snapshot: Option<Box<SceneSnapshot>>,
        }
        impl SceneSource for TestSource {
            fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>> {
                self.next_snapshot.take()
            }
            fn drain_deltas(&mut self) -> Vec<SceneDelta> {
                vec![]
            }
            fn drain_events(&mut self) -> Vec<ViewerEvent> {
                vec![]
            }
        }
        let mut app = App::new();
        app.init_resource::<TestSource>();
        app.init_resource::<SceneState>();
        app.init_resource::<EventLog>();
        app.init_resource::<EntityTable>();
        app.add_systems(Update, ingest_system::<TestSource>);

        app.world_mut()
            .resource_mut::<SceneState>()
            .push_local_toast(ChatLine {
                spans: Vec::new(),
                channel: ChatChannel::System,
                sender: "client".into(),
                text: "/sound on".into(),
                server_ts: 0,
                local_seq: 0,
                stamp: String::new(),
                relation: None,
                result: None,
                battle: None,
            });

        let mut s = SceneSnapshot::default();
        for text in ["server-a", "server-b"] {
            s.chat.push(ChatLine {
                spans: Vec::new(),
                channel: ChatChannel::Battle,
                sender: "mob".into(),
                text: text.into(),
                server_ts: 0,
                local_seq: 0,
                stamp: String::new(),
                relation: None,
                result: None,
                battle: None,
            });
        }
        app.world_mut().resource_mut::<TestSource>().next_snapshot = Some(Box::new(s));
        app.update();

        let state = app.world().resource::<SceneState>();
        assert_eq!(
            state.local_toasts.len(),
            1,
            "toast must survive snapshot replacement"
        );
        let lines = rendered_chat(state);
        assert_eq!(
            lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(),
            vec!["/sound on", "server-a", "server-b"],
            "the toast preceded both lines, so it keeps its place ahead of them"
        );
    }

    #[test]
    fn ingest_system_compiles_with_test_source() {
        #[derive(Resource, Default)]
        struct TestSource {
            next_snapshot: Option<Box<SceneSnapshot>>,
        }
        impl SceneSource for TestSource {
            fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>> {
                self.next_snapshot.take()
            }
            fn drain_deltas(&mut self) -> Vec<SceneDelta> {
                vec![]
            }
            fn drain_events(&mut self) -> Vec<ViewerEvent> {
                vec![]
            }
        }
        let mut app = App::new();
        app.init_resource::<TestSource>();
        app.init_resource::<SceneState>();
        app.init_resource::<EventLog>();
        app.init_resource::<EntityTable>();
        app.add_systems(Update, ingest_system::<TestSource>);

        let s = SceneSnapshot {
            stage: Stage::InZone,
            ..Default::default()
        };
        app.world_mut().resource_mut::<TestSource>().next_snapshot = Some(Box::new(s));
        app.update();
        assert_eq!(
            app.world().resource::<SceneState>().snapshot.stage,
            Stage::InZone
        );
        assert!(app.world().resource::<SceneState>().dirty);

        app.update();
        assert!(!app.world().resource::<SceneState>().dirty);
    }

    #[test]
    fn empty_poll_frame_does_not_tick_scene_state() {
        #[derive(Resource, Default)]
        struct TestSource {
            next_snapshot: Option<Box<SceneSnapshot>>,
        }
        impl SceneSource for TestSource {
            fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>> {
                self.next_snapshot.take()
            }
            fn drain_deltas(&mut self) -> Vec<SceneDelta> {
                vec![]
            }
            fn drain_events(&mut self) -> Vec<ViewerEvent> {
                vec![]
            }
        }
        #[derive(Resource, Default)]
        struct ChangedProbe(bool);
        fn probe(state: Res<SceneState>, mut p: ResMut<ChangedProbe>) {
            p.0 = state.is_changed();
        }

        let mut app = App::new();
        app.init_resource::<TestSource>();
        app.init_resource::<SceneState>();
        app.init_resource::<EventLog>();
        app.init_resource::<ChangedProbe>();
        app.init_resource::<EntityTable>();
        app.add_systems(Update, (ingest_system::<TestSource>, probe).chain());

        app.world_mut().resource_mut::<TestSource>().next_snapshot =
            Some(Box::new(SceneSnapshot::default()));
        app.update();
        assert!(
            app.world().resource::<ChangedProbe>().0,
            "snapshot arrival must tick SceneState"
        );

        app.update();
        assert!(
            !app.world().resource::<ChangedProbe>().0,
            "an empty poll frame must not tick SceneState (dirty clear bypasses change detection)"
        );
    }

    /// The committed pose reaches the scene with its event, ahead of the next snapshot.
    #[test]
    fn a_committed_event_pose_updates_the_scene_before_the_next_snapshot() {
        #[derive(Resource, Default)]
        struct TestSource {
            events: Vec<ViewerEvent>,
        }
        impl SceneSource for TestSource {
            fn poll_snapshot(&mut self) -> Option<Box<SceneSnapshot>> {
                None
            }
            fn drain_deltas(&mut self) -> Vec<SceneDelta> {
                vec![]
            }
            fn drain_events(&mut self) -> Vec<ViewerEvent> {
                std::mem::take(&mut self.events)
            }
        }
        const NPC: u32 = 0x0100_0123;
        let committed = Vec3 {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        };
        let mut app = App::new();
        app.init_resource::<TestSource>();
        app.init_resource::<SceneState>();
        app.init_resource::<EventLog>();
        app.init_resource::<EntityTable>();
        app.add_systems(Update, ingest_system::<TestSource>);
        app.world_mut()
            .resource_mut::<SceneState>()
            .snapshot
            .entities
            .push(ent(NPC, 0.0));
        app.world_mut()
            .resource_mut::<TestSource>()
            .events
            .push(ViewerEvent::EventActorPlaced {
                id: NPC,
                pos: committed,
                heading: 68,
            });

        app.update();

        let state = app.world().resource::<SceneState>();
        assert_eq!(state.snapshot.entities[0].pos, committed);
        assert_eq!(state.snapshot.entities[0].heading, 68);
        assert!(state.dirty);
    }

    fn pm(id: u32, hp: u32, hp_pct: u8) -> PartyMember {
        PartyMember {
            id,
            act_index: id as u16,
            name: Some("X".into()),
            hp,
            mp: 0,
            tp: 0,
            hp_pct,
            mp_pct: 0,
            zone_no: 0,
            main_job: 0,
            main_job_lv: 0,
            sub_job: 0,
            sub_job_lv: 0,
            is_party_leader: false,
            is_alliance_leader: false,
            is_level_sync: false,
            in_mog_house: false,
            party_no: 0,
        }
    }

    #[test]
    fn resolve_self_uses_self_char_id_when_present() {
        let party = vec![pm(1, 100, 100), pm(42, 500, 80)];
        let me = resolve_self(&party, Some(42));
        assert_eq!(me.unwrap().hp, 500);
    }

    #[test]
    fn resolve_self_falls_back_to_first_when_id_unknown() {
        let party = vec![pm(1, 100, 100), pm(42, 500, 80)];
        let me = resolve_self(&party, None);
        assert_eq!(me.unwrap().hp, 100);
    }

    #[test]
    fn resolve_self_falls_back_to_first_when_id_not_in_party() {
        let party = vec![pm(1, 100, 100), pm(42, 500, 80)];
        let me = resolve_self(&party, Some(999));
        assert_eq!(me.unwrap().hp, 100);
    }

    #[test]
    fn resolve_self_returns_none_for_empty_party() {
        let party: Vec<PartyMember> = vec![];
        assert!(resolve_self(&party, Some(42)).is_none());
    }

    fn show_cue(server_id: u32) -> SourceEventUpdate {
        SourceEventUpdate::Event(crate::source::SourceEvent {
            event: ViewerEvent::Cutscene {
                cue: kuluu_snapshot::CutsceneCue::ActorHide {
                    target: kuluu_snapshot::CutsceneActor::Entity { server_id },
                    hide: false,
                },
            },
            action_receipt: None,
        })
    }

    /// A consumer that reads the ring once per frame sees every event of a burst
    /// larger than the ring, in order.
    #[test]
    fn a_burst_larger_than_the_ring_reaches_a_once_per_frame_reader_whole() {
        let mut log = EventLog::default();
        let burst = EVENT_LOG_CAP * 2 + 5;
        log.admit_source_updates((0..burst as u32).map(show_cue).collect());
        let mut seen = Vec::new();
        let mut cursor = 0u64;
        for _ in 0..4 {
            for (index, event) in log.recent_with_index() {
                if index < cursor {
                    continue;
                }
                let ViewerEvent::Cutscene {
                    cue:
                        kuluu_snapshot::CutsceneCue::ActorHide {
                            target: kuluu_snapshot::CutsceneActor::Entity { server_id },
                            ..
                        },
                } = event
                else {
                    panic!("unexpected event {event:?}");
                };
                seen.push(*server_id);
            }
            cursor = log.pushed_total;
            log.admit_source_updates(Vec::new());
        }
        assert_eq!(seen, (0..burst as u32).collect::<Vec<_>>());
    }

    /// A scope change after a deferred event waits for that event.
    #[test]
    fn a_deferred_event_keeps_its_place_before_a_later_invalidate() {
        let mut log = EventLog::default();
        let mut updates: Vec<_> = (0..EVENT_LOG_CAP as u32 + 1).map(show_cue).collect();
        updates.push(SourceEventUpdate::Invalidate);
        let revision = log.receipt_revision();
        log.admit_source_updates(updates);
        assert_eq!(log.pushed_total, EVENT_LOG_CAP as u64);
        assert_eq!(log.receipt_revision(), revision);
        log.admit_source_updates(Vec::new());
        assert_eq!(log.pushed_total, EVENT_LOG_CAP as u64 + 1);
        assert_eq!(log.receipt_revision(), revision + 1);
    }
}
