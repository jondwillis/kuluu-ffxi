//! Session-side bridge from the event-trigger packets (0x32) to the event VM.
//!
//! Holds the per-zone event + dialog DATs and the active [`DialogRunner`] across
//! player interactions, turning VM yields into real [`DialogState`]s. When no
//! event DAT can drive an admitted trigger, [`DialogSession::begin`] returns
//! an [`Undriveable`](Begin::Undriveable) outcome. The caller auto-releases that event (EVENT_END)
//! rather than pin the character InEvent behind an empty dialog.

use std::sync::Arc;

use crate::event_bus::EventSender;
use ffxi_dat::dmsg::{
    plain_marker, StringDat, MARKER_CHOCOBO_NAME, MARKER_ITEM, MARKER_KEY_ITEM,
    MARKER_KEY_ITEM_ARTICLED, MARKER_KEY_ITEM_PLURAL, MARKER_LINE_STRING, MARKER_LITERAL_ITEM,
    MARKER_LITERAL_ITEM_ARTICLED, MARKER_LITERAL_ITEM_DEFINITE, MARKER_LITERAL_ITEM_PLURAL,
    MARKER_LITERAL_KEY_ITEM, MARKER_LITERAL_KEY_ITEM_PLURAL, MARKER_NUM, MARKER_PLAYER_NAME,
    MARKER_SPEAKER_NAME, MARKER_STATUS_ADJECTIVE, MARKER_STATUS_NOUN,
};
use ffxi_dat::event_dat::{EventBlockSource, EventDat};
use ffxi_dat::journal_metadata::MissionMetadataTable;
use ffxi_dat::DatRoot;
use ffxi_event::{
    ActorLookup, DialogRunner, DialogStep, EventCue, FourCc, FrameSegment, ListSelection,
    PendingTag, QueryConfirm,
};
use ffxi_proto::linkshell_concierge::{ConciergeEntry, ConciergePacket};

use crate::state::{AgentEvent, CutsceneActor, CutsceneCue, DialogState};
use hide_targets::retain_participant_hides;

struct ActiveEvent {
    /// The zone the event runs in. A redirected event loads its tables from another id.
    event_zone: u16,
    unique_no: u32,
    act_index: u16,
    /// The event id the VM runs — `EventPara` from the trigger packet, echoed in
    /// the 0x05B EVENT_END `EventPara` field the server validates.
    event_id: u16,
    /// Opaque id for the agent event stream (`unique_no << 16 | event_id`).
    agent_event_id: u32,
    npc_name: Option<String>,
}

/// Outcome of advancing an in-progress event after a player response.
#[derive(Clone)]
pub enum Advance {
    /// Show the next frame.
    Frame(Box<DialogState>),
    /// Stage EVENT_END with `end_para` as its result value.
    /// The result is shared Work_Zone[1], or the cancellation sentinel.
    /// The transport owner releases the event only after successful local submission.
    Ended {
        end_para: u32,
        final_position: Option<ffxi_event::vm::scene::EventPosition>,
        /// The cancel line for a stalled or stopped event: the caller emits
        /// it as [`AgentEvent::Error`](crate::state::AgentEvent) and closes
        /// the cutscene scope with [`EventSessionExit::Cancelled`].
        error: Option<String>,
    },
    /// The event remains active without a new frame, including during acknowledgement waits.
    /// Outgoing commands travel through the prepared action stream.
    Waiting,
}

/// Outcome of starting a VM-driven event.
/// Why an event could not be driven. Collapsing these into one message hid
/// which half of the pipeline failed: a missing string DAT and an event id no
/// block in the zone authors are different bugs with the same symptom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndriveableReason {
    /// No dialog (dmsg) DAT for the zone — every event in it is undriveable.
    NoStrings,
    /// No event DAT for the zone.
    NoEventDat,
    /// No block in the zone authors this event id — not the entity's own, not
    /// the zone master, and not a sole owner elsewhere (see
    /// [`EventDat::block_for_event`]).
    ///
    /// [`EventDat::block_for_event`]: ffxi_dat::event_dat::EventDat::block_for_event
    NoEventEntry,
    /// The VM stopped on an opcode it cannot advance past.
    StoppedOnOpcode,
}

impl UndriveableReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoStrings => "no string DAT for zone",
            Self::NoEventDat => "no event DAT for zone",
            Self::NoEventEntry => "no block in this zone authors that event id",
            Self::StoppedOnOpcode => "unimplemented opcode",
        }
    }
}

/// Why a stalled or stopped event is being cancelled, for the chat line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StallReason {
    /// Parked with nothing that can move it.
    NoOpcodeCanAdvance,
    /// The s2c ack never arrived.
    ServerDidNotAnswer,
    /// The renderer never reported the routine finished.
    AnimationNeverFinished,
    /// The timed wait's units stopped moving.
    WaitNotTicking,
    /// No block in the zone authors this event id.
    NoScriptForEvent,
    /// The VM stopped on an opcode it cannot advance past.
    UnsupportedOpcode,
    /// The event opened the zone window and the install gave no zone table.
    NoZoneTable,
}

impl StallReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NoOpcodeCanAdvance => "no opcode can advance",
            Self::ServerDidNotAnswer => "server did not answer",
            Self::AnimationNeverFinished => "animation never finished",
            Self::WaitNotTicking => "wait not ticking",
            Self::NoScriptForEvent => "no script for this event",
            Self::UnsupportedOpcode => "unsupported opcode",
            Self::NoZoneTable => "no zone table in the install",
        }
    }
}

/// The diagnostic a stalled or stopped event ends with: one shape for every
/// cancel, the reason naming what broke.
pub(crate) fn cutscene_error_line(
    event_id: u16,
    zone: u16,
    op: u8,
    ep: usize,
    reason: StallReason,
) -> String {
    format!(
        "Cutscene error: event {event_id} in zone {zone} stalled at 0x{op:02X} \
         (offset {ep}, {}); cancelled.",
        reason.as_str()
    )
}

/// A server trigger cannot replace the event that currently owns the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventAlreadyActive;

pub enum Begin {
    /// Show the first frame and wait for the player.
    Frame(Box<DialogState>),
    /// The VM ran the whole event without producing a dialog frame
    /// (choreography-only or bookkeeping script) — the caller sends EVENT_END
    /// with `end_para`, same as [`Advance::Ended`].
    Ended { end_para: u32 },
    /// The VM can't drive the event. `stopped_op` is set only when the bytecode
    /// itself hit an opcode we cannot advance past; the other reasons never
    /// reach the VM at all.
    Undriveable {
        stopped_op: Option<u8>,
        reason: UndriveableReason,
    },
    /// The event remains active while timed work or an acknowledgement is pending.
    Waiting,
}

/// The shared-table number the reference adds to an `EventNum2` that names no
/// zone of its own (0x100AED00, docs/ui-quad-zone-string-resolver-static-research-20261202.md).
const EVENT_TABLE_REDIRECT: u16 = 1000;

/// The table id both event DATs load from: `EventNum` when `EventNum2` repeats
/// it, else `EventNum2 + 1000`.
pub fn event_table_id(event_num: u16, event_num2: u16) -> u16 {
    if event_num == event_num2 {
        event_num
    } else {
        event_num2.saturating_add(EVENT_TABLE_REDIRECT)
    }
}

/// One server-dispatched event trigger, normalised across 0x32/0x33/0x34.
#[derive(Debug, Clone)]
pub struct EventTrigger {
    /// The zone the server raised the event in (`EventNum`).
    pub event_zone: u16,
    pub mode: u16,
    /// Selects both the event-bytecode DAT and the dialog DAT; see
    /// [`event_table_id`].
    pub table_id: u16,
    pub unique_no: u32,
    pub act_index: u16,
    pub event_id: u16,
    /// `num[8]`, the numerics behind the `{Num:N}` markers. Empty on 0x32,
    /// which carries none.
    pub params: Vec<i32>,
    pub npc_name: Option<String>,
}

/// The low bits of an entity id are its index in the zone's actor table.
const ACTOR_INDEX_MASK: u32 = 0x03FF;

/// The prompt of an event text-input bar, chosen by window type. The pinned
/// reference shows a different label for each of types 1 to 5 (the Chocobet
/// counter passes type 1; the casket, exchange and furnace events pass 2).
/// Type 0 draws no d_msg label; its bar uses the menu resource's own
/// 'Password:' label (Chululu event 199, 0x71 case 0x00). Other types show
/// 'Enter number:' here.
fn text_input_prompt(window: i32) -> &'static str {
    match window {
        0 => "Password:",
        1 | 3 => "Enter quill amount:",
        4 => "Enter password:",
        5 => "Enter name:",
        _ => "Enter number:",
    }
}

/// Ticks of the reference's frame-delta clock in one second.
const TICKS_PER_SECOND: f32 = ffxi_dat::dmsg::TICKS_PER_SECOND as f32;

/// The delivery inputs of one event update. The clock is whole sixtieths of
/// measured wall time with the fraction carried; it is distinct from the
/// fractional elapsed time WAIT consumes, and it is never floored or capped.
#[derive(Debug, Default)]
struct DeliveryFeed {
    readiness: ffxi_event::DeliveryReadiness,
    /// The budget the next event pass reads.
    ticks: u32,
    carry: f64,
    last_publish: Option<std::time::Instant>,
}

impl DeliveryFeed {
    /// Whole sixtieths in `elapsed_secs` plus the carry; the remainder stays carried.
    fn publish(&mut self, elapsed_secs: f64) -> u32 {
        let total = self.carry + elapsed_secs.max(0.0) * f64::from(TICKS_PER_SECOND);
        let whole = total.floor();
        self.carry = total - whole;
        self.ticks = whole as u32;
        self.ticks
    }

    /// Publish after the pass, from the wall time since the previous publication.
    /// The first update has no earlier mark and uses the nominal period.
    fn publish_after_pass(&mut self, now: std::time::Instant, nominal_secs: f32) {
        let elapsed = self.last_publish.map_or(f64::from(nominal_secs), |last| {
            now.saturating_duration_since(last).as_secs_f64()
        });
        self.last_publish = Some(now);
        self.publish(elapsed);
    }
}

/// The message frame that is up and the ticks left on its current segment.
struct SegmentClock {
    frame: ffxi_event::DialogFrame,
    /// `None` while only a confirm ends the segment.
    ticks_left: Option<i64>,
}

/// The least time between an event starting an actor motion and its end, so the
/// routine and its sound start before the event end packet leaves (docs/home-point-bind-effect-paired-observations-2-20261202.json:
/// the reference sends it 0.02 to 0.67 s after the sound starts).
const END_AFTER_MOTION_SECS: f32 = 0.25;

pub struct DialogSession {
    /// Clearing or replacing an event invalidates every prepared batch from its previous generation.
    submission_scope: u64,
    staged_end: Option<Advance>,
    /// Seconds left of [`END_AFTER_MOTION_SECS`] since the latest actor motion.
    motion_settle_secs: f32,
    /// `staged_end` waits for `motion_settle_secs` to run out.
    end_held: bool,
    completion_prepared: bool,
    /// Frames ordered before the scalar outcome, including after normal event finish.
    published_dialogs: Vec<DialogState>,
    cancel_policy_update: Option<bool>,
    /// The event-cancel enable. It outlives each event and resets on zone change.
    cancel_enable: ffxi_event::CancelEnable,
    /// Opcode 0x20 has given the player back the controls in the running event.
    player_released: bool,
    /// Flags a 0x38 local-mode write left; with 0x2000 set they block an idle release.
    secondary_flags: u32,
    dat_root: Option<Arc<DatRoot>>,
    item_wording: ItemWording,
    /// The first parameter of the latest basic message (0x029), or 0 before
    /// one arrives. A zone message's gil code prints it, not its own parameter.
    last_basic_param: i32,
    /// The logged-in character the `{PlayerName}` and `{PlayerGender}` markers name.
    player: DialogPlayer,
    /// The player's server id: the wire id a LocalPlayer emote cue resolves to.
    player_id: u32,
    loaded_event_zone: Option<u16>,
    loaded_string_zone: Option<u16>,
    /// Instance overlay in force: the zone it belongs to and its `ZoneSubNo`.
    /// While that zone is current, its dialog and event tables come from the overlay.
    instance_overlay: Option<(u16, u16)>,
    loaded_event_overlay: Option<u16>,
    loaded_string_overlay: Option<u16>,
    loaded_zone_rects_zone: Option<u16>,
    /// The event zone's range rects 0x82 RANGE_RECT hit-tests against, loaded
    /// from the zone resource DAT's RID chunks (ffxi-dat zone_interaction,
    /// research/XiEvents/OpCodes/0x0082.md).
    zone_rects: Option<std::sync::Arc<Vec<ffxi_dat::zone_interaction::ZoneInteraction>>>,
    event_dat: Option<Arc<EventDat>>,
    player_position: Option<ffxi_event::vm::scene::EventPosition>,
    /// Where the running event draws the player. The player's own position
    /// stays put until the event ends.
    drawn_self: std::cell::Cell<Option<crate::state::Position>>,
    /// The snapshot still carries a drawn pose. The tick clears it once no
    /// event draws the player.
    drawn_published: std::cell::Cell<bool>,
    /// The mode word of the packet that started the event.
    start_mode: u16,
    /// The event string slots. They outlive events: s2c 0x033 and 0x05D fill
    /// them, s2c 0x059 fills slot 0, and 0x032 and 0x034 leave the previous
    /// content.
    event_strings: [[u8; 16]; 4],
    /// The pending-string slots 0xB4 case 1 reads. They outlive events: s2c
    /// 0x033, s2c 0x05D and case 4 fill them; s2c 0x059 leaves them unchanged
    /// (docs/packet-audit-pending-str-tables-implement-5f9d-w58-20261228.json).
    pending_strings: [[u8; 16]; 4],
    /// The four start strings of the s2c 0x033 trigger the next event begins
    /// from; they replace the event string slots.
    start_strings: Option<[[u8; 16]; 4]>,
    /// A 0x52 case 2 key admitted during the participant load. The next
    /// begin hands it to the new runner before the first actor pass.
    start_server_cancel: Option<u32>,
    scene_actions: Vec<ffxi_event::vm::scene::SceneAction>,
    strings: Option<StringDat>,
    runner: Option<DialogRunner>,
    active: Option<ActiveEvent>,
    /// Cues drained from the VM after each step, held until the caller takes
    /// them: a step that ends the event still emits them (the chocobo rental's
    /// fade-in lands in the step that ends the script).
    cues: Vec<ResolvedCue>,
    /// Per-zone fishing-era reconciliation state, built lazily on the first
    /// TALKNUM-family message of the zone.
    fishing: std::collections::HashMap<u16, FishingEra>,
    /// The Fish Ranking fetch in flight, cleared with the event.
    fish_ranking: crate::fish_ranking::FishRankingFetch,

    /// Last known position of every entity since the zone-in, in event
    /// coordinates: server placements, then event places and walk steps. A
    /// scene seeds each actor's start position from it.
    entity_positions: std::collections::HashMap<u32, ffxi_event::vm::scene::EventPosition>,
    /// The retail entity Type byte (ent+0xEE) of every 0x0E'd entity, keyed by
    /// the entity's server id and target index: the input the VM's 0x5B/0x66
    /// load gate reads. Fed from
    /// [`crate::session::event_transport::receive`]; an absent entry is Type 0.
    /// research/XiEvents/OpCodes/0x005B.md
    /// Retail field and offset are partial: docs/reference-citation-events-dialog-contracts.json.
    entity_types: std::collections::HashMap<u32, u8>,
    actor_table_positions: std::collections::HashMap<u32, u16>,
    /// The entities whose last positioned 0x00E told the client to keep the server
    /// height, by server id. An event does not ground them.
    server_height_holds: Arc<std::collections::HashSet<u32>>,
    /// The zone collision that events ground their actors on.
    event_ground: crate::event_ground::EventGroundSlot,
    /// Entity display names by target index, as of the last event trigger. The
    /// VM's 0xB7 case 1 reads them.
    actor_names: Arc<std::collections::HashMap<u16, String>>,
    /// Party and alliance records that event member selectors resolve through.
    group: ffxi_event::vm::scene::GroupRoster,
    /// Member names and open Mog Houses, which the roster does not carry.
    member_details: group_roster::MemberDetails,
    /// The concierge records of the talk, in slot order (s2c 0x048). A list pick
    /// and the `7F 81` text code read them until the next event starts.
    concierge_listing: Vec<ConciergeEntry>,
    /// The global weather forecast table 0x72 GETWEATHER reads, loaded once
    /// from the install's forecast DATs and shared across every runner
    /// (research/XiEvents/OpCodes/0x0072.md). `None` until the first event
    /// that needs it (or the install has no forecast DATs).
    weather_forecast: Option<std::sync::Arc<ffxi_dat::weather::WeatherForecast>>,
    /// The client game clock 0x83 stores, synced from the zone-in `GameTime`
    /// and nowhere else. `None` before the first zone-in.
    game_clock: Option<ffxi_event::vm::ClientGameClock>,
    /// The songs of the zone's music slots, which name the song that plays when an event starts.
    zone_songs: crate::zone_songs::ZoneSongs,
    /// The work store every event of this character session runs in.
    event_work: ffxi_event::EventWork,
    /// The Casting Time pane readout installed on every event VM.
    casting_time: ffxi_event::CastingTimeReadout,
    /// The host's window aspect, read as each event starts.
    background_aspect: crate::background_aspect_record::BackgroundAspectRecord,
    /// The music player installed on every event VM, once the host names one.
    music: Option<ffxi_event::MusicReadout>,
    /// The race data installed on every event VM.
    chocobo_race_data: Option<ffxi_event::ChocoboRaceData>,
    pending_motion_holds: PendingMotionHolds,
    /// Whether a frame was displayed before the last step, so
    /// [`take_frame_closed`](Self::take_frame_closed) fires exactly once per
    /// up→down transition instead of on every tick parked after it.
    frame_was_up: bool,
    /// The runner holds an open text-input window; the next
    /// [`Drive::Text`](crate::session::event_transport::Drive::Text) answers it.
    text_input_open: bool,
    /// The segment of the message frame that is up and the ticks left on its
    /// wait (docs/event-prompt-codes-research-20261202.md). While a timed
    /// segment is up, [`tick`](Self::tick) subtracts the whole sixtieths of
    /// each update and moves on at zero: the next segment, or the next script
    /// step after the last one. `None` while no frame is up, and after the
    /// event ends.
    segment_clock: Option<SegmentClock>,
    /// The integer delivery clock for 0xB2 mode 0 and the readiness for mode 1.
    delivery: DeliveryFeed,
    /// Event motion residency for the 0x5B and 0x66 loads and the 0x6E emote
    /// files. It outlives each event and drops at zone change and login.
    motion_loader: crate::event_motion_loader::EventMotionLoader,
    /// Emote cues that wait for their motion file, in the order the VM emitted them.
    deferred_emotes: Vec<DeferredEmote>,
    emote_files: EmoteFiles,
    /// Event actor models that load, for the 0x80 waits. Cleared with the event.
    model_loader: crate::event_model_loader::EventModelLoader,
    /// The 0xB4 case 5 auto-confirm flag. While set, each update confirms the
    /// message frame that is up, through the same gate as a player confirm.
    /// Cleared when the event ends.
    auto_confirm: bool,
    /// Sub-area ids from event 0x75 case 2 that the map connection has not sent.
    sub_area_reports: Vec<u16>,
    pub(crate) walk_pacer: crate::session::event_transport::WalkPacer,
    /// Server requests that wait for the periodic send. Cleared with the event.
    pub(crate) held_requests: crate::session::event_transport::HeldRequests,
    /// The open odds board's refresh clock. Cleared with the event.
    pub(crate) chocobet_refresh: Option<crate::chocobet_refresh::BoardRefresh>,
    /// Per-zone dialog-numbering skew between the server and this install,
    /// learned from the messages themselves.
    skew: std::collections::HashMap<u16, ZoneTextSkew>,
    /// Whether the install numbers zone text as the server does, judged once
    /// at [`NUMBERING_ANCHOR_ZONE`] for zones with no landmark of their own.
    anchor_numbering: Option<bool>,
    /// The number table that zone text reads. s2c 0x05C writes it; a zone
    /// message overrides the slots that its packet carries.
    zone_nums: [i32; ZONE_NUM_SLOTS],
    /// The last-observed liveness tuple `(park, exec pointer, progress stamp)`
    /// and the instant it was first seen: a stall is the same tuple held
    /// across the park-specific grace.
    liveness: Option<(ffxi_event::Park, usize, u64, std::time::Instant)>,
    registration_result: Option<u16>,
    registration_update_acked: bool,
}

impl DialogSession {
    pub fn new(dat_root: Option<Arc<DatRoot>>, player_name: String) -> Self {
        Self {
            submission_scope: 0,
            staged_end: None,
            motion_settle_secs: 0.0,
            end_held: false,
            completion_prepared: false,
            published_dialogs: Vec::new(),
            cancel_policy_update: None,
            cancel_enable: ffxi_event::CancelEnable::default(),
            player_released: false,
            secondary_flags: 0,
            item_wording: ItemWording::new(dat_root.clone()),
            last_basic_param: 0,
            dat_root,
            player: DialogPlayer {
                name: player_name,
                race: None,
                member_names: Vec::new(),
                numbered_names: Vec::new(),
            },
            member_details: Default::default(),
            player_id: 0,
            loaded_event_zone: None,
            loaded_string_zone: None,
            instance_overlay: None,
            loaded_event_overlay: None,
            loaded_string_overlay: None,
            loaded_zone_rects_zone: None,
            zone_rects: None,
            event_dat: None,
            player_position: None,
            drawn_self: std::cell::Cell::new(None),
            drawn_published: std::cell::Cell::new(false),
            start_mode: 0,
            event_strings: [[0; 16]; 4],
            pending_strings: [[0; 16]; 4],
            start_strings: None,
            start_server_cancel: None,
            scene_actions: Vec::new(),
            strings: None,
            runner: None,
            active: None,
            cues: Vec::new(),
            fishing: std::collections::HashMap::new(),
            fish_ranking: crate::fish_ranking::FishRankingFetch::default(),

            entity_positions: std::collections::HashMap::new(),
            entity_types: std::collections::HashMap::new(),
            actor_table_positions: std::collections::HashMap::new(),
            server_height_holds: Arc::default(),
            event_ground: Default::default(),
            actor_names: Arc::default(),
            group: Default::default(),
            concierge_listing: Vec::new(),
            weather_forecast: None,
            game_clock: None,
            zone_songs: Default::default(),
            event_work: Default::default(),
            casting_time: Default::default(),
            background_aspect: Default::default(),
            music: None,
            chocobo_race_data: None,
            pending_motion_holds: std::collections::HashMap::new(),
            frame_was_up: false,
            text_input_open: false,
            segment_clock: None,
            delivery: DeliveryFeed::default(),
            motion_loader: Default::default(),
            deferred_emotes: Vec::new(),
            emote_files: EmoteFiles::default(),
            model_loader: Default::default(),
            auto_confirm: false,
            sub_area_reports: Vec::new(),
            walk_pacer: Default::default(),
            held_requests: Default::default(),
            chocobet_refresh: None,
            skew: std::collections::HashMap::new(),
            anchor_numbering: None,
            zone_nums: [0; ZONE_NUM_SLOTS],
            liveness: None,
            registration_result: None,
            registration_update_acked: false,
        }
    }

    /// The staging cues the VM emitted since the last drain, in execution
    /// order, with their actors resolved. Empty after one call. Drain after
    /// every [`begin`](Self::begin) / [`advance`](Self::advance) /
    /// [`cancel`](Self::cancel), including the ones that ended the event.
    pub fn take_cues(&mut self) -> Vec<ResolvedCue> {
        std::mem::take(&mut self.cues)
    }

    /// `(unique_no, act_index, event_id)` of the active VM-driven event, for the
    /// EVENT_END reply. `None` when no VM event is running (legacy path).
    pub fn active_end(&self) -> Option<(u32, u16, u16)> {
        self.active
            .as_ref()
            .map(|a| (a.unique_no, a.act_index, a.event_id))
    }

    /// Whether the running event holds the player. The event start takes the controls and opcode
    /// 0x20 changes that until the end.
    pub fn holds_player(&self) -> bool {
        self.active.is_some() && !self.player_released
    }

    /// The participants of `event_id` in `zone`, in event-file order. `None`
    /// is the local player; `Some(index)` is the actor at that entity index.
    /// The event waits for every participant to be loaded before it runs
    /// (docs/event-participant-load-gate-static-research-20261207.json).
    pub fn event_participants(&mut self, zone: u16, event_id: u16) -> Vec<Option<u16>> {
        self.ensure_event_dat(zone);
        self.event_dat
            .as_ref()
            .map(|dat| dat.actors_with_event(event_id))
            .unwrap_or_default()
            .into_iter()
            .map(participant_entity_index)
            .collect()
    }

    /// Record the 0x00A `ZoneSubNo` of a zone-in. A value in the overlay range
    /// selects the overlay tables for `zone`; any other value clears the overlay.
    pub fn set_zone_sub_no(&mut self, zone: u16, zone_sub_no: Option<u16>) {
        self.instance_overlay = zone_sub_no
            .filter(|n| {
                (ffxi_dat::zone_dat::OVERLAY_SUB_NO_MIN..=ffxi_dat::zone_dat::OVERLAY_SUB_NO_MAX)
                    .contains(n)
            })
            .map(|n| (zone, n));
    }

    fn overlay_for(&self, zone: u16) -> Option<u16> {
        self.instance_overlay
            .and_then(|(z, n)| (z == zone).then_some(n))
    }

    fn ensure_event_dat(&mut self, zone: u16) {
        let overlay = self.overlay_for(zone);
        self.ensure_event_table(zone, overlay);
    }

    fn ensure_event_table(&mut self, zone: u16, overlay: Option<u16>) {
        if self.loaded_event_zone == Some(zone) && self.loaded_event_overlay == overlay {
            return;
        }
        self.loaded_event_zone = Some(zone);
        self.loaded_event_overlay = overlay;
        self.event_dat = load_event_dat_for(self.dat_root.as_deref(), zone, overlay).map(Arc::new);
    }

    fn ensure_strings(&mut self, zone: u16) {
        let overlay = self.overlay_for(zone);
        self.ensure_string_table(zone, overlay);
    }

    fn ensure_string_table(&mut self, zone: u16, overlay: Option<u16>) {
        if self.loaded_string_zone == Some(zone) && self.loaded_string_overlay == overlay {
            return;
        }
        self.loaded_string_zone = Some(zone);
        self.loaded_string_overlay = overlay;
        self.strings = load_strings_for(self.dat_root.as_deref(), zone, overlay);
    }

    /// Load the global weather forecast table once, for 0x72 GETWEATHER
    /// (research/XiEvents/OpCodes/0x0072.md). The table is zone-independent,
    /// so it is cached for the session's life; a missing install or forecast
    /// DAT leaves it `None` and 0x72 advances without writing.
    fn ensure_weather_forecast(&mut self) {
        if self.weather_forecast.is_some() {
            return;
        }
        let Some(root) = self.dat_root.clone() else {
            return;
        };
        match ffxi_dat::weather::load_weather_forecast(&root) {
            Ok(forecast) => self.weather_forecast = Some(std::sync::Arc::new(forecast)),
            Err(e) => {
                tracing::debug!(
                    error = %e,
                    "could not load the weather forecast table; 0x72 will advance without writing"
                );
            }
        }
    }

    /// Load the event zone's range rects once, for 0x82 RANGE_RECT
    /// (research/XiEvents/OpCodes/0x0082.md). The RID table is per-zone, so it
    /// is cached per zone; a missing install or zone resource DAT leaves it
    /// empty and 0x82 always misses.
    fn ensure_zone_rects(&mut self, zone: u16) {
        if self.loaded_zone_rects_zone == Some(zone) {
            return;
        }
        self.loaded_zone_rects_zone = Some(zone);
        self.zone_rects = None;
        let Some(root) = self.dat_root.clone() else {
            return;
        };
        let Some(file_id) = ffxi_dat::zone_dat::zone_id_to_mzb_file_id(zone) else {
            return;
        };
        let Ok(loc) = root.resolve(file_id) else {
            return;
        };
        let Ok(bytes) = std::fs::read(loc.path_under(&root)) else {
            return;
        };
        match ffxi_dat::zone_interaction::from_dat(&bytes) {
            Ok(rects) => self.zone_rects = Some(std::sync::Arc::new(rects)),
            Err(e) => {
                tracing::debug!(
                    zone,
                    error = %e,
                    "could not parse the zone RID table; 0x82 will always miss"
                );
            }
        }
    }

    /// Admit a server trigger only when no event owns this session.
    /// Rejection preserves the runner, queued output and completion identity.
    /// It drops the start strings and the cancel key that were staged for the
    /// refused trigger, so that a later begin does not take them.
    pub fn begin(&mut self, trigger: EventTrigger) -> Result<Begin, EventAlreadyActive> {
        if self.active.is_some() {
            self.start_strings = None;
            self.start_server_cancel = None;
            return Err(EventAlreadyActive);
        }
        Ok(self.begin_admitted(trigger))
    }

    fn begin_admitted(&mut self, trigger: EventTrigger) -> Begin {
        let start_strings = self.start_strings.take();
        let server_cancel = self.start_server_cancel.take();
        self.clear();
        if let Some(strings) = start_strings {
            self.event_strings = strings;
            self.pending_strings = strings;
        }
        let event_strings = self.event_strings;
        let pending_strings = self.pending_strings;
        let EventTrigger {
            mode,
            event_zone,
            table_id,
            unique_no,
            act_index,
            event_id,
            params,
            npc_name,
        } = trigger;
        self.drawn_self.set(None);
        self.start_mode = mode;
        self.secondary_flags = 0;
        self.note_actor_table_position(unique_no, act_index);
        // The zone-in's ZoneSubNo overlay outranks the table id.
        let overlay = self.overlay_for(event_zone);
        self.ensure_event_table(table_id, overlay);
        self.ensure_string_table(table_id, overlay);
        self.ensure_weather_forecast();
        self.ensure_zone_rects(event_zone);
        let undriveable = |reason| Begin::Undriveable {
            stopped_op: None,
            reason,
        };
        let Some(strings) = self.strings.as_ref() else {
            return undriveable(UndriveableReason::NoStrings);
        };
        let Some(dat) = self.event_dat.as_ref() else {
            return undriveable(UndriveableReason::NoEventDat);
        };
        let Some((block, source)) = ffxi_event::EventVm::driving_block(dat, unique_no, event_id)
        else {
            return undriveable(UndriveableReason::NoEventEntry);
        };
        let participants = event_participant_cues(dat, event_id, unique_no);
        if source != EventBlockSource::OwnBlock {
            tracing::info!(
                zone = event_zone,
                unique_no = format!("0x{unique_no:08X}"),
                event_id,
                ?source,
                "event program resolved on another participating actor"
            );
        }
        let mut enable = self.cancel_enable;
        enable.begin_setup();
        enable.complete_setup();
        let Some(mut runner) = DialogRunner::start_staged(
            block,
            event_id,
            act_index,
            params,
            crate::session::EVENT_TICK_PERIOD,
            |runner| {
                runner.set_event_work(&self.event_work);
                runner.set_cancel_enable(enable);
                runner.set_actor_types(&self.entity_types);
                runner.set_entity_positions(&self.entity_positions);
                runner.set_server_height_holds(self.server_height_holds.clone());
                runner.set_event_ground(self.event_ground.for_zone(event_zone));
                if let Some(forecast) = self.weather_forecast.clone() {
                    runner.set_weather_forecast(forecast);
                }
                if let Some(rects) = self.zone_rects.clone() {
                    runner.set_zone_rects(rects);
                }
                runner.set_current_zone(event_zone as i32);
                if let Some(race) = self.player.race {
                    runner.set_player_race(race);
                }
                runner.set_player_name(&self.player.name);
                runner.set_actor_names(self.actor_names.clone());
                if let Some(clock) = self.game_clock {
                    runner.set_game_clock(clock);
                }
                runner.set_casting_time_readout(self.casting_time.clone());
                runner.set_event_data_entry_67(self.background_aspect.step());
                if let Some(data) = &self.chocobo_race_data {
                    runner.set_chocobo_race_data(data.clone());
                }
                runner.set_motion_residency(self.motion_loader.residency());
                runner.set_model_residency(self.model_loader.residency());
                runner.restore_strings(&event_strings, &pending_strings);
                // Bootstrap waits need motion lengths from the install that supplied this event.
                runner.set_dat_root(self.dat_root.clone());
                if let Some(position) = self.player_position {
                    runner.attach_scene(dat.clone(), block.actor, position);
                    for (&actor, &table_position) in &self.actor_table_positions {
                        runner.set_actor_presence(actor, Some(table_position));
                    }
                    runner.set_group_roster(self.group.clone());
                }
                runner.set_mog_visit_members(self.member_details.open_mog_houses(&self.group));
                let hour = self
                    .game_clock
                    .map(|clock| clock.vana_hour(std::time::Instant::now()));
                if let Some(track) = self.zone_songs.playing(hour) {
                    runner.set_playing_song(track);
                }
                if let Some(music) = &self.music {
                    runner.set_music_readout(music.clone());
                }
            },
        ) else {
            return undriveable(UndriveableReason::NoEventEntry);
        };
        if self.player_position.is_some() {
            for (owner, ordinal) in ffxi_event::EventVm::owner_blocks(dat, event_id) {
                if owner.actor != block.actor {
                    runner.spawn_owner(owner, ordinal);
                }
            }
        }
        runner.finish_bootstrap();
        if let Some(key) = server_cancel {
            runner.receive_server_cancel(key);
        }
        // The initialization update dispatches nothing; the next session tick opens dispatch.
        let step = runner.advance(None, strings);
        self.motion_loader.request(runner.take_motion_requests());
        self.model_loader.request(runner.take_model_requests());
        self.arm_segment(match &step {
            DialogStep::Frame(frame) => Some((**frame).clone()),
            _ => None,
        });
        self.scene_actions.extend(runner.take_scene_actions());
        self.cues.extend(participants);
        let raw_cues = runner.take_cues();
        self.cancel_enable = runner.cancel_enable();
        self.player_released = false;
        note_player_control(&mut self.player_released, &raw_cues);
        note_local_mode(&mut self.secondary_flags, &raw_cues);
        self.zone_songs.note_cues(&raw_cues);
        let raw_cues = self.take_session_cues(raw_cues);
        let raw_cues = arm_motion_holds(
            &mut runner,
            raw_cues,
            self.dat_root.as_deref(),
            unique_no,
            event_zone,
            &mut self.pending_motion_holds,
        );
        track_actor_positions(&raw_cues, &mut self.entity_positions, unique_no);
        let mut cues = raw_cues
            .into_iter()
            .map(|c| resolve_cue(c, unique_no, event_zone, self.player_id))
            .collect();
        retain_participant_hides(&mut cues, self.event_dat.as_deref(), event_id, unique_no);
        let cues = self.defer_cold_emotes(cues);
        self.cues.extend(cues);
        let active = ActiveEvent {
            event_zone,
            unique_no,
            act_index,
            event_id,
            agent_event_id: agent_event_id(unique_no, event_id),
            npc_name,
        };
        self.published_dialogs
            .extend(runner.take_frames().into_iter().map(|frame| {
                self.cues.extend(segment_sounds(&frame.segments));
                frame_to_dialog(
                    &active,
                    frame.finished(),
                    &self.player,
                    &self.item_wording,
                    &self.concierge_listing,
                    runner.cancel_armed(),
                )
            }));
        match step {
            DialogStep::Frame(frame) => {
                self.cues
                    .extend(segment_sounds(frame.segments.get(frame.segment)));
                let dialog = frame_to_dialog(
                    &active,
                    *frame,
                    &self.player,
                    &self.item_wording,
                    &self.concierge_listing,
                    runner.cancel_armed(),
                );
                self.runner = Some(runner);
                self.active = Some(active);
                Begin::Frame(Box::new(dialog))
            }
            DialogStep::Ended { end_para } => {
                self.cancel_enable.end();
                self.finish();
                Begin::Ended { end_para }
            }
            DialogStep::Stopped(op) => {
                self.cancel_enable.end();
                self.finish();
                Begin::Undriveable {
                    stopped_op: Some(op),
                    reason: UndriveableReason::StoppedOnOpcode,
                }
            }
            DialogStep::ListSelect => {
                let dialog = list_window_dialog(&active, runner.cancel_armed());
                self.runner = Some(runner);
                self.active = Some(active);
                Begin::Frame(Box::new(dialog))
            }
            DialogStep::AreaPick(picker) => {
                let Some(dialog) = area_picker::frame(
                    &active,
                    runner.cancel_armed(),
                    picker,
                    self.dat_root.as_deref(),
                ) else {
                    self.cancel_enable.end();
                    self.finish();
                    return Begin::Undriveable {
                        stopped_op: Some(area_picker::OPCODE),
                        reason: UndriveableReason::StoppedOnOpcode,
                    };
                };
                self.runner = Some(runner);
                self.active = Some(active);
                Begin::Frame(Box::new(dialog))
            }
            DialogStep::TextInput(input) => {
                let dialog = text_input_dialog(&active, runner.cancel_armed(), input);
                self.text_input_open = true;
                self.runner = Some(runner);
                self.active = Some(active);
                Begin::Frame(Box::new(dialog))
            }
            DialogStep::Waiting | DialogStep::AwaitServerAck(_) => {
                self.runner = Some(runner);
                self.active = Some(active);
                Begin::Waiting
            }
        }
    }

    /// Whether the admitted event still waits for its readiness tick.
    #[cfg(test)]
    pub(crate) fn readiness_pending(&self) -> bool {
        self.runner
            .as_ref()
            .is_some_and(DialogRunner::readiness_pending)
    }

    /// Admit a trigger, then run the readiness tick that delivers the first selected dispatch.
    /// A bootstrap frame from the admission moves to the published dialogs when the
    /// readiness tick shows a newer frame.
    #[cfg(test)]
    pub(crate) fn begin_ready(
        &mut self,
        trigger: EventTrigger,
    ) -> Result<Begin, EventAlreadyActive> {
        let begin = self.begin(trigger)?;
        if !self.readiness_pending() {
            return Ok(begin);
        }
        Ok(
            match (
                begin,
                self.tick(crate::session::EVENT_TICK_PERIOD.as_secs_f32()),
            ) {
                (Begin::Frame(shown), Advance::Frame(dialog)) => {
                    self.published_dialogs.push(*shown);
                    Begin::Frame(dialog)
                }
                (_, Advance::Frame(dialog)) => Begin::Frame(dialog),
                (_, Advance::Ended { end_para, .. }) => Begin::Ended { end_para },
                (begin, Advance::Waiting) => begin,
            },
        )
    }

    pub(crate) fn step(
        &mut self,
        drive: crate::session::event_transport::Drive,
        _permit: &crate::session::event_transport::DrivePermit,
    ) -> Advance {
        use crate::session::event_transport::Drive;
        match drive {
            // While the event waits for a server answer, the reference ignores
            // Escape and runs on when the reply arrives
            // (kuluu-session/src/session/event_transport/contracts/pending_tag.rs
            // `cancel_waits_for_the_pending_tag`). The cancel is not latched.
            Drive::BackCancel | Drive::Cancel if self.held_for_server_reply() => Advance::Waiting,
            // 0x42 locks the event, not its list window: the reference leaves
            // event 6100's list on Escape
            // (docs/linkshell-concierge-listing-paired-observations-20261206-w275.json).
            Drive::BackCancel
                if self.runner.as_ref().is_some_and(|runner| {
                    !runner.cancel_armed() && !runner.list_window_pending()
                }) =>
            {
                Advance::Waiting
            }
            Drive::BackCancel | Drive::Cancel => self.cancel(),
            Drive::Choice(choice) => match self.confirm_segment() {
                Some(advance) => advance,
                None => self.advance(Some(choice)),
            },
            Drive::Text(text) => self.submit_text(&text),
            Drive::Tick(seconds) => self.tick(seconds),
            Drive::ServerAck => self.ack_server(),
        }
    }

    /// Apply the player's response (dismiss, or `Some(index)` choice) and return
    /// the next frame or [`Advance::Ended`]. A dismissal returns
    /// [`Advance::Waiting`]; the next tick runs the script on. Call only while
    /// [`active_end`] is `Some`.
    ///
    /// [`active_end`]: Self::active_end
    fn advance(&mut self, choice: Option<u32>) -> Advance {
        let list_open = self
            .runner
            .as_ref()
            .is_some_and(DialogRunner::list_window_pending);
        if let (true, Some(slot)) = (list_open, choice) {
            return self.pick_concierge_slot(slot);
        }
        self.drive(|runner, strings| runner.answer(choice, strings))
    }

    /// Answer the open list window with the record in list slot `slot`. A slot
    /// that holds no record leaves the window open.
    fn pick_concierge_slot(&mut self, slot: u32) -> Advance {
        let Some(pick) = self.concierge_entry(slot).map(|entry| ListSelection {
            slot: entry.slot,
            group_id: entry.group_id,
            attributes: entry.attributes,
        }) else {
            return Advance::Waiting;
        };
        self.drive(|runner, strings| runner.answer_list(Some(pick), strings))
    }

    /// The concierge record in list slot `slot`.
    pub(crate) fn concierge_entry(&self, slot: u32) -> Option<&ConciergeEntry> {
        self.concierge_listing
            .iter()
            .find(|entry| u32::from(entry.slot) == slot)
    }

    /// Keep the records of one s2c 0x048 for the running talk.
    pub(crate) fn note_concierge_packet(&mut self, packet: &ConciergePacket) {
        packet.apply_to(&mut self.concierge_listing);
    }

    /// Answer the open text-input window. An empty line is a reply: the
    /// server receives an empty string, and the numeric poll reads 0.
    fn submit_text(&mut self, text: &str) -> Advance {
        if !self.text_input_open {
            return Advance::Waiting;
        }
        self.text_input_open = false;
        self.drive(|runner, strings| runner.submit_text(Some(text), strings))
    }

    /// The active event's `(actor, act_index, event_id)` while its script
    /// holds a text-input window open.
    pub fn text_input_target(&self) -> Option<(u32, u16, u16)> {
        self.text_input_open.then(|| self.active_end()).flatten()
    }

    /// Cancel the in-progress event from any frame (the Esc path): the VM
    /// reports the frame's cancel result and ends with
    /// [`ffxi_event::EVENT_CANCELLED_END_PARA`].
    fn cancel(&mut self) -> Advance {
        self.scene_actions.clear();
        self.text_input_open = false;
        self.drive(|runner, strings| runner.cancel(strings))
    }

    /// Arm the segment clock from the frame that just came up, or clear it
    /// for every other step (wait, tag, end).
    fn arm_segment(&mut self, frame: Option<ffxi_event::DialogFrame>) {
        self.segment_clock = frame.map(|frame| SegmentClock {
            ticks_left: frame.wait().ticks().map(i64::from),
            frame,
        });
    }

    /// A confirm while a message frame is up. A timed segment without skip
    /// ignores it; a segment with a later segment shows that one. `None`
    /// leaves the confirm to the script: the last segment, a menu, or no frame.
    fn confirm_segment(&mut self) -> Option<Advance> {
        let clock = self.segment_clock.as_ref()?;
        if !clock.frame.choices.is_empty() {
            return None;
        }
        if !clock.frame.wait().accepts_confirm() {
            return Some(Advance::Waiting);
        }
        clock.frame.has_next_segment().then(|| self.next_segment())
    }

    /// The 0xB4 case 5 key press: one confirm per update while the flag is
    /// set and a message frame without choices is up. A timed segment without
    /// skip ignores it, as a player confirm is. `None` when nothing advanced
    /// and the update runs as usual.
    fn auto_confirm_frame(&mut self) -> Option<Advance> {
        let clock = self.segment_clock.as_ref().filter(|_| self.auto_confirm)?;
        if !clock.frame.choices.is_empty() || !clock.frame.wait().accepts_confirm() {
            return None;
        }
        let advance = self.confirm_segment().unwrap_or_else(|| self.advance(None));
        (!matches!(advance, Advance::Waiting)).then_some(advance)
    }

    /// Show the segment after the current one as a new frame. The caller
    /// checked that one exists.
    fn next_segment(&mut self) -> Advance {
        let next = self
            .segment_clock
            .as_ref()
            .and_then(|clock| clock.frame.at_segment(clock.frame.segment + 1));
        let (Some(next), Some(active), Some(runner)) = (next, &self.active, &self.runner) else {
            return Advance::Waiting;
        };
        let dialog = frame_to_dialog(
            active,
            next.clone(),
            &self.player,
            &self.item_wording,
            &self.concierge_listing,
            runner.cancel_armed(),
        );
        self.cues
            .extend(segment_sounds(next.segments.get(next.segment)));
        self.arm_segment(Some(next));
        Advance::Frame(Box::new(dialog))
    }

    /// Supply the delivery readiness the next event pass reads. The provider
    /// calls this once per update, before the pass.
    pub fn set_delivery_readiness(&mut self, readiness: ffxi_event::DeliveryReadiness) {
        self.delivery.readiness = readiness;
    }

    /// The motion file of an emote that the loader must bring in. `None` when
    /// the session cannot name it: the cue then leaves at once. Only the
    /// player's race is known here, so another actor's emote does not wait.
    fn emote_motion(
        &mut self,
        actor_id: u32,
        wire: CutsceneActor,
        emote_id: u16,
        param: u16,
    ) -> Option<ffxi_event::ExtSchedulerMotion> {
        if wire != CutsceneActor::LocalPlayer && actor_id != self.player_id {
            return None;
        }
        let race = self.player.race?;
        let (offset, _) = ffxi_vocab::emote_anim::emote_routine(emote_id, param)?;
        let base = *self.emote_files.0.get(&race)?;
        Some(ffxi_event::ExtSchedulerMotion::Event(
            u32::from(base) + offset,
        ))
    }

    /// Hold back each emote cue whose motion file is not resident and request
    /// the file. The VM's 0x99 hold is already armed, so it waits for the load
    /// and then for the renderer's report. A later emote of an actor that
    /// waits stays behind it.
    fn defer_cold_emotes(&mut self, cues: Vec<ResolvedCue>) -> Vec<ResolvedCue> {
        let mut ready = Vec::with_capacity(cues.len());
        for cue in cues {
            let ResolvedCue::Emote {
                actor_id,
                wire,
                emote_id,
                param,
            } = cue
            else {
                ready.push(cue);
                continue;
            };
            let Some((_, routine)) = ffxi_vocab::emote_anim::emote_routine(emote_id, param) else {
                ready.push(cue);
                continue;
            };
            let motion = self.emote_motion(actor_id, wire, emote_id, param);
            let cold = motion.is_some_and(|motion| !self.motion_loader.is_resident(motion));
            let queued = self.deferred_emotes.iter().any(|e| e.report.0 == wire);
            if !cold && !queued {
                ready.push(cue);
                continue;
            }
            self.motion_loader.request(motion);
            self.deferred_emotes.push(DeferredEmote {
                motion,
                report: (wire, routine),
                cue,
            });
        }
        ready
    }

    /// Send the emote cues whose files became resident. A stop cue that
    /// released an emote's hold drops the emote.
    fn release_resident_emotes(&mut self) {
        let mut blocked = Vec::new();
        for emote in std::mem::take(&mut self.deferred_emotes) {
            if !self.pending_motion_holds.contains_key(&emote.report) {
                continue;
            }
            let waits = emote
                .motion
                .is_some_and(|motion| !self.motion_loader.is_resident(motion));
            if waits || blocked.contains(&emote.report.0) {
                blocked.push(emote.report.0);
                self.deferred_emotes.push(emote);
            } else {
                self.cues.push(emote.cue);
            }
        }
    }

    /// A zone change or login drops the event motion files.
    pub fn drop_event_motions(&mut self) {
        self.motion_loader.drop_all();
        self.deferred_emotes.clear();
    }

    /// One update: the event pass reads the delivery inputs published earlier,
    /// then the integer delivery clock for the next pass is published from the
    /// wall time this update took.
    fn tick(&mut self, dt_secs: f32) -> Advance {
        // Each update is one motion loader update; a file that is not resident
        // when one update requests it is ready three updates later.
        self.motion_loader.begin_update();
        self.release_resident_emotes();
        self.model_loader.begin_update();
        if let Some(runner) = self.runner.as_mut() {
            runner.set_delivery_readiness(self.delivery.readiness);
            runner.set_delivery_clock(ffxi_event::DeliveryClockTicks(self.delivery.ticks));
        }
        let advance = self.tick_pass(dt_secs);
        self.delivery
            .publish_after_pass(std::time::Instant::now(), dt_secs);
        advance
    }

    /// The event pass of one update. A timed segment loses the whole sixtieths
    /// of the frame time, at least one, and ends at zero or below. The rest of
    /// the frame time is dropped, as in the 0x1C wait clock: with a carry, the
    /// 34 ms period of 2.04 ticks ends a 360-tick message 3 updates early
    /// (docs/event36-timed-message-span-implement-084c-w349-20261225.json).
    fn tick_pass(&mut self, dt_secs: f32) -> Advance {
        self.motion_settle_secs = (self.motion_settle_secs - dt_secs).max(0.0);
        if self.end_held {
            if self.motion_settle_secs > 0.0 {
                return Advance::Waiting;
            }
            self.end_held = false;
            if let Some(end) = &self.staged_end {
                return end.clone();
            }
        }
        if let Some(advance) = self.auto_confirm_frame() {
            return advance;
        }
        self.sweep_pending_motion_holds();
        let clock = self.segment_clock.take();
        let advance = self.drive(|runner, strings| runner.tick(dt_secs, strings));
        let Some(mut clock) = clock.filter(|_| matches!(advance, Advance::Waiting)) else {
            return self.check_liveness(advance);
        };
        let Some(ticks_left) = clock.ticks_left else {
            self.segment_clock = Some(clock);
            return self.check_liveness(advance);
        };
        let elapsed = ((dt_secs * TICKS_PER_SECOND) as i64).max(1);
        let left = ticks_left - elapsed;
        if left > 0 {
            clock.ticks_left = Some(left);
            self.segment_clock = Some(clock);
            return Advance::Waiting;
        }
        if clock.frame.has_next_segment() {
            self.segment_clock = Some(clock);
            return self.next_segment();
        }
        let advance = self.advance(None);
        self.check_liveness(advance)
    }

    /// The liveness check: the event's `(park, exec pointer, progress stamp)`
    /// tuple must change on every tick while it is parked; the same tuple
    /// held across the park's grace is a stall, and the event cancels itself
    /// with an error in chat instead of pinning the player. A frame is never
    /// stale (it waits on the player), and a timed wait the session ticks
    /// moves every tick, so only the release-bound parks can stall.
    fn check_liveness(&mut self, advance: Advance) -> Advance {
        if matches!(advance, Advance::Ended { .. }) {
            self.liveness = None;
            return advance;
        }
        let (Some(runner), Some(_)) = (self.runner.as_ref(), self.active.as_ref()) else {
            self.liveness = None;
            return advance;
        };
        let park = runner.park();
        let ep = runner.exec_pointer();
        let progress = runner.progress_stamp();
        let send_tag = matches!(
            runner.pending_tag(),
            Some(ffxi_event::PendingTag::SendTag { .. } | ffxi_event::PendingTag::SendXzy { .. })
        );
        let now = std::time::Instant::now();
        match self.liveness.as_mut() {
            Some((p, e, w, _)) if *p == park && *e == ep && *w == progress => {}
            _ => {
                self.liveness = Some((park, ep, progress, now));
                return advance;
            }
        }
        let since = self.liveness.as_ref().expect("set above").3;
        let reason = match park {
            ffxi_event::Park::None
            | ffxi_event::Park::Frame
            | ffxi_event::Park::Yield
            | ffxi_event::Park::CallStackFull
            | ffxi_event::Park::RequestWait
            | ffxi_event::Park::PositionReply
            | ffxi_event::Park::EventCompletion => return advance,
            ffxi_event::Park::TimedWait => {
                if since.elapsed() > WAIT_TICK_GRACE {
                    Some(StallReason::WaitNotTicking)
                } else {
                    return advance;
                }
            }
            ffxi_event::Park::Hold => {
                // A participant that holds a 0x43 SendTag parks the root at
                // its end while the tag is in flight. The reference waits for
                // the server answer: zone 246 event 324 holds the root until
                // the ack releases the storyline line.
                if send_tag {
                    return advance;
                }
                // The deadline sweep releases a hold that outlives its routine
                // and the script continues - that is progress, and it changes
                // the tuple. A tuple held past the longest pending-hold
                // deadline plus the grace means the release did not move the
                // script.
                let hold_grace = self
                    .pending_motion_holds
                    .values()
                    .map(|(_, _, _, deadline)| *deadline)
                    .max()
                    .unwrap_or_default();
                if since.elapsed() > hold_grace + HOLD_FINISH_GRACE {
                    Some(StallReason::AnimationNeverFinished)
                } else {
                    return advance;
                }
            }
            ffxi_event::Park::ServerAck => {
                // The reference holds a 0x43 or 0x47 tag until the server
                // answers: event 823 waited through eight replies delayed by
                // 8 s (docs/chocobo-retire-and-ack-wait-paired-20261208-survey-8d0c-w18.json
                // part2_slow_ack), so a slow server never cancels it here.
                if send_tag || since.elapsed() <= REQUEST_ANSWER_LIMIT {
                    return advance;
                }
                Some(StallReason::ServerDidNotAnswer)
            }
            ffxi_event::Park::Dead => {
                if since.elapsed() > STALL_GRACE_DEAD {
                    Some(StallReason::NoOpcodeCanAdvance)
                } else {
                    return advance;
                }
            }
        };
        self.stall(reason.expect("reason set above"))
    }

    /// Cancel a stalled event: force-cancel the VM and end the event the way
    /// an Esc-cancelled frame ends — 0x05B with
    /// [`ffxi_event::EVENT_CANCELLED_END_PARA`] and the cancel line riding the
    /// [`Advance::Ended`] so the caller emits it and closes the cutscene
    /// scope with [`EventSessionExit::Cancelled`] in the same tick.
    fn stall(&mut self, reason: StallReason) -> Advance {
        self.scene_actions.clear();
        let active = self.active.as_ref().expect("a stall needs an active event");
        let zone = active.event_zone;
        let (op, ep) = self
            .runner
            .as_ref()
            .map_or((0, 0), |r| (r.current_opcode(), r.exec_pointer()));
        let line = cutscene_error_line(active.event_id, zone, op, ep, reason);
        tracing::error!(
            event_id = active.event_id,
            zone,
            op = format!("0x{op:02X}"),
            ep,
            reason = reason.as_str(),
            unique_no = format!("0x{:08X}", active.unique_no),
            "event stalled; cancelling with an error in chat"
        );
        let mut advance = self.drive(|runner, strings| {
            runner.force_cancel();
            runner.advance(None, strings)
        });
        if let Advance::Ended { error, .. } = &mut advance {
            *error = Some(line);
        }
        advance
    }

    /// Test seam: ages the recorded liveness observation by `by` so the next
    /// tick sees the park's grace as elapsed without waiting in real time.
    #[cfg(test)]
    pub(crate) fn age_liveness_for_test(&mut self, by: std::time::Duration) {
        if let Some((_, _, _, since)) = self.liveness.as_mut() {
            *since -= by;
        }
    }

    /// The server acknowledged the pending tag: both c2s event-end process()
    /// functions push s2c EVENTUCOFF EventRecvPending right after handling it,
    /// and that is the release of the VM's case-1 hold. Call only while a tag
    /// is in flight ([`has_pending_tag`](Self::has_pending_tag)); like
    /// [`advance`](Self::advance), a desynced call releases the event rather
    /// than wedging it open.
    pub fn ack_server(&mut self) -> Advance {
        self.drive(|runner, strings| runner.ack_server(strings))
    }

    /// s2c PENDINGNUM's num[8] into the VM's Work_Zone from index 2, where the
    /// event system reads its loop conditions; lands before the next step even
    /// while a tag is held (research/XiPackets/world/server/0x005C). The zone
    /// text number table takes the values with or without an event.
    pub fn apply_pending_num(&mut self, num: &[i32; 8]) {
        self.zone_nums = *num;
        if let Some(runner) = self.runner.as_mut() {
            runner.apply_pending_num(num);
        }
    }

    /// s2c 0x031's recipe into the VM's Work_Zone and parameter extension;
    /// releases the 0x8C poll on the next step. No-op when no VM event runs.
    pub fn apply_recipe_reply(&mut self, reply: &ffxi_event::RecipeReply) {
        if let Some(runner) = self.runner.as_mut() {
            runner.apply_recipe_reply(reply);
        }
    }

    /// s2c 0x059's World Pass reply into the VM's Work_Zone and event string
    /// slot 0; releases the 0x87/0x88 poll on the next step. The reply leaves
    /// the pending-string table unchanged, as the reference does. With no VM
    /// event running it still fills the event string slot.
    pub fn apply_world_pass_reply(&mut self, reply: &ffxi_event::WorldPassReply) {
        if let Some(runner) = self.runner.as_mut() {
            runner.apply_world_pass_reply(reply);
        }
        self.event_strings[0] = reply.code;
        self.event_strings[1][0] = 0;
    }

    /// Begin the Fish Ranking fetch for a 0xB3 request case and return its
    /// first request.
    pub fn start_fish_ranking(
        &mut self,
        request: &ffxi_event::RankingRequest,
    ) -> crate::fish_ranking::RankingNextRequest {
        self.fish_ranking.start(request, std::time::Instant::now())
    }

    /// Runs the fetch's reply clocks and returns the request to send again. A
    /// fetch that got no reply lands its failed result in the VM descriptor.
    pub fn ranking_tick(
        &mut self,
        now: std::time::Instant,
    ) -> Option<crate::fish_ranking::RankingNextRequest> {
        match self.fish_ranking.tick(now) {
            crate::fish_ranking::RankingTick::Idle => None,
            crate::fish_ranking::RankingTick::Send(request) => Some(request),
            crate::fish_ranking::RankingTick::Fail(reply) => {
                tracing::warn!("fish ranking request got no reply");
                self.apply_ranking_reply(&reply);
                None
            }
        }
    }

    /// Feed one s2c 0x04D body to the Fish Ranking fetch. A completed list
    /// lands in the VM descriptor before the next step.
    pub fn ranking_fragment(&mut self, data: &[u8]) -> crate::fish_ranking::RankingFragmentOutcome {
        let outcome = self
            .fish_ranking
            .on_fragment(data, std::time::Instant::now());
        if let crate::fish_ranking::RankingFragmentOutcome::Complete(reply) = &outcome {
            self.apply_ranking_reply(reply);
        }
        outcome
    }

    /// s2c 0x04D's Fish Ranking reply into the descriptor and row buffer;
    /// releases the 0xB3 poll on the next step. No-op when no VM event runs.
    pub fn apply_ranking_reply(&mut self, reply: &ffxi_event::RankingReply) {
        if let Some(runner) = self.runner.as_mut() {
            runner.apply_ranking_reply(reply);
        }
    }

    /// s2c PENDINGSTR's four strings into both string tables, where the
    /// message text and 0xB4 case 1 read them; lands before the next step even
    /// while a tag is held (research/XiPackets/world/server/0x005D). With no
    /// VM event running the tables still keep them for the next one.
    pub fn apply_pending_str(&mut self, strings: &[[u8; 16]; 4]) {
        self.event_strings = *strings;
        self.pending_strings = *strings;
        if let Some(runner) = self.runner.as_mut() {
            runner.apply_pending_str(strings);
        }
    }

    pub(crate) fn set_registration_result(&mut self, result: u16) -> bool {
        self.registration_result = Some(result);
        self.finish_registration_reply()
    }

    pub(crate) fn ack_registration_update(&mut self) -> bool {
        self.registration_update_acked = true;
        self.finish_registration_reply()
    }

    // vendor/server/src/map/packets/c2s/0x05b_eventend.cpp process appends EVENTUCOFF after OnEventUpdate.
    fn finish_registration_reply(&mut self) -> bool {
        if !self.registration_update_acked {
            return false;
        }
        let Some(result) = self.registration_result.take() else {
            return false;
        };
        self.registration_update_acked = false;
        if let Some(runner) = self.runner.as_mut() {
            runner.set_registration_result(result);
        }
        true
    }

    /// s2c 0x10E REQSUBMAPNUM's MapNum into the VM's 0xA6 result slot, where
    /// case 2 reads it; lands before the next step even while the SubMapNum
    /// tag is held. No-op when no VM event runs
    /// (research/XiEvents/OpCodes/0x00A6.md).
    pub fn set_submap_num(&mut self, num: u32) {
        if let Some(runner) = self.runner.as_mut() {
            runner.set_submap_num(num);
        }
    }

    /// True while any VM in the event (the master or an owner child) holds a
    /// pending tag awaiting its s2c ack — the tag is one global per event in
    /// retail, so a child's held tag gates the drain too. While true the
    /// owning event must not be drained by a Mode-0 EVENT_END: that would
    /// kill the server-side event mid-transaction and OnEventUpdate would find
    /// no currentEvent (vendor/server/src/map/packets/c2s/0x05b_eventend.cpp).
    /// That retail's tag is global per event is unverified.
    pub fn has_pending_tag(&self) -> bool {
        self.runner
            .as_ref()
            .is_some_and(|r| r.pending_tag().is_some())
    }

    fn held_for_server_reply(&self) -> bool {
        self.runner
            .as_ref()
            .is_some_and(DialogRunner::held_for_server_reply)
    }

    /// The pending tag held by any VM in the event, if one: a clone, so the
    /// caller can match on the variant without borrowing the runner.
    pub fn pending_tag(&self) -> Option<PendingTag> {
        self.runner.as_ref().and_then(|r| r.pending_tag())
    }

    pub(crate) fn trace_step(&self, advance: &Advance) {
        let (Some(runner), Some(active)) = (self.runner.as_ref(), self.active.as_ref()) else {
            return;
        };
        let outcome = match advance {
            Advance::Frame(_) => "frame",
            Advance::Ended { .. } => "ended",
            Advance::Waiting => "waiting",
        };
        tracing::trace!(
            target: "event_trace",
            unique_no = active.unique_no,
            act_index = active.act_index,
            event_id = active.event_id,
            outcome,
            park = ?runner.park(),
            exec_pointer = runner.exec_pointer(),
            pending_tag = ?runner.pending_tag(),
            progress = runner.progress_stamp(),
            pending_motion_holds = ?self.pending_motion_holds,
            "prepared event step"
        );
    }

    /// True while the event VM shows a menu that waits on the player's choice.
    pub fn menu_displayed(&self) -> bool {
        !self.text_input_open && self.runner.as_ref().is_some_and(|r| r.menu_displayed())
    }

    /// True exactly once per up→down transition of the displayed frame: call it
    /// after every step and emit [`AgentEvent::DialogDismissed`](crate::state::AgentEvent)
    /// when it fires. Retail clears CliEventMessOpenFlag on dismissal, so the
    /// box hides until the next message opcode reopens it; a plain
    /// `Advance::Waiting` cannot signal this because ticks parked while a frame
    /// is up report Waiting too.
    /// The retail flag behaviour is unverified (research/XiEvents).
    pub fn take_frame_closed(&mut self) -> bool {
        let up = self.text_input_open || self.runner.as_ref().is_some_and(|r| r.frame_displayed());
        let closed = self.frame_was_up && !up;
        self.frame_was_up = up;
        closed
    }

    fn drive(&mut self, step: impl FnOnce(&mut DialogRunner, &StringDat) -> DialogStep) -> Advance {
        if let Some(end) = &self.staged_end {
            if self.end_held {
                return Advance::Waiting;
            }
            return end.clone();
        }
        let types = self.entity_types.clone();
        let (Some(strings), Some(runner), Some(active)) = (
            self.strings.as_ref(),
            self.runner.as_mut(),
            self.active.as_ref(),
        ) else {
            self.finish();
            return Advance::Ended {
                end_para: 0,
                final_position: None,
                error: None,
            };
        };
        let event_entity = active.unique_no;
        runner.set_actor_types(&types);
        runner.set_dat_root(self.dat_root.clone());
        runner.set_entity_positions(&self.entity_positions);
        runner.set_server_height_holds(self.server_height_holds.clone());
        runner.set_event_ground(self.event_ground.for_zone(active.event_zone));
        runner.set_motion_residency(self.motion_loader.residency());
        let previous_policy = runner.cancel_armed();
        runner.set_model_residency(self.model_loader.residency());
        let outcome = step(runner, strings);
        if runner.take_cancel_input_taken() {
            self.cues
                .push(ResolvedCue::MessageSound(EVENT_CANCEL_SOUND));
        }
        self.motion_loader.request(runner.take_motion_requests());
        self.model_loader.request(runner.take_model_requests());
        if !runner.frame_displayed()
            || matches!(
                outcome,
                DialogStep::Frame(_)
                    | DialogStep::Ended { .. }
                    | DialogStep::Stopped(_)
                    | DialogStep::TextInput(_)
                    | DialogStep::ListSelect
                    | DialogStep::AreaPick(_)
            )
        {
            self.cancel_policy_update = None;
        }
        if previous_policy != runner.cancel_armed()
            && runner.frame_displayed()
            && matches!(outcome, DialogStep::Waiting | DialogStep::AwaitServerAck(_))
        {
            self.cancel_policy_update = Some(runner.cancel_armed());
        }
        self.published_dialogs
            .extend(runner.take_frames().into_iter().map(|frame| {
                self.cues.extend(segment_sounds(&frame.segments));
                frame_to_dialog(
                    active,
                    frame.finished(),
                    &self.player,
                    &self.item_wording,
                    &self.concierge_listing,
                    runner.cancel_armed(),
                )
            }));
        let final_position = runner.controlled_position();
        self.scene_actions.extend(runner.take_scene_actions());
        let raw_cues = runner.take_cues();
        self.cancel_enable = runner.cancel_enable();
        note_player_control(&mut self.player_released, &raw_cues);
        note_local_mode(&mut self.secondary_flags, &raw_cues);
        self.zone_songs.note_cues(&raw_cues);
        let zone = active.event_zone;
        let raw_cues = arm_motion_holds(
            runner,
            raw_cues,
            self.dat_root.as_deref(),
            event_entity,
            zone,
            &mut self.pending_motion_holds,
        );
        track_actor_positions(&raw_cues, &mut self.entity_positions, event_entity);
        let mut cues: Vec<ResolvedCue> = raw_cues
            .into_iter()
            .map(|c| resolve_cue(c, event_entity, zone, self.player_id))
            .collect();
        retain_participant_hides(
            &mut cues,
            self.event_dat.as_deref(),
            active.event_id,
            event_entity,
        );
        let clock_frame = match &outcome {
            DialogStep::Frame(frame) => Some((**frame).clone()),
            _ => None,
        };
        let advance = match outcome {
            DialogStep::Frame(frame) => {
                self.cues
                    .extend(segment_sounds(frame.segments.get(frame.segment)));
                Advance::Frame(Box::new(frame_to_dialog(
                    active,
                    *frame,
                    &self.player,
                    &self.item_wording,
                    &self.concierge_listing,
                    runner.cancel_armed(),
                )))
            }
            DialogStep::Ended { end_para } => Advance::Ended {
                end_para,
                final_position,
                error: None,
            },
            DialogStep::ListSelect => {
                Advance::Frame(Box::new(list_window_dialog(active, runner.cancel_armed())))
            }
            DialogStep::AreaPick(picker) => match area_picker::frame(
                active,
                runner.cancel_armed(),
                picker,
                self.dat_root.as_deref(),
            ) {
                Some(dialog) => Advance::Frame(Box::new(dialog)),
                None => Advance::Ended {
                    end_para: 0,
                    final_position: None,
                    error: Some(cutscene_error_line(
                        active.event_id,
                        zone,
                        area_picker::OPCODE,
                        runner.exec_pointer(),
                        StallReason::NoZoneTable,
                    )),
                },
            },
            DialogStep::TextInput(input) => {
                self.text_input_open = true;
                Advance::Frame(Box::new(text_input_dialog(
                    active,
                    runner.cancel_armed(),
                    input,
                )))
            }
            DialogStep::Stopped(op) => {
                tracing::warn!(
                    op = format!("0x{op:02X}"),
                    zone,
                    event_id = active.event_id,
                    unique_no = format!("0x{:08X}", active.unique_no),
                    "event VM stopped mid-dialog; releasing with the cancel line"
                );
                Advance::Ended {
                    end_para: 0,
                    final_position: None,
                    error: Some(cutscene_error_line(
                        active.event_id,
                        zone,
                        op,
                        runner.exec_pointer(),
                        StallReason::UnsupportedOpcode,
                    )),
                }
            }
            DialogStep::Waiting | DialogStep::AwaitServerAck(_) => Advance::Waiting,
        };
        self.arm_segment(clock_frame);
        let starts_motion = cues.iter().any(|cue| {
            matches!(
                cue,
                ResolvedCue::Scene(crate::state::CutsceneCue::ActorMotion { .. })
            )
        });
        let cues = self.defer_cold_emotes(cues);
        self.cues.extend(cues);
        if starts_motion {
            self.motion_settle_secs = END_AFTER_MOTION_SECS;
        }
        if matches!(advance, Advance::Ended { .. }) {
            self.staged_end = Some(advance.clone());
            if self.motion_settle_secs > 0.0
                && matches!(advance, Advance::Ended { error: None, .. })
            {
                self.end_held = true;
                return Advance::Waiting;
            }
        }
        advance
    }

    /// Stage a 0x52 case 2 key that the participant load admitted for the next begin.
    pub fn set_start_server_cancel(&mut self, key: Option<u32>) {
        self.start_server_cancel = key;
    }

    /// Incoming 0x52 case 2 for the running event. Receipt only stores the
    /// request; the next event tick decides it after the actor pass, and the
    /// cancelled result then goes out as 0x05B. Returns whether it was admitted.
    pub fn receive_server_cancel(&mut self, incoming_key: u32) -> bool {
        match (&self.active, &mut self.runner) {
            (Some(_), Some(runner)) => runner.receive_server_cancel(incoming_key),
            _ => false,
        }
    }

    /// A fresh press of the event cancel input for the running event. The next
    /// event tick reads it after the actor pass. With cancellation enabled and
    /// no message open, the event ends with the cancel result, even when every
    /// actor task has retired. Returns whether an event received the press.
    pub fn press_cancel_input(&mut self) -> bool {
        match (&self.active, &mut self.runner) {
            (Some(_), Some(runner)) => {
                runner.press_cancel_input();
                true
            }
            _ => false,
        }
    }

    /// Set the start strings of the next event: the four strings of an s2c
    /// 0x033 trigger, or `None` for the triggers that carry none.
    pub fn set_start_strings(&mut self, strings: Option<[[u8; 16]; 4]>) {
        self.start_strings = strings;
    }

    pub fn set_player_position(&mut self, position: ffxi_event::vm::scene::EventPosition) {
        self.player_position = Some(position);
    }

    /// Remember the race byte of the player's own appearance (s2c 0x051). It
    /// selects the `{PlayerGender}[male/female]` branch and feeds the event VM's
    /// player-race operand, which chooses race-specific item ids.
    pub fn set_player_race(&mut self, race: u8) {
        self.player.race = Some(race);
        if let Some(runner) = &mut self.runner {
            runner.set_player_race(race);
        }
    }

    /// The logged-in character the dialog markers name.
    pub fn player(&self) -> &DialogPlayer {
        &self.player
    }

    /// Run every later event in `work`, which a zone change keeps.
    pub fn set_event_work(&mut self, work: ffxi_event::EventWork) {
        self.event_work = work;
    }

    pub(crate) fn set_emote_files(&mut self, files: EmoteFiles) {
        self.emote_files = files;
    }

    /// Install the host's Background Aspect Ratio record for every later event.
    pub fn set_background_aspect(
        &mut self,
        record: crate::background_aspect_record::BackgroundAspectRecord,
    ) {
        self.background_aspect = record;
    }

    /// Install the host's Casting Time readout for every later event VM.
    pub fn set_casting_time_readout(&mut self, readout: ffxi_event::CastingTimeReadout) {
        self.casting_time = readout;
    }

    /// The published floor query of `zone`, if the host has one.
    pub(crate) fn event_ground_of(
        &self,
        zone: u16,
    ) -> Option<Arc<dyn crate::event_ground::EventGround>> {
        self.event_ground.for_zone(zone)
    }

    /// Install the slot the host publishes the zone collision into.
    pub fn set_event_ground(&mut self, slot: crate::event_ground::EventGroundSlot) {
        self.event_ground = slot;
    }

    /// Install the host's music readout for every later event VM.
    pub fn set_music_readout(&mut self, readout: ffxi_event::MusicReadout) {
        self.music = Some(readout);
    }

    /// Install the host's race data for every later event VM.
    pub fn set_chocobo_race_data(&mut self, data: Option<ffxi_event::ChocoboRaceData>) {
        self.chocobo_race_data = data;
    }

    /// Sync the client game clock from the zone-in `GameTime`.
    pub fn sync_game_clock(&mut self, clock: ffxi_event::vm::ClientGameClock) {
        self.game_clock = Some(clock);
    }

    /// Take the zone's songs from the packets that reached the session before this one began.
    pub(crate) fn set_zone_songs(&mut self, songs: crate::zone_songs::ZoneSongs) {
        self.zone_songs = songs;
    }

    /// The zone's songs, for the packets that change them.
    pub(crate) fn zone_songs_mut(&mut self) -> &mut crate::zone_songs::ZoneSongs {
        &mut self.zone_songs
    }

    /// Remember the player's server id: the wire id a LocalPlayer emote cue
    /// resolves to.
    pub fn note_player_id(&mut self, id: u32) {
        self.player_id = id;
        self.group.local_identity = id;
        if let Some(&index) = self.actor_table_positions.get(&id) {
            self.note_actor_table_position(ffxi_dat::event_dat::ZONE_PLAYER_ACTOR, index);
        }
    }

    pub(crate) fn note_actor_table_position(&mut self, actor: u32, table_position: u16) {
        // A table position identifies only the current full entity identity.
        let replaced: Vec<u32> = self
            .actor_table_positions
            .iter()
            .filter(|(old, _)| **old != actor && **old != ffxi_dat::event_dat::ZONE_PLAYER_ACTOR)
            .filter(|(_, old_position)| **old_position == table_position)
            .map(|(old, _)| *old)
            .collect();
        for old in replaced {
            self.note_actor_absence(old, table_position);
        }
        self.actor_table_positions.insert(actor, table_position);
        if actor == self.player_id {
            self.actor_table_positions
                .insert(ffxi_dat::event_dat::ZONE_PLAYER_ACTOR, table_position);
        }
        if let Some(runner) = &mut self.runner {
            runner.set_actor_presence(actor, Some(table_position));
            if actor == self.player_id {
                runner.set_actor_presence(
                    ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
                    Some(table_position),
                );
            }
        }
    }

    /// Apply a GROUP_TBL to the member-selector roster.
    pub(crate) fn note_group_table(&mut self, kind: u8, entries: &[group_roster::GroupTableEntry]) {
        if group_roster::apply_table(&mut self.group, kind, entries) {
            self.publish_group();
        }
    }

    /// Apply a GROUP_LIST to the member-selector roster.
    pub(crate) fn note_group_list(&mut self, record: group_roster::GroupListRecord) {
        if group_roster::apply_list(&mut self.group, record) {
            self.publish_group();
        }
    }

    #[cfg(test)]
    pub(crate) fn group_roster(&self) -> &ffxi_event::vm::scene::GroupRoster {
        &self.group
    }

    /// Keep what a GROUP_LIST adds to the roster: the member's name and Mog House.
    pub(crate) fn note_member_list_detail(
        &mut self,
        identity: u32,
        name: Option<&str>,
        open_mog: bool,
    ) {
        self.member_details.note(identity, name, open_mog);
        self.publish_group();
    }

    /// Keep the Mog House state that a GROUP_ATTR carries.
    pub(crate) fn note_member_attr_detail(&mut self, identity: u32, open_mog: bool) {
        self.member_details.note(identity, None, open_mog);
        self.publish_group();
    }

    fn publish_group(&mut self) {
        self.player.member_names = self.member_details.names(&self.group);
        self.player.numbered_names = self.member_details.numbered_names(&self.group);
        if let Some(runner) = &mut self.runner {
            runner.set_group_roster(self.group.clone());
            runner.set_mog_visit_members(self.member_details.open_mog_houses(&self.group));
        }
    }

    /// Returns the current entity table slot for this full actor identity.
    pub(crate) fn published_actor_table_position(&self, actor: u32) -> Option<u16> {
        self.actor_table_positions.get(&actor).copied()
    }

    pub(crate) fn note_actor_absence(&mut self, actor: u32, table_position: u16) {
        if self.actor_table_positions.get(&actor) == Some(&table_position) {
            self.actor_table_positions.remove(&actor);
            self.entity_positions.remove(&actor);
            self.note_server_height_hold(actor, false);
        }
        if actor == self.player_id
            && self
                .actor_table_positions
                .get(&ffxi_dat::event_dat::ZONE_PLAYER_ACTOR)
                == Some(&table_position)
        {
            self.actor_table_positions
                .remove(&ffxi_dat::event_dat::ZONE_PLAYER_ACTOR);
        }
        if let Some(runner) = &mut self.runner {
            runner.set_actor_presence(actor, None);
            if actor == self.player_id {
                runner.set_actor_presence(ffxi_dat::event_dat::ZONE_PLAYER_ACTOR, None);
            }
        }
    }

    /// Remember where the server placed an entity, in event coordinates. A
    /// scene that walks that actor starts from this position.
    pub fn note_entity_position(
        &mut self,
        id: u32,
        position: ffxi_event::vm::scene::EventPosition,
    ) {
        self.entity_positions.insert(id, position);
    }

    /// Remember whether an entity's positioned 0x00E told the client to keep the server
    /// height. Each such packet sets or clears the hold
    /// (docs/remote-actor-grounding-observations.md, rules 1 and 5).
    pub fn note_server_height_hold(&mut self, id: u32, held: bool) {
        if held == self.server_height_holds.contains(&id) {
            return;
        }
        let holds = Arc::make_mut(&mut self.server_height_holds);
        if held {
            holds.insert(id);
        } else {
            holds.remove(&id);
        }
    }

    #[cfg(test)]
    pub(crate) fn server_height_held(&self, id: u32) -> bool {
        self.server_height_holds.contains(&id)
    }

    /// Remember the retail entity Type byte a 0x0E assigned to an entity,
    /// under both its server id and target index: the VM's 0x5B/0x66 gate
    /// resolves a named actor to one of those keys (retail's GetActorIndex,
    /// research/XiEvents/Event VM Functions.md).
    /// Partial contract: docs/reference-citation-events-dialog-contracts.json.
    pub fn note_entity_type(&mut self, unique_no: u32, act_index: u16, type_: u8) {
        self.note_actor_table_position(unique_no, act_index);
        self.entity_types.insert(unique_no, type_);
        self.entity_types.insert(act_index as u32, type_);
    }

    pub fn controls_player_position(&self) -> bool {
        self.runner
            .as_ref()
            .is_some_and(|r| r.controls_player_position())
    }

    /// Take the names the next event reads for its actors: the session's
    /// target-index table joined with its entity names.
    pub(crate) fn set_actor_names(
        &mut self,
        targets: &std::collections::HashMap<u16, u32>,
        names: &std::collections::HashMap<u32, String>,
    ) {
        self.actor_names = Arc::new(
            targets
                .iter()
                .filter_map(|(&index, id)| Some((index, names.get(id)?.clone())))
                .collect(),
        );
    }

    pub(crate) fn drain_scene_actions(
        &mut self,
        _permit: &crate::session::event_transport::DrivePermit,
    ) -> Vec<ffxi_event::vm::scene::SceneAction> {
        self.take_scene_actions()
    }

    fn take_scene_actions(&mut self) -> Vec<ffxi_event::vm::scene::SceneAction> {
        std::mem::take(&mut self.scene_actions)
    }

    /// The host's collision moved the player of a running event walk to
    /// `position`. A position held for the next sample predates it, so it is dropped.
    /// Returns the position the walk goes on from.
    pub fn correct_player_walk(
        &mut self,
        position: ffxi_event::vm::scene::EventPosition,
        blocked: bool,
    ) -> Option<ffxi_event::vm::scene::EventPosition> {
        let corrected = self.runner.as_mut()?.correct_player_walk(position, blocked);
        self.walk_pacer.discard_held();
        corrected
    }

    pub fn acknowledge_position(&mut self, position: ffxi_event::vm::scene::EventPosition) {
        if let Some(runner) = &mut self.runner {
            runner.acknowledge_position(position);
        }
    }

    pub fn reject_position(&mut self) {
        if let Some(runner) = &mut self.runner {
            runner.reject_position();
        }
    }

    pub fn acknowledge_event(&mut self) {
        if let Some(runner) = &mut self.runner {
            runner.acknowledge_event();
        }
    }

    /// s2c 0x052 case 3 (CancelInput) clears the string text-input server wait
    /// that 0x71 case 0x02 polls.
    pub fn acknowledge_text_server_wait(&mut self) {
        if let Some(runner) = &mut self.runner {
            runner.acknowledge_text_server_wait();
        }
    }

    pub(super) fn active_submission_scope(&self) -> Option<u64> {
        self.active.as_ref().map(|_| self.submission_scope)
    }

    pub(super) fn completion_is_prepared(&self) -> bool {
        self.completion_prepared
    }

    /// Give one prepared completion exclusive ownership of the staged outcome.
    pub(super) fn prepare_completion(&mut self, scope: u64) -> bool {
        if self.active_submission_scope() != Some(scope)
            || self.staged_end.is_none()
            || self.completion_prepared
        {
            return false;
        }
        self.completion_prepared = true;
        true
    }

    /// Release the staged scope only after successful local completion submission.
    pub(super) fn commit_completion(&mut self, scope: u64) -> bool {
        if self.active_submission_scope() != Some(scope) || !self.completion_prepared {
            return false;
        }
        if let Some(runner) = &mut self.runner {
            runner.acknowledge_completion();
        }
        self.finish();
        true
    }

    /// A failed local submission returns its ordered output to the same active scope.
    pub(super) fn restore_prepared_output(
        &mut self,
        scope: u64,
        mut cues: Vec<ResolvedCue>,
        mut dialogs: Vec<DialogState>,
        mut actions: Vec<ffxi_event::vm::scene::SceneAction>,
        completion: bool,
    ) {
        if self.active_submission_scope() != Some(scope) {
            return;
        }
        if completion {
            self.completion_prepared = false;
        }
        cues.append(&mut self.cues);
        self.cues = cues;
        dialogs.append(&mut self.published_dialogs);
        self.published_dialogs = dialogs;
        actions.append(&mut self.scene_actions);
        self.scene_actions = actions;
    }

    pub(super) fn take_cancel_policy_update(&mut self) -> Option<bool> {
        self.cancel_policy_update.take()
    }

    pub(super) fn restore_cancel_policy_update(&mut self, scope: u64, policy: bool) {
        if self.active_submission_scope() == Some(scope)
            && self.cancel_policy_update.is_none()
            && self
                .runner
                .as_ref()
                .is_some_and(|runner| runner.frame_displayed() && runner.cancel_armed() == policy)
        {
            self.cancel_policy_update = Some(policy);
        }
    }

    pub(super) fn take_published_dialogs(&mut self) -> Vec<DialogState> {
        std::mem::take(&mut self.published_dialogs)
    }

    /// Interior mutability lets the action encoder, which only reads the
    /// dialog, record the pose on screen.
    pub(crate) fn set_drawn_self(&self, pose: crate::state::Position) {
        self.drawn_self.set(Some(pose));
        self.drawn_published.set(true);
    }

    pub(crate) fn drawn_self(&self) -> Option<crate::state::Position> {
        self.drawn_self.get()
    }

    /// Turns the drawn player to the heading of a viewer move made at the drawn
    /// position. A move from anywhere else predates the drawn pose and changes nothing.
    pub(crate) fn turn_drawn_self(
        &self,
        x: f32,
        y: f32,
        heading: u8,
    ) -> Option<crate::state::Position> {
        let mut drawn = self.drawn_self.get()?;
        if drawn.pos.x != x || drawn.pos.y != y || drawn.heading == heading {
            return None;
        }
        drawn.heading = heading;
        self.drawn_self.set(Some(drawn));
        Some(drawn)
    }

    /// Ends the drawn pose. The snapshot keeps showing it until
    /// [`Self::take_drawn_release`].
    pub(crate) fn take_drawn_self(&self) -> Option<crate::state::Position> {
        self.drawn_self.take()
    }

    /// True once after an event stopped drawing the player by any route
    /// (script end, cancel, walk-away, zone change). The caller then clears
    /// the published drawn pose.
    pub(crate) fn take_drawn_release(&mut self) -> bool {
        if self.active.is_none() {
            self.drawn_self.set(None);
        }
        self.drawn_self.get().is_none() && self.drawn_published.take()
    }

    /// Whether the event's end puts the player back where the event began.
    /// Otherwise the player stays where the event drew it last. The start
    /// packet or the script (opcode 0x38) sets the bit
    /// (docs/event-player-end-position-implement-b978-w36-20261223.json).
    pub(crate) fn returns_player_at_end(&self) -> bool {
        (u32::from(self.start_mode) | self.secondary_flags) & EVENT_END_RETURN_BIT != 0
    }

    /// The session-lifetime cancel enable.
    pub fn cancel_enable(&self) -> ffxi_event::CancelEnable {
        self.cancel_enable
    }

    /// An accepted interaction request clears the current enable.
    pub fn request_interaction(&mut self) {
        self.cancel_enable.request_interaction();
    }

    /// A zone change or scene load drops the enable and the local-mode flags.
    pub fn reset_cancel_enable(&mut self) {
        self.cancel_enable.reset();
        self.secondary_flags = 0;
        self.drawn_self.set(None);
    }

    /// Incoming 0x052 case 0. A server event in progress carries the block flag.
    /// Returns true when no server event runs, so the control lock releases too.
    pub fn release_cancel(&mut self) -> bool {
        let event_flags = if self.active.is_some() {
            ffxi_event::RELEASE_BLOCK_FLAG
        } else {
            0
        };
        self.cancel_enable
            .release(event_flags, self.secondary_flags);
        self.active.is_none()
    }

    pub fn clear(&mut self) {
        self.submission_scope = self.submission_scope.wrapping_add(1);
        self.published_dialogs.clear();
        self.cues.clear();
        self.scene_actions.clear();
        self.concierge_listing.clear();
        self.clear_zone_nums();
        self.finish();
    }

    /// Zero the zone text number table, at an event end or a zone change.
    pub fn clear_zone_nums(&mut self) {
        self.zone_nums = [0; ZONE_NUM_SLOTS];
    }

    /// The values that the number codes of a zone message read: the number
    /// table with the packet's `nums` over its first slots, and zero in every
    /// slot past the table.
    pub fn zone_print_nums(&self, nums: &[i32]) -> Vec<i32> {
        let mut out = vec![0; ffxi_dat::dmsg::MAX_PARAM_SLOT as usize + 1];
        out[..ZONE_NUM_SLOTS].copy_from_slice(&self.zone_nums);
        for (slot, &value) in out.iter_mut().zip(nums) {
            *slot = value;
        }
        out
    }

    fn finish(&mut self) {
        if self.active.is_some() {
            self.clear_zone_nums();
            if let Some(runner) = &self.runner {
                self.cancel_enable = runner.cancel_enable();
            }
            self.cancel_enable.end();
        }
        self.cancel_policy_update = None;
        self.staged_end = None;
        self.motion_settle_secs = 0.0;
        self.end_held = false;
        self.completion_prepared = false;
        if let Some(runner) = self.runner.take() {
            (self.event_strings, self.pending_strings) = runner.string_tables();
        }
        self.active = None;
        self.frame_was_up = false;
        self.text_input_open = false;
        self.chocobet_refresh = None;
        self.held_requests.clear();
        self.segment_clock = None;
        // The 0xB2 delivery clock starts again with the next event, so the wall
        // time between events does not count as one update.
        self.delivery = DeliveryFeed::default();
        self.auto_confirm = false;
        // An event that ends before an emote's file is resident still plays it.
        for emote in std::mem::take(&mut self.deferred_emotes) {
            if self.pending_motion_holds.contains_key(&emote.report) {
                self.cues.push(emote.cue);
            }
        }
        self.pending_motion_holds.clear();
        self.model_loader.clear();
        self.liveness = None;
        self.registration_result = None;
        self.registration_update_acked = false;
        self.fish_ranking.clear();
    }

    /// The renderer finished (or could not start) the motion routine this wire
    /// `(actor, key)` named: decrement the pending hold's issue count and
    /// release the VM's hold when the last one lands. No-op when nothing is
    /// pending for the pair (stray report, event already ended).
    pub fn motion_done(&mut self, actor: CutsceneActor, key: FourCc) {
        tracing::trace!(
            target: "event_trace",
            ?actor,
            ?key,
            pending = self.pending_motion_holds.contains_key(&(actor, key)),
            "renderer motion completion"
        );
        let Some(entry) = self.pending_motion_holds.get_mut(&(actor, key)) else {
            return;
        };
        entry.1 = entry.1.saturating_sub(1);
        if entry.1 > 0 {
            return;
        }
        let ((lookup, vm_key), _, _, _) = self
            .pending_motion_holds
            .remove(&(actor, key))
            .expect("entry held above");
        // A routine the renderer finished has started its sound. A turn plays none.
        if ffxi_event::is_routine_hold_key(vm_key) {
            self.motion_settle_secs = 0.0;
        }
        if let Some(runner) = self.runner.as_mut() {
            runner.release_action_hold(lookup, vm_key);
        }
    }

    /// Last-resort release for a motion hold that waits out its deadline:
    /// a stopped routine, a despawned entity, or a session with no renderer at
    /// all. Each hold ages out on its own deadline (the DAT-authored routine
    /// length, or [`PENDING_MOTION_HOLD_MAX`] when the session cannot read the
    /// DAT); the sweep is the degradation path, not the clock.
    fn sweep_pending_motion_holds(&mut self) {
        let now = std::time::Instant::now();
        let stale: Vec<(CutsceneActor, FourCc)> = self
            .pending_motion_holds
            .iter()
            .filter(|(_, (_, _, armed, deadline))| now.duration_since(*armed) > *deadline)
            .map(|(key, _)| *key)
            .collect();
        for key in stale {
            let Some(((lookup, vm_key), _, armed, _)) = self.pending_motion_holds.remove(&key)
            else {
                continue;
            };
            tracing::warn!(
                target: "kuluu_session::event_dialog",
                age_secs = now.duration_since(armed).as_secs_f32(),
                "motion hold released on its deadline without a renderer finish report"
            );
            if ffxi_event::is_routine_hold_key(vm_key) {
                self.motion_settle_secs = 0.0;
            }
            if let Some(runner) = self.runner.as_mut() {
                runner.release_action_hold(lookup, vm_key);
            }
        }
    }

    /// Entry `index` of `zone`'s dialog DAT, loading it if needed. `None` when
    /// the zone has no available string DAT (missing FFXI_DAT_PATH, unmapped
    /// zone) or the index is out of range.
    pub fn zone_text(&mut self, zone: u16, index: usize) -> Option<String> {
        self.ensure_strings(zone);
        self.strings.as_ref()?.text(index)
    }

    /// The install's item and area wording, shared with the zone message log lines.
    /// Record the first parameter of a basic message for later gil codes.
    pub fn note_basic_message_param(&mut self, param: i32) {
        self.last_basic_param = param;
    }

    /// Resolve the `{Gil:N}` markers of a zone message to the latest basic
    /// message parameter. The reference prints `GIL:0 gil` before any basic
    /// message and ignores the zone message's own parameters.
    pub fn apply_basic_message_gil(&self, text: String) -> String {
        let amount = self.last_basic_param;
        substitute_param_marker(text, ffxi_dat::dmsg::MARKER_GIL, &|_| {
            Some(ffxi_dat::sysmes::format_gil(i64::from(amount)))
        })
    }

    pub fn item_wording(&self) -> &ItemWording {
        &self.item_wording
    }

    /// The chat line a TALKNUM-family `mes_num` prints, with its log mode.
    /// On an install that numbers zone text as the server does, `mes_num`
    /// names the entry, whatever the packet parameters are
    /// (docs/ballista-survey-131d-w118-20261205.json). A menu entry prints its
    /// prompt and options as lines. On another client era, see
    /// [`Self::skewed_chat_index`].
    pub fn zone_chat_text(
        &mut self,
        zone: u16,
        mes_num: u16,
        nums: &[i32],
    ) -> Option<(String, Option<u8>)> {
        let index = if self.numbers_like_server(zone) {
            usize::from(mes_num)
        } else {
            self.skewed_chat_index(zone, mes_num, nums)?
        };
        self.ensure_strings(zone);
        let dat = self.strings.as_ref()?;
        let selection = format!("{{{}}}", ffxi_dat::dmsg::MARKER_SELECTION);
        let text = dat.text(index)?.replace(&selection, "");
        let nums = &self.zone_print_nums(nums);
        let text = substitute_weather_names(text, nums, &self.item_wording);
        let text = substitute_event_names(text, nums, &self.item_wording);
        let text = monster_names::substitute(text, nums, &self.item_wording);
        let text = substitute_mission_names(text, nums, &self.item_wording);
        let text = substitute_area_names(text, nums, &self.item_wording);
        Some((text, dat.log_mode(index)))
    }

    /// The entry `mes_num` means on an install of another client era than the
    /// server's ([`ZoneTextSkew`]). `None` for a menu entry, which the shape
    /// search cannot tell from a wrong guess.
    fn skewed_chat_index(&mut self, zone: u16, mes_num: u16, nums: &[i32]) -> Option<usize> {
        self.ensure_strings(zone);
        let dat = self.strings.as_ref()?;
        let shape = |index: usize| {
            if dat.menu(index).is_some() {
                return None;
            }
            let slots = dat.param_slots(index)?;
            Some(if dat.has_unmodelled_code(index) {
                UNMODELLED_SHAPE
            } else {
                zone_param_shape(slots, nums.len())
            })
        };
        let skew = self.skew.entry(zone).or_default();
        let stamped = skew.settled().is_none()
            && dat
                .timestamp_slots(usize::from(mes_num))
                .is_some_and(|slots| holds_timestamp(slots, nums));
        let resolved = if stamped {
            Some((usize::from(mes_num), 0))
        } else {
            resolve_shaped_index(&shape, skew, mes_num, supplied_param_slots(nums))
        };
        let index = match resolved {
            Some((index, delta)) => {
                if delta != 0 {
                    tracing::debug!(
                        zone,
                        mes_num,
                        delta,
                        "server dialog numbering is skewed from this install's; \
                         resolved by parameter shape"
                    );
                }
                // An entry that reads more slots than the packet filled is no evidence.
                if shape(index) == Some(supplied_param_slots(nums)) {
                    skew.record(delta, mes_num);
                }
                index
            }
            None => apply_skew(mes_num, skew.settled().unwrap_or(0))?,
        };
        if dat.menu(index).is_some() {
            tracing::warn!(
                zone,
                index,
                "zone message names a menu entry, not a chat line; keeping the placeholder"
            );
            return None;
        }
        Some(index)
    }

    /// Whether this install holds `zone`'s text at the indices the server
    /// sends. The fishing block is the landmark: the vendored server's base
    /// for the zone, or for [`NUMBERING_ANCHOR_ZONE`] when the zone has none.
    fn numbers_like_server(&mut self, zone: u16) -> bool {
        if let Some(pin) = ffxi_proto::fishing_messages::zone_offset(zone) {
            if let Some(found) = self.fishing_base(zone) {
                return found == pin;
            }
        }
        if let Some(verdict) = self.anchor_numbering {
            return verdict;
        }
        let anchor = load_strings_for(self.dat_root.as_deref(), NUMBERING_ANCHOR_ZONE, None);
        let verdict = anchor.as_ref().and_then(find_fishing_block)
            == ffxi_proto::fishing_messages::zone_offset(NUMBERING_ANCHOR_ZONE);
        self.anchor_numbering = Some(verdict);
        verdict
    }

    /// Where the install's dialog DAT for `zone` holds its fishing block.
    fn fishing_base(&mut self, zone: u16) -> Option<u16> {
        self.ensure_strings(zone);
        let era = self.fishing.entry(zone).or_default();
        if let Some(found) = era.install_base {
            return found;
        }
        let found = self.strings.as_ref().and_then(find_fishing_block);
        if found.is_none() {
            tracing::debug!(zone, "no fishing block landmarks in the zone dialog DAT");
        }
        era.install_base = Some(found);
        found
    }

    /// Resolve a TALKNUM-family message as a fishing line, reconciling the
    /// client-era skew between the server's text ids and this install's
    /// dialog DAT. The wire id is `server_base + offset`; the DAT entry lives
    /// at `install_base + offset`, and the two bases differ whenever the
    /// server and the install were built for different client eras: against
    /// the vendored LSB pin's fishing base, KNOWN_CLIENTS horizonxi-2023 sits
    /// 8-10 entries below and retail-2026-09 sits 4 above (LSB origin/base at
    /// 30260904_1 matches retail-2026-09 exactly). Without reconciliation
    /// every fishing line renders as whatever entry the skew lands on —
    /// another line entirely, or the menu-guard placeholder.
    pub fn fishing_chat(&mut self, zone: u16, mes_num: u16, opcode: u16) -> FishingChat {
        let Some(pin_base) = ffxi_proto::fishing_messages::zone_offset(zone) else {
            return FishingChat::NotFishing;
        };
        let install_base = self.fishing_base(zone);
        let Some(install_base) = install_base else {
            return FishingChat::NotFishing;
        };

        let era = self.fishing.get_mut(&zone).expect("entry inserted above");
        let server = std::mem::take(&mut era.server);
        let dat = self.strings.as_ref().expect("strings ensured above");
        let printable = |offset: u8| -> Option<String> {
            let index = install_base as usize + offset as usize;
            if dat.menu(index).is_some() {
                return None;
            }
            dat.text(index)
        };
        let index = usize::from(mes_num);
        let ordinary_line = dat.menu(index).is_none()
            && dat.text(index).is_some()
            && !mes_num
                .checked_sub(install_base)
                .is_some_and(ffxi_proto::fishing_messages::is_known_offset);
        let (chat, server) = resolve_fishing(
            &printable,
            ordinary_line,
            pin_base,
            install_base,
            mes_num,
            opcode,
            server,
        );
        self.fishing
            .get_mut(&zone)
            .expect("entry inserted above")
            .server = server;
        chat
    }
}

/// The mode word bit that, at the event's end, returns the player to where the event began and
/// seats the camera behind them.
const EVENT_END_RETURN_BIT: u32 = 1;

/// Keep the flags a 0x38 local-mode write sets, for the idle release gate.
impl DialogSession {
    /// The sub-area ids the running event asked to report to the server.
    pub(crate) fn take_sub_area_reports(&mut self) -> Vec<u16> {
        std::mem::take(&mut self.sub_area_reports)
    }

    /// Consume the cues that only change session state and drop them: they
    /// have no wire form.
    fn take_session_cues(&mut self, cues: Vec<EventCue>) -> Vec<EventCue> {
        cues.into_iter()
            .filter(|cue| match cue {
                EventCue::AutoConfirm { on } => {
                    self.auto_confirm = *on;
                    false
                }
                EventCue::SceneSubAreaReport { sub_area } => {
                    self.sub_area_reports.push(*sub_area);
                    false
                }
                _ => true,
            })
            .collect()
    }
}

fn note_player_control(released: &mut bool, cues: &[EventCue]) {
    for cue in cues {
        if let EventCue::PlayerControl { locked } = cue {
            *released = !locked;
        }
    }
}

fn note_local_mode(flags: &mut u32, cues: &[EventCue]) {
    for cue in cues {
        if let EventCue::LocalMode { mode } = cue {
            *flags = u32::from(*mode);
        }
    }
}

/// Opaque id for the agent event stream, joining the triggering entity to the
/// event it runs. Emitted by [`DialogSession::begin`] as
/// [`DialogState::event_id`] and by the cutscene channel as
/// [`AgentEvent::CutsceneStarted::event_id`]; the two must agree.
pub fn agent_event_id(unique_no: u32, event_id: u16) -> u32 {
    ((unique_no as u64) << 16 | event_id as u64) as u32
}

/// The system sound of an event that a cancel input press ends with no message window open
/// (docs/charts/audio-system-sound-triggers.md).
const EVENT_CANCEL_SOUND: u32 = 3;

/// The sound requests of message segments, in text order.
fn segment_sounds<'a>(segments: impl IntoIterator<Item = &'a FrameSegment>) -> Vec<ResolvedCue> {
    segments
        .into_iter()
        .flat_map(|segment| segment.sounds.iter().copied())
        .map(ResolvedCue::MessageSound)
        .collect()
}

/// An emote cue that waits for its motion file.
#[derive(Debug)]
struct DeferredEmote {
    /// `None` for a cue with no file to load, held back to keep its actor's order.
    motion: Option<ffxi_event::ExtSchedulerMotion>,
    /// The hold's key in `pending_motion_holds`.
    report: (CutsceneActor, FourCc),
    cue: ResolvedCue,
}

/// The first emote file id of each player race; empty when the install's
/// FFXiMain.dll does not read. Each zone's session shares one table.
#[derive(Debug, Default, Clone)]
pub(crate) struct EmoteFiles(Arc<std::collections::HashMap<u8, u16>>);

impl EmoteFiles {
    /// Reads the whole FFXiMain.dll, so an async task must not call it directly.
    pub(crate) fn open(root: &DatRoot) -> Self {
        let Ok(dll) = ffxi_dat::main_dll::MainDll::load(root.root()) else {
            return Self::default();
        };
        Self(Arc::new(
            PLAYER_LOOK_RACES
                .filter_map(|race| Some((race, dll.base_emote_index(race)?)))
                .collect(),
        ))
    }
}

/// The look race bytes of player characters.
const PLAYER_LOOK_RACES: std::ops::RangeInclusive<u8> = 1..=8;

/// A drained [`EventCue`] with its actors resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedCue {
    /// The text roll as it now is, for [`AgentEvent::EventTextRollChanged`].
    TextRoll(Option<kuluu_snapshot::EventTextRoll>),
    ActorRetention {
        actor: CutsceneActor,
        change: ffxi_event::cue::ActorRetention,
    },
    /// Crosses the wire boundary as a [`CutsceneCue`].
    Scene(CutsceneCue),
    /// A sound effect that a shown message segment requests. It rides
    /// [`AgentEvent::MessageSound`], as a zone message's sound does.
    MessageSound(u32),
    /// 0xB6 case 0 rides [`AgentEvent::EventActorModel`]: the model is entity
    /// state the snapshot carries, not staging the renderer plays.
    ActorModel {
        actor: CutsceneActor,
        model: u16,
    },
    /// 0xB6 cases 0x0B/0x16 and 0x0F/0x17 ride [`AgentEvent::EventActorLook`]
    /// and [`AgentEvent::EventActorScale`]: the session holds them as entity
    /// state for the snapshot.
    ActorLook {
        actor: CutsceneActor,
        look: ffxi_proto::decode::LookData,
    },
    /// 0xB6 case 0x11 rides [`AgentEvent::EventActorFurnishing`].
    ActorFurnishing {
        actor: CutsceneActor,
        model: u16,
    },
    /// 0xB6 cases 1 to 0x0A ride [`AgentEvent::EventActorLookWord`].
    ActorLookWord {
        actor: CutsceneActor,
        case: u8,
        value: u16,
    },
    /// 0x7E cases 3 and 6 ride [`AgentEvent::EventActorMount`], or
    /// [`AgentEvent::CsChocoboParts`] for the local player.
    ChocoboMount {
        target: CutsceneActor,
        race: u8,
        models: [u16; 5],
    },
    ActorScale {
        actor: CutsceneActor,
        percent: u16,
    },
    /// 0x5D rides the existing [`AgentEvent::MusicVolumeChanged`] instead of
    /// the cue stream.
    MusicVolume {
        volume: u8,
        fade_frames: u16,
    },
    /// 0x5C rides the existing [`AgentEvent::MusicChanged`] (the song) and
    /// [`AgentEvent::MusicVolumeChanged`] (its start volume) on the named BGM
    /// slot instead of the cue stream (research/XiEvents/OpCodes/0x005C.md).
    MusicSong {
        slot: u8,
        track: u16,
        volume: u8,
    },
    /// 0x5C sub 0xB1 rides [`AgentEvent::EventMusicRestart`] instead of the cue stream.
    MusicRestart,
    /// 0x69/0x6A ride [`AgentEvent::EventSoundVolume`] instead of the cue stream.
    SoundVolume {
        mask: u8,
        permille: u16,
        fade_frames: u16,
    },
    /// 0xC8/0x8B/0x8A ride their own map AgentEvents: the Map screen is client
    /// UI state, not scene state.
    /// research/XiEvents/OpCodes/0x00C8.md
    Map(MapOp),
    /// The countdown window opens with these units of 1/60 s left, or closes.
    Timer(Option<u32>),
    QueryConfirm(kuluu_snapshot::QueryConfirm),
    /// 0x6E rides the existing [`AgentEvent::EntityEmoted`] (the same event a
    /// server MOTIONMES sends), so the renderer's emote dispatcher plays the
    /// DAT routine (research/XiEvents/OpCodes/0x006E.md). `wire` is the cue's
    /// actor as the renderer reports the routine's end, the key of the pending
    /// hold [`arm_motion_holds`] arms for the 0x99 wait.
    Emote {
        actor_id: u32,
        wire: CutsceneActor,
        emote_id: u16,
        param: u16,
    },
}

/// One event-script ask on the player's Map screen (research/XiEvents/OpCodes/
/// 0x00C8.md, 0x008B.md, 0x008A.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapOp {
    /// Open the Map on zone `map_id`; `tutorial` is retail's help-flag operand.
    /// The retail operand's meaning is unverified.
    Open {
        map_id: u16,
        submap: Option<i16>,
        tutorial: bool,
    },
    /// Place a named marker at milli-unit coordinates on zone `map_id`'s map.
    Marker {
        map_id: u16,
        slot: u16,
        x_milli: i32,
        y_milli: i32,
        label: String,
    },
    /// Load zone `map_id`'s map page without a window.
    PageLoad { map_id: u16 },
    /// Close the Map screen.
    Close,
    /// Set or animate the open map window's view.
    View(kuluu_snapshot::MapViewCommand),
    /// Clear an event marker slot on zone `map_id`, or on the open event map.
    RemoveMarker { map_id: Option<u16>, slot: u16 },
}

/// The cue's motion resource across the wire boundary: the VM's type is
/// isomorphic to the wire's, so this is a field-for-field copy.
fn snapshot_motion(motion: ffxi_event::ExtSchedulerMotion) -> kuluu_snapshot::ExtSchedulerMotion {
    match motion {
        ffxi_event::ExtSchedulerMotion::Event(id) => kuluu_snapshot::ExtSchedulerMotion::Event(id),
        ffxi_event::ExtSchedulerMotion::Tpc(pkgs) => kuluu_snapshot::ExtSchedulerMotion::Tpc {
            a: pkgs.a,
            b_set: pkgs.b_set,
            b_clear: pkgs.b_clear,
        },
    }
}

/// The cues that act on an event window or the audio mix and name no actor.
fn window_or_audio_cue(cue: &EventCue) -> Option<ResolvedCue> {
    use kuluu_snapshot::QueryConfirm as Wire;
    Some(match *cue {
        EventCue::Timer { units } => ResolvedCue::Timer(units),
        EventCue::QueryConfirm(mode) => ResolvedCue::QueryConfirm(match mode {
            QueryConfirm::Off => Wire::Off,
            QueryConfirm::Once => Wire::Once,
            QueryConfirm::Held => Wire::Held,
        }),
        EventCue::MusicVolume {
            volume,
            fade_frames,
        } => ResolvedCue::MusicVolume {
            volume,
            fade_frames,
        },
        EventCue::MusicSong {
            slot,
            track,
            volume,
        } => ResolvedCue::MusicSong {
            slot,
            track,
            volume,
        },
        EventCue::MusicRestart => ResolvedCue::MusicRestart,
        EventCue::TextRoll { roll, .. } => {
            ResolvedCue::TextRoll(roll.map(|roll| kuluu_snapshot::EventTextRoll {
                text_id: roll.text_id,
                seconds: roll.seconds,
                rect: roll.rect,
                argb: roll.argb,
            }))
        }
        EventCue::SoundVolume {
            mask,
            permille,
            fade_frames,
        } => ResolvedCue::SoundVolume {
            mask,
            permille,
            fade_frames,
        },
        _ => return None,
    })
}

/// The whole PC look that a look cue names.
fn equipped_look(race: u8, face: u8, equipment: [u16; 8]) -> ffxi_proto::decode::LookData {
    let [head, body, hands, legs, feet, main, sub, ranged] = equipment;
    ffxi_proto::decode::LookData::Equipped {
        face,
        race,
        head,
        body,
        hands,
        legs,
        feet,
        main,
        sub,
        ranged,
    }
}

/// The cues that change what an actor is drawn as, which the session holds as entity state.
fn look_cue(cue: &EventCue, resolve: impl Fn(ActorLookup) -> CutsceneActor) -> Option<ResolvedCue> {
    Some(match *cue {
        EventCue::ActorModel { actor, model } => ResolvedCue::ActorModel {
            actor: resolve(actor),
            model,
        },
        EventCue::ActorLook {
            actor,
            race,
            face,
            equipment,
        } => ResolvedCue::ActorLook {
            actor: resolve(actor),
            look: equipped_look(race, face, equipment),
        },
        EventCue::ActorInitializedModel { actor, model } => ResolvedCue::ActorLook {
            actor: resolve(actor),
            look: ffxi_proto::decode::LookData::InitializedAppearance { modelid: model },
        },
        EventCue::ActorFurnishing { actor, model } => ResolvedCue::ActorFurnishing {
            actor: resolve(actor),
            model,
        },
        EventCue::ActorLookWord { actor, case, value } => ResolvedCue::ActorLookWord {
            actor: resolve(actor),
            case,
            value,
        },
        EventCue::ChocoboMount {
            target,
            race,
            models,
        } => ResolvedCue::ChocoboMount {
            target: resolve(target),
            race,
            models,
        },
        EventCue::ActorScale { actor, percent } => ResolvedCue::ActorScale {
            actor: resolve(actor),
            percent,
        },
        _ => return None,
    })
}

/// Resolve one VM cue against `event_entity`, the server id of the entity the
/// running event belongs to, and `player_id`, the server id the LocalPlayer
/// lookup resolves to. `zone` is the event's zone, carried on the
/// ZoneScheduler cue so the host resolves its key out of the zone's own model
/// DAT (the VM does not know it). A scene map load of `zone` restores the zone map.
/// research/XiEvents/OpCodes/0x002D.md
pub fn resolve_cue(cue: EventCue, event_entity: u32, zone: u16, player_id: u32) -> ResolvedCue {
    let actor = |lookup| resolve_actor(lookup, event_entity);
    tracing::trace!(target: "event_cue_actor", ?cue, "cue");
    if let Some(op) = map_op(&cue) {
        return ResolvedCue::Map(op);
    }
    if let Some(resolved) = window_or_audio_cue(&cue) {
        return resolved;
    }
    if let Some(resolved) = look_cue(&cue, actor) {
        return resolved;
    }
    ResolvedCue::Scene(match cue {
        EventCue::ActorRetention {
            actor: target,
            change,
        } => {
            return ResolvedCue::ActorRetention {
                actor: actor(target),
                change,
            }
        }
        EventCue::ActorMotion {
            actor1,
            actor2,
            key,
        } => CutsceneCue::ActorMotion {
            actor: actor(actor1),
            partner: actor(actor2),
            key,
        },
        EventCue::Scheduler {
            dat_id,
            actor1,
            actor2,
            tag,
            duration,
        } => CutsceneCue::Scheduler {
            dat_id,
            actor: actor(actor1),
            partner: actor(actor2),
            tag,
            duration,
        },
        EventCue::ExtScheduler {
            motion,
            actor1,
            actor2,
            key,
        } => CutsceneCue::ExtScheduler {
            motion: motion.map(snapshot_motion),
            actor: actor(actor1),
            partner: actor(actor2),
            key,
        },
        EventCue::ZoneScheduler {
            key,
            actor1,
            actor2,
        } => CutsceneCue::ZoneScheduler {
            key,
            actor: actor(actor1),
            partner: actor(actor2),
            zone_id: zone,
        },
        EventCue::ActorHide { target, hide } => CutsceneCue::ActorHide {
            target: actor(target),
            hide,
        },
        EventCue::Transpar {
            actor: target,
            end_alpha,
            duration_frames,
        } => CutsceneCue::Transpar {
            target: actor(target),
            end_alpha,
            duration_frames,
        },
        EventCue::CameraLock { lock } => CutsceneCue::CameraLock { lock },
        EventCue::CameraOffset {
            x_milli,
            y_milli,
            z_milli,
        } => CutsceneCue::CameraOffset {
            x_milli,
            y_milli,
            z_milli,
        },
        EventCue::LocalMode { mode } => CutsceneCue::LocalMode { mode },
        EventCue::PlayerControl { locked } => CutsceneCue::PlayerControl { locked },
        EventCue::PresentationKeep => CutsceneCue::PresentationKeep,
        EventCue::ActorAnimationSpeed {
            actor: target,
            speed,
        } => CutsceneCue::ActorAnimationSpeed {
            actor: actor(target),
            speed,
        },
        EventCue::SoundEffectLimit { raised } => CutsceneCue::SoundEffectLimit { raised },
        EventCue::HudHide { hide } => CutsceneCue::HudHide { hide },
        EventCue::KeyItemView { id } => CutsceneCue::KeyItemView { id },
        EventCue::TargetGauge { gauge } => CutsceneCue::TargetGauge {
            gauge: gauge.map(|(name, percent)| kuluu_snapshot::EventTargetGauge { name, percent }),
        },
        EventCue::ActorModelsReleased => CutsceneCue::ActorModelsReleased,
        // A scene start that selects the event's own zone draws that zone's
        // map, which is the zone map without an override.
        EventCue::SceneMapLoad { map } if ffxi_dat::zone_dat::scene_map_is_zone(map, zone) => {
            CutsceneCue::SceneMapRestore
        }
        EventCue::SceneMapLoad { map } => CutsceneCue::SceneMapLoad { map },
        EventCue::ActorAttachmentsReleased => CutsceneCue::ActorAttachmentsReleased,
        EventCue::SceneReset => CutsceneCue::SceneReset,
        EventCue::SceneSubArea { sub_area } => CutsceneCue::SceneSubArea { sub_area },
        EventCue::WeatherFactorHold { hold } => CutsceneCue::WeatherFactorHold { hold },
        EventCue::WindOverride { base, width } => CutsceneCue::WindOverride { base, width },
        EventCue::WeatherOverride {
            weather,
            fade_seconds,
        } => CutsceneCue::WeatherOverride {
            weather,
            fade_seconds,
        },
        EventCue::WeatherRestore => CutsceneCue::WeatherRestore,
        EventCue::ActorEventField {
            actor: target,
            change,
        } => CutsceneCue::ActorEventField {
            actor: actor(target),
            change: snapshot_actor_field(change, |lookup| {
                crate::wire_translate::cutscene_actor_to_wire(actor(lookup))
            }),
        },
        EventCue::ActorFlag { target, flag, set } => CutsceneCue::ActorFlag {
            target: actor(target),
            flag: snapshot_actor_flag(flag, |lookup| {
                resolve_actor_id(lookup, event_entity, player_id)
            }),
            set,
        },
        EventCue::ClockHold {
            stop,
            hour,
            minute,
            day_from_epoch,
        } => CutsceneCue::ClockHold {
            stop,
            hour,
            minute,
            day_from_epoch,
        },
        EventCue::Mount {
            target,
            status_event,
            mount_id,
        } => CutsceneCue::Mount {
            target: actor(target),
            status_event,
            mount_id,
        },
        EventCue::ActorMove {
            actor: target,
            goal,
            speed,
            spatial,
        } => CutsceneCue::ActorMove {
            actor: actor(target),
            x: goal.x,
            y: goal.y,
            z: goal.z,
            heading: goal.heading,
            speed,
            spatial,
        },
        EventCue::ActorPlace {
            actor: target,
            position,
        } => CutsceneCue::ActorPlace {
            actor: actor(target),
            x: position.x,
            y: position.y,
            z: position.z,
            heading: position.heading,
        },
        EventCue::ActorTransform {
            actor: target,
            position,
        } => CutsceneCue::ActorTransform {
            actor: actor(target),
            x: position.x,
            y: position.y,
            z: position.z,
            heading: position.heading,
        },
        EventCue::ActorFace {
            actor: target,
            heading,
        } => CutsceneCue::ActorFace {
            actor: actor(target),
            heading,
        },
        EventCue::ActorTurn {
            actor: target,
            heading,
        } => CutsceneCue::ActorTurn {
            actor: actor(target),
            heading,
        },
        EventCue::ActorLookAt {
            actor: from,
            target: toward,
            heading,
            turn_step,
        } => CutsceneCue::ActorLookAt {
            actor: actor(from),
            target: actor(toward),
            heading,
            turn_step,
        },
        EventCue::ActorStopAction { actor: target, key } => CutsceneCue::ActorStopAction {
            actor: actor(target),
            key,
        },
        EventCue::ActorIdleMotion { actor: target, key } => CutsceneCue::ActorIdleMotion {
            actor: actor(target),
            key,
        },
        EventCue::ActorModel { .. }
        | EventCue::ActorInitializedModel { .. }
        | EventCue::ActorLook { .. }
        | EventCue::ActorLookWord { .. }
        | EventCue::ActorFurnishing { .. }
        | EventCue::ChocoboMount { .. }
        | EventCue::ActorScale { .. } => unreachable!("look cues resolve before this match"),
        EventCue::Timer { .. }
        | EventCue::QueryConfirm(_)
        | EventCue::MusicVolume { .. }
        | EventCue::MusicSong { .. }
        | EventCue::MusicRestart
        | EventCue::SoundVolume { .. }
        | EventCue::TextRoll { .. }
        | EventCue::AutoConfirm { .. }
        | EventCue::SceneSubAreaReport { .. }
        | EventCue::ZoneSchedulerStop { .. } => {
            unreachable!("window, audio and session-consumed cues resolve before this match")
        }
        EventCue::MapOpen { .. }
        | EventCue::MapMarker { .. }
        | EventCue::MapClose
        | EventCue::MapPageLoad { .. }
        | EventCue::MapMarkerRemove { .. }
        | EventCue::MapView { .. } => unreachable!("map cues resolve before this match"),
        EventCue::Emote {
            actor,
            emote_id,
            param,
        } => {
            let actor_id = resolve_actor_id(actor, event_entity, player_id);
            return ResolvedCue::Emote {
                actor_id,
                wire: resolve_actor(actor, event_entity),
                emote_id,
                param,
            };
        }
        EventCue::EntityName {
            actor: target,
            name,
        } => CutsceneCue::EntityName {
            actor: actor(target),
            name,
        },
    })
}

/// The event-entity selector and the default handler's fallback both mean "the
/// entity this event belongs to"; only a literal server id names another.
fn resolve_actor(lookup: ActorLookup, event_entity: u32) -> CutsceneActor {
    let resolved = resolve_actor_inner(lookup, event_entity);
    tracing::trace!(
        target: "event_cue_actor",
        selector = format_args!("{:#x}", lookup.0),
        event_entity,
        ?resolved,
        "cue actor resolved"
    );
    resolved
}

fn resolve_actor_inner(lookup: ActorLookup, event_entity: u32) -> CutsceneActor {
    if lookup.is_local_player() {
        return CutsceneActor::LocalPlayer;
    }
    // A member selector that reaches here missed the group roster or the entity table.
    // It names no actor, so it must not fall back to the owner.
    if lookup.is_member_selector() {
        return CutsceneActor::Entity {
            server_id: NO_ACTOR_SERVER_ID,
        };
    }
    CutsceneActor::Entity {
        server_id: lookup.server_id().unwrap_or(event_entity),
    }
}

/// Server id of the actor that a missed member selector names. No entity has it.
const NO_ACTOR_SERVER_ID: u32 = 0;

/// First block actor of the alias range. Ids from here up name the player or
/// a party-style lookup, never a zone entity.
const ACTOR_ALIAS_BASE: u32 = 0x7FFF_FFC0;

/// The entity index the load gate waits on for a block actor, or `None` for an
/// alias that has no zone entity. The reference resolves 0x7FFFFFF0 to the
/// local player and the other ids in the range through party-style lookups
/// (docs/event-participant-load-gate-static-research-20261207.json). No zone
/// entity has indices 0x3F1 to 0x3F5, so waiting on them would never finish.
fn participant_entity_index(actor: u32) -> Option<u16> {
    (actor < ACTOR_ALIAS_BASE).then_some((actor & ACTOR_INDEX_MASK) as u16)
}

/// One [`CutsceneCue::EventParticipant`] for each actor whose DAT block lists
/// `event_id` or the wildcard event, and for the event's own actor `unique_no`. The zone-player
/// block stands for the local player, who has no participant cue.
fn event_participant_cues(
    dat: &ffxi_dat::event_dat::EventDat,
    event_id: u16,
    unique_no: u32,
) -> Vec<ResolvedCue> {
    let mut actors = dat.actors_with_event(event_id);
    actors.push(unique_no);
    actors.retain(|&actor| actor != ffxi_dat::event_dat::ZONE_PLAYER_ACTOR);
    actors.sort_unstable();
    actors.dedup();
    actors
        .into_iter()
        .map(|server_id| ResolvedCue::Scene(CutsceneCue::EventParticipant { server_id }))
        .collect()
}

/// [`resolve_actor`] down to a server id, with `player_id` for the local player.
fn resolve_actor_id(lookup: ActorLookup, event_entity: u32, player_id: u32) -> u32 {
    match resolve_actor(lookup, event_entity) {
        CutsceneActor::LocalPlayer => player_id,
        CutsceneActor::Entity { server_id } => server_id,
    }
}

/// Why an event session is closing. Every variant releases the scope
/// identically; the enum exists so each call site names its exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSessionExit {
    /// The script reached END/EXECEND, or the 0x05B EVENT_END went out.
    ScriptEnded,
    /// The player escaped the frame, or the server cancelled the event.
    Cancelled,
    /// The pinned-event watchdog grace expired, or the player walked away.
    WatchdogReleased,
    ZoneChanged,
    Disconnected,
}

/// The event session's ownership of the client state its cues change.
///
/// 0x46 case 1 takes camera control and 1310 of 5269 installed event bodies never
/// issue the matching case 0 — an unpaired lock is the norm, and retail's de
/// facto release is the zone change. So the lock is scoped to the session and
/// dropped at every [`EventSessionExit`], never latched by the bytecode alone:
/// a permanently locked camera after a cutscene is worse than no lock at all.
/// That retail releases at the zone change is unverified.
#[derive(Debug, Default)]
pub struct CutsceneScope {
    actors: event_actors::EventActors,
    open: bool,
    camera_locked: bool,
    published: bool,
    server_released: bool,
    /// The server mode word of the latest event.
    server_mode: u16,
    /// The latest 0x38 mode word of the running event.
    local_mode: u16,
    /// The mode word the open session has published. Zero needs no cue.
    sent_server_mode: u16,
    /// Display names event scripts gave actors (0xB5 case 0), keyed by target
    /// index. The latest rename wins. A script resets its own renames, so
    /// these outlive the event and drop only with the zone.
    speaker_names: std::collections::HashMap<u16, String>,
    /// Actors that hold an event's 0xB5 name in the viewer, which no server update has
    /// written over yet.
    renamed: std::collections::HashSet<CutsceneActor>,
}

mod area_picker;
mod event_actors;
pub(crate) mod group_roster;
mod hide_targets;
#[cfg(test)]
mod model_load_tests;
mod monster_names;

impl CutsceneScope {
    pub(crate) fn prepare_actors(&mut self, mode: u16, dialog: &mut DialogSession) {
        self.actors.begin(mode, &mut dialog.entity_positions);
    }

    pub(crate) fn actors(&mut self) -> &mut event_actors::EventActors {
        &mut self.actors
    }

    /// Open the session. Idempotent while one is already open.
    pub fn start(&mut self, event_id: u32, event_tx: &EventSender) {
        if self.open {
            return;
        }
        self.open = true;
        self.server_released = false;
        self.sent_server_mode = 0;
        tracing::info!(
            event_id,
            "cutscene session opened (player pinned until CutsceneEnded)"
        );
        let _ = event_tx.send(AgentEvent::CutsceneStarted { event_id });
        self.publish_server_mode(event_tx);
    }

    /// Takes the server mode word of an event. It goes out now when the session is open,
    /// else with its start.
    pub(crate) fn set_server_mode(&mut self, mode: u16, event_tx: &EventSender) {
        self.server_mode = mode;
        if self.open {
            self.publish_server_mode(event_tx);
        }
    }

    fn publish_server_mode(&mut self, event_tx: &EventSender) {
        let mode = self.server_mode;
        if std::mem::replace(&mut self.sent_server_mode, mode) != mode {
            let _ = event_tx.send(AgentEvent::CutsceneCue {
                cue: CutsceneCue::ServerMode { mode },
            });
        }
    }

    /// Open the session for a zone-in event, or announce the open one again. The 0x00A that
    /// carries the event first announces the zone change, which ends the viewer's event mode,
    /// and the server can deliver that 0x00A twice. When `hide_hud` is set, the HUD hide cue
    /// goes out with the announcement so no zone frame shows the HUD.
    pub fn start_zone_in(&mut self, event_id: u32, hide_hud: bool, event_tx: &EventSender) {
        self.open = false;
        self.start(event_id, event_tx);
        if hide_hud {
            self.push(
                ResolvedCue::Scene(CutsceneCue::HudHide { hide: true }),
                event_tx,
            );
        }
    }

    /// Publish one resolved cue, recording the scope-owned state it takes.
    pub fn push(&mut self, cue: ResolvedCue, event_tx: &EventSender) {
        self.published = true;
        match cue {
            ResolvedCue::ActorRetention { actor, change } => {
                if let CutsceneActor::Entity { server_id } = actor {
                    self.actors.change(server_id, change);
                }
            }
            ResolvedCue::Scene(cue) => {
                self.actors.observe(&cue);
                if let CutsceneCue::CameraLock { lock } = cue {
                    self.camera_locked = lock;
                }
                if let CutsceneCue::LocalMode { mode } = cue {
                    self.local_mode = mode;
                }
                if let CutsceneCue::EntityName { actor, .. } = cue {
                    self.renamed.insert(actor);
                }
                if let CutsceneCue::EntityName {
                    actor: CutsceneActor::Entity { server_id },
                    name,
                } = cue
                {
                    if let Some(index) = ActorLookup(server_id).target_index() {
                        self.speaker_names.insert(index, event_name_string(&name));
                    }
                }
                // A 0x7E mount cue on the local player is the client-side "get on
                // the chocobo": the server never sees it, so the session writes the
                // mount state itself (the animation byte + mount index 0x037 would
                // carry) or the render's self_mount stays on foot and the riding
                // pose never plays. status_event is the GameStatus the script wrote,
                // which is the animation byte (5 = chocobo, 85 = other mount, 0 =
                // off); mount_id is the mount index, 0 for the chocobo. The write
                // arms `cs_mount_armed` so a stale on-foot 0x037 cannot clobber it
                // until the server re-asserts the mount of its own.
                if let CutsceneCue::Mount {
                    target: CutsceneActor::LocalPlayer,
                    status_event,
                    mount_id,
                } = cue
                {
                    let _ = event_tx.send(AgentEvent::CsMountArmed {
                        status: status_event,
                        mount_id: mount_id.unwrap_or(0).min(u16::from(u8::MAX)) as u8,
                    });
                }
                // Another actor has no server mount state to hold the write, so
                // the session keeps it with the event looks.
                if let CutsceneCue::Mount {
                    target: CutsceneActor::Entity { server_id },
                    status_event,
                    mount_id,
                } = cue
                {
                    let _ = event_tx.send(AgentEvent::EventActorMount {
                        id: server_id,
                        mount: crate::wire_translate::event_mount_to_wire(status_event, mount_id),
                    });
                }
                let _ = event_tx.send(AgentEvent::CutsceneCue { cue });
                // Only a script releases the lock through here (opcode 0x46 sub 0), which also
                // seats the camera. The release in `end` does not.
                if matches!(cue, CutsceneCue::CameraLock { lock: false }) {
                    let _ = event_tx.send(AgentEvent::CutsceneCue {
                        cue: CutsceneCue::CameraSeat { at_end: false },
                    });
                }
            }
            ResolvedCue::MessageSound(se_id) => {
                let _ = event_tx.send(AgentEvent::MessageSound { se_id });
            }
            ResolvedCue::ActorModel {
                actor: CutsceneActor::Entity { server_id },
                model,
            } => {
                let _ = event_tx.send(AgentEvent::EventActorModel {
                    id: server_id,
                    modelid: model,
                });
            }
            // Only an NPC's model word is observed; the local player's look has its own opcode.
            ResolvedCue::ActorModel { .. } => {}
            ResolvedCue::ActorLook { actor, look } => {
                let _ = event_tx.send(AgentEvent::EventActorLook { actor, look });
            }
            ResolvedCue::ActorFurnishing { actor, model } => {
                // The local player is no prop.
                if let CutsceneActor::Entity { server_id } = actor {
                    let _ = event_tx.send(AgentEvent::EventActorFurnishing {
                        id: server_id,
                        model,
                    });
                }
            }
            ResolvedCue::ActorLookWord { actor, case, value } => {
                if let Some(word) = ffxi_proto::decode::LookWord::from_lookset_case(case) {
                    let _ = event_tx.send(AgentEvent::EventActorLookWord { actor, word, value });
                }
            }
            ResolvedCue::ChocoboMount {
                target: CutsceneActor::Entity { server_id },
                race,
                models,
            } => {
                let _ = event_tx.send(AgentEvent::EventActorMount {
                    id: server_id,
                    mount: Some(kuluu_snapshot::Mount::EventChocobo { race, models }),
                });
            }
            ResolvedCue::ChocoboMount {
                target: CutsceneActor::LocalPlayer,
                race,
                models,
            } => {
                let _ = event_tx.send(AgentEvent::CsChocoboParts { race, models });
            }
            ResolvedCue::ActorScale { actor, percent } => {
                let _ = event_tx.send(AgentEvent::EventActorScale { actor, percent });
            }
            ResolvedCue::MusicVolume {
                volume,
                fade_frames,
            } => {
                tracing::debug!(volume, fade_frames, "event script set music volume (0x5D)");
                let _ = event_tx.send(AgentEvent::MusicVolumeChanged {
                    slot: kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT,
                    volume,
                    fade_frames,
                });
            }
            ResolvedCue::MusicSong {
                slot,
                track,
                volume,
            } => {
                tracing::debug!(slot, track, volume, "event script set BGM slot song (0x5C)");
                let _ = event_tx.send(AgentEvent::MusicChanged {
                    slot,
                    track_id: track,
                });
                let _ = event_tx.send(AgentEvent::MusicVolumeChanged {
                    slot,
                    volume,
                    fade_frames: 0,
                });
            }
            ResolvedCue::MusicRestart => {
                tracing::debug!("event script asked for the stopped song again (0x5C)");
                let _ = event_tx.send(AgentEvent::EventMusicRestart);
            }
            ResolvedCue::SoundVolume {
                mask,
                permille,
                fade_frames,
            } => {
                tracing::debug!(mask, permille, fade_frames, "event script set sound volume");
                let _ = event_tx.send(AgentEvent::EventSoundVolume {
                    mask,
                    permille,
                    fade_frames,
                });
            }
            ResolvedCue::Map(op) => {
                let ev = match op {
                    MapOp::Open {
                        map_id,
                        submap,
                        tutorial,
                    } => AgentEvent::MapOpen {
                        map_id,
                        submap,
                        tutorial,
                    },
                    MapOp::Marker {
                        map_id,
                        slot,
                        x_milli,
                        y_milli,
                        label,
                    } => AgentEvent::MapMarkerPlaced {
                        map_id,
                        slot: Some(slot),
                        x_milli,
                        y_milli,
                        label,
                    },
                    MapOp::PageLoad { map_id } => AgentEvent::MapPageLoaded { map_id },
                    MapOp::Close => AgentEvent::MapClosed,
                    MapOp::View(view) => AgentEvent::MapViewSet(view),
                    MapOp::RemoveMarker { map_id, slot } => {
                        AgentEvent::MapMarkerRemoved { map_id, slot }
                    }
                };
                let _ = event_tx.send(ev);
            }
            ResolvedCue::Timer(units) => {
                let _ = event_tx.send(AgentEvent::EventTimerSet { units });
            }
            ResolvedCue::TextRoll(roll) => {
                let _ = event_tx.send(AgentEvent::EventTextRollChanged { roll });
            }
            ResolvedCue::QueryConfirm(mode) => {
                let _ = event_tx.send(AgentEvent::EventQueryConfirmSet(mode));
            }
            ResolvedCue::Emote {
                actor_id,
                wire,
                emote_id,
                param,
            } => {
                let _ = event_tx.send(AgentEvent::EntityEmoted {
                    actor_id,
                    actor_index: 0,
                    target_id: 0,
                    target_index: 0,
                    emote_id,
                    param,
                    mode: ffxi_proto::map::emote::mode::MOTION,
                    event_actor: Some(wire),
                    alter_egos: [0; 5],
                });
            }
        }
    }

    /// The server released the running event (s2c 0x052 case 2). The end of this session
    /// then tells the viewer to hold a black screen. The reference keeps it until a zone
    /// change (docs/event-15-end-screen-colour-paired-implement-084c-w328-20261224.json).
    pub(crate) fn server_release(&mut self) {
        self.server_released = true;
    }

    /// Close the session, releasing everything it still owns. Idempotent, and
    /// safe to call on a path that had no event running.
    pub fn end(&mut self, exit: EventSessionExit, event_tx: &EventSender) {
        let mode_words = u32::from(std::mem::take(&mut self.server_mode))
            | u32::from(std::mem::take(&mut self.local_mode));
        // A zone change and a lost session place the camera by their own rules.
        let seats_camera = mode_words & EVENT_END_RETURN_BIT != 0
            && !matches!(
                exit,
                EventSessionExit::ZoneChanged | EventSessionExit::Disconnected
            );
        if matches!(
            exit,
            EventSessionExit::ZoneChanged | EventSessionExit::Disconnected
        ) {
            self.speaker_names.clear();
            self.renamed.clear();
            self.actors = Default::default();
        } else if self.open || self.published || self.actors.has_event() {
            self.actors.finish(event_tx);
        }
        let released_by_server = std::mem::take(&mut self.server_released)
            && !matches!(
                exit,
                EventSessionExit::ZoneChanged | EventSessionExit::Disconnected
            );
        if std::mem::take(&mut self.camera_locked) {
            // No event end gives the camera back in the reference. A script that runs to its
            // end does it, so the release here covers a script that this client cut short.
            let cue = if released_by_server {
                CutsceneCue::CameraKept
            } else {
                CutsceneCue::CameraLock { lock: false }
            };
            let _ = event_tx.send(AgentEvent::CutsceneCue { cue });
        }
        if seats_camera {
            let _ = event_tx.send(AgentEvent::CutsceneCue {
                cue: CutsceneCue::CameraSeat { at_end: true },
            });
        }
        // A cue can still be published after the scope closed — a scope
        // closed while the runner lives on, and the next drive pushes into it. Anything that reached the renderer has to be
        // released, or a fade latches the screen black with no driver left.
        if !self.open && !self.published {
            return;
        }
        self.open = false;
        self.published = false;
        if released_by_server {
            let _ = event_tx.send(AgentEvent::CutsceneCue {
                cue: CutsceneCue::ScreenColourHold,
            });
        }
        tracing::info!(?exit, "cutscene session closed (player unpinned)");
        let _ = event_tx.send(AgentEvent::CutsceneEnded);
    }

    pub fn camera_locked(&self) -> bool {
        self.camera_locked
    }

    /// The name an event script last gave the actor at `index`, if any. The
    /// 0x2B speaker prefix reads this ahead of the entity's own name.
    pub fn speaker_name(&self, index: u16) -> Option<&str> {
        self.speaker_names.get(&index).map(String::as_str)
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Ends the 0xB5 rename of the actor in `head` when a server update writes its name again or
    /// removes it. The reference writes the name onto the actor, so the event's end keeps it
    /// (docs/packet-audit-static-answers-implement-2d89-w140-20261228.json).
    pub(crate) fn server_wrote_name(
        &mut self,
        head: &ffxi_proto::decode::PosHead,
        self_id: u32,
        event_tx: &EventSender,
    ) {
        let id = head.unique_no;
        let mut renamed = self
            .renamed
            .remove(&CutsceneActor::Entity { server_id: id });
        if id == self_id {
            renamed |= self.renamed.remove(&CutsceneActor::LocalPlayer);
        }
        if renamed {
            self.speaker_names.remove(&head.act_index);
            let _ = event_tx.send(AgentEvent::ActorNameRewritten { id });
        }
    }
}

/// The C string inside a 16-byte event name slot; the bytes after the NUL
/// are padding.
fn event_name_string(name: &[u8; 16]) -> String {
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    String::from_utf8_lossy(&name[..end]).into_owned()
}

/// Outcome of reconciling a TALKNUM-family message against the installed
/// dialog DAT across client eras.
pub enum FishingChat {
    /// Not a fishing message under any verified hypothesis — the caller falls
    /// back to the plain direct lookup.
    NotFishing,
    /// A verified fishing line: the DAT entry text and the FISHMESSAGEOFFSET
    /// it resolved to.
    Line { text: String, offset: u8 },
    /// Fishing-shaped, but no hypothesis survived verification — the caller
    /// prints the placeholder rather than a guess.
    Unresolved,
}

/// Per-zone era-reconciliation state.
#[derive(Default)]
struct FishingEra {
    /// Landmark-verified fishing-block base of the installed dialog DAT.
    /// `Some(None)` = scanned, block not found.
    install_base: Option<Option<u16>>,
    server: ServerBase,
}

/// The server-side fishing base, learned from the wire.
#[derive(Debug, Default)]
enum ServerBase {
    #[default]
    Unknown,
    /// Surviving candidates, intersected across messages.
    Candidates(Vec<u16>),
    Known(u16),
}

/// How far apart the same zone's fishing base can sit between the installed
/// DAT and the server's text ids and still count as the same block. Measured
/// against the vendored LSB pin's fishing base: KNOWN_CLIENTS horizonxi-2023
/// sits 8-10 entries below it and retail-2026-09 sits 4 above it (LSB
/// origin/base at 30260904_1 matches retail-2026-09 exactly); an older LSB
/// fork sat 26 from horizonxi-2023.
pub const MAX_ERA_SKEW: u16 = 96;

/// West Ronfaure: the zone whose fishing block tells the install's numbering
/// apart for zones that have no block.
const NUMBERING_ANCHOR_ZONE: u16 = 100;

/// Slots of the number table that zone text reads.
const ZONE_NUM_SLOTS: usize = 8;

/// How far this install's dialog numbering sits from the numbering the server
/// speaks, learned per zone from the messages themselves.
///
/// A TALKNUM `MesNum` indexes the *server's* client era, and an install built
/// for another era holds the same line at another index: HorizonXI numbers
/// `ITEM_OBTAINED` 6391 in the Jeuno/Bastok zones, the horizonxi-2023 DATs
/// number it 6390 and retail-2026-09 6395, so LSB's stacked-item message
/// (`ITEM_OBTAINED + 9`, vendor/server/scripts/globals/npc_util.lua giveItem)
/// printed the neighbouring line on both. Anchoring on the vendored LSB pin
/// cannot fix that — the pin is a third era. The message carries its own
/// evidence instead: the `num[]` slots the server filled have to be the slots
/// the entry substitutes, so the delta is whatever lands on an entry the
/// parameters fit.
#[derive(Debug, Default)]
struct ZoneTextSkew {
    /// The distinct `MesNum`s that resolved at each delta.
    votes: std::collections::HashMap<i32, std::collections::HashSet<u16>>,
}

/// How far from the wire index to look for the line the parameters fit.
/// Bounds the search to the skews installs actually show: 1 entry on
/// horizonxi-2023 and 4 on retail-2026-09 for the shared system-message block,
/// 13 between the vendored LSB pin and horizonxi-2023 for the fishing block.
const MAX_TEXT_SKEW: i32 = 16;

/// Distinct messages that must agree before a delta is trusted for a message
/// whose parameters cannot pick a line out on their own. One agreement is a
/// coincidence away from a same-shaped neighbour; two is the block moving.
const SETTLED_SKEW_VOTES: usize = 2;

impl ZoneTextSkew {
    fn record(&mut self, delta: i32, mes_num: u16) {
        self.votes.entry(delta).or_default().insert(mes_num);
    }

    /// The zone's delta once enough distinct messages agree on it, for lines
    /// whose parameters do not narrow the candidates. `None` while the
    /// evidence is thin or split, which leaves the wire index standing.
    fn settled(&self) -> Option<i32> {
        let mut ranked: Vec<(usize, i32)> = self
            .votes
            .iter()
            .map(|(&delta, ids)| (ids.len(), delta))
            .collect();
        ranked.sort_unstable_by(|a, b| b.cmp(a));
        let (best, delta) = ranked.first().copied()?;
        let runner_up = ranked.get(1).map(|&(n, _)| n).unwrap_or(0);
        (best >= SETTLED_SKEW_VOTES && best > runner_up).then_some(delta)
    }
}

/// The `num[]` slots the server filled, as the bitmask [`StringDat::param_slots`]
/// reports for an entry. A slot left zero carries no evidence — LSB passes the
/// unused tail of `messageSpecial` as zeroes — so it reads as unfilled.
fn supplied_param_slots(nums: &[i32]) -> u32 {
    let mut mask = 0u32;
    for (slot, &value) in nums.iter().enumerate() {
        let slot = slot as u32;
        if value != 0 && slot <= ffxi_dat::dmsg::MAX_PARAM_SLOT {
            mask |= 1 << slot;
        }
    }
    mask
}

/// The shape of an entry with a code this client does not decode. It may read
/// any slot, so it holds every packet and fits none: the wire index stands
/// instead of moving to a neighbour that happens to read the filled slots.
const UNMODELLED_SHAPE: u32 = u32::MAX;

/// An entry whose markers read slots the packet cannot carry has no
/// comparable shape: those slots read zero (zone 80 entry 12964 reads slot 8
/// while 0x02A carries four nums), so it holds every packet instead of moving
/// to a neighbour that happens to read the filled slots.
fn zone_param_shape(slots: u32, packet_slots: usize) -> u32 {
    let packet_mask = if packet_slots >= 32 {
        u32::MAX
    } else {
        (1u32 << packet_slots) - 1
    };
    if slots & !packet_mask != 0 {
        UNMODELLED_SHAPE
    } else {
        slots
    }
}

/// Seconds in a 365-day year. The server counts a message timestamp from 2002,
/// and item ids and counts stay far below this.
const MIN_TIMESTAMP_PARAM: i32 = 31_536_000;

/// Whether an entry's date codes (`slots`) read a timestamp that the packet
/// carries. Such an entry is the addressed line even when the packet also fills
/// slots it does not read: ASSIST_CHANNEL arrives as (expiry, now, 1, 0) and
/// prints only the expiry (LandSandBoat src/map/aman.cpp onZoneIn).
fn holds_timestamp(slots: u32, nums: &[i32]) -> bool {
    nums.iter()
        .enumerate()
        .any(|(slot, &value)| slot < 32 && slots & (1 << slot) != 0 && value >= MIN_TIMESTAMP_PARAM)
}

fn apply_skew(mes_num: u16, delta: i32) -> Option<usize> {
    usize::try_from(i64::from(mes_num) + i64::from(delta)).ok()
}

/// The entry `mes_num` means in this install. `shape` reports an entry's
/// [`StringDat::param_slots`], `None` for one out of range or carrying a menu.
/// The expected entry is at the delta the zone has settled on, or at the wire
/// index. A settled zone numbering names its entry: spare packet parameters do
/// not move it. Zhayolm Remnants fail() sends MISSION_FAILED 7428 with
/// (10, 10), and the neighbour that reads them is the Rune of Release line.
/// While the delta is unsettled, the expected entry stands when its shape is
/// exactly what the packet filled, or when it reads every filled slot.
/// Otherwise the nearest entry with the exact shape wins. Pure, so the search
/// is testable without a DAT.
fn resolve_shaped_index(
    shape: &dyn Fn(usize) -> Option<u32>,
    skew: &ZoneTextSkew,
    mes_num: u16,
    supplied: u32,
) -> Option<(usize, i32)> {
    let fits = |delta: i32| -> Option<(usize, i32)> {
        let index = apply_skew(mes_num, delta)?;
        (shape(index)? == supplied).then_some((index, delta))
    };
    // A zero is also a value: the fire element of a Synergy line is parameter 0 = 0.
    // The expected entry stands when it reads every slot the packet filled.
    let holds = |delta: i32| -> Option<(usize, i32)> {
        let index = apply_skew(mes_num, delta)?;
        (supplied & !shape(index)? == 0).then_some((index, delta))
    };
    let expected = skew.settled().unwrap_or(0);
    if skew.settled().is_some() {
        if let Some(index) = apply_skew(mes_num, expected) {
            if shape(index).is_some() {
                return Some((index, expected));
            }
        }
    }
    fits(expected)
        .or_else(|| holds(expected))
        .or_else(|| (0..=MAX_TEXT_SKEW).find_map(|d| fits(-d).or_else(|| fits(d))))
}

/// Locate the fishing block in an installed dialog DAT by its landmark lines,
/// returning the block's base — the index LSB calls FISHING_MESSAGE_OFFSET.
/// One landmark could collide with another block's duplicate line, so the
/// match requires three lines at their exact relative offsets.
pub fn find_fishing_block(dat: &StringDat) -> Option<u16> {
    use ffxi_proto::fishing_messages::{kind, offset_text};
    let (norod, nocatch, hooked) = (
        offset_text(kind::NOROD)?,
        offset_text(kind::NOCATCH)?,
        offset_text(kind::HOOKED_SMALL_FISH)?,
    );
    let at = |index: usize, probe: &str| dat.text(index).is_some_and(|t| t.starts_with(probe));
    for i in kind::NOROD as usize..dat.len() {
        if !at(i, norod) {
            continue;
        }
        let base = i - kind::NOROD as usize;
        if at(base + kind::NOCATCH as usize, nocatch)
            && at(base + kind::HOOKED_SMALL_FISH as usize, hooked)
        {
            return u16::try_from(base).ok();
        }
    }
    None
}

/// Pick the DAT entry for a TALKNUM-family fishing message. `printable`
/// resolves a FISHMESSAGEOFFSET to the install's entry text, honoring the
/// menu guard. `ordinary_line` is true when the install has a printable line
/// at the wire index that is not at a fishing offset of its own block.
/// Pure state machine so it can be unit-tested without a DAT.
fn resolve_fishing(
    printable: &dyn Fn(u8) -> Option<String>,
    ordinary_line: bool,
    pin_base: u16,
    install_base: u16,
    mes_num: u16,
    opcode: u16,
    server: ServerBase,
) -> (FishingChat, ServerBase) {
    use ffxi_proto::fishing_messages as fm;

    // The line `base` claims this message is: a known offset the opcode
    // carries, landing on a printable in-block entry.
    let hypothesis = |base: u16| -> Option<(u8, String)> {
        let offset = u8::try_from(mes_num.checked_sub(base)?).ok()?;
        if !fm::carried_by(opcode, offset) {
            return None;
        }
        printable(offset).map(|text| (offset, text))
    };

    // The not-yet-locked path. The server almost always speaks the vendor
    // pin's era (the dev stack) or the installed DAT's own era (a server
    // matched to the player's client); exactly one verified hypothesis locks
    // the zone's base. Both verifying is a skew coincidence, and neither
    // means a third era — those fall through to learning, which intersects
    // the `mes_num - offset` candidates each message implies until one
    // survives.
    let unknown = |candidates: Option<Vec<u16>>| -> (FishingChat, ServerBase) {
        let mut verified = Vec::new();
        for base in [install_base, pin_base] {
            if candidates.as_ref().is_some_and(|c| !c.contains(&base)) {
                continue;
            }
            if verified.iter().any(|&(b, _, _)| b == base) {
                continue;
            }
            if let Some((offset, text)) = hypothesis(base) {
                verified.push((base, offset, text));
            }
        }
        // Catch opcodes distinguish the sparse catch entries; TALKNUM's dense
        // status entries cannot identify an adjacent text-table revision.
        // vendor/server/src/map/utils/fishingutils.cpp CatchFish
        if verified.is_empty() && opcode == ffxi_proto::map::s2c::TALKNUMWORK2 {
            for base in [install_base, pin_base].into_iter().flat_map(|base| {
                [base.checked_sub(1), base.checked_add(1)]
                    .into_iter()
                    .flatten()
            }) {
                if verified.iter().any(|&(b, _, _)| b == base)
                    || candidates.as_ref().is_some_and(|c| !c.contains(&base))
                {
                    continue;
                }
                if let Some((offset, text)) = hypothesis(base) {
                    verified.push((base, offset, text));
                }
            }
        }
        if verified.len() == 1 {
            let (base, offset, text) = verified.pop().expect("len checked");
            return (FishingChat::Line { text, offset }, ServerBase::Known(base));
        }
        // LSB numbers its dig line 15 past the fishing base and its clamming lines
        // just below it. Such a line is not evidence of another fishing base.
        if ordinary_line {
            let server = match candidates {
                None => ServerBase::Unknown,
                Some(prev) => ServerBase::Candidates(prev),
            };
            return (FishingChat::NotFishing, server);
        }

        let observations: Vec<u16> = fm::OFFSETS
            .iter()
            .copied()
            .filter(|&o| fm::carried_by(opcode, o))
            .filter(|&o| printable(o).is_some())
            .filter_map(|o| mes_num.checked_sub(u16::from(o)))
            .filter(|&b| b.abs_diff(install_base) <= MAX_ERA_SKEW)
            .collect();
        if observations.is_empty() {
            // Nothing about this message says fishing (e.g. a lua-driven
            // messageSpecial): leave any learning state untouched.
            let server = match candidates {
                None => ServerBase::Unknown,
                Some(prev) => ServerBase::Candidates(prev),
            };
            return (FishingChat::NotFishing, server);
        }
        let survivors = match candidates {
            None => observations,
            Some(prev) => {
                let next: Vec<u16> = prev
                    .into_iter()
                    .filter(|b| observations.contains(b))
                    .collect();
                if next.is_empty() {
                    tracing::warn!(
                        mes_num,
                        "fishing era candidates exhausted; restarting learning"
                    );
                    observations
                } else {
                    next
                }
            }
        };
        if let [base] = survivors.as_slice() {
            let base = *base;
            match hypothesis(base) {
                Some((offset, text)) => {
                    (FishingChat::Line { text, offset }, ServerBase::Known(base))
                }
                None => (FishingChat::Unresolved, ServerBase::Known(base)),
            }
        } else {
            (FishingChat::Unresolved, ServerBase::Candidates(survivors))
        }
    };

    match server {
        ServerBase::Known(base) => match hypothesis(base) {
            Some((offset, text)) => (FishingChat::Line { text, offset }, ServerBase::Known(base)),
            // The lock can be a skew coincidence: retry unlocked and adopt a
            // verified rival, but a message that says nothing about fishing
            // (a lua special) leaves the lock alone.
            None => match unknown(None) {
                (FishingChat::NotFishing, _) => (FishingChat::NotFishing, ServerBase::Known(base)),
                retried => retried,
            },
        },
        ServerBase::Unknown => unknown(None),
        ServerBase::Candidates(prev) => unknown(Some(prev)),
    }
}

/// The frame for an open text-input window: no choice rows, and the viewer
/// answers with `AgentCommand::TextInput`.
fn text_input_dialog(
    active: &ActiveEvent,
    cancel_armed: bool,
    input: ffxi_event::EventTextInput,
) -> DialogState {
    DialogState {
        event_id: active.agent_event_id,
        npc_id: active.unique_no,
        npc_name: active.npc_name.clone(),
        act_index: active.act_index,
        event_para: active.event_id,
        prompt: Some(text_input_prompt(input.window).to_string()),
        text_entry: true,
        text_max_len: Some(input.max_len.clamp(0, 16) as u16),
        concierge_list: false,
        area_picker: None,
        cancel_armed,
        ..DialogState::default()
    }
}

/// The frame for an open list window: no choice rows, and the viewer answers
/// with the picked row's list slot as the event choice.
fn list_window_dialog(active: &ActiveEvent, cancel_armed: bool) -> DialogState {
    DialogState {
        event_id: active.agent_event_id,
        npc_id: active.unique_no,
        npc_name: active.npc_name.clone(),
        act_index: active.act_index,
        event_para: active.event_id,
        concierge_list: true,
        cancel_armed,
        ..DialogState::default()
    }
}

fn frame_to_dialog(
    active: &ActiveEvent,
    frame: ffxi_event::DialogFrame,
    player: &DialogPlayer,
    items: &ItemWording,
    concierge: &[ConciergeEntry],
    cancel_armed: bool,
) -> DialogState {
    let ffxi_event::DialogFrame {
        speaker_index,
        text,
        choices,
        params,
        prompt,
        segments,
        segment,
        appended_from,
        placement,
        default_choice,
        choice_ids: _,
        map_rows,
        item_rows,
        item_card,
        maze_view,
        query_serial,
        string_slots,
        name_slots,
        log_mode,
    } = frame;
    let substitute = |text: String| {
        let text = substitute_nums(
            substitute_names(text, player, active.npc_name.as_deref()),
            &params,
        );
        let text = substitute_entity_names(text, &params, items);
        let text = substitute_spell_names(text, &params, items);
        let text = substitute_member_names(text, &player.member_names);
        let text = substitute_numbered_names(text, player);
        let text = substitute_event_strings(text, &string_slots);
        let text = substitute_name_slots(text, &params, &name_slots);
        let text = substitute_concierge_names(text, &params, concierge);
        let text = substitute_title_names(text, &params, items);
        let text = substitute_roe_objective_names(text, &params, items);
        let text = substitute_naming_words(text, &params, items);
        let text = monster_names::substitute(text, &params, items);
        let text = substitute_event_names(text, &params, items);
        let text = substitute_mission_names(text, &params, items);
        substitute_weather_names(substitute_area_names(text, &params, items), &params, items)
    };
    let markers = [
        MARKER_ITEM,
        MARKER_KEY_ITEM,
        MARKER_KEY_ITEM_ARTICLED,
        MARKER_KEY_ITEM_PLURAL,
        MARKER_LITERAL_ITEM,
        MARKER_LITERAL_ITEM_PLURAL,
        MARKER_LITERAL_ITEM_ARTICLED,
        MARKER_LITERAL_ITEM_DEFINITE,
        MARKER_LITERAL_KEY_ITEM,
        MARKER_LITERAL_KEY_ITEM_PLURAL,
    ]
    .map(|m| format!("{{{m}:"));
    let names_item = |t: &String| markers.iter().any(|m| t.contains(m.as_str()));
    let contains_item = names_item(&text) || choices.iter().any(names_item);
    let choices_empty = choices.is_empty();
    // A segment that follows a clear opens its rows but continues its message.
    let continues_message = appended_from.is_some()
        || segment
            .checked_sub(1)
            .and_then(|previous| segments.get(previous))
            .is_some_and(|previous| previous.clear_after);
    let choice_item_tags = tagged_item_rows(&choices, &params);
    let prompt_item_tag = tagged_item(&text, &params);
    // The segment just added starts after the substituted rows before it.
    let appended_from = appended_from.map_or(0, |at| {
        let rows = ffxi_event::split_color_runs(&substitute(text[..at].to_string())).0;
        (rows.len() + 1) as u32
    });
    let prompt_key_items = key_item_names(&text, &params, items);
    let (prompt_text, prompt_runs) = ffxi_event::split_color_runs(&substitute(text));
    let mut prompt_colors: Vec<kuluu_snapshot::ChoiceColorRun> = prompt_runs
        .into_iter()
        .map(|run| kuluu_snapshot::ChoiceColorRun {
            start: run.start as u32,
            end: run.end as u32,
            code: run.code,
        })
        .collect();
    prompt_colors.extend(key_item_runs(&prompt_text, &prompt_key_items));
    let (choices, choice_colors): (Vec<String>, Vec<Vec<kuluu_snapshot::ChoiceColorRun>>) = choices
        .into_iter()
        .map(|choice| {
            let key_items = key_item_names(&choice, &params, items);
            let (text, runs) = ffxi_event::split_color_runs(&substitute(choice));
            let mut runs: Vec<kuluu_snapshot::ChoiceColorRun> = runs
                .into_iter()
                .map(|run| kuluu_snapshot::ChoiceColorRun {
                    start: run.start as u32,
                    end: run.end as u32,
                    code: run.code,
                })
                .collect();
            runs.extend(key_item_runs(&text, &key_items));
            (text, runs)
        })
        .unzip();
    let choice_colors = if choice_colors.iter().any(|runs| !runs.is_empty()) {
        choice_colors
    } else {
        Vec::new()
    };
    DialogState {
        event_id: active.agent_event_id,
        npc_id: active.unique_no,
        npc_name: active.npc_name.clone(),
        act_index: active.act_index,
        event_num: 0,
        event_para: active.event_id,
        mode: 0,
        event_num2: 0,
        event_para2: 0,
        strings: Vec::new(),
        nums: params.clone(),
        prompt: Some(prompt_text),
        choices,
        text_entry: false,
        text_max_len: None,
        concierge_list: false,
        area_picker: None,
        grid: None,
        cancel_armed,
        speaker_index,
        contains_item,
        auto_advance: prompt.auto_seconds(),
        appended_from,
        continues_message,
        placement: placement.map(|p| kuluu_snapshot::DialogPlacement { x: p.x, y: p.y }),
        default_choice: (!choices_empty).then_some(default_choice),
        query_serial,
        map_rows: map_rows
            .into_iter()
            .map(|row| {
                row.map(|marker| crate::state::EventMapMarker {
                    category: marker.category,
                    id: marker.id,
                })
            })
            .collect(),
        item_row_data: item_row_data(&item_rows),
        item_rows: item_rows
            .into_iter()
            .map(|row| row.map(|row| row.item))
            .collect(),
        item_card,
        maze_view: maze_view.map(|view| kuluu_snapshot::MazeTabulaView {
            item_no: view.item,
            exdata: view.exdata,
        }),
        choice_item_tags,
        prompt_item_tag,
        choice_colors,
        prompt_colors,
        log_mode: log_mode.and_then(std::num::NonZeroU8::new),
    }
}

/// The key-item names a prompt or a choice row substitutes, in order of appearance.
fn key_item_names(raw: &str, params: &[i32], items: &ItemWording) -> Vec<String> {
    spanned_entity_names(raw, params, items)
        .into_iter()
        .filter(|span| span.kind == ffxi_dat::sysmes::SpanKind::KeyItem)
        .map(|span| span.text)
        .collect()
}

/// Colour runs that cover each key-item name in the substituted row `text`.
/// The reference draws these names in the key-item colour inside choice rows and query titles.
fn key_item_runs(text: &str, names: &[String]) -> Vec<kuluu_snapshot::ChoiceColorRun> {
    let mut runs = Vec::new();
    let mut from = 0;
    for name in names {
        let Some(at) = text[from..].find(name.as_str()).map(|at| at + from) else {
            continue;
        };
        from = at + name.len();
        runs.push(kuluu_snapshot::ChoiceColorRun {
            start: at as u32,
            end: from as u32,
            code: kuluu_snapshot::CHOICE_RUN_KEY_ITEM,
        });
    }
    runs
}

/// The item data of each row, or empty when no row has any.
fn item_row_data(
    rows: &[Option<ffxi_event::ItemRow>],
) -> Vec<Option<kuluu_snapshot::EventItemData>> {
    let data: Vec<_> = rows
        .iter()
        .map(|row| {
            row.and_then(|row| row.data)
                .map(|data| kuluu_snapshot::EventItemData {
                    extdata: data.extdata,
                    opens_at_augments: data.opens_at_augments,
                })
        })
        .collect();
    if data.iter().any(Option::is_some) {
        data
    } else {
        Vec::new()
    }
}

/// The item each choice row names through an item tag. A row's first item tag
/// gives its item id, itself or through a frame parameter. The query window draws
/// that item's name in the item colour; the tag does not make the row an
/// item-aware query, so no item card opens for it.
fn tagged_item_rows(choices: &[String], params: &[i32]) -> Vec<Option<u16>> {
    choices
        .iter()
        .map(|choice| tagged_item(choice, params))
        .collect()
}

/// The item a string names through its first item tag. A literal tag holds the
/// item id; the other tags hold the index of the parameter that has it.
fn tagged_item(text: &str, params: &[i32]) -> Option<u16> {
    const TAGS: [(&str, bool); 6] = [
        (MARKER_ITEM, false),
        (MARKER_ITEM_LOG, false),
        (MARKER_LITERAL_ITEM, true),
        (MARKER_LITERAL_ITEM_PLURAL, true),
        (MARKER_LITERAL_ITEM_ARTICLED, true),
        (MARKER_LITERAL_ITEM_DEFINITE, true),
    ];
    TAGS.into_iter()
        .filter_map(|(marker, literal)| {
            let open = format!("{{{marker}:");
            let at = text.find(&open)?;
            let digits: String = text[at + open.len()..]
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            let operand = digits.parse::<usize>().ok()?;
            let id = if literal {
                u16::try_from(operand).ok()?
            } else {
                u16::try_from(*params.get(operand)?).ok()?
            };
            (id != 0).then_some((at, id))
        })
        .min_by_key(|&(at, _)| at)
        .map(|(_, id)| id)
}

/// The logged-in character that dialog text names and addresses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DialogPlayer {
    pub name: String,
    /// The race byte of the player's own appearance; `None` before s2c 0x051.
    pub race: Option<u8>,
    /// Group member names by alliance display slot; slot 0, the player, is empty.
    pub member_names: Vec<String>,
    /// Group member numbers and names, in display order.
    pub numbered_names: Vec<(u8, String)>,
}

impl DialogPlayer {
    /// A player with the given name and an unknown race.
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_string(),
            race: None,
            member_names: Vec::new(),
            numbered_names: Vec::new(),
        }
    }

    /// Whether the race is a female one, None while it is unknown. See [`race_is_female`].
    pub fn is_female(&self) -> Option<bool> {
        race_is_female(self.race?)
    }
}

/// Whether a race code is a female one. The race byte is the character creation code: Hume,
/// Elvaan and Tarutaru have a male (1, 3, 5) and a female (2, 4, 6) code, Mithra (7) is female
/// and Galka (8) is male.
pub(crate) fn race_is_female(race: u8) -> Option<bool> {
    match race {
        1 | 3 | 5 | 8 => Some(false),
        2 | 4 | 6 | 7 => Some(true),
        _ => None,
    }
}

/// Resolve the plain player markers the dmsg decoder leaves in dialog text:
/// `{PlayerName}` → the logged-in character, `{PlayerGender}[a/b]` → the
/// branch for the character's gender, and `{SpeakerName}` → the speaking NPC.
/// A `{SpeakerName}` with no known speaker name is left as-is, and so is a
/// gender bracket while the race is unknown.
pub fn substitute_names(text: String, player: &DialogPlayer, speaker_name: Option<&str>) -> String {
    let text = text.replace(&plain_marker(MARKER_PLAYER_NAME), &player.name);
    // A line string that no packet filled prints nothing, as in the reference.
    let text = substitute_line_string(text, None);
    let text = ffxi_event::resolve_gender_brackets(&text, player.is_female());
    match speaker_name {
        Some(name) => text.replace(&plain_marker(MARKER_SPEAKER_NAME), name),
        None => text,
    }
}

/// Resolve `{LineString}` (`7F 93`) with the string argument the zone-text
/// packet carried. `None` or an empty string prints nothing.
pub fn substitute_line_string(text: String, string: Option<&str>) -> String {
    text.replace(&plain_marker(MARKER_LINE_STRING), string.unwrap_or(""))
}

/// Resolve the parameterized text slots the dmsg decoder leaves as
/// `{ChocoboName:N}` (control code 0x1C — POLUtils' `ChocoboName`, really a
/// generic string slot) with the name the packet carried: the angler on LSB's
/// catch broadcasts. Every index resolves to the same name — zone messages
/// carry just one. `None` leaves the markers visible, like [`substitute_names`]
/// does for an unknown speaker.
pub fn substitute_text_params(text: String, name: Option<&str>) -> String {
    match name {
        Some(name) => {
            substitute_param_marker(text, MARKER_CHOCOBO_NAME, &|_| Some(name.to_string()))
        }
        None => text,
    }
}

/// Print the event string slots in the `{ChocoboName:N}` markers of event
/// text (text code `<1c><N>`); a marker past the four slots prints nothing.
/// The event writes the slots itself: the chocobo naming event stores "???"
/// and then each chosen word (docs/chocobo-raising-research-20261202.md,
/// section 8.2). For a character with no named chocobo, the reference
/// prints nothing for both slots of the Chocobo NPC debug header in Bastok
/// Mines ("Debug menu for :").
fn substitute_event_strings(text: String, slots: &[String; 4]) -> String {
    substitute_param_marker(text, MARKER_CHOCOBO_NAME, &|index| {
        Some(slots.get(index).cloned().unwrap_or_default())
    })
}

/// Print the event name slots in the `{SlotName:N}` and `{SlotChoice:N}[a/b]`
/// markers of dialog text. The value of parameter N is the slot number; a number
/// outside the slots prints nothing
/// (docs/event-text-name-slot-codes-implement-1462-w47-20261222.json).
pub fn substitute_name_slots(
    text: String,
    params: &[i32],
    slots: &[ffxi_event::NameSlot; ffxi_event::NAME_SLOTS],
) -> String {
    let text = substitute_param_marker(text, ffxi_dat::dmsg::MARKER_SLOT_NAME, &|index| {
        let slot = (index < ffxi_event::NAME_SLOT_PARAMS)
            .then(|| ffxi_event::name_slot(index, params, slots))
            .flatten();
        Some(slot.map(ffxi_event::NameSlot::text).unwrap_or_default())
    });
    ffxi_event::resolve_slot_choice_brackets(&text, params, slots)
}

/// Print the linkshell name of a concierge record in the `{ConciergeName:N}`
/// markers of dialog text. The value of parameter N is the record's list slot; a
/// slot with no record prints nothing.
///
/// The reference stops the event when the record's linkshell type byte is 0,
/// which no registration at the concierge writes. Kuluu prints the name of such
/// a record too
/// (docs/linkshell-concierge-pick-paired-observation-implement-084c-w294-20261225.json).
pub(crate) fn substitute_concierge_names(
    text: String,
    params: &[i32],
    listing: &[ConciergeEntry],
) -> String {
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_CONCIERGE_NAME, &|index| {
        let slot = params.get(index).copied().unwrap_or(0);
        let entry = listing.iter().find(|entry| i32::from(entry.slot) == slot);
        Some(entry.map(|entry| entry.name.clone()).unwrap_or_default())
    })
}

/// Resolve the parameterized number markers the dmsg decoder leaves in dialog
/// text: `{Num:N}` → `params[N]` (the event's numeric parameters). An index
/// the message does not carry reads 0, as the reference does (Archanne event
/// 10007). `{PaddedNum:N}` prints the value with at least two digits, and
/// prints `00` for an index the message does not carry.
pub fn substitute_nums(text: String, params: &[i32]) -> String {
    let text = substitute_dates(text, params, local_utc_offset_secs());
    let text = substitute_param_marker(text, MARKER_NUM, &|index| {
        Some(params.get(index).copied().unwrap_or(0).to_string())
    });
    let padded = [
        (ffxi_dat::dmsg::MARKER_PADDED_NUM, 2),
        (ffxi_dat::dmsg::MARKER_PADDED_NUM3, 3),
        (ffxi_dat::dmsg::MARKER_PADDED_NUM4, 4),
        (ffxi_dat::dmsg::MARKER_PADDED_NUM5, 5),
    ];
    let text = padded.into_iter().fold(text, |text, (marker, width)| {
        substitute_param_marker(text, marker, &|index| {
            let value = params.get(index).copied().unwrap_or(0);
            Some(format!("{value:0width$}"))
        })
    });
    let text = substitute_param_marker(text, ffxi_dat::dmsg::MARKER_GIL, &|index| {
        Some(ffxi_dat::sysmes::format_gil(i64::from(
            params.get(index).copied().unwrap_or(0),
        )))
    });
    let text = substitute_param_marker(text, ffxi_dat::dmsg::MARKER_HEX_E, &|index| {
        Some(ffxi_dat::dmsg::format_hex(i64::from(
            params.get(index).copied().unwrap_or(0),
        )))
    });
    let text = substitute_param_marker(text, ffxi_dat::dmsg::MARKER_BINARY_E, &|index| {
        Some(ffxi_dat::dmsg::format_binary(i64::from(
            params.get(index).copied().unwrap_or(0),
        )))
    });
    // Zone dialog carries only the event array E. The battle array B has no
    // source in this path, so `7F 97` reads zero here; no stock zone entry
    // uses the code (basic-message 740 is the one known use).
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_HEX_B, &|_| {
        Some(ffxi_dat::dmsg::format_hex(0))
    })
}

/// The player's current offset from UTC. The reference prints a date in the
/// offset in force now, with no daylight-saving change for the date itself
/// (a 2028-10-15 date printed at UTC-8 on a machine in Pacific time).
pub(crate) fn local_utc_offset_secs() -> i32 {
    use chrono::Offset;
    chrono::Local::now().offset().fix().local_minus_utc()
}

/// Resolve the calendar markers `{DateYear:N}` .. `{DateSecond:N}`, their
/// other widths and the whole date strings: `params[N]` is Vana'diel-epoch
/// seconds. Calendar fields print in the player's time. A calendar field
/// with no parameter is left as it is; a date string with no parameter
/// reads 0, as the reference printed for zone 80 entry 12964's parameter 8.
pub fn substitute_dates(text: String, params: &[i32], utc_offset_secs: i32) -> String {
    use chrono::{Datelike, Timelike};
    use ffxi_dat::dmsg as d;
    let local = |vana: u32| {
        let unix = i64::from(vana) + ffxi_vocab::vana_time::VANA_EPOCH_UNIX as i64;
        chrono::DateTime::from_timestamp(unix + i64::from(utc_offset_secs), 0)
            .map(|t| t.naive_utc())
    };
    let field = |index: usize, pick: &dyn Fn(&chrono::NaiveDateTime) -> String| {
        let vana = u32::try_from(*params.get(index)?).ok()?;
        Some(pick(&local(vana)?))
    };
    let mut text = text;
    let pickers: [(&str, &dyn Fn(&chrono::NaiveDateTime) -> String); 11] = [
        (d::MARKER_DATE_YEAR, &|t| format!("{:04}", t.year())),
        (d::MARKER_DATE_MONTH, &|t| t.month().to_string()),
        (d::MARKER_DATE_DAY, &|t| t.day().to_string()),
        (d::MARKER_DATE_HOUR, &|t| t.hour().to_string()),
        (d::MARKER_DATE_MINUTE, &|t| format!("{:02}", t.minute())),
        (d::MARKER_DATE_SECOND, &|t| format!("{:02}", t.second())),
        (d::MARKER_DATE_MONTH_PADDED, &|t| {
            format!("{:02}", t.month())
        }),
        (d::MARKER_DATE_DAY_PADDED, &|t| format!("{:02}", t.day())),
        (d::MARKER_DATE_HOUR_PADDED, &|t| format!("{:02}", t.hour())),
        (d::MARKER_DATE_MINUTE_UNPADDED, &|t| t.minute().to_string()),
        (d::MARKER_DATE_SECOND_UNPADDED, &|t| t.second().to_string()),
    ];
    for (marker, pick) in pickers {
        text = substitute_param_marker(text, marker, &|index| field(index, pick));
    }
    let stamp = |index: usize| params.get(index).map_or(0, |&v| v as u32);
    let text = substitute_param_marker(text, d::MARKER_EARTH_TIME, &|index| {
        local(stamp(index)).map(|t| earth_time_string(&t))
    });
    substitute_param_marker(text, d::MARKER_VANA_TIME, &|index| {
        Some(vana_time_string(stamp(index)))
    })
}

/// "2026, Dec. 2 12:42:31": year, abbreviated month, day, then the time with
/// an unpadded hour. A paired trial of the linkshell message date showed these
/// month abbreviations; "May" takes no period.
pub(crate) fn earth_time_string(t: &chrono::NaiveDateTime) -> String {
    use chrono::{Datelike, Timelike};
    const MONTHS: [&str; 12] = [
        "Jan.", "Feb.", "Mar.", "Apr.", "May", "Jun.", "Jul.", "Aug.", "Sep.", "Oct.", "Nov.",
        "Dec.",
    ];
    format!(
        "{}, {} {} {}:{:02}:{:02}",
        t.year(),
        MONTHS[t.month0() as usize],
        t.day(),
        t.hour(),
        t.minute(),
        t.second()
    )
}

/// "1518/2/6 22:42": the Vana'diel calendar date and time for Vana'diel-epoch
/// Earth seconds. Vana'diel time runs 25 times faster, from 886/1/1 0:00, in
/// 360-day years of twelve 30-day months.
fn vana_time_string(vana: u32) -> String {
    let minutes = u64::from(vana) * 25 / 60;
    let days = minutes / 1440;
    format!(
        "{}/{}/{} {}:{:02}",
        886 + days / 360,
        days % 360 / 30 + 1,
        days % 30 + 1,
        minutes / 60 % 24,
        minutes % 60
    )
}

/// The game's own item, area and weather wording for dialog text, read from
/// the install on first use. Without an install every lookup is `None`.
#[derive(Default)]
pub struct ItemWording {
    root: Option<Arc<DatRoot>>,
    table: std::sync::OnceLock<ffxi_dat::item_dat::ItemTable>,
    areas: std::sync::OnceLock<crate::area_line::AreaNames>,
    weather: std::sync::OnceLock<Option<ffxi_dat::weather_names::WeatherNames>>,
    key_items: std::sync::OnceLock<ffxi_dat::KeyItemTextTable>,
    titles: std::sync::OnceLock<ffxi_dat::MenuTextTable>,
    event_names: std::sync::OnceLock<ffxi_dat::MenuTextTable>,
    naming_words: std::sync::OnceLock<ffxi_dat::MenuTextTable>,
    monster_names: std::sync::OnceLock<monster_names::MonsterNames>,
    missions: std::sync::OnceLock<Vec<Option<MissionMetadataTable>>>,
    quests: std::sync::OnceLock<Vec<Option<MissionMetadataTable>>>,
    roe_objectives: std::sync::OnceLock<ffxi_dat::roe_objective::RoeObjectiveTable>,
    statuses: std::sync::OnceLock<Option<ffxi_dat::sysmes::StatusNameDat>>,
    spells: std::sync::OnceLock<Option<std::collections::HashMap<u16, String>>>,
    /// Items a message named since the last take.
    pub(crate) item_lookups: ffxi_dat::autotranslate_names::ItemLookups,
}

impl std::fmt::Debug for ItemWording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ItemWording")
            .field("root", &self.root.is_some())
            .finish_non_exhaustive()
    }
}

impl Clone for ItemWording {
    /// A clone re-reads the install tables on first use instead of copying
    /// the `OnceLock` caches, whose table types are not all `Clone`.
    fn clone(&self) -> Self {
        Self::new(self.root.clone())
    }
}

impl ItemWording {
    pub fn new(root: Option<Arc<DatRoot>>) -> Self {
        Self {
            root,
            table: std::sync::OnceLock::new(),
            areas: std::sync::OnceLock::new(),
            weather: std::sync::OnceLock::new(),
            key_items: std::sync::OnceLock::new(),
            titles: std::sync::OnceLock::new(),
            event_names: std::sync::OnceLock::new(),
            naming_words: std::sync::OnceLock::new(),
            monster_names: std::sync::OnceLock::new(),
            missions: std::sync::OnceLock::new(),
            quests: std::sync::OnceLock::new(),
            roe_objectives: std::sync::OnceLock::new(),
            statuses: std::sync::OnceLock::new(),
            spells: std::sync::OnceLock::new(),
            item_lookups: Default::default(),
        }
    }

    /// A wording with the Records of Eminence objectives given, for tests
    /// without an install.
    #[cfg(test)]
    fn with_roe_objectives(table: ffxi_dat::roe_objective::RoeObjectiveTable) -> Self {
        let wording = Self::default();
        let _ = wording.roe_objectives.set(table);
        wording
    }

    /// The install's name for a spell id, or the built-in name without an
    /// install.
    fn spell_name(&self, id: u16) -> Option<String> {
        let install = self
            .spells
            .get_or_init(|| crate::session::install_spell_names(self.root.as_deref()?));
        match install {
            Some(names) => names.get(&id).cloned(),
            None => ffxi_vocab::spell_names::lookup(id).map(str::to_string),
        }
    }

    /// The install's name for a Records of Eminence objective id.
    fn roe_objective_name(&self, id: u16) -> Option<String> {
        self.roe_objectives
            .get_or_init(|| match self.root.as_deref() {
                Some(root) => ffxi_dat::roe_objective::RoeObjectiveTable::open_from_root(root),
                None => Default::default(),
            })
            .get(id)
            .map(|objective| objective.name.clone())
            .filter(|name| !name.is_empty())
    }

    /// A wording with the title names given, for tests without an install.
    #[cfg(test)]
    fn with_titles(table: ffxi_dat::MenuTextTable) -> Self {
        let wording = Self::default();
        let _ = wording.titles.set(table);
        wording
    }

    /// A wording with the area names given, for tests without an install.
    #[cfg(test)]
    fn with_areas(names: Vec<String>) -> Self {
        let wording = Self::default();
        let _ = wording
            .areas
            .set(crate::area_line::AreaNames::from_names(names));
        wording
    }

    /// The install's name for a title id ("New Adventurer" for 206). An empty
    /// table entry counts as unresolved.
    fn title_name(&self, title_id: u16) -> Option<String> {
        self.titles
            .get_or_init(|| match self.root.as_deref() {
                Some(root) => ffxi_dat::MenuTextTable::open_from_root(
                    root,
                    ffxi_dat::menu_text::TITLE_NAME_FILE_ID,
                ),
                None => ffxi_dat::MenuTextTable::default(),
            })
            .get(title_id)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
    }

    /// A wording with the naming words given, for tests without an install.
    #[cfg(test)]
    fn with_naming_words(table: ffxi_dat::MenuTextTable) -> Self {
        let wording = Self::default();
        let _ = wording.naming_words.set(table);
        wording
    }

    /// The chocobo naming word at zero-based `index` of the install's word
    /// table. An index past the table, or an empty entry, is unresolved.
    fn naming_word(&self, index: u16) -> Option<String> {
        self.naming_words
            .get_or_init(|| match self.root.as_deref() {
                Some(root) => ffxi_dat::MenuTextTable::open_from_root(
                    root,
                    ffxi_dat::menu_text::NAMING_WORD_FILE_ID,
                ),
                None => ffxi_dat::MenuTextTable::default(),
            })
            .get(index)
            .filter(|word| !word.is_empty())
            .map(str::to_string)
    }

    /// A wording with the mission groups given, for tests without an install.
    #[cfg(test)]
    fn with_missions(groups: Vec<Option<MissionMetadataTable>>) -> Self {
        let wording = Self::default();
        let _ = wording.missions.set(groups);
        wording
    }

    /// A wording with the quest areas given, for tests without an install.
    #[cfg(test)]
    fn with_quests(areas: Vec<Option<MissionMetadataTable>>) -> Self {
        let wording = Self::default();
        let _ = wording.quests.set(areas);
        wording
    }

    /// The title tables of `file_ids` in order, read from the install on
    /// first use. A table whose resource fails to decode stays unresolved.
    fn title_tables<'a>(
        &self,
        cell: &'a std::sync::OnceLock<Vec<Option<MissionMetadataTable>>>,
        file_id: fn(u8) -> Option<u32>,
    ) -> &'a [Option<MissionMetadataTable>] {
        cell.get_or_init(|| {
            let Some(root) = self.root.as_deref() else {
                return Vec::new();
            };
            (0u8..)
                .map_while(file_id)
                .map(|file_id| {
                    MissionMetadataTable::open(root, file_id)
                        .map_err(|error| {
                            tracing::warn!(
                                file_id,
                                %error,
                                "journal title table unavailable; its names print empty"
                            );
                        })
                        .ok()
                })
                .collect()
        })
    }

    /// The title of mission `mission_id` in mission group `group`.
    fn mission_title(&self, group: u8, mission_id: u32) -> Option<&str> {
        self.title_tables(
            &self.missions,
            ffxi_dat::journal_metadata::mission_group_file_id,
        )
        .get(usize::from(group))?
        .as_ref()?
        .text_title(mission_id)
    }

    /// The title of quest `quest_id` in quest area `area`.
    fn quest_title(&self, area: u8, quest_id: u32) -> Option<&str> {
        self.title_tables(&self.quests, ffxi_dat::journal_metadata::quest_area_file_id)
            .get(usize::from(area))?
            .as_ref()?
            .quest_text_title(quest_id)
    }

    /// A wording with the key-item table given, for tests without an install.
    #[cfg(test)]
    pub(crate) fn with_key_items(table: ffxi_dat::KeyItemTextTable) -> Self {
        let wording = Self::default();
        let _ = wording.key_items.set(table);
        wording
    }

    /// The article and in-text name the install writes for a key item
    /// ("a", "chocobo license").
    fn articled_key_item(&self, key_item_id: u16) -> Option<(&'static str, String)> {
        let row = self
            .key_item_table()
            .get(key_item_id)
            .filter(|_| key_item_id != 0)?;
        Some((row.article()?, row.name.clone()))
    }

    fn key_item_table(&self) -> &ffxi_dat::KeyItemTextTable {
        self.key_items.get_or_init(|| match self.root.as_deref() {
            Some(root) => ffxi_dat::KeyItemTextTable::open_from_root(root),
            None => ffxi_dat::KeyItemTextTable::default(),
        })
    }

    /// A key item's plural name, or `None` when the install gives none. Unlike
    /// [`Self::key_item_plural_name`] it logs nothing for a missing plural.
    pub fn key_item_plural_text(&self, key_item_id: u16) -> Option<String> {
        self.key_item_table()
            .get(key_item_id)
            .map(|row| row.plural.clone())
            .filter(|name| !name.is_empty())
    }

    /// A key item's plural name as the install writes it ("moglophones II").
    /// A row without one is logged and left unresolved, never printed empty.
    pub fn key_item_plural_name(&self, key_item_id: u16) -> Option<String> {
        let plural = self.key_item_plural_text(key_item_id);
        if plural.is_none() {
            tracing::warn!(
                key_item_id,
                "key item has no plural name; tag left unresolved"
            );
        }
        plural
    }

    /// A key item's name as the install writes it in a line ("job breaker"),
    /// else the scraped display name. Id 0 names no key item.
    pub fn key_item_name(&self, key_item_id: u16) -> Option<String> {
        if key_item_id == 0 {
            return None;
        }
        self.key_item_table()
            .get(key_item_id)
            .map(|row| row.name.clone())
            .filter(|name| !name.is_empty())
            .or_else(|| ffxi_vocab::key_item_names::lookup(key_item_id).map(str::to_string))
    }

    /// A wording with the weather names given, for tests without an install.
    #[cfg(test)]
    fn with_weather(names: ffxi_dat::weather_names::WeatherNames) -> Self {
        let wording = Self::default();
        let _ = wording.weather.set(Some(names));
        wording
    }

    /// The weather name table, read from the install on first use.
    fn weather_names(&self) -> Option<&ffxi_dat::weather_names::WeatherNames> {
        self.weather
            .get_or_init(|| {
                let names = ffxi_dat::weather_names::WeatherNames::open(self.root.as_deref()?);
                if names.is_none() {
                    tracing::warn!("weather name table unavailable; weather names stay unresolved");
                }
                names
            })
            .as_ref()
    }

    fn table(&self) -> Option<&ffxi_dat::item_dat::ItemTable> {
        let root = self.root.as_ref()?;
        Some(
            self.table
                .get_or_init(|| ffxi_dat::item_dat::ItemTable::open(root.root())),
        )
    }

    fn log_name(&self, item_id: u16) -> Option<String> {
        // Id 0 names no item, though the DAT row carries a lone ".". Other
        // ids print that "." as the reference does (items 11 and 44,
        // docs/ballista-survey-131d-w118-20261205.json).
        self.item_lookups.note(item_id);
        let name = self
            .table()?
            .lookup(item_id)
            .filter(|_| item_id != 0)?
            .log_name;
        (!name.is_empty()).then_some(name)
    }

    /// The install's plural log name for an item ("pickaxes"), else its
    /// singular slot name. Id 0 names no item.
    fn plural_name(&self, item_id: u16) -> Option<String> {
        self.item_lookups.note(item_id);
        self.table()?
            .lookup(item_id)
            .filter(|_| item_id != 0)
            .map(|item| item.log_name_plural)
            .filter(|name| !name.is_empty())
            .or_else(|| self.slot_name(item_id))
    }

    /// The install's singular log name for an item ("Orcish armor plate").
    pub fn item_log_name(&self, item_id: u16) -> Option<String> {
        self.log_name(item_id)
    }

    /// The name a plain item slot prints: the install's log name, else the
    /// built-in display name.
    fn slot_name(&self, item_id: u16) -> Option<String> {
        if item_id == 0 {
            return None;
        }
        self.log_name(item_id)
            .or_else(|| ffxi_vocab::item_names::lookup(item_id).map(str::to_string))
    }

    /// The area name of a zone, read from the install on first use.
    fn area_name(&self, zone_id: u16) -> Option<String> {
        self.areas
            .get_or_init(|| crate::area_line::AreaNames::open(self.root.as_ref()))
            .name(zone_id)
    }

    /// The install's plural log name for an item ("fire crystals").
    pub fn item_log_plural_name(&self, item_id: u16) -> Option<String> {
        self.plural_name(item_id)
    }

    /// A status effect's noun form from the install table.
    pub fn status_noun(&self, status_id: u16) -> Option<String> {
        self.status_table()?.noun(status_id)
    }

    /// A status effect's adjective form from the install table.
    pub fn status_adjective(&self, status_id: u16) -> Option<String> {
        self.status_table()?.adjective(status_id)
    }

    fn status_table(&self) -> Option<&ffxi_dat::sysmes::StatusNameDat> {
        let root = self.root.as_deref()?;
        self.statuses
            .get_or_init(|| ffxi_dat::sysmes::StatusNameDat::open(root))
            .as_ref()
    }

    /// The install's indefinite article for an item's singular log name.
    pub fn item_log_article(&self, item_id: u16) -> Option<&'static str> {
        Some(self.table()?.log_article(item_id)?.word())
    }
}

/// An item marker that prints the singular log name. [`place_articles`] writes
/// it; the dialog decoder does not.
const MARKER_ITEM_LOG: &str = "ItemLog";

/// An item marker that prints the plural log name. [`resolve_item_number`]
/// writes it; the dialog decoder does not.
const MARKER_ITEM_PLURAL_LOG: &str = "ItemPluralLog";

/// Resolve the grammatical-number prefix the decoder writes before an item
/// marker. A plural kind, and a counted kind whose count is not one, become
/// [`MARKER_ITEM_PLURAL_LOG`]. A counted kind with a count of one keeps its
/// singular item marker.
fn resolve_item_number(text: String, params: &[i32]) -> String {
    use ffxi_dat::dmsg::{MARKER_ITEM_NUMBER, MARKER_ITEM_PLURAL};
    let plural_open = plain_marker(MARKER_ITEM_PLURAL);
    let number_open = format!("{{{MARKER_ITEM_NUMBER}:");
    if !text.contains(&plural_open) && !text.contains(&number_open) {
        return text;
    }
    let item_open = format!("{{{MARKER_ITEM}:");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    loop {
        let next = [&plural_open, &number_open]
            .into_iter()
            .filter_map(|open| rest.find(open.as_str()).map(|at| (at, open)))
            .min_by_key(|(at, _)| *at);
        let Some((at, open)) = next else { break };
        out.push_str(&rest[..at]);
        let after_open = &rest[at + open.len()..];
        let (plural, after) = if open == &plural_open {
            (true, after_open)
        } else {
            let Some(end) = after_open.find('}') else {
                rest = after_open;
                continue;
            };
            let count = after_open[..end]
                .parse::<usize>()
                .ok()
                .and_then(|i| params.get(i).copied());
            (count != Some(1), &after_open[end + 1..])
        };
        rest = match after.strip_prefix(item_open.as_str()) {
            Some(item) if plural => {
                out.push_str(&format!("{{{MARKER_ITEM_PLURAL_LOG}:"));
                item
            }
            _ => after,
        };
    }
    out.push_str(rest);
    out
}

/// True when `before` ends at a line start or after sentence punctuation. An
/// ellipsis that opens a line continues a sentence: the reference prints
/// "...a serving of icecap rolanberry".
fn at_sentence_start(before: &str) -> bool {
    let trimmed = before.trim_end_matches([' ', '\t']);
    let line = trimmed.rsplit('\n').next().unwrap_or_default();
    if line.starts_with("...") && line.chars().all(|c| c == '.') {
        return false;
    }
    trimmed.is_empty() || trimmed.ends_with('\n') || trimmed.ends_with(['.', '!', '?'])
}

/// Append `article`. A case flag at the end of `out` applies to it ("A drover's
/// belt", zone 100 entry 8329; kuluu-next-yxn4.62). An article at a line or
/// sentence start is capitalised too.
fn push_article(out: &mut String, article: &str) {
    let (before, mode) = ffxi_dat::dmsg::split_case_marker(out);
    let prefix_len = before.len();
    if mode != 0 {
        out.truncate(prefix_len);
        out.push_str(&ffxi_dat::dmsg::apply_case_mode(mode, article));
    } else if at_sentence_start(out) {
        out.push_str(&capitalize_first(article));
    } else {
        out.push_str(article);
    }
}

/// Resolve each `{ItemCount:N}`: the number in `params[N]`, or for a count of
/// one the article of the counted item behind it ("You obtain a pickaxe!"). An
/// item without a known article keeps the number.
fn place_counts(text: String, params: &[i32], items: &ItemWording) -> String {
    let open = format!("{{{}:", ffxi_dat::dmsg::MARKER_ITEM_COUNT);
    if !text.contains(&open) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find(&open) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + open.len()..];
        let Some((index, after)) = after_open.split_once('}') else {
            rest = after_open;
            continue;
        };
        let count = index
            .parse::<usize>()
            .ok()
            .and_then(|i| params.get(i).copied())
            .unwrap_or(0);
        let article = (count == 1)
            .then(|| counted_item(after, index))
            .flatten()
            .and_then(|item| items.item_log_article(name_id(params, item)?));
        match article {
            Some(article) => push_article(&mut out, article),
            None => out.push_str(&count.to_string()),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The parameter index of the item marker that `text` opens with, when parameter
/// `count` counts that item.
fn counted_item(text: &str, count: &str) -> Option<usize> {
    let number = format!(" {{{}:{count}}}", ffxi_dat::dmsg::MARKER_ITEM_NUMBER);
    let item = text.strip_prefix(&number)?;
    let index = item.strip_prefix(&format!("{{{MARKER_ITEM}:"))?;
    index.split_once('}')?.0.parse().ok()
}

/// Resolve each `{ItemArticle:N}`. Where the item's article and log name are
/// known, the slot prints the article and the item marker behind it becomes a
/// log-name marker ("an adventurer coupon"). Otherwise the slot prints nothing.
fn place_articles(text: String, params: &[i32], items: &ItemWording) -> String {
    let open = format!("{{{}:", ffxi_dat::dmsg::MARKER_ITEM_ARTICLE);
    if !text.contains(&open) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find(&open) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + open.len()..];
        let Some(end) = after_open.find('}') else {
            rest = after_open;
            continue;
        };
        let index = &after_open[..end];
        rest = &after_open[end + 1..];
        let worded = index
            .parse::<usize>()
            .ok()
            .and_then(|i| name_id(params, i))
            .and_then(|id| Some((items.item_log_article(id)?, items.log_name(id)?)));
        let item = format!(" {{{MARKER_ITEM}:{index}}}");
        if let (Some((article, _)), Some(tail)) = (worded, rest.strip_prefix(item.as_str())) {
            push_article(&mut out, article);
            out.push_str(&format!(" {{{MARKER_ITEM_LOG}:{index}}}"));
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// Resolve the counts, plural forms and articles around the item markers.
fn place_item_words(text: String, params: &[i32], items: &ItemWording) -> String {
    let text = place_counts(text, params, items);
    place_articles(resolve_item_number(text, params), params, items)
}

/// The item or key-item id in `params[index]`. A parameter the message does not
/// carry reads 0, as in [`substitute_nums`]: the reference leaves the key item
/// name of event 200 blank when the event starts without parameters.
/// `None` for a value that is no id.
fn name_id(params: &[i32], index: usize) -> Option<u16> {
    u16::try_from(params.get(index).copied().unwrap_or(0)).ok()
}

/// Resolve `{KeyItem:N}` / `{Item:N}` (dmsg control codes 0x1a / 0x19):
/// `params[N]` is a key-item / item id. An item prints the install's singular
/// log name, as the reference does ("a good Orcish armor plate"), else the
/// scraped LSB name; a key item uses the scraped table. `{KeyItemArticled:N}`
/// prints the install's article and in-text name ("a chocobo license").
/// A key-item or item id with no name (including id 0) prints nothing, as the
/// reference does (High Wind event 164). So does a parameter the message does
/// not carry ([`name_id`]).
/// Other unresolvable markers are left as-is, like [`substitute_nums`].
pub fn substitute_entity_names(text: String, params: &[i32], items: &ItemWording) -> String {
    let text = place_item_words(text, params, items);
    let text = substitute_status_names(text, params, items);
    let text = substitute_literal_names(text, items);
    let text = substitute_param_marker(text, MARKER_ITEM_LOG, &|i| {
        let id = name_id(params, i)?;
        Some(items.log_name(id).unwrap_or_default())
    });
    let text = substitute_param_marker(text, MARKER_ITEM_PLURAL_LOG, &|i| {
        let id = name_id(params, i)?;
        Some(items.plural_name(id).unwrap_or_default())
    });
    let text = substitute_param_marker(text, MARKER_KEY_ITEM_ARTICLED, &|index| {
        let id = name_id(params, index)?;
        Some(
            items
                .articled_key_item(id)
                .map(|(article, name)| format!("{article} {name}"))
                .unwrap_or_default(),
        )
    });
    let text = substitute_param_marker(text, MARKER_KEY_ITEM_PLURAL, &|index| {
        let id = name_id(params, index)?;
        Some(items.key_item_plural_name(id).unwrap_or_default())
    });
    let text = substitute_param_marker(text, MARKER_KEY_ITEM, &|index| {
        let id = name_id(params, index)?;
        Some(items.key_item_name(id).unwrap_or_default())
    });
    let text = substitute_param_marker(text, MARKER_ITEM, &|index| {
        let id = name_id(params, index)?;
        Some(items.slot_name(id).unwrap_or_default())
    });
    ffxi_dat::dmsg::strip_case_markers(&text)
}

/// Resolve `{StatusNoun:N}` and `{StatusAdjective:N}`. A parameter the message
/// does not carry reads 0.
fn substitute_status_names(text: String, params: &[i32], items: &ItemWording) -> String {
    let status = |index: usize| u16::try_from(params.get(index).copied().unwrap_or(0)).ok();
    let text = substitute_param_marker(text, MARKER_STATUS_NOUN, &|index| {
        items.status_noun(status(index)?)
    });
    substitute_param_marker(text, MARKER_STATUS_ADJECTIVE, &|index| {
        items.status_adjective(status(index)?)
    })
}

/// The kind of name a literal marker prints, its article and the name itself.
/// `None` when the install has no name or article for the id.
fn literal_name(
    marker: &str,
    id: u16,
    items: &ItemWording,
) -> Option<(Option<&'static str>, String)> {
    match marker {
        MARKER_LITERAL_ITEM => items.slot_name(id).map(|name| (None, name)),
        MARKER_LITERAL_ITEM_PLURAL => items.plural_name(id).map(|name| (None, name)),
        MARKER_LITERAL_ITEM_ARTICLED => Some((items.item_log_article(id), items.log_name(id)?)),
        MARKER_LITERAL_ITEM_DEFINITE => Some((Some("the"), items.log_name(id)?)),
        MARKER_LITERAL_KEY_ITEM => items.key_item_name(id).map(|name| (None, name)),
        MARKER_LITERAL_KEY_ITEM_PLURAL => items.key_item_plural_name(id).map(|name| (None, name)),
        _ => None,
    }
}

const LITERAL_MARKERS: [&str; 6] = [
    MARKER_LITERAL_ITEM,
    MARKER_LITERAL_ITEM_PLURAL,
    MARKER_LITERAL_ITEM_ARTICLED,
    MARKER_LITERAL_ITEM_DEFINITE,
    MARKER_LITERAL_KEY_ITEM,
    MARKER_LITERAL_KEY_ITEM_PLURAL,
];

/// Resolve the markers that carry an item or key-item id of their own.
fn substitute_literal_names(text: String, items: &ItemWording) -> String {
    LITERAL_MARKERS.iter().fold(text, |text, marker| {
        substitute_param_marker(text, marker, &|id| {
            let (article, name) = literal_name(marker, u16::try_from(id).ok()?, items)?;
            Some(match article {
                Some(article) => format!("{article} {name}"),
                None => name,
            })
        })
    })
}

/// Resolve `{SpellName:N}`: the low 16 bits of `params[N]` are the spell id. An
/// id with no name prints nothing.
pub fn substitute_spell_names(text: String, params: &[i32], wording: &ItemWording) -> String {
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_SPELL_NAME, &|index| {
        let id = params.get(index).copied().unwrap_or(0) as u16;
        Some(wording.spell_name(id).unwrap_or_default())
    })
}

/// Resolve `{MemberName:N}`: the name of the group member in display slot N. A slot with no
/// member prints nothing; the script hides that row.
fn substitute_member_names(text: String, names: &[String]) -> String {
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_MEMBER_NAME, &|slot| {
        Some(names.get(slot).cloned().unwrap_or_default())
    })
}

/// Resolve `{NumberedMemberName:N}`: the player for 0, else the first member with
/// member number N. A number with no member prints nothing.
pub fn substitute_numbered_names(text: String, player: &DialogPlayer) -> String {
    let marker = ffxi_dat::dmsg::MARKER_NUMBERED_MEMBER_NAME;
    substitute_param_marker(text, marker, &|number| {
        if number == 0 {
            return Some(player.name.clone());
        }
        let member = player
            .numbered_names
            .iter()
            .find(|(member, _)| usize::from(*member) == number);
        Some(member.map(|(_, name)| name.clone()).unwrap_or_default())
    })
}

/// Resolve `{AreaName:N}`, where `params[N]` is a zone id, and `{ZoneName:Z}`,
/// where `Z` is the zone id. The text is the zone's name in the install's
/// area-name table. An unresolved marker is left as it is.
pub fn substitute_area_names(text: String, params: &[i32], wording: &ItemWording) -> String {
    let text = substitute_param_marker(text, ffxi_dat::dmsg::MARKER_ZONE_NAME, &|zone| {
        wording.area_name(u16::try_from(zone).ok()?)
    });
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_AREA_NAME, &|index| {
        wording.area_name(u16::try_from(*params.get(index)?).ok()?)
    })
}

/// Resolve `{Title:N}`: `params[N]` is a title id and the text is its name in
/// the install's title table. The title changer in zone 230 lists earned
/// titles this way. The event VM sets bit 31 of a random-row parameter
/// (Moozo-Koozo event 674 step 3, `0x80000000`), and the reference reads only
/// the low 16 bits: id 0 prints the table's "N/A". An unresolved marker is
/// left as it is.
pub fn substitute_title_names(text: String, params: &[i32], wording: &ItemWording) -> String {
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_TITLE, &|index| {
        let id = (*params.get(index)? as u32 & 0xffff) as u16;
        wording.title_name(id)
    })
}

/// Resolve `{RoeObjective:N}`: `params[N]` is a Records of Eminence objective
/// id and the text is its name, wrapped in the objective colour mark so the
/// dialogue draws it orange-red (zone 230 entry 16179, event 3526). An
/// unresolved marker is left as it is.
pub fn substitute_roe_objective_names(
    text: String,
    params: &[i32],
    wording: &ItemWording,
) -> String {
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_ROE_OBJECTIVE, &|index| {
        let id = u16::try_from(*params.get(index)?).ok()?;
        let name = wording.roe_objective_name(id)?;
        Some(format!(
            "{}{name}{}",
            ffxi_event::color_mark(kuluu_snapshot::CHOICE_RUN_OBJECTIVE),
            ffxi_event::color_mark(1),
        ))
    })
}

fn substitute_event_names(text: String, params: &[i32], wording: &ItemWording) -> String {
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_EVENT_NAME, &|index| {
        let id = params.get(index).and_then(|&n| u16::try_from(n).ok());
        let name = id.and_then(|id| {
            let root = wording.root.as_deref()?;
            wording
                .event_names
                .get_or_init(|| ffxi_dat::MenuTextTable::open_from_root(root, 55688))
                .get(id)
        });
        Some(name.unwrap_or_default().to_owned())
    })
}

/// Resolve `{NamingWord:N}`: `params[N]` is a zero-based index into the
/// install's chocobo naming word table. The naming word lists of the
/// chocobo raising events (zone 230 entry 10699) use it. The reference's
/// output for an index outside the table is not observed, so it prints
/// nothing here.
pub fn substitute_naming_words(text: String, params: &[i32], wording: &ItemWording) -> String {
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_NAMING_WORD, &|index| {
        let word = u16::try_from(*params.get(index)?)
            .ok()
            .and_then(|word| wording.naming_word(word));
        Some(word.unwrap_or_default())
    })
}

/// Resolve `{MissionName:N:G}`: `params[N]` is a mission id in mission group
/// `G`, and the text is its title ("Commencing Leujaoam Cleansing!"). The
/// reference prints empty item names for item id 0 (synthetic Temenos furnace
/// event 1033), so a missing parameter, group or title prints nothing here.
/// The reference output for an unknown mission id is not observed.
/// `{QuestName:N:A}` resolves the same way through the quest area tables.
pub fn substitute_mission_names(text: String, params: &[i32], wording: &ItemWording) -> String {
    let text = substitute_journal_titles(
        text,
        params,
        ffxi_dat::dmsg::MARKER_MISSION_NAME,
        &|group, id| wording.mission_title(group, id),
    );
    substitute_journal_titles(
        text,
        params,
        ffxi_dat::dmsg::MARKER_QUEST_NAME,
        &|area, id| wording.quest_title(area, id),
    )
}

fn substitute_journal_titles<'w>(
    text: String,
    params: &[i32],
    marker: &str,
    title: &dyn Fn(u8, u32) -> Option<&'w str>,
) -> String {
    let open = format!("{{{marker}:");
    if !text.contains(&open) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find(&open) {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + open.len()..];
        let Some(end) = after_open.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let title = after_open[..end]
            .split_once(':')
            .and_then(|(index, group)| {
                let id = u32::try_from(*params.get(index.parse::<usize>().ok()?)?).ok()?;
                title(group.parse().ok()?, id)
            });
        out.push_str(title.unwrap_or_default());
        rest = &after_open[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Resolve `{Weather:N}` and `{WeatherAdjective:N}`: `params[N]` is a weather
/// id, and the text is the noun ("dust storms") or the adjective ("dusty")
/// for it in the install's weather name table. An unresolved marker is left
/// as it is.
pub fn substitute_weather_names(text: String, params: &[i32], wording: &ItemWording) -> String {
    let weather = |index: usize| usize::try_from(*params.get(index)?).ok();
    let text = substitute_param_marker(text, ffxi_dat::dmsg::MARKER_WEATHER, &|index| {
        Some(wording.weather_names()?.noun(weather(index)?)?.to_string())
    });
    substitute_param_marker(text, ffxi_dat::dmsg::MARKER_WEATHER_ADJECTIVE, &|index| {
        Some(
            wording
                .weather_names()?
                .adjective(weather(index)?)?
                .to_string(),
        )
    })
}

/// [`substitute_entity_names`] keeping the substitution boundary, so the item /
/// key-item name can be coloured apart from the text around it. Unverified
/// lead, untracked note treasure-pool-chat.md: does the reference render the
/// name as its own green run whose boundary is exactly the substitution slot,
/// excluding the article before it and the punctuation after?
pub fn spanned_entity_names(
    text: &str,
    params: &[i32],
    items: &ItemWording,
) -> Vec<ffxi_dat::sysmes::Span> {
    use ffxi_dat::sysmes::{Span, SpanKind};

    const MARKERS: [(&str, SpanKind); 12] = [
        (MARKER_LITERAL_ITEM, SpanKind::Item),
        (MARKER_LITERAL_ITEM_PLURAL, SpanKind::Item),
        (MARKER_LITERAL_ITEM_ARTICLED, SpanKind::Item),
        (MARKER_LITERAL_ITEM_DEFINITE, SpanKind::Item),
        (MARKER_LITERAL_KEY_ITEM, SpanKind::KeyItem),
        (MARKER_LITERAL_KEY_ITEM_PLURAL, SpanKind::KeyItem),
        (MARKER_KEY_ITEM, SpanKind::KeyItem),
        (MARKER_KEY_ITEM_PLURAL, SpanKind::KeyItem),
        (MARKER_KEY_ITEM_ARTICLED, SpanKind::KeyItem),
        (MARKER_ITEM, SpanKind::Item),
        (MARKER_ITEM_LOG, SpanKind::Item),
        (MARKER_ITEM_PLURAL_LOG, SpanKind::Item),
    ];
    let placed = place_item_words(text.to_string(), params, items);
    let placed = substitute_status_names(placed, params, items);
    let text = placed.as_str();
    let opens: Vec<(String, SpanKind)> = MARKERS
        .iter()
        .map(|(m, k)| (format!("{{{m}:"), *k))
        .collect();

    let mut spans: Vec<Span> = Vec::new();
    let push_text = |spans: &mut Vec<Span>, text: &str| {
        let text = ffxi_dat::dmsg::strip_case_markers(text);
        let text = text.as_str();
        if text.is_empty() {
            return;
        }
        match spans.last_mut() {
            Some(last) if last.kind == SpanKind::Text => last.text.push_str(text),
            _ => spans.push(Span {
                text: text.to_string(),
                kind: SpanKind::Text,
            }),
        }
    };

    let mut rest = text;
    loop {
        let next = opens
            .iter()
            .filter_map(|(open, kind)| rest.find(open.as_str()).map(|at| (at, open, *kind)))
            .min_by_key(|(at, _, _)| *at);
        let Some((at, open, kind)) = next else { break };

        let after_open = &rest[at + open.len()..];
        let resolved = after_open.find('}').and_then(|end| {
            let index: usize = after_open[..end].parse().ok()?;
            let literal = LITERAL_MARKERS
                .into_iter()
                .find(|marker| *open == format!("{{{marker}:"));
            let id = match literal {
                Some(_) => u16::try_from(index).ok()?,
                None => name_id(params, index)?,
            };
            // The reference colours only the name; the article stays text.
            let name = match kind {
                _ if literal.is_some() => literal_name(literal?, id, items),
                _ if open.contains(MARKER_KEY_ITEM_ARTICLED) => items
                    .articled_key_item(id)
                    .map(|(article, name)| (Some(article), name)),
                _ if open.contains(MARKER_KEY_ITEM_PLURAL) => {
                    items.key_item_plural_name(id).map(|name| (None, name))
                }
                SpanKind::KeyItem => items.key_item_name(id).map(|name| (None, name)),
                _ if open.contains(MARKER_ITEM_PLURAL_LOG) => {
                    Some((None, items.plural_name(id).unwrap_or_default()))
                }
                _ if open.contains(MARKER_ITEM_LOG) => {
                    Some((None, items.log_name(id).unwrap_or_default()))
                }
                _ => Some((None, items.slot_name(id).unwrap_or_default())),
            };
            Some((name, end + 1))
        });

        let before = &rest[..at];
        let (before, mode) = ffxi_dat::dmsg::split_case_marker(before);
        push_text(&mut spans, before);
        match resolved {
            Some((Some((article, name)), consumed)) => {
                let (article, name) = match article.filter(|article| !article.is_empty()) {
                    // The case mode applies to the substituted "article name" as one string,
                    // as the plain substitution does, so `{Capitalize}` raises only the article.
                    Some(article) if mode != 0 => {
                        let whole =
                            ffxi_dat::dmsg::apply_case_mode(mode, &format!("{article} {name}"));
                        let split = whole
                            .char_indices()
                            .nth(article.chars().count())
                            .map_or(whole.len(), |(at, _)| at);
                        let (article, name) = whole.split_at(split);
                        let name = name.strip_prefix(' ').unwrap_or(name);
                        (Some(article.to_string()), name.to_string())
                    }
                    Some(article) => (Some(article.to_string()), name),
                    None if mode != 0 => (None, ffxi_dat::dmsg::apply_case_mode(mode, &name)),
                    None => (None, name),
                };
                if let Some(article) = article {
                    push_text(&mut spans, &format!("{article} "));
                }
                if !name.is_empty() {
                    spans.push(Span { text: name, kind });
                }
                rest = &after_open[consumed..];
            }
            // A key-item id with no name prints nothing, like the plain
            // substitution (High Wind event 164).
            Some((None, consumed)) if kind == SpanKind::KeyItem => {
                rest = &after_open[consumed..];
            }
            // Unresolvable marker: left verbatim, exactly like the plain
            // substitution, so a missing name stays visible instead of
            // silently vanishing.
            _ => {
                push_text(&mut spans, open);
                rest = after_open;
            }
        }
    }
    push_text(&mut spans, rest);
    spans
}

fn capitalize_first(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn substitute_param_marker(
    text: String,
    marker: &str,
    resolve: &dyn Fn(usize) -> Option<String>,
) -> String {
    let open = format!("{{{marker}:");
    if !text.contains(&open) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(start) = rest.find(&open) {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let resolved = rest[open.len()..].find('}').and_then(|end| {
            let index: usize = rest[open.len()..open.len() + end].parse().ok()?;
            let value = resolve(index)?;
            Some((value, open.len() + end + 1))
        });
        match resolved {
            Some((value, consumed)) => {
                let (before, mode) = ffxi_dat::dmsg::split_case_marker(&out);
                if mode != 0 {
                    let len = before.len();
                    out.truncate(len);
                    out.push_str(&ffxi_dat::dmsg::apply_case_mode(mode, &value));
                } else {
                    out.push_str(&value);
                }
                rest = &rest[consumed..];
            }
            None => {
                out.push_str(&open);
                rest = &rest[open.len()..];
            }
        }
    }
    out.push_str(rest);
    out
}

// The load failures below are logged once per zone: `ensure_event_dat` /
// `ensure_strings` only call these when their loaded zone changes, and cache the
// (None) result (kuluu-zkuf).

#[cfg(test)]
fn load_event_dat(root: Option<&DatRoot>, zone: u16) -> Option<EventDat> {
    load_event_dat_for(root, zone, None)
}

fn load_event_dat_for(root: Option<&DatRoot>, zone: u16, overlay: Option<u16>) -> Option<EventDat> {
    let root = root?;
    let file_id = overlay
        .and_then(ffxi_dat::event_locate::overlay_event_dat_file_id)
        .unwrap_or_else(|| ffxi_dat::event_locate::event_dat_file_id(zone));
    let loc = match root.resolve(file_id) {
        Ok(loc) => loc,
        Err(e) => {
            tracing::warn!(
                zone,
                error = %e,
                "no event DAT for zone; NPC dialog disabled for this zone"
            );
            return None;
        }
    };
    let path = loc.path_under(root);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!(
                zone,
                path = %path.display(),
                error = %e,
                "failed to read event DAT; NPC dialog disabled for this zone"
            );
            return None;
        }
    };
    match EventDat::parse(&bytes) {
        Ok(dat) => Some(dat),
        Err(e) => {
            tracing::warn!(
                zone,
                path = %path.display(),
                error = %e,
                "failed to parse event DAT; NPC dialog disabled for this zone"
            );
            None
        }
    }
}

/// The VM's wait clock: one hold unit per 1/60 s (ffxi-event vm.rs
/// WAIT_UNITS_PER_SEC).
const WAIT_UNITS_PER_SEC: f32 = 60.0;

/// Deadline for a motion hold the renderer does not report (stopped routine,
/// despawned entity, renderer-less session) when the session cannot read the
/// routine's authored length: well above any model-DAT routine length, so a
/// live finish report releases the hold ahead of the sweep.
const PENDING_MOTION_HOLD_MAX: std::time::Duration = std::time::Duration::from_secs(15);

/// Motion holds awaiting the renderer's finish report, keyed by the wire actor
/// and key of that report. The value is the VM's own hold (its unresolved
/// lookup and key, for the release), the count of outstanding issues for the
/// pair (a repeat issue re-arms before the first finishes), the arm time the
/// deadline sweep measures from, and the deadline itself: the DAT-authored
/// routine length the event system reads from the motion DAT when it can, so a
/// renderer-less session times out on the authored length itself, else
/// [`PENDING_MOTION_HOLD_MAX`].
type PendingMotionHolds = std::collections::HashMap<
    (CutsceneActor, FourCc),
    (
        (ActorLookup, FourCc),
        u32,
        std::time::Instant,
        std::time::Duration,
    ),
>;

/// The length that times a turn hold's deadline, in WAIT* units: a half circle eases to within
/// 16/4096 of its target in under 40 of them.
const TURN_HOLD_UNITS: f32 = 60.0;

/// Kuluu guard: the deadline of a map close hold, for a host that shows no window or sends no
/// report. The reference waits for the window with no time limit.
const MAP_CLOSE_HOLD_UNITS: f32 = 60.0;

/// Kuluu guard: the deadline of a mount model hold, for a host that draws no mount or a model
/// that fails to load. The reference waits for the model with no time limit.
const MOUNT_HOLD_UNITS: f32 = 180.0;

/// Slack added to a routine's authored length before the sweep may release its hold.
/// The renderer starts the routine on a later frame than the cue and advances it by
/// clamped frame deltas, so a healthy finish report lands after the authored length
/// on wall time. The Home Point trial saw reports 0.1 to 0.5 s late.
const MOTION_HOLD_RENDER_GRACE: std::time::Duration = std::time::Duration::from_secs(2);
/// A Park::Dead VM has no clock that can move it: the stall is near-immediate.
const STALL_GRACE_DEAD: std::time::Duration = std::time::Duration::from_secs(2);
/// A Park::Hold held past the longest pending-hold deadline plus this grace:
/// the release did not move the script.
const HOLD_FINISH_GRACE: std::time::Duration = std::time::Duration::from_secs(5);
/// The longest wait for the answer to a request tag other than 0x43 and 0x47. The
/// reference waits without a limit
/// (docs/event-server-wait-limit-static-read-implement-084c-w825-20261227.json). LSB leaves
/// some requests unanswered, such as 0x0EB REQSUBMAPNUM from a character that is not
/// npc-locked, so Kuluu frees the player once a silent server would have ended the session.
const REQUEST_ANSWER_LIMIT: std::time::Duration = crate::net_health::MAP_SILENCE_TIMEOUT;
/// A Park::TimedWait whose units did not move across this grace: the session
/// stopped ticking it, a session bug made visible as a stall.
const WAIT_TICK_GRACE: std::time::Duration = std::time::Duration::from_secs(5);

/// Record each actor transform in `raw_cues` as that entity's current event
/// position. A place or a walk step is a position the actor has actually
/// reached. A move request carries only the task's goal, so it records nothing:
/// the scene VM measures and holds the walk, and reports each step.
fn track_actor_positions(
    raw_cues: &[EventCue],
    positions: &mut std::collections::HashMap<u32, ffxi_event::vm::scene::EventPosition>,
    event_entity: u32,
) {
    for cue in raw_cues {
        let (EventCue::ActorPlace { actor, position }
        | EventCue::ActorTransform { actor, position }) = *cue
        else {
            continue;
        };
        let server_id = if actor.is_event_entity() {
            Some(event_entity)
        } else {
            actor.server_id()
        };
        if let Some(server_id) = server_id {
            positions.insert(server_id, position);
        }
    }
}

/// Arm WAIT* holds for motion cues, before their actors are resolved: the hold
/// keys on the VM's own unresolved ActorLookup. Every routine the renderer
/// plays and reports (0x2C, 0x45 non-fade, 0x5B/0x66, 0x2D) arms a pending
/// hold the renderer's finish report releases; the DAT-authored routine length
/// is its deadline, so a renderer-less session times out on the authored
/// length itself (the deadline sweep in [`DialogSession::tick`] is the last
/// resort). Only the 0x45 fades, which cutscene.rs plays without reporting,
/// keep a timed hold. The lengths come from the event system's own DAT read
/// ([`DialogRunner::routine_length`]); `root` is passed only for the 0x2D
/// file-id lookup, which the cue's zone id (not a DAT id) names.
///
/// A 0x51 zone-routine stop releases the hold its 0x2D armed and becomes a
/// stop of that routine on the actor the 0x2D cue played it on, in the same
/// place in the cue order. A stop with no armed routine plays nothing.
///
/// An actor stop releases the holds of the routines it kills
/// ([`release_stopped_holds`]).
fn arm_motion_holds(
    runner: &mut DialogRunner,
    raw_cues: Vec<EventCue>,
    root: Option<&DatRoot>,
    event_entity: u32,
    zone: u16,
    pending: &mut PendingMotionHolds,
) -> Vec<EventCue> {
    let mut routed = Vec::with_capacity(raw_cues.len());
    for cue in raw_cues {
        if let EventCue::ZoneSchedulerStop { key } = cue {
            routed.extend(stop_zone_routine(runner, pending, key));
            continue;
        }
        if let EventCue::ActorStopAction { actor, key } = cue {
            release_stopped_holds(runner, pending, resolve_actor(actor, event_entity), key);
        }
        arm_motion_hold(runner, &cue, root, event_entity, zone, pending);
        arm_text_roll_hold(runner, &cue, pending);
        routed.push(cue);
    }
    routed
}

/// Release the zone-routine hold for `key` and return the stops of that
/// routine on each actor its 0x2D cue played it on.
fn stop_zone_routine(
    runner: &mut DialogRunner,
    pending: &mut PendingMotionHolds,
    key: FourCc,
) -> Vec<EventCue> {
    let mut wires: Vec<CutsceneActor> = pending
        .iter()
        .filter(|((_, k), ((lookup, _), ..))| *k == key && *lookup == ActorLookup::ZONE)
        .map(|((wire, _), _)| *wire)
        .collect();
    wires.sort_by_key(|wire| match wire {
        CutsceneActor::LocalPlayer => 0,
        CutsceneActor::Entity { server_id } => u64::from(*server_id) + 1,
    });
    runner.release_action_hold(ActorLookup::ZONE, key);
    wires
        .into_iter()
        .map(|wire| {
            pending.remove(&(wire, key));
            let actor = match wire {
                CutsceneActor::LocalPlayer => ActorLookup::LOCAL_PLAYER,
                CutsceneActor::Entity { server_id } => ActorLookup::member(server_id),
            };
            EventCue::ActorStopAction {
                actor,
                key: Some(key),
            }
        })
        .collect()
}

/// Release the holds of the routines a stop cue kills on `wire`: the ones named
/// `key`, or every one. The renderer removes a stopped routine without a finish
/// report. The reference stop kills the routine
/// (docs/reference-citation-events-vm2-contracts.json), and a routine wait only
/// asks whether it still exists
/// (docs/event-0x55-wait-count-static-trace-implement-0e8f-w23-20261224.json).
/// A turn is not a routine, and a zone routine stops through 0x51.
fn release_stopped_holds(
    runner: &mut DialogRunner,
    pending: &mut PendingMotionHolds,
    wire: CutsceneActor,
    key: Option<FourCc>,
) {
    pending.retain(|&(actor, routine), &mut ((lookup, vm_key), ..)| {
        let stopped = actor == wire
            && key.is_none_or(|key| key == routine)
            && ffxi_event::is_routine_hold_key(vm_key)
            && lookup != ActorLookup::ZONE;
        if stopped {
            runner.release_action_hold(lookup, vm_key);
        }
        !stopped
    });
}

/// 0x71 case 0x52 gives the roll its seconds, and case 0x53 waits for the host's report. The
/// deadline is for a host that draws no roll.
fn arm_text_roll_hold(runner: &mut DialogRunner, cue: &EventCue, pending: &mut PendingMotionHolds) {
    let report = (CutsceneActor::LocalPlayer, ffxi_event::TEXT_ROLL_HOLD_KEY);
    match *cue {
        EventCue::TextRoll {
            roll:
                Some(ffxi_event::TextRoll {
                    seconds: Some(seconds),
                    ..
                }),
            started: true,
        } => {
            pending.remove(&report);
            arm_pending_hold_as(
                runner,
                pending,
                (ActorLookup::ZONE, ffxi_event::TEXT_ROLL_HOLD_KEY),
                report,
                Some(seconds as f32 * WAIT_UNITS_PER_SEC),
            );
        }
        // A closed roll has no report to wait for.
        EventCue::TextRoll { roll: None, .. } => {
            pending.remove(&report);
        }
        _ => {}
    }
}

/// Arm the hold for one motion cue; see [`arm_motion_holds`].
fn arm_motion_hold(
    runner: &mut DialogRunner,
    cue: &EventCue,
    root: Option<&DatRoot>,
    event_entity: u32,
    zone: u16,
    pending: &mut PendingMotionHolds,
) {
    match *cue {
        // 0x2C: the routine is in the actor's own model DAT, which this
        // session does not open: no DAT length, so [`PENDING_MOTION_HOLD_MAX`] stands.
        // research/XiEvents/OpCodes/0x002C.md
        EventCue::ActorMotion { actor1, key, .. } => {
            arm_pending_motion_hold(
                runner,
                pending,
                actor1,
                resolve_actor(actor1, event_entity),
                key,
                None,
            );
        }
        // A body turn: the renderer reports when the drawn heading reaches the
        // event heading, and 0x70 and 0x76 wait for that report.
        EventCue::ActorTurn { actor, .. }
        | EventCue::ActorLookAt {
            actor,
            heading: Some(_),
            ..
        } => arm_pending_motion_hold(
            runner,
            pending,
            actor,
            resolve_actor(actor, event_entity),
            ffxi_event::TURN_HOLD_KEY,
            Some(TURN_HOLD_UNITS),
        ),
        // 0x8A: the host reports when the event map window has finished its close, and 0xB4 case
        // 0x15 waits for that report.
        EventCue::MapClose => arm_pending_hold_as(
            runner,
            pending,
            (ActorLookup::ZONE, ffxi_event::MAP_CLOSE_HOLD_KEY),
            (CutsceneActor::LocalPlayer, ffxi_event::MAP_CLOSE_HOLD_KEY),
            Some(MAP_CLOSE_HOLD_UNITS),
        ),
        // A mounting 0x7E: the renderer reports when the mount model is resident, and 0x7E
        // case 2 waits for that report.
        EventCue::Mount {
            target,
            status_event,
            ..
        } if status_event != ffxi_event::STATUS_EVENT_IDLE => arm_pending_motion_hold(
            runner,
            pending,
            target,
            resolve_actor(target, event_entity),
            ffxi_event::MOUNT_HOLD_KEY,
            Some(MOUNT_HOLD_UNITS),
        ),
        // 0x6E: the renderer plays the emote's routine out of the actor's
        // race emote file and reports under the routine name when the emote
        // stops holding its actor. The VM's hold names the emote alone, as
        // 0x99 does. An emote with no body routine plays nothing, so it arms
        // no hold and the 0x99 after it passes.
        EventCue::Emote {
            actor,
            emote_id,
            param,
        } => {
            if let Some((_, routine)) = ffxi_vocab::emote_anim::emote_routine(emote_id, param) {
                arm_pending_hold_as(
                    runner,
                    pending,
                    (actor, ffxi_event::EMOTE_ANIMATION_KEY),
                    (resolve_actor(actor, event_entity), routine),
                    None,
                );
            }
        }
        EventCue::Scheduler {
            dat_id,
            actor1,
            tag,
            duration,
            ..
        } => {
            let units = runner
                .routine_length(dat_id, tag, duration)
                .map(|units| units as f32);
            if dat_id == ffxi_event::SCHEDULER_FADE_DAT_ID {
                // The fade plays in cutscene.rs, which reports no finish:
                // its hold stays timed from the DAT length.
                if let Some(units) = units {
                    runner.hold_action(actor1, tag, units);
                }
            } else {
                arm_pending_motion_hold(
                    runner,
                    pending,
                    actor1,
                    resolve_actor(actor1, event_entity),
                    tag,
                    units,
                );
            }
        }
        EventCue::ExtScheduler {
            motion,
            actor1,
            key,
            ..
        } => {
            // The routine's schedulers live in container A (tag 1), which
            // both the 0x5B single file and the 0x66 package name. An
            // out-of-range 0x66 package names no container: the renderer
            // plays nothing and reports nothing, so arm nothing.
            // research/XiEvents/OpCodes/0x005B.md
            let file_id = match motion {
                Some(ffxi_event::ExtSchedulerMotion::Event(id)) => Some(id),
                Some(ffxi_event::ExtSchedulerMotion::Tpc(pkgs)) => Some(pkgs.a),
                None => None,
            };
            let Some(file_id) = file_id else {
                return;
            };
            let units = runner
                .routine_length(file_id, key, ffxi_event::SCHEDULER_DURATION_FROM_DAT)
                .map(|units| units as f32);
            arm_pending_motion_hold(
                runner,
                pending,
                actor1,
                resolve_actor(actor1, event_entity),
                key,
                units,
            );
        }
        // 0x2D: retail runs the routine out of the CURRENT zone's own model DAT
        // (the cue carries the zone id); on a miss, the entrance/instance partner
        // zone's model DAT, then the non-model scene carriers. The hold arms from
        // the file the key resolved in; retail waits on it via the zone object, so
        // the VM's hold keys on the zone sentinel while the renderer's report keys
        // on the cue's actor1.
        // research/XiEvents/OpCodes/0x002D.md
        // The retail behaviour here is unverified (research/XiEvents).
        EventCue::ZoneScheduler { key, actor1, .. } => {
            let units = root
                .and_then(|root| ffxi_dat::scheduler::zone_scene_file_id(root, zone, key))
                .and_then(|file_id| {
                    runner.routine_length(file_id, key, ffxi_event::SCHEDULER_DURATION_FROM_DAT)
                })
                .map(|units| units as f32);
            arm_pending_motion_hold(
                runner,
                pending,
                ffxi_event::ActorLookup::ZONE,
                resolve_actor(actor1, event_entity),
                key,
                units,
            );
        }

        _ => {}
    }
}

/// Arm the pending hold for a motion cue the renderer plays and reports: the
/// renderer's finish report releases it, and the DAT-authored routine length
/// (in WAIT* units) is its deadline, so a renderer-less session times out on
/// the authored length itself. An unreadable DAT falls back to
/// [`PENDING_MOTION_HOLD_MAX`]. `wire` is the cue's own resolved actor - the
/// value the renderer's report carries back - which for the 0x2D zone
/// sentinel is not the VM's hold key.
/// research/XiEvents/OpCodes/0x002D.md
fn arm_pending_motion_hold(
    runner: &mut DialogRunner,
    pending: &mut PendingMotionHolds,
    lookup: ActorLookup,
    wire: CutsceneActor,
    key: FourCc,
    units: Option<f32>,
) {
    arm_pending_hold_as(runner, pending, (lookup, key), (wire, key), units);
}

/// [`arm_pending_motion_hold`] for a routine that the VM and the renderer's
/// report name by different keys.
fn arm_pending_hold_as(
    runner: &mut DialogRunner,
    pending: &mut PendingMotionHolds,
    vm_hold: (ActorLookup, FourCc),
    report: (CutsceneActor, FourCc),
    units: Option<f32>,
) {
    runner.hold_action_pending(vm_hold.0, vm_hold.1);
    let deadline = units
        .map(|units| {
            std::time::Duration::from_secs_f32(units / WAIT_UNITS_PER_SEC)
                + MOTION_HOLD_RENDER_GRACE
        })
        .unwrap_or(PENDING_MOTION_HOLD_MAX);
    let entry = pending
        .entry(report)
        .or_insert((vm_hold, 0, std::time::Instant::now(), deadline));
    entry.1 += 1;
    entry.2 = std::time::Instant::now();
}

#[cfg(test)]
fn load_strings(root: Option<&DatRoot>, zone: u16) -> Option<StringDat> {
    load_strings_for(root, zone, None)
}

fn load_strings_for(root: Option<&DatRoot>, zone: u16, overlay: Option<u16>) -> Option<StringDat> {
    let root = root?;
    let file_id = overlay
        .and_then(ffxi_dat::zone_dat::overlay_string_dat_file_id)
        .unwrap_or_else(|| ffxi_dat::zone_dat::string_dat_file_id(zone));
    let loc = match root.resolve(file_id) {
        Ok(loc) => loc,
        Err(e) => {
            tracing::warn!(
                zone,
                file_id,
                error = %e,
                "failed to resolve string DAT file id; NPC dialog disabled for this zone"
            );
            return None;
        }
    };
    let path = loc.path_under(root);
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            tracing::warn!(
                zone,
                path = %path.display(),
                error = %e,
                "failed to read string DAT; NPC dialog disabled for this zone"
            );
            return None;
        }
    };
    match StringDat::parse(&bytes) {
        Ok(dat) => Some(dat),
        Err(e) => {
            tracing::warn!(
                zone,
                path = %path.display(),
                error = %e,
                "failed to parse string DAT; NPC dialog disabled for this zone"
            );
            None
        }
    }
}

#[cfg(test)]
mod zone_text_skew_tests {
    use super::*;

    const NONE: u32 = 0;
    const ITEM: u32 = 1 << 0;
    const ITEM_AND_COUNT: u32 = (1 << 0) | (1 << 1);

    /// The shared system-message block as the two installs in hand lay it out,
    /// as `(first index, parameter shape per entry)`. Read off the dialog DATs
    /// with `cargo run -p ffxi-dat --example dat-zone-string-grep -- "" 245`;
    /// both hold the same lines in the same order, retail-2026-09 five entries
    /// further along than horizonxi-2023 because the newer client inserted
    /// "cannot obtain" lines ahead of them.
    const HORIZONXI_2023_BLOCK: (usize, &[u32]) = (
        6390,
        &[
            ITEM,           // Obtained: {Item:0}.
            ITEM,           // Obtained {Num:0} gil.{Auto:49}
            ITEM,           // Obtained {Num:0} gil.
            ITEM,           // Obtained key item: {KeyItem:0}.
            ITEM,           // Lost key item: {KeyItem:0}.
            NONE,           // You do not have enough gil.{Auto:49}
            ITEM_AND_COUNT, // You obtain {Num:1} {Item:0}!{Auto:49}
            NONE,           // You do not have enough gil.
            NONE,           // A party member has an NPC called up.
            ITEM_AND_COUNT, // You obtain {Num:1} {Item:0}!{Auto:49}
            NONE,           // You find the hoofprint of a gigantic warhorse...
            ITEM,           // You set the {KeyItem:0} in the warhorse hoofprint.
            ITEM,           // The {Item:0} is returned to you.
            ITEM_AND_COUNT, // The {Num:1} {Item:0} are returned to you.
                            // dat-zone-string-grep.rs readout of zone 245: each entry's line text.
        ],
    );
    const RETAIL_2026_09_BLOCK: (usize, &[u32]) = (6395, HORIZONXI_2023_BLOCK.1);

    /// HorizonXI's `ITEM_OBTAINED`, recovered from the wire: LSB's `giveItem`
    /// sends `ITEM_OBTAINED + 9` for a stack
    /// (vendor/server/scripts/globals/npc_util.lua), and using a hatchling
    /// shield for a stack of sairui-ran put 6400 on the wire.
    const HORIZONXI_STACKED_ITEM_MESNUM: u16 = 6400;

    fn shape_of(block: (usize, &'static [u32])) -> impl Fn(usize) -> Option<u32> {
        let (base, shapes) = block;
        move |index: usize| shapes.get(index.checked_sub(base)?).copied()
    }

    /// Both installs printed a neighbouring line for the same message because
    /// HorizonXI numbers the block from a third era; the parameters the server
    /// filled name the line either way.
    #[test]
    fn a_stacked_item_message_resolves_on_an_install_of_either_era() {
        for (era, block, want_index, want_delta) in [
            ("horizonxi-2023", HORIZONXI_2023_BLOCK, 6399, -1),
            ("retail-2026-09", RETAIL_2026_09_BLOCK, 6401, 1),
        ] {
            let got = resolve_shaped_index(
                &shape_of(block),
                &ZoneTextSkew::default(),
                HORIZONXI_STACKED_ITEM_MESNUM,
                ITEM_AND_COUNT,
            );
            assert_eq!(got, Some((want_index, want_delta)), "{era}");
        }
    }

    /// The same message on an install that numbers the block the way the
    /// server does: the entry under the wire index already fits.
    #[test]
    fn an_era_matched_install_keeps_the_wire_index() {
        let matched: (usize, &[u32]) = (6391, HORIZONXI_2023_BLOCK.1);
        assert_eq!(
            resolve_shaped_index(
                &shape_of(matched),
                &ZoneTextSkew::default(),
                HORIZONXI_STACKED_ITEM_MESNUM,
                ITEM_AND_COUNT,
            ),
            Some((HORIZONXI_STACKED_ITEM_MESNUM as usize, 0))
        );
    }

    /// ITEM_OBTAINED itself: 6391 on the wire fits both the install's
    /// "Obtained: {Item:0}." at 6390 and its "Obtained {Num:0} gil." at
    /// 6391, and the nearer one is the wrong line. The delta the zone has
    /// already proven breaks the tie.
    #[test]
    fn a_settled_delta_wins_over_a_nearer_same_shaped_entry() {
        let obtained: u16 = 6391;
        let mut skew = ZoneTextSkew::default();
        assert_eq!(
            resolve_shaped_index(&shape_of(HORIZONXI_2023_BLOCK), &skew, obtained, ITEM),
            Some((6391, 0)),
            "with no evidence the wire index stands"
        );

        skew.record(-1, HORIZONXI_STACKED_ITEM_MESNUM);
        skew.record(-1, 6402);
        assert_eq!(
            resolve_shaped_index(&shape_of(HORIZONXI_2023_BLOCK), &skew, obtained, ITEM),
            Some((6390, -1))
        );
    }

    /// The Zhayolm Remnants Salvage failure block on retail-2026-09, read off
    /// the 30261102_0 dialog DAT as `(first index, parameter shape per entry)`.
    /// fail() sends MISSION_FAILED 7428 with two spare parameters (10, 10);
    /// 7428 reads none and the Rune of Release line 7429 reads both.
    const SALVAGE_FAILURE_BLOCK: (usize, &[u32]) = (
        7427,
        &[
            ITEM,           // You have {Num:0} minute(s) remaining.
            NONE,           // The mission has failed. Leaving area.
            ITEM_AND_COUNT, // Mission objective completed. Unlocking Rune of Release ({Choice:0}...-{Num:1}).
            NONE,           // Mission objective completed. Unlocking Rune of Release.
        ],
    );

    /// A settled zone numbering names the entry even when the packet carries
    /// spare parameters the line does not read.
    #[test]
    fn a_settled_zone_keeps_the_entry_when_the_packet_carries_spare_parameters() {
        let mut skew = ZoneTextSkew::default();
        skew.record(0, 7427);
        skew.record(0, 7232);
        assert_eq!(
            resolve_shaped_index(
                &shape_of(SALVAGE_FAILURE_BLOCK),
                &skew,
                7428,
                supplied_param_slots(&[10, 10, 0, 0]),
            ),
            Some((7428, 0))
        );
    }

    #[test]
    fn a_delta_settles_only_once_distinct_messages_agree() {
        let mut skew = ZoneTextSkew::default();
        assert_eq!(skew.settled(), None);
        skew.record(-1, 6400);
        assert_eq!(skew.settled(), None, "one message is not evidence");
        skew.record(-1, 6400);
        assert_eq!(
            skew.settled(),
            None,
            "the same message repeated is not either"
        );
        skew.record(-1, 6402);
        assert_eq!(skew.settled(), Some(-1));
        skew.record(-5, 6410);
        skew.record(-5, 6411);
        assert_eq!(skew.settled(), None, "a split vote settles nothing");
    }

    /// Nothing in range reads three parameters, so there is no line to
    /// prefer and the caller falls back to the index the server sent.
    #[test]
    fn a_message_no_entry_fits_leaves_the_wire_index_standing() {
        assert_eq!(
            resolve_shaped_index(
                &shape_of(HORIZONXI_2023_BLOCK),
                &ZoneTextSkew::default(),
                HORIZONXI_STACKED_ITEM_MESNUM,
                ITEM_AND_COUNT | (1 << 2),
            ),
            None
        );
    }

    /// Port Jeuno's Synergy lines around "{Choice:0}[…] elemental power has
    /// begun leaking from the furnace." at 154, read off the 30261102_0 dialog DAT.
    const SYNERGY_BLOCK: (usize, &[u32]) = (
        152,
        &[
            NONE, // The effect of Heating Smarts wears off.
            ITEM, // {Choice:0}[…] fewell fed.
            ITEM, // {Choice:0}[…] elemental power has begun leaking from the furnace.
            ITEM, // {Choice:0}[…] elemental power is no longer leaking.
            0xFF, // Total fewell fed: {Num:0} … {Num:7}
            NONE, // You do not have enough fewell.
        ],
    );

    /// A fire leak sends element 0, so the packet fills no slot. The entry at
    /// the wire index reads slot 0 and must still stand.
    #[test]
    fn a_zero_valued_parameter_keeps_the_wire_index() {
        for leak in [154_u16, 155] {
            assert_eq!(
                resolve_shaped_index(
                    &shape_of(SYNERGY_BLOCK),
                    &ZoneTextSkew::default(),
                    leak,
                    supplied_param_slots(&[0, 0, 0, 0]),
                ),
                Some((usize::from(leak), 0))
            );
        }
    }

    /// Mog Garden 7592 is `GIL:` plus `7F B4`; it reads slot 0 like 7593. An
    /// entry with a code this client does not decode keeps the wire index.
    const MOG_GARDEN_BLOCK: (usize, &[u32]) = (
        7591,
        &[
            NONE,             // 7591 control: reads nothing
            ITEM,             // 7592 GIL:{Gil:0}
            ITEM,             // 7593 (F)NextIdx: {Num:0}
            UNMODELLED_SHAPE, // an entry with an unmodelled code
        ],
    );

    #[test]
    fn a_date_line_holds_a_timestamp_packet_with_spare_parameters() {
        let assist = [788_864_400, 788_000_000, 1, 0];
        assert!(holds_timestamp(0b1, &assist));
        assert!(!holds_timestamp(0b1000, &assist));
        assert!(!holds_timestamp(0b1, &[2026, 12, 0, 0]));
        assert!(!holds_timestamp(0, &assist));
    }

    #[test]
    fn an_entry_with_an_unmodelled_code_keeps_the_wire_index() {
        let resolve = |mes_num| {
            resolve_shaped_index(
                &shape_of(MOG_GARDEN_BLOCK),
                &ZoneTextSkew::default(),
                mes_num,
                supplied_param_slots(&[77, 0, 0, 0]),
            )
        };
        assert_eq!(resolve(7592), Some((7592, 0)));
        assert_eq!(resolve(7594), Some((7594, 0)));
        // Control: a line with a modelled shape still resolves as before.
        assert_eq!(resolve(7593), Some((7593, 0)));
        assert_eq!(resolve(7591), Some((7592, 1)));
    }

    /// Zone 80 entry 12964 reads slot 8 while 0x02A carries four nums. The
    /// wire entry must stand even when slot 0 is filled and a neighbour reads
    /// slot 0 (entry 12970 did capture the line before this guard).
    #[test]
    fn an_entry_reading_past_the_packet_slots_keeps_the_wire_index() {
        let shape = |index: usize| match index {
            12964 => Some(zone_param_shape(1 << 8, 4)),
            12970 => Some(ITEM),
            _ => None,
        };
        assert_eq!(zone_param_shape(1 << 8, 4), UNMODELLED_SHAPE);
        assert_eq!(
            resolve_shaped_index(
                &shape,
                &ZoneTextSkew::default(),
                12964,
                supplied_param_slots(&[789012345, 0, 0, 0]),
            ),
            Some((12964, 0))
        );
    }

    #[test]
    fn only_the_filled_num_slots_count_as_evidence() {
        // LSB pads messageSpecial's unused parameters with zeroes.
        assert_eq!(supplied_param_slots(&[4386, 8, 0, 0]), ITEM_AND_COUNT);
        assert_eq!(supplied_param_slots(&[4386, 0, 0, 0]), ITEM);
        assert_eq!(supplied_param_slots(&[]), NONE);
    }
}

/// The map request of an event map cue, `None` for any other cue.
fn map_op(cue: &EventCue) -> Option<MapOp> {
    Some(match *cue {
        EventCue::MapOpen {
            map_id,
            submap,
            tutorial,
        } => MapOp::Open {
            map_id: map_id as u16,
            submap,
            tutorial,
        },
        EventCue::MapMarker {
            map_id,
            slot,
            x_milli,
            y_milli,
            name,
        } => MapOp::Marker {
            map_id: map_id as u16,
            slot,
            x_milli,
            y_milli,
            label: map_marker_label(&name),
        },
        EventCue::MapPageLoad { map_id } => MapOp::PageLoad {
            map_id: map_id as u16,
        },
        EventCue::MapClose => MapOp::Close,
        EventCue::MapView {
            x_milli,
            y_milli,
            zoom_milli,
            rate_milli,
            curve,
        } => MapOp::View(kuluu_snapshot::MapViewCommand {
            x_milli,
            y_milli,
            zoom_milli,
            rate_milli,
            curve,
        }),
        EventCue::MapMarkerRemove { map_id, slot } => MapOp::RemoveMarker {
            map_id: map_id.map(|id| id as u16),
            slot,
        },
        _ => return None,
    })
}

/// A map marker's label: its name bytes up to the first NUL.
fn map_marker_label(name: &[u8]) -> String {
    // The map reserves the last byte for its terminator.
    let display_bytes = &name[..name.len() - 1];
    let end = display_bytes
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(display_bytes.len());
    String::from_utf8_lossy(&display_bytes[..end]).into_owned()
}

fn snapshot_actor_field(
    change: ffxi_event::cue::ActorFieldChange,
    wire_actor: impl Fn(ActorLookup) -> kuluu_snapshot::CutsceneActor,
) -> kuluu_snapshot::ActorFieldChange {
    use ffxi_event::cue::ActorFieldChange as Vm;
    use kuluu_snapshot::ActorFieldChange as Snap;
    match change {
        Vm::NameColour(colour) => Snap::NameColour(colour),
        Vm::ResetNameColour => Snap::ResetNameColour,
        Vm::MotionTag(tag) => Snap::MotionTag(tag),
        Vm::Word20c(word) => Snap::Word20c(word),
        Vm::LightAreaHeld(held) => Snap::LightAreaHeld(held),
        Vm::Follow(leader) => Snap::Follow(wire_actor(leader)),
        Vm::Unfollow => Snap::Unfollow,
        Vm::Rotation(axes) => Snap::Rotation(axes),
        Vm::ResetRotation => Snap::ResetRotation,
    }
}

/// The snapshot form of one VM actor flag. `server_id` resolves a talk
/// start's listener lookup to the server id the snapshot carries.
fn snapshot_actor_flag(
    flag: ffxi_event::EventActorFlag,
    server_id: impl Fn(ActorLookup) -> u32,
) -> kuluu_snapshot::EventActorFlag {
    use ffxi_event::EventActorFlag as Vm;
    use kuluu_snapshot::EventActorFlag as Snap;
    match flag {
        Vm::FloorSnapHold => Snap::FloorSnapHold,
        Vm::ExtraA => Snap::ExtraA,
        Vm::ExtraB => Snap::ExtraB,
        Vm::Op2f => Snap::Op2f,
        Vm::Op61 => Snap::Op61,
        Vm::IdleSteps => Snap::IdleSteps,
        Vm::TargetRefused => Snap::TargetRefused,
        Vm::Op7c => Snap::Op7c,
        Vm::ModelRebuild => Snap::ModelRebuild,
        Vm::Op86 => Snap::Op86,
        Vm::OpA4 => Snap::OpA4,
        Vm::OpA5 => Snap::OpA5,
        Vm::OpC0 => Snap::OpC0,
        Vm::ModelMode => Snap::ModelMode,
        Vm::ModelVariantLow => Snap::ModelVariantLow,
        Vm::ModelVariantHigh => Snap::ModelVariantHigh,
        Vm::BlinkHeld => Snap::BlinkHeld,
        Vm::TalkStopped => Snap::TalkStopped,
        Vm::DeferredTask => Snap::DeferredTask,
        Vm::TurnRate { percent } => Snap::TurnRate { percent },
        Vm::HeadLookRate { percent } => Snap::HeadLookRate { percent },
        Vm::Talk { word, listener } => Snap::Talk {
            word,
            listener: server_id(listener),
        },
        Vm::LookAtPoint { pitch, yaw } => Snap::LookAtPoint { pitch, yaw },
    }
}

#[cfg(test)]
pub(crate) mod tests {
    #[test]
    fn the_next_event_starts_the_delivery_clock_at_the_nominal_period() {
        let mut session = super::DialogSession::new(None, "Tester".into());
        let then = std::time::Instant::now();
        session.delivery.publish_after_pass(then, 0.1);
        session.finish();
        let later = then + std::time::Duration::from_secs(120);
        session.delivery.publish_after_pass(later, 0.1);
        assert_eq!(session.delivery.ticks, 6);
    }

    #[test]
    fn actor_names_join_target_indices_to_entity_names() {
        let mut session = super::DialogSession::new(None, "Tester".into());
        session.set_actor_names(
            &std::collections::HashMap::from([(0x0DA, 0x0110_00DA), (0x0E8, 0x0110_00E8)]),
            &std::collections::HashMap::from([(0x0110_00DA, "Tuffle-Buffle".to_string())]),
        );
        assert_eq!(
            *session.actor_names,
            std::collections::HashMap::from([(0x0DA, "Tuffle-Buffle".to_string())])
        );
    }

    #[test]
    fn gil_amounts_group_digits_and_default_to_zero() {
        let text = "GIL:{Gil:0} {Gil:1} {Gil:2}".to_string();
        assert_eq!(
            super::substitute_nums(text, &[1500, 1_234_567]),
            "GIL:1,500 gil 1,234,567 gil 0 gil"
        );
        assert_eq!(super::substitute_nums("{Gil:0}".into(), &[1]), "1 gil");
        assert_eq!(super::substitute_nums("{Gil:0}".into(), &[-42]), "-42 gil");
    }

    #[test]
    fn zone_gil_code_prints_the_latest_basic_message_parameter() {
        let mut session = super::DialogSession::new(None, "Tester".into());
        let zone_line = |session: &super::DialogSession| {
            super::substitute_nums(
                session.apply_basic_message_gil("GIL:{Gil:0}".into()),
                &[1500],
            )
        };
        // Before any basic message the reference prints 0, not the zone parameter.
        assert_eq!(zone_line(&session), "GIL:0 gil");
        session.note_basic_message_param(77);
        assert_eq!(zone_line(&session), "GIL:77 gil");
        session.note_basic_message_param(1_234_567);
        assert_eq!(zone_line(&session), "GIL:1,234,567 gil");
    }

    #[test]
    fn padded_numbers_print_two_digits_and_zero_for_absent_parameters() {
        let text = "{PaddedNum:0} {PaddedNum:1} {PaddedNum:5} {Num:0}".to_string();
        assert_eq!(super::substitute_nums(text, &[3, 120]), "03 120 00 3");
    }

    /// `7F 98`, `7F 99` and `7F 9A` print at least three, four and five digits.
    #[test]
    fn wide_padded_numbers_print_their_digit_count() {
        let text = "{PaddedNum3:0} {PaddedNum4:0} {PaddedNum5:0} {PaddedNum4:1}".to_string();
        assert_eq!(
            super::substitute_nums(text, &[7, 12345]),
            "007 0007 00007 12345"
        );
    }

    /// `7F 95` and `7F 96` print the event parameter as `$` plus hex and `%`
    /// plus binary; `7F 97` reads the battle array, which zone dialog lacks.
    #[test]
    fn hex_and_binary_markers_format_event_parameters() {
        let text = "{HexE:0} {BinaryE:1} {HexE:5} {HexB:0}".to_string();
        assert_eq!(super::substitute_nums(text, &[0x1f, 5]), "$1f %101 $0 $0");
    }

    /// Each `7F 80 <mode>` marker sets the case of the next substitution.
    #[test]
    fn case_mode_markers_transform_the_next_substitution() {
        let resolve = |_: usize| Some("aLl MiXeD wOrD".to_string());
        let cases = [
            ("{Capitalize}{Num:0}", "ALl MiXeD wOrD"),
            ("{CaseUpper}{Num:0}", "ALL MIXED WORD"),
            ("{CaseLower}{Num:0}", "all mixed word"),
            ("{CaseAlternating}{Num:0}", "AlL MiXeD WoRd"),
            ("{Num:0}", "aLl MiXeD wOrD"),
        ];
        for (text, want) in cases {
            assert_eq!(
                substitute_param_marker(text.to_string(), MARKER_NUM, &resolve),
                want,
                "{text}"
            );
        }
    }

    /// A self-only Fish Ranking reply completes the pending fetch, and
    /// clearing the dialog drops an in-flight fetch and its buffered rows.
    #[test]
    fn fish_ranking_fetch_completes_and_clears_with_the_dialog() {
        let mut session = super::DialogSession::new(None, "Tester".into());
        let request = ffxi_event::RankingRequest {
            kind: 12,
            selector: 2,
            argument: 1,
        };
        session.start_fish_ranking(&request);
        assert!(session.fish_ranking.active());
        let mut body = vec![0u8; 60];
        body[0] = 12;
        body[1] = 1;
        body[2] = 2;
        body[3] = 1;
        body[8..12].copy_from_slice(&60i32.to_le_bytes());
        body[16..20].copy_from_slice(&60i32.to_le_bytes());
        body[20..24].copy_from_slice(&5u32.to_le_bytes());
        body[32] = 7;
        let outcome = session.ranking_fragment(&body);
        assert!(matches!(
            outcome,
            crate::fish_ranking::RankingFragmentOutcome::Complete(_)
        ));
        assert!(!session.fish_ranking.active());
        session.start_fish_ranking(&request);
        assert!(session.fish_ranking.active());
        session.clear();
        assert!(!session.fish_ranking.active());
    }

    fn accept_completion_for_test(session: &mut super::DialogSession) {
        let scope = session
            .active_submission_scope()
            .expect("staged active scope");
        assert!(session.prepare_completion(scope));
        assert!(session.commit_completion(scope));
    }

    use super::*;

    #[test]
    fn missing_new_zone_rects_discards_previous_zone_cache() {
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_zone_rects_zone = Some(1);
        session.zone_rects = Some(Arc::new(Vec::new()));
        session.ensure_zone_rects(2);
        assert_eq!(session.loaded_zone_rects_zone, Some(2));
        assert!(session.zone_rects.is_none());
    }

    use crate::session::event_transport::contracts::NPC;

    /// Places and walk steps update the entity record; a move request never
    /// records its unvisited goal.
    #[test]
    fn tracked_positions_follow_reached_transforms_not_move_goals() {
        use ffxi_event::vm::scene::{EventPosition, EVENT_COORD_UNITS};
        let actor = ActorLookup(NPC);
        let at = |x: f32| EventPosition {
            x: (x * EVENT_COORD_UNITS) as i32,
            ..EventPosition::default()
        };
        let mut positions = std::collections::HashMap::from([(NPC, at(100.0))]);
        let place = EventCue::ActorPlace {
            actor,
            position: at(0.0),
        };
        let request = EventCue::ActorMove {
            actor,
            goal: at(2.0),
            speed: 10,
            spatial: false,
        };
        track_actor_positions(&[place, request], &mut positions, NPC);
        assert_eq!(positions[&NPC], at(0.0), "the goal is not a position");

        let step = EventCue::ActorTransform {
            actor: ActorLookup::EVENT_ENTITY,
            position: at(0.5),
        };
        track_actor_positions(&[step], &mut positions, NPC);
        assert_eq!(positions[&NPC], at(0.5), "the event entity resolves");
    }

    /// A miniature fishing block: offsets relative to a base, mirroring the
    /// real layout's landmark lines.
    struct FakeDat {
        lines: Vec<(u8, &'static str)>,
    }

    impl FakeDat {
        /// The landmarks `find_fishing_block` keys on, plus the lines the
        /// tests exercise.
        fn new() -> Self {
            Self {
                lines: vec![
                    (0x01, "You can't fish without a rod in your hands."),
                    (0x04, "You didn't catch anything."),
                    (0x08, "Something caught the hook!"),
                    (
                        0x11,
                        "Your rod breaks. Whatever caught the hook was pretty big.",
                    ),
                    (0x27, "{ChocoboName:0} caught  {Item:0}!"),
                    (0x0E, "{ChocoboName:0} caught {Num:1} {Item:0}!"),
                ],
            }
        }

        fn printable(&self) -> impl Fn(u8) -> Option<String> + '_ {
            |offset| {
                self.lines
                    .iter()
                    .find(|(o, _)| *o == offset)
                    .map(|(_, t)| t.to_string())
            }
        }
    }

    use ffxi_proto::fishing_messages::kind;
    use ffxi_proto::map::s2c;

    /// The vendor pin's base sits 9 above a May-2023 install's, the skew the
    /// era reconciliation exists for.
    const PIN: u16 = 7258;
    const INSTALL: u16 = 7249;

    fn line_text(chat: &FishingChat) -> Option<&str> {
        match chat {
            FishingChat::Line { text, .. } => Some(text),
            _ => None,
        }
    }

    /// Dev stack: a pin-era server against a May-2023 install. A catch
    /// announcement verifies against the pin base alone and locks it.
    #[test]
    fn pin_era_server_locks_on_the_first_catch() {
        let dat = FakeDat::new();
        let mes = PIN + kind::CATCH as u16;
        let (chat, server) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            mes,
            s2c::TALKNUMWORK2,
            ServerBase::Unknown,
        );
        assert_eq!(line_text(&chat), Some("{ChocoboName:0} caught  {Item:0}!"));
        assert!(matches!(server, ServerBase::Known(PIN)));

        // Once locked, a message whose direct index would have been another
        // line entirely (install[PIN + NOCATCH - INSTALL] = offset 13, not the
        // NOCATCH line) renders the shifted NOCATCH line.
        let (chat, _) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            PIN + kind::NOCATCH as u16,
            s2c::TALKNUM,
            server,
        );
        assert_eq!(line_text(&chat), Some("You didn't catch anything."));
    }

    #[test]
    fn ferry_catch_from_adjacent_server_revision_resolves_before_local_fishing() {
        const FERRY_PIN: u16 = 7250;
        const FERRY_INSTALL: u16 = 7241;
        const FERRY_SERVER: u16 = 7249;
        const REPORTED_CATCH: u16 = 7288;
        let dat = FakeDat::new();
        let (chat, server) = resolve_fishing(
            &dat.printable(),
            false,
            FERRY_PIN,
            FERRY_INSTALL,
            REPORTED_CATCH,
            s2c::TALKNUMWORK2,
            ServerBase::Unknown,
        );
        assert_eq!(line_text(&chat), Some("{ChocoboName:0} caught  {Item:0}!"));
        assert!(matches!(server, ServerBase::Known(FERRY_SERVER)));
        let (chat, _) = resolve_fishing(
            &dat.printable(),
            false,
            FERRY_PIN,
            FERRY_INSTALL,
            FERRY_SERVER + u16::from(kind::NOCATCH),
            s2c::TALKNUM,
            server,
        );
        assert_eq!(line_text(&chat), Some("You didn't catch anything."));
    }

    /// An era-matched server (base == install's) keeps rendering directly,
    /// and locks on the first message.
    #[test]
    fn era_matched_server_renders_directly() {
        let dat = FakeDat::new();
        let (chat, server) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            INSTALL + kind::NOCATCH as u16,
            s2c::TALKNUM,
            ServerBase::Unknown,
        );
        assert_eq!(line_text(&chat), Some("You didn't catch anything."));
        assert!(matches!(server, ServerBase::Known(INSTALL)));
    }

    /// A skew coincidence — the pin hypothesis and the install hypothesis both
    /// land on real lines — must not guess: placeholder and keep learning.
    /// (HOOKED_SMALL at skew 9 aliases RODBREAK_TOOBIG.)
    #[test]
    fn a_skew_coincidence_is_unresolved_not_guessed() {
        let dat = FakeDat::new();
        let (chat, server) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            PIN + kind::HOOKED_SMALL_FISH as u16,
            s2c::TALKNUM,
            ServerBase::Unknown,
        );
        assert!(matches!(chat, FishingChat::Unresolved));
        assert!(matches!(server, ServerBase::Candidates(_)));
    }

    /// A server from a third era (base matching neither pin nor install) is
    /// learned by intersecting the candidates each message implies: an
    /// ambiguous catch, then any TALKNUM line, converges.
    #[test]
    fn a_third_era_server_base_is_learned_from_the_wire() {
        const SERVER: u16 = 7220; // matches neither PIN nor INSTALL
        let dat = FakeDat::new();

        // A catch broadcast: CATCH and CATCH_INV_FULL/CATCH_MULTI candidates.
        let (chat, server) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            SERVER + kind::CATCH as u16,
            s2c::TALKNUMWORK2,
            ServerBase::Unknown,
        );
        assert!(matches!(chat, FishingChat::Unresolved));

        // Any single-offset message intersects the candidates to a singleton.
        let (chat, server) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            SERVER + kind::NOCATCH as u16,
            s2c::TALKNUM,
            server,
        );
        assert_eq!(line_text(&chat), Some("You didn't catch anything."));
        assert!(matches!(server, ServerBase::Known(SERVER)));

        // The catch that previously had to wait now renders.
        let (chat, _) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            SERVER + kind::CATCH as u16,
            s2c::TALKNUMWORK2,
            server,
        );
        assert_eq!(line_text(&chat), Some("{ChocoboName:0} caught  {Item:0}!"));
    }

    /// A catch broadcast on a third-era server narrows the base to the
    /// catch-family candidates; the next single-offset line intersects them
    /// to a singleton.
    #[test]
    fn a_multi_catch_narrows_then_a_talknum_locks() {
        const SERVER: u16 = 7220;
        let dat = FakeDat::new();
        let (chat, server) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            SERVER + kind::CATCH_MULTI as u16,
            s2c::TALKNUMWORK2,
            ServerBase::Unknown,
        );
        assert!(matches!(chat, FishingChat::Unresolved));
        let ServerBase::Candidates(c) = &server else {
            panic!("multi-catch must narrow, not lock: {server:?}");
        };
        assert!(c.contains(&SERVER) && c.len() >= 2, "candidates: {c:?}");

        let (chat, server) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            SERVER + kind::NOCATCH as u16,
            s2c::TALKNUM,
            server,
        );
        assert_eq!(line_text(&chat), Some("You didn't catch anything."));
        assert!(matches!(server, ServerBase::Known(SERVER)));
    }

    /// A message with no fishing-shaped interpretation (a lua messageSpecial)
    /// is NotFishing and must not disturb learning state.
    #[test]
    fn non_fishing_messages_do_not_disturb_learning() {
        let dat = FakeDat::new();
        let (chat, server) = resolve_fishing(
            &dat.printable(),
            false,
            PIN,
            INSTALL,
            42,
            s2c::TALKNUMWORK,
            ServerBase::Unknown,
        );
        assert!(matches!(chat, FishingChat::NotFishing));
        assert!(matches!(server, ServerBase::Unknown));
    }

    /// LSB sends the chocobo dig line as the fishing base + 15 and the clamming
    /// lines from just below the block. The install prints them at the wire
    /// index, whether or not the zone's fishing base is settled.
    #[test]
    fn dig_and_clamming_lines_are_not_fishing() {
        let dat = FakeDat::new();
        for (mes, opcode) in [
            (INSTALL + 15, s2c::TALKNUM),
            (INSTALL - 17, s2c::TALKNUM),
            (INSTALL - 15, s2c::TALKNUMWORK),
        ] {
            for before in [ServerBase::Unknown, ServerBase::Known(INSTALL)] {
                let locked = matches!(before, ServerBase::Known(_));
                let (chat, after) = resolve_fishing(
                    &dat.printable(),
                    true,
                    INSTALL,
                    INSTALL,
                    mes,
                    opcode,
                    before,
                );
                assert!(matches!(chat, FishingChat::NotFishing), "{mes}");
                assert_eq!(matches!(after, ServerBase::Known(INSTALL)), locked);
                assert_eq!(matches!(after, ServerBase::Unknown), !locked);
            }
        }
    }

    /// Build a synthetic DialogTable from per-entry (already-plain) text
    /// bytes. Mirrors ffxi_dat::dmsg's own test helper; the offset XOR is
    /// imported from the format's owner, the magic and text-xor values are
    /// small enough to stay local.
    fn synth_dat(entries: &[&[u8]]) -> Vec<u8> {
        const STRING_DAT_MAGIC_BASE: u32 = 0x1000_0000;
        const STRING_DAT_TEXT_XOR: u8 = 0x80;
        let count = entries.len();
        let table_size = 4 * count;
        let mut offsets = Vec::with_capacity(count);
        let mut running = table_size as u32;
        for e in entries {
            offsets.push(running);
            running += e.len() as u32;
        }
        let data_len = table_size as u32 + entries.iter().map(|e| e.len() as u32).sum::<u32>();
        let mut buf = Vec::new();
        buf.extend_from_slice(&(STRING_DAT_MAGIC_BASE.wrapping_add(data_len)).to_le_bytes());
        for off in &offsets {
            buf.extend_from_slice(&(off ^ ffxi_dat::dmsg::OFFSET_XOR).to_le_bytes());
        }
        for e in entries {
            buf.extend(e.iter().map(|b| b ^ STRING_DAT_TEXT_XOR));
        }
        buf
    }

    pub(crate) fn contract_session(dat: EventDat, event_zone: u16, table_id: u16) -> DialogSession {
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(event_zone);
        session.loaded_string_zone = Some(table_id);
        session.event_dat = Some(Arc::new(dat));
        session.strings = Some(
            StringDat::parse(&synth_dat(&[
                b"Balance {Num:0}, fare {Num:1}\x7f\x31\0",
                b"Accepted: {Num:0}, fare {Num:1}\x7f\x31\0",
                b"Insufficient: {Num:0}, fare {Num:1}\x7f\x31\0",
                b"Narration\x7f\x34\x05\x00",
            ]))
            .unwrap(),
        );
        session
    }

    #[test]
    fn maximum_event_id_reaches_session_dialog_through_exact_or_wildcard_entry() {
        for directory_id in [u16::MAX, ffxi_dat::event_dat::EVENT_ID_WILDCARD] {
            let mut event_ids = vec![7; 260];
            event_ids[258] = directory_id;
            event_ids[259] = directory_id;
            let mut event_offsets = vec![0; 260];
            event_offsets[258] = 1;
            event_offsets[259] = 6;
            let mut session = contract_session(
                EventDat {
                    blocks: vec![ffxi_dat::event_dat::EventBlock {
                        actor: NPC,
                        event_ids,
                        event_offsets,
                        references: vec![0, 1],
                        event_data: vec![0, 0x1D, 0, 0x80, 0x23, 0, 0x1D, 1, 0x80, 0x23, 0],
                    }],
                },
                248,
                248,
            );
            session.set_player_position(Default::default());
            let Begin::Frame(dialog) = session
                .begin_ready(EventTrigger {
                    mode: 0,
                    event_zone: 248,
                    table_id: 248,
                    unique_no: NPC,
                    act_index: 54,
                    event_id: u16::MAX,
                    params: vec![12, 34],
                    npc_name: None,
                })
                .unwrap()
            else {
                panic!("ID 65535 must reach its dialog")
            };
            assert_eq!(dialog.event_para, u16::MAX);
            assert_eq!(dialog.prompt.as_deref(), Some("Balance 12, fare 34"));
            assert!(session.runner.as_ref().unwrap().frame_displayed());
            session.clear();
            assert!(session.active_end().is_none());
        }
    }

    #[test]
    fn active_event_admission_preserves_every_parked_runner() {
        let mut motion = vec![0x2C];
        motion.extend(NPC.to_le_bytes());
        motion.extend(0u32.to_le_bytes());
        motion.extend(*b"test");
        motion.push(0x53);
        motion.extend(NPC.to_le_bytes());
        motion.extend(0u32.to_le_bytes());
        motion.extend(*b"test");
        motion.push(0x21);
        let programs = [
            vec![0x1D, 0, 0x80, 0x23, 0x21],
            vec![0x24, 0, 0x80, 0, 0x80, 0, 0, 0x25, 0x21],
            vec![0x1C, 1, 0x80, 0x21],
            motion,
            vec![0x43, 0, 0x43, 1, 0x21],
        ];
        let parks = [
            ffxi_event::Park::Frame,
            ffxi_event::Park::Frame,
            ffxi_event::Park::TimedWait,
            ffxi_event::Park::Hold,
            ffxi_event::Park::ServerAck,
        ];
        for (program, expected_park) in programs.into_iter().zip(parks) {
            for different in [false, true] {
                let mut session = contract_session(
                    EventDat {
                        blocks: vec![ffxi_dat::event_dat::EventBlock {
                            actor: NPC,
                            event_ids: vec![221],
                            event_offsets: vec![0],
                            references: vec![0, 60],
                            event_data: program.clone(),
                        }],
                    },
                    248,
                    248,
                );
                let trigger = || EventTrigger {
                    mode: 0,
                    event_zone: 248,
                    table_id: 248,
                    unique_no: NPC,
                    act_index: 54,
                    event_id: 221,
                    params: vec![123],
                    npc_name: Some("Original".into()),
                };
                assert!(session.begin_ready(trigger()).is_ok());
                let runner = session.runner.as_ref().unwrap();
                assert_eq!(runner.park(), expected_park);
                let execution = (
                    runner.exec_pointer(),
                    runner.progress_stamp(),
                    runner.park(),
                );
                let identity = session.active_end();
                let tag = session.pending_tag();
                let cues = format!("{:?}", session.cues);
                let actions = format!("{:?}", session.scene_actions);
                let holds = format!("{:?}", session.pending_motion_holds);
                let dat = session.event_dat.clone().unwrap();
                session.registration_result = Some(17);
                session.registration_update_acked = true;
                session.frame_was_up = true;
                session.segment_clock = Some(SegmentClock {
                    frame: ffxi_event::DialogFrame {
                        placement: None,
                        speaker_index: None,
                        text: String::new(),
                        choices: Vec::new(),
                        params: Vec::new(),
                        prompt: ffxi_dat::dmsg::DialogPrompt::Auto { seconds: 8 },
                        segments: Vec::new(),
                        segment: 0,
                        appended_from: None,
                        default_choice: 0,
                        choice_ids: Vec::new(),
                        map_rows: Vec::new(),
                        item_rows: Vec::new(),
                        item_card: None,
                        maze_view: None,
                        query_serial: 0,
                        string_slots: Default::default(),
                        name_slots: Default::default(),
                        log_mode: None,
                    },
                    ticks_left: Some(450),
                });
                session.liveness = Some((
                    expected_park,
                    execution.0,
                    execution.1,
                    std::time::Instant::now(),
                ));
                let liveness = session.liveness;
                let mut incoming = trigger();
                if different {
                    incoming.event_zone = 999;
                    incoming.table_id = 998;
                    incoming.unique_no += 1;
                    incoming.act_index += 1;
                    incoming.event_id += 1;
                    incoming.params = vec![456];
                    incoming.npc_name = Some("Replacement".into());
                }
                assert!(matches!(
                    session.begin_ready(incoming),
                    Err(EventAlreadyActive)
                ));
                assert_eq!(session.active_end(), identity);
                assert_eq!(
                    session.active.as_ref().unwrap().npc_name.as_deref(),
                    Some("Original")
                );
                assert_eq!(session.pending_tag(), tag);
                let runner = session.runner.as_ref().unwrap();
                assert_eq!(
                    (
                        runner.exec_pointer(),
                        runner.progress_stamp(),
                        runner.park()
                    ),
                    execution
                );
                assert!(Arc::ptr_eq(&dat, session.event_dat.as_ref().unwrap()));
                assert_eq!(session.loaded_event_zone, Some(248));
                assert_eq!(session.loaded_string_zone, Some(248));
                assert_eq!(format!("{:?}", session.cues), cues);
                assert_eq!(format!("{:?}", session.scene_actions), actions);
                assert_eq!(format!("{:?}", session.pending_motion_holds), holds);
                assert_eq!(session.registration_result, Some(17));
                assert!(session.registration_update_acked);
                assert!(session.frame_was_up);
                assert_eq!(
                    session.segment_clock.as_ref().unwrap().ticks_left,
                    Some(450)
                );
                assert_eq!(session.liveness, liveness);
                session.clear();
                assert!(session.begin_ready(trigger()).is_ok());
            }
        }
    }

    /// Run the supplied program as a selected event after an empty initial entry.
    fn selected_event(
        actor: u32,
        event: u16,
        mut program: Vec<u8>,
        references: Vec<u32>,
    ) -> ffxi_dat::event_dat::EventBlock {
        let initial = u16::try_from(program.len()).unwrap();
        program.push(0);
        ffxi_dat::event_dat::EventBlock {
            actor,
            event_ids: vec![u16::MAX, event],
            event_offsets: vec![initial, 0],
            event_data: program,
            references,
        }
    }

    fn position_update_session() -> (DialogSession, EventTrigger) {
        use crate::test_support::ZONE;
        const EVENT: u16 = 221;
        let block = selected_event(
            NPC,
            EVENT,
            vec![0x47, 0, 0, 0x80, 1, 0x80, 2, 0x80, 3, 0x80, 0x47, 1, 0x21],
            vec![33_762, (-31_432i32) as u32, (-2_558i32) as u32, 0],
        );
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        session.set_player_position(ffxi_event::vm::scene::EventPosition::default());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 54,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        (session, trigger)
    }

    /// The drawn heights of an event walk of [`NPC`] at height 0, over a floor 5 yalms
    /// under it that the host publishes for `zone` after the event began.
    fn event_walk_heights(zone: Option<u16>, height_held: bool) -> Vec<i32> {
        use crate::event_ground::{EventGround, EventGroundSlot};
        struct Flat;
        impl EventGround for Flat {
            fn ground(&self, _x: f32, _z: f32, _ref_y: f32) -> Option<f32> {
                Some(5.0)
            }
        }
        let (mut session, trigger) = position_update_session();
        // Speed 50, then a 0x5A walk to x 10 at height 0, and its poll.
        let program = vec![
            0x32, 0, 0x80, 0x5A, 0, 1, 0x80, 2, 0x80, 2, 0x80, 0x5A, 1, 0x26,
        ];
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![selected_event(
                NPC,
                trigger.event_id,
                program,
                vec![50, 10_000, 0],
            )],
        }));
        session.note_entity_position(NPC, Default::default());
        session.note_server_height_hold(NPC, height_held);
        let slot = EventGroundSlot::default();
        session.set_event_ground(slot.clone());
        session.begin_ready(trigger).unwrap();
        if let Some(zone) = zone {
            slot.publish(zone, Arc::new(Flat));
        }
        let mut heights = Vec::new();
        for _ in 0..4 {
            session.tick(crate::session::EVENT_TICK_PERIOD.as_secs_f32());
            heights.extend(session.take_cues().iter().filter_map(|cue| match cue {
                ResolvedCue::Scene(crate::state::CutsceneCue::ActorTransform { y, .. }) => Some(*y),
                _ => None,
            }));
        }
        assert!(heights.len() >= 3, "the actor walks: {heights:?}");
        heights
    }

    #[test]
    fn an_event_grounds_its_actors_on_the_floor_published_for_its_zone() {
        use crate::test_support::ZONE;
        let grounded = event_walk_heights(Some(ZONE), false);
        assert!(grounded.iter().all(|y| *y > 4_800), "{grounded:?}");
        for (zone, held) in [(None, false), (Some(ZONE + 1), false), (Some(ZONE), true)] {
            let linear = event_walk_heights(zone, held);
            assert!(
                linear.iter().all(|y| *y == 0),
                "floor of {zone:?}, height held {held}: {linear:?}"
            );
        }
    }

    /// The reference NPC that Mog Garden event 2044 keeps ends on the heading of its last turn
    /// toward another actor, not on its walk heading
    /// (docs/event-keep-flag-paired-retrial-implement-084c-w296-20261225.json, `case_kept`).
    #[test]
    fn a_kept_actor_keeps_the_heading_of_its_last_turn_toward_an_actor() {
        use ffxi_event::{cue::ActorRetention, vm::scene::EventPosition};
        // Place the event entity at heading 0, turn it toward the local player, then hold.
        let mut program = vec![0x37, 0, 0x80, 1, 0x80, 2, 0x80, 3, 0x80, 0x4A];
        program.extend(ActorLookup::EVENT_ENTITY.0.to_le_bytes());
        program.extend(ActorLookup::LOCAL_PLAYER.0.to_le_bytes());
        program.push(0x26);
        let (mut session, trigger) = position_update_session();
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![selected_event(
                NPC,
                trigger.event_id,
                program,
                vec![(-1_695i32) as u32, (-2_106i32) as u32, 379, 0],
            )],
        }));
        session.note_entity_position(NPC, EventPosition::default());
        session.set_player_position(EventPosition {
            x: -1_695,
            y: 379,
            z: -1_106,
            heading: 0,
        });
        session.begin_ready(trigger).unwrap();
        session.tick(crate::session::EVENT_TICK_PERIOD.as_secs_f32());

        let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
        let mut scope = CutsceneScope::default();
        scope.start(1, &tx);
        for cue in session.take_cues() {
            scope.push(cue, &tx);
        }
        scope.push(
            ResolvedCue::ActorRetention {
                actor: CutsceneActor::Entity { server_id: NPC },
                change: ActorRetention::Keep,
            },
            &tx,
        );
        scope.end(EventSessionExit::ScriptEnded, &tx);
        let kept: Vec<_> = drain(&mut rx)
            .into_iter()
            .filter_map(|event| match event {
                AgentEvent::EventActorPlaced {
                    id: NPC,
                    position,
                    heading,
                } => Some((position.x, position.y, heading)),
                _ => None,
            })
            .collect();
        // The player stands along +y, a quarter turn from heading 0.
        assert_eq!(kept, [(-1.695, -2.106, 192)]);
    }

    /// The admission update runs initialization only; the session's next event
    /// tick runs the readiness update, which dispatches the selected entry
    /// (`docs/event-global-init-observations.json`, `readiness_handoff`).
    #[test]
    fn the_first_selected_frame_waits_for_the_next_session_tick() {
        use crate::test_support::{NPC, ZONE};
        const EVENT: u16 = 503;
        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![0, EVENT],
            event_offsets: vec![0, 1],
            references: vec![900],
            event_data: vec![0x00, 0x1D, 0x00, 0x80, 0x23, 0x21],
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        session.set_player_position(Default::default());
        let begin = session
            .begin(EventTrigger {
                mode: 0,
                event_zone: ZONE,
                table_id: ZONE,
                unique_no: NPC,
                act_index: 54,
                event_id: EVENT,
                params: vec![],
                npc_name: None,
            })
            .unwrap();
        let kind = match &begin {
            Begin::Frame(_) => "frame",
            Begin::Ended { .. } => "ended",
            Begin::Undriveable { reason, .. } => reason.as_str(),
            Begin::Waiting => "waiting",
        };
        assert_eq!(kind, "waiting");
        assert!(session.readiness_pending());
        assert!(session.take_published_dialogs().is_empty());
        assert!(
            matches!(
                session.tick(crate::session::EVENT_TICK_PERIOD.as_secs_f32()),
                Advance::Frame(_)
            ),
            "the readiness tick must dispatch the selected entry"
        );
        assert!(!session.readiness_pending());
    }

    /// The concierge records of the paired pick trial
    /// (docs/linkshell-concierge-pick-paired-observation-implement-084c-w294-20261225.json).
    fn concierge_records() -> ffxi_proto::linkshell_concierge::ConciergePacket {
        use ffxi_proto::linkshell_concierge::{ConciergeEntry, ConciergeLanguage, ConciergePacket};
        let entry =
            |slot, group_id, name: &str, attributes, language, members_left| ConciergeEntry {
                slot,
                group_id,
                name: name.to_string(),
                color: 0xF0F0,
                language: Some(language),
                members_left,
                attributes,
            };
        ConciergePacket::Records(vec![
            entry(
                1,
                101,
                "AlphaShell",
                0x0005_40C5,
                ConciergeLanguage::English,
                3,
            ),
            entry(
                4,
                102,
                "BetaShell",
                0x0005_8203,
                ConciergeLanguage::Japanese,
                8,
            ),
        ])
    }

    /// Update the session until its next frame, and acknowledge each request
    /// the script sends on the way with the s2c 0x05C numbers `reply`.
    fn next_event_frame(
        session: &mut DialogSession,
        mut advance: Advance,
        reply: Option<&[i32; 8]>,
    ) -> DialogState {
        for _ in 0..300 {
            advance = match advance {
                Advance::Frame(dialog) => return *dialog,
                Advance::Waiting if session.has_pending_tag() => {
                    if let Some(num) = reply {
                        session.apply_pending_num(num);
                    }
                    session.ack_server()
                }
                Advance::Waiting => session.tick(crate::session::EVENT_TICK_PERIOD.as_secs_f32()),
                Advance::Ended { error, .. } => panic!("the event ended: {error:?}"),
            };
        }
        panic!("the event shows no frame");
    }

    /// A pick hands the script the slot, group id and attribute word of the
    /// listed record, and `7F 81` prints the linkshell in that slot, in a
    /// message, a question and its rows. A slot with no record is no answer.
    #[test]
    fn a_concierge_pick_names_the_record_in_its_slot() {
        // 71 40, 71 41 into message parameters 1 to 3, the line, the question.
        let program = vec![
            0x71, 0x40, 0x00, 0x80, 0x71, 0x41, 0x03, 0x10, 0x04, 0x10, 0x05, 0x10, 0x1D, 0x00,
            0x80, 0x23, 0x24, 0x01, 0x80, 0x00, 0x80, 0x00, 0x80, 0x25, 0x21,
        ];
        let entries: [&[u8]; 2] = [
            b"\x7f\x81\x01, correct? \x0a\x01 \x0a\x02 \x0a\x03\x7f\x31\x00",
            b"Information for \x7f\x81\x01:\x07\x0bJoin \x7f\x81\x01.\x07Back.\x7f\x31\x00",
        ];
        for (slot, name, words) in [
            (1, "AlphaShell", "1 101 344261"),
            (4, "BetaShell", "4 102 360963"),
        ] {
            let (mut session, trigger) = position_update_session();
            session.event_dat = Some(Arc::new(EventDat {
                blocks: vec![selected_event(
                    NPC,
                    trigger.event_id,
                    program.clone(),
                    vec![0, 1],
                )],
            }));
            session.strings = Some(StringDat::parse(&synth_dat(&entries)).unwrap());
            let Begin::Frame(list) = session.begin_ready(trigger).unwrap() else {
                panic!("the list window opens");
            };
            assert!(list.concierge_list);
            session.note_concierge_packet(&concierge_records());
            assert!(matches!(session.advance(Some(9)), Advance::Waiting));

            let picked = session.advance(Some(slot));
            let line = next_event_frame(&mut session, picked, None);
            assert_eq!(
                line.prompt.as_deref(),
                Some(format!("{name}, correct? {words}").as_str())
            );
            let confirmed = session.advance(Some(0));
            let detail = next_event_frame(&mut session, confirmed, None);
            assert_eq!(
                detail.prompt.as_deref(),
                Some(format!("Information for {name}:").as_str())
            );
            assert_eq!(detail.choices, [format!("Join {name}."), "Back.".into()]);
        }
    }

    /// Event 6100 of the installed zone 231 prints the reference's confirm line
    /// and detail rows for both linkshells
    /// (docs/linkshell-concierge-pick-paired-observation-implement-084c-w294-20261225.json).
    #[test]
    #[ignore = "needs the game install (FFXI_DAT_PATH)"]
    fn the_installed_concierge_event_prints_the_reference_detail() {
        const NORTHERN_SAN_DORIA: u16 = 231;
        const CONCIERGE: u32 = 17_723_854;
        const LIST_ROW: &str = "Show me recruiting linkshells.";
        const POSTED: i32 = 787_924_800;
        // Parameter 0 is time zone | days << 2 | hours << 10.
        const HOURS: i32 = 798_483 << 10;
        let cases = [
            (
                1,
                "AlphaShell",
                1 | (21 << 2) | HOURS,
                ["EN", "3", "7-18", "JST", "MWF"],
            ),
            (
                4,
                "BetaShell",
                3 | (64 << 2) | HOURS,
                ["JP", "8", "19+", "GMT", "Su"],
            ),
        ];
        for (slot, name, schedule, [language, wanted, active, zone, days]) in cases {
            let root = ffxi_dat::archive::open_test_install().expect("game install");
            let mut session = DialogSession::new(Some(Arc::new(root)), "Test".into());
            session.set_player_position(Default::default());
            let begin = session
                .begin_ready(EventTrigger {
                    mode: 0,
                    event_zone: NORTHERN_SAN_DORIA,
                    table_id: NORTHERN_SAN_DORIA,
                    unique_no: CONCIERGE,
                    act_index: 462,
                    event_id: 6100,
                    params: vec![0, 1000, 0, 0, 0, 2, 2, 0],
                    npc_name: Some("Linkshell Concierge".into()),
                })
                .unwrap();
            let mut frame = match begin {
                Begin::Frame(dialog) => *dialog,
                Begin::Waiting => next_event_frame(&mut session, Advance::Waiting, None),
                _ => panic!("the event starts"),
            };
            while !frame.concierge_list {
                let row = frame.choices.iter().position(|row| row == LIST_ROW);
                assert_eq!(row.is_none(), frame.choices.is_empty(), "{frame:?}");
                let answered = session.advance(Some(row.unwrap_or(0) as u32));
                frame = next_event_frame(&mut session, answered, None);
            }
            session.note_concierge_packet(&concierge_records());
            let picked = session.advance(Some(slot));
            let line = next_event_frame(&mut session, picked, None);
            assert_eq!(
                line.prompt.as_deref(),
                Some(format!("{name}, correct?").as_str())
            );

            let reply = [schedule, POSTED, 0, 0, 0, 2, 0, 0];
            let confirmed = session.advance(Some(0));
            let detail = next_event_frame(&mut session, confirmed, Some(&reply));
            assert_eq!(
                detail.prompt.as_deref(),
                Some(format!("Information for {name}:").as_str())
            );
            let mut rows = detail.choices.clone();
            // The date follows the time zone of the machine that runs the test.
            assert!(rows.remove(8).starts_with("Date posted: "));
            assert_eq!(
                rows,
                [
                    format!("Language: {language}."),
                    format!("Number of New Members Wanted: {wanted}."),
                    format!("Active Members: {active}."),
                    format!("Time Zone: {zone}."),
                    format!("Days Active: {days}."),
                    "Times Active (Weekdays): 6:00 p.m. to 11:00 p.m.".to_string(),
                    "Times Active (Weekend): 10:00 a.m. to 11:00 p.m.".to_string(),
                    "Linkshell characteristics.".to_string(),
                    "Receive linkpearl.".to_string(),
                    "Back.".to_string(),
                ]
            );
            assert_eq!(detail.choice_item_tags[9], Some(515));

            let opened = session.advance(Some(7));
            let characteristics = next_event_frame(&mut session, opened, None);
            assert_eq!(
                characteristics.choices,
                ["New players welcome.", "Adults only.", "Back"]
            );
        }
    }

    /// Event 503's master block runs 0x42 as its second opcode (the VM's cancel
    /// disarm). The first dialog frame must carry cancel_armed=false so the
    /// client's ESC gate holds; a program without it stays cancellable.
    /// research/XiEvents/OpCodes/0x0042.md
    #[test]
    fn cancel_disarm_opcodes_flow_into_the_first_frame() {
        use crate::test_support::NPC;
        const EVENT: u16 = 503;
        use crate::test_support::ZONE;

        fn begin_with(program: Vec<u8>) -> Begin {
            let block = ffxi_dat::event_dat::EventBlock {
                actor: NPC,
                event_ids: vec![EVENT],
                event_offsets: vec![0],
                references: vec![900],
                event_data: program,
            };
            let mut session = DialogSession::new(None, "Test".into());
            session.loaded_event_zone = Some(ZONE);
            session.loaded_string_zone = Some(ZONE);
            session.event_dat = Some(Arc::new(EventDat {
                blocks: vec![block],
            }));
            session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
            let trigger = EventTrigger {
                mode: 0,
                event_zone: ZONE,
                table_id: ZONE,
                unique_no: NPC,
                act_index: 54,
                event_id: EVENT,
                params: vec![],
                npc_name: None,
            };
            session.begin_ready(trigger).unwrap()
        }

        // 0x42 disarm, then a chat line (0x1D, ref[0]) + MESWAIT.
        // research/XiEvents/OpCodes/0x0042.md
        let Begin::Frame(dialog) = begin_with(vec![0x42, 0x1D, 0x00, 0x80, 0x23, 0x21]) else {
            panic!("the disarmed program produced no frame");
        };
        assert!(!dialog.cancel_armed);
        assert_eq!(
            dialog.speaker_index,
            Some(54),
            "the trigger's target index rides the frame as its speaker"
        );

        let Begin::Frame(dialog) = begin_with(vec![0x1D, 0x00, 0x80, 0x23, 0x21]) else {
            panic!("the armed program produced no frame");
        };
        assert!(
            dialog.cancel_armed,
            "without the disarm opcode the program stays cancellable"
        );
    }

    fn session_with_program(program: Vec<u8>) -> (DialogSession, EventTrigger) {
        const NPC: u32 = 0x010E_6032;
        const EVENT: u16 = 503;
        const ZONE: u16 = 248;
        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![900],
            event_data: program,
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 54,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        (session, trigger)
    }

    /// The title changer's opening line prints string slot 0 (`<1c><00>`).
    /// Only a 0x033 start fills it; a 0x034 start and the events after it keep
    /// the previous content (docs/title-changer-event-research-20261202.md).
    #[test]
    fn event_string_slot_zero_survives_triggers_without_strings() {
        let (mut session, trigger) = session_with_program(vec![0x1D, 0x00, 0x80, 0x23, 0x21]);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![ffxi_dat::event_dat::EventBlock {
                actor: trigger.unique_no,
                event_ids: vec![trigger.event_id],
                event_offsets: vec![0],
                references: vec![0],
                event_data: vec![0x1D, 0x00, 0x80, 0x23, 0x21],
            }],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"deeds of \x1c\x00,"])).unwrap());
        let prompt = |session: &mut DialogSession| {
            let Ok(Begin::Frame(dialog)) = session.begin(trigger.clone()) else {
                panic!("the program produced no frame");
            };
            session.clear();
            dialog.prompt.unwrap_or_default()
        };
        let mut strings = [[0u8; 16]; 4];
        strings[0][..9].copy_from_slice(b"Bardprobe");

        assert_eq!(prompt(&mut session), "deeds of ,");
        session.set_start_strings(Some(strings));
        assert_eq!(prompt(&mut session), "deeds of Bardprobe,");
        session.set_start_strings(None);
        assert_eq!(prompt(&mut session), "deeds of Bardprobe,");
    }

    /// Opcode 0x30 keeps the session cancel enable past the event end; without
    /// it the end clears the current value. Opcode 0x42 stays cleared either way.
    #[test]
    fn session_cancel_enable_survives_the_end_only_with_the_keep_opcode() {
        for (program, kept, desired) in [
            (vec![0x30, 0x1D, 0x00, 0x80, 0x23, 0x21], true, true),
            (vec![0x1D, 0x00, 0x80, 0x23, 0x21], false, true),
            (vec![0x30, 0x42, 0x1D, 0x00, 0x80, 0x23, 0x21], false, false),
        ] {
            let (mut session, trigger) = session_with_program(program);
            assert!(matches!(session.begin(trigger), Ok(Begin::Frame(_))));
            assert_eq!(session.cancel_enable().desired(), desired);
            session.clear();
            assert_eq!(session.cancel_enable().current(), kept);
        }
    }

    #[test]
    fn either_mode_word_returns_the_player_at_the_event_end() {
        let mut session = DialogSession::new(None, "Test".into());
        for (start, script, returns) in [
            (0x2000, 0, false),
            (8, 0x2002, false),
            (0x2001, 0, true),
            (0, 0x2003, true),
        ] {
            session.start_mode = start;
            session.secondary_flags = script;
            assert_eq!(session.returns_player_at_end(), returns);
        }
    }

    #[test]
    fn a_viewer_move_turns_the_drawn_player_only_at_the_drawn_position() {
        let session = DialogSession::new(None, "Test".into());
        assert!(session.turn_drawn_self(1.0, 2.0, 7).is_none(), "not drawn");
        let mut pose = crate::state::Position::default();
        pose.pos.x = 1.0;
        pose.pos.y = 2.0;
        session.set_drawn_self(pose);
        assert!(session.turn_drawn_self(5.0, 2.0, 7).is_none(), "elsewhere");
        assert!(session.turn_drawn_self(1.0, 2.0, 0).is_none(), "no turn");
        let turned = session.turn_drawn_self(1.0, 2.0, 7).expect("a turn");
        assert_eq!((turned.pos, turned.heading), (pose.pos, 7));
        assert_eq!(session.drawn_self(), Some(turned));
    }

    /// 0x052 case 0 enables cancellation with no event active, and a 0x38
    /// local-mode write or a live server event blocks it.
    #[test]
    fn release_enables_cancel_outside_events_and_honours_the_block_flag() {
        let mut session = DialogSession::new(None, "Test".into());
        assert!(!session.cancel_enable().current());
        session.release_cancel();
        assert!(session.cancel_enable().current());

        let mut session = DialogSession::new(None, "Test".into());
        session.secondary_flags = 0x2003;
        session.release_cancel();
        assert!(!session.cancel_enable().current());

        let (mut session, trigger) = session_with_program(vec![0x1D, 0x00, 0x80, 0x23, 0x21]);
        assert!(matches!(session.begin(trigger), Ok(Begin::Frame(_))));
        session.request_interaction();
        session.release_cancel();
        assert!(!session.cancel_enable().current(), "server event blocks");

        session.reset_cancel_enable();
        assert!(!session.cancel_enable().desired());
    }

    /// Retail's auto-prompt frames (the `7F 34/35/36 NN` continue-prompt code,
    /// research/cexi-docs/dialog/format.md) dismiss themselves on the session
    /// clock after NN seconds, exactly like a key press: the Bastok intro
    /// narration advances with no player input, while the manual line that
    /// follows it still waits for one.
    /// The timed codes are an unverified lead (research/cexi-docs); no trial paired them.
    #[test]
    fn auto_prompt_frames_advance_on_the_session_clock() {
        use crate::test_support::NPC;
        const EVENT: u16 = 503;
        use crate::test_support::ZONE;

        fn session_with(entries: &[&[u8]]) -> (DialogSession, EventTrigger) {
            let block = ffxi_dat::event_dat::EventBlock {
                actor: NPC,
                event_ids: vec![EVENT],
                event_offsets: vec![0],
                references: vec![0, 1],
                // Two chat lines, each gated on MESWAIT.
                event_data: vec![0x1D, 0x00, 0x80, 0x23, 0x1D, 0x01, 0x80, 0x23, 0x21],
            };
            let mut session = DialogSession::new(None, "Test".into());
            session.loaded_event_zone = Some(ZONE);
            session.loaded_string_zone = Some(ZONE);
            session.event_dat = Some(Arc::new(EventDat {
                blocks: vec![block],
            }));
            session.strings = Some(StringDat::parse(&synth_dat(entries)).unwrap());
            let trigger = EventTrigger {
                mode: 0,
                event_zone: ZONE,
                table_id: ZONE,
                unique_no: NPC,
                act_index: 54,
                event_id: EVENT,
                params: vec![],
                npc_name: None,
            };
            (session, trigger)
        }

        let (mut session, trigger) =
            session_with(&[b"narration line\x7f\x34\x05\x00", b"npc line\x7f\x31\x00"]);
        let Begin::Frame(dialog) = session.begin_ready(trigger).unwrap() else {
            panic!("the narration should open on a frame");
        };
        assert_eq!(dialog.auto_advance, Some(5));

        assert!(
            matches!(session.tick(2.0), Advance::Waiting),
            "3 s of the 5 s remain"
        );
        assert!(
            matches!(session.tick(3.0), Advance::Waiting),
            "the auto line dismisses itself at 5 s"
        );
        let Advance::Frame(dialog) = session.tick(0.0) else {
            panic!("the next tick runs on to the npc line");
        };
        assert_eq!(dialog.auto_advance, None, "the npc line is manual");
        assert!(
            matches!(session.tick(100.0), Advance::Waiting),
            "a manual frame outlives any tick"
        );
        assert!(matches!(session.advance(Some(0)), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        assert!(
            matches!(session.tick(0.0), Advance::Ended { .. }),
            "the player's key press ends the event"
        );

        // A line with no continue-prompt code closes at the next tick, and the
        // tick after it runs on.
        let (mut session, trigger) = session_with(&[b"menu preface\x00", b"npc line\x7f\x31\x00"]);
        let Begin::Frame(dialog) = session.begin_ready(trigger).unwrap() else {
            panic!("the unprompted line should open on a frame");
        };
        assert_eq!(dialog.auto_advance, Some(0));
        assert!(matches!(session.tick(0.02), Advance::Waiting));
        let Advance::Frame(dialog) = session.tick(0.02) else {
            panic!("the unprompted line must not hold for input");
        };
        assert_eq!(dialog.auto_advance, None, "the npc line is manual");
    }

    fn segment_session(entries: &[&[u8]]) -> (DialogSession, EventTrigger) {
        use crate::test_support::{NPC, ZONE};
        const EVENT: u16 = 503;
        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![0, 1],
            // Two chat lines, each gated on MESWAIT.
            event_data: vec![0x1D, 0x00, 0x80, 0x23, 0x1D, 0x01, 0x80, 0x23, 0x21],
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(entries)).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 54,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        (session, trigger)
    }

    /// A timed code in the middle of an entry shows part A, ignores a confirm,
    /// then appends part B below it and waits for a confirm (docs/event-prompt-
    /// codes-research-20261202.md). The chat log takes only the appended part.
    #[test]
    fn a_mid_entry_timed_code_appends_the_next_segment() {
        let (mut session, trigger) = segment_session(&[
            b"Part A\x7f\x36\x02\x07Part B\x7f\x31\x00",
            b"npc line\x7f\x31\x00",
        ]);
        let Begin::Frame(dialog) = session.begin_ready(trigger).unwrap() else {
            panic!("the entry should open on a frame");
        };
        assert_eq!(dialog.prompt.as_deref(), Some("Part A"));
        assert_eq!(dialog.auto_advance, Some(2));
        assert!(matches!(session.confirm_segment(), Some(Advance::Waiting)));
        assert!(matches!(session.tick(1.0), Advance::Waiting));
        let Advance::Frame(dialog) = session.tick(1.0) else {
            panic!("the second segment should follow the timer");
        };
        assert_eq!(dialog.prompt.as_deref(), Some("Part A\nPart B"));
        assert_eq!(
            &dialog.prompt.as_deref().unwrap()[dialog.appended_from as usize..],
            "Part B"
        );
        assert_eq!(dialog.auto_advance, None);
        assert!(matches!(session.tick(100.0), Advance::Waiting));
        assert!(
            session.confirm_segment().is_none(),
            "the last segment's confirm is the script's"
        );
    }

    /// The status and article codes of GM Home messages 7481 and 7483 print
    /// the install's words, as the reference does with no event parameters.
    #[test]
    fn installed_status_and_literal_codes_print_their_names() {
        let Some(dir) = std::env::var_os("FFXI_DAT_PATH") else {
            return;
        };
        let root = DatRoot::open(dir).expect("install");
        let items = ItemWording::new(Some(Arc::new(root)));
        let entries: [&[u8]; 3] = [
            b"status_noun=1{\x01\x05\x13\x82\x81\x80\x80},status_adj=1{\x01\x05\x14\x82\x81\x80\x80}",
            b"{\x01\x01\x01 \x01\x05 \x82\x80\x81\x80}",
            b"{\x01\x01\x02 \x01\x05 \x82\x80\x81\x80}",
        ];
        let strings = StringDat::parse(&synth_dat(&entries)).unwrap();
        let shown =
            |index: usize| substitute_entity_names(strings.text(index).unwrap(), &[], &items);
        assert_eq!(shown(0), "status_noun=1{KO},status_adj=1{KO'd}");
        assert_eq!(shown(1), "{a console}");
        assert_eq!(shown(2), "{the console}");
    }

    /// Only a message's first segment carries the speaker name in the log,
    /// whether the next one appends or follows a clear. The first entry is the
    /// bytes of Western Adoulin message 10604.
    #[test]
    fn a_later_segment_continues_its_message() {
        for (entry, clears) in [
            (
                &b"But before that...\x7f\x36\x02\x07My stomach-womach demands recompense!\x7f\x31\x00\x07"[..],
                false,
            ),
            (&b"Part A\x7f\x33\x07Part B\x7f\x31\x00"[..], true),
        ] {
            let (mut session, trigger) = segment_session(&[entry, b"npc line\x7f\x31\x00"]);
            let Begin::Frame(dialog) = session.begin_ready(trigger).unwrap() else {
                panic!("the entry should open on a frame");
            };
            assert!(!dialog.continues_message);
            let next = if clears {
                session.confirm_segment()
            } else {
                Some(session.tick(2.0))
            };
            let Some(Advance::Frame(dialog)) = next else {
                panic!("the second segment should follow");
            };
            assert!(dialog.continues_message);
            assert_eq!(dialog.appended_from == 0, clears);
        }
    }

    /// A bare `7F 31` after a timed code ends the message with the timer, and
    /// a confirm cannot cut a `7F 34` or `7F 38` wait short.
    #[test]
    fn timed_segments_ignore_confirm_and_a_bare_confirm_code() {
        let (mut session, trigger) = segment_session(&[
            b"Incoming ship!\x7f\x34\x01\x7f\x31\x00",
            b"npc line\x7f\x31\x00",
        ]);
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Frame(_)
        ));
        assert!(matches!(session.confirm_segment(), Some(Advance::Waiting)));
        assert!(matches!(session.tick(0.5), Advance::Waiting));
        assert!(
            matches!(session.tick(0.5), Advance::Waiting),
            "the timer ends the line"
        );
        let Advance::Frame(dialog) = session.tick(0.0) else {
            panic!("the next line should follow without a confirm");
        };
        assert_eq!(dialog.prompt.as_deref(), Some("npc line"));

        // `7F 38 C8 00` is 200 ticks, not 200 seconds: 3 s is 180 ticks.
        let (mut session, trigger) =
            segment_session(&[b"Crystal line\x7f\x38\xc8\x00\x00", b"npc line\x7f\x31\x00"]);
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Frame(_)
        ));
        assert!(matches!(session.confirm_segment(), Some(Advance::Waiting)));
        assert!(matches!(session.tick(3.0), Advance::Waiting));
        assert!(
            matches!(session.tick(0.3), Advance::Waiting),
            "18 more ticks: 2 left"
        );
        assert!(
            matches!(session.tick(0.04), Advance::Waiting),
            "2 ticks end the wait"
        );
        assert!(matches!(session.tick(0.0), Advance::Frame(_)));
    }

    /// `7F 35 NN` accepts a confirm and a prompt-less line accepts one too.
    #[test]
    fn a_7f_35_segment_accepts_confirm() {
        let (mut session, trigger) = segment_session(&[b"Hmm.\x7f\x35\x05\x00"]);
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Frame(_)
        ));
        assert!(session.confirm_segment().is_none());
    }

    /// With the 0xB4 case 5 flag on, each update confirms the frame that is
    /// up, but a timed segment without skip still ignores it, and the event's
    /// end clears the flag.
    #[test]
    fn auto_confirm_confirms_each_update_through_the_gate() {
        let (mut session, trigger) = segment_session(&[
            b"Part A\x7f\x36\x02\x07Part B\x7f\x31\x00",
            b"npc line\x7f\x31\x00",
        ]);
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Frame(_)
        ));
        let kept = session.take_session_cues(vec![
            EventCue::AutoConfirm { on: true },
            EventCue::LocalMode { mode: 1 },
        ]);
        assert_eq!(kept, [EventCue::LocalMode { mode: 1 }]);
        assert!(session.auto_confirm);
        assert!(
            matches!(session.tick(0.5), Advance::Waiting),
            "the timed segment ignores the flag"
        );
        let Advance::Frame(dialog) = session.tick(2.0) else {
            panic!("the timer shows the second segment");
        };
        assert_eq!(dialog.prompt.as_deref(), Some("Part A\nPart B"));
        assert!(
            matches!(session.tick(0.0), Advance::Waiting | Advance::Frame(_)),
            "the last segment's confirm reaches the script"
        );
        session.take_session_cues(vec![EventCue::AutoConfirm { on: false }]);
        assert!(!session.auto_confirm);
        session.take_session_cues(vec![EventCue::AutoConfirm { on: true }]);
        session.finish();
        assert!(!session.auto_confirm, "the event end clears the flag");
    }

    /// Reference observation (docs/event36-timed-message-span-implement-084c-w349-20261225.json):
    /// messages of 180, 240 and 360 ticks hold their MESWAIT for 91, 121 and
    /// 181 updates. Each 34 ms update takes two ticks and drops the other
    /// 0.04, and the script goes on in the update after the timer ends.
    #[test]
    fn a_timed_message_takes_two_ticks_from_each_event_update() {
        let period = crate::session::EVENT_TICK_PERIOD.as_secs_f32();
        for ticks in [180u16, 200, 240, 360] {
            let [low, high] = ticks.to_le_bytes();
            let line = [&b"Narration\x7f\x38"[..], &[low, high, 0]].concat();
            let (mut session, trigger) =
                segment_session(&[line.as_slice(), b"npc line\x7f\x31\x00"]);
            assert!(matches!(
                session.begin_ready(trigger).unwrap(),
                Begin::Frame(_)
            ));
            let updates = (1..=400)
                .find(|_| matches!(session.tick(period), Advance::Frame(_)))
                .expect("the timed message must end");
            assert_eq!(updates, u32::from(ticks) / 2 + 1, "{ticks} ticks");
        }
    }

    /// Each update takes the whole sixtieths of its frame time, at least one.
    #[test]
    fn the_timer_takes_at_least_one_tick_per_update() {
        let (mut session, trigger) =
            segment_session(&[b"Zero\x7f\x34\x00\x00", b"npc line\x7f\x31\x00"]);
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Frame(_)
        ));
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Frame(_)));
    }

    /// A manual frame's clock is never armed: ticking it for far longer than
    /// any authored auto-advance leaves the frame up.
    #[test]
    fn manual_frames_never_advance_on_the_session_clock() {
        use crate::test_support::NPC;
        const EVENT: u16 = 503;
        use crate::test_support::ZONE;
        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![0],
            event_data: vec![0x1D, 0x00, 0x80, 0x23, 0x21],
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"npc line\x7f\x31\x00"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 54,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        let Begin::Frame(dialog) = session.begin_ready(trigger).unwrap() else {
            panic!("the manual line should open on a frame");
        };
        assert_eq!(dialog.auto_advance, None);
        for _ in 0..10 {
            assert!(matches!(session.tick(60.0), Advance::Waiting));
        }
        assert!(session.active_end().is_some(), "the frame is still up");
    }

    /// Event 503's map beat (master +045D9..+04606): the coupon line parks on its MESWAIT
    /// with the map open, and CLOSE_MAP only runs after dismissal. The up→down edge detector
    /// must fire exactly once — on the step that dismisses the parked frame into a timed hold —
    /// and not again while the scene stays parked: ticks parked with the frame still up also
    /// report Waiting, so a plain Advance::Waiting cannot carry this signal.
    /// refs[0] is the string index; refs[1] a long WAIT in 1/60s units so the
    /// post-dismissal hold outlives every tick this test runs.
    #[test]
    fn message_closed_fires_exactly_once_per_up_down_transition() {
        use crate::test_support::NPC;
        const EVENT: u16 = 503;
        use crate::test_support::ZONE;

        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![900, 60 * 100],
            event_data: vec![
                0x1D, 0x00, 0x80, // MESSAGE refs[0]
                0x23, // MESWAIT
                0x1C, 0x01, 0x80, // WAIT refs[1] (timed hold after dismissal)
                0x21, // END
                      // research/XiEvents/OpCodes/0x001D.md
            ],
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 54,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };

        let Begin::Frame(_dialog) = session.begin_ready(trigger).unwrap() else {
            panic!("the program produced no first frame");
        };
        assert!(
            !session.take_frame_closed(),
            "the first frame syncs the detector; no close before any dismissal"
        );
        assert!(!session.menu_displayed(), "a message frame is not a menu");

        for _ in 0..3 {
            let Advance::Waiting = session.tick(1.0 / 60.0) else {
                panic!("parked tick should wait");
            };
            assert!(
                !session.take_frame_closed(),
                "parked on the MESWAIT with the frame still displayed: ticks must not fire the detector"
            );
        }

        let Advance::Waiting = session.advance(None) else {
            panic!("dismissal should park on the hold");
        };
        assert!(
            session.take_frame_closed(),
            "the box hides and the scene parks on its timed WAIT — exactly one fire"
        );

        for _ in 0..3 {
            let Advance::Waiting = session.tick(1.0 / 60.0) else {
                panic!("parked tick should wait");
            };
            assert!(!session.take_frame_closed(), "no re-fire while parked");
        }
    }

    /// The menu half of the same rule: answering a choice frame closes it, so the box must
    /// hide exactly as a dismissed message does. Before this, only MESWAIT frames raised the
    /// flag the detector reads, so an answered menu produced no up→down edge and stayed on
    /// screen for the rest of the event — the chocobo rental's "Do you wish to rent a
    /// chocobo?" sat over the whole rental cutscene.
    /// refs[0] is the string index; refs[1] a long WAIT so the post-answer hold
    /// outlives every tick this test runs.
    #[test]
    fn answering_a_menu_closes_its_frame() {
        use crate::test_support::NPC;
        const EVENT: u16 = 503;
        use crate::test_support::ZONE;

        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![900, 60 * 100],
            event_data: vec![
                0x24, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, // QUERY refs[0], default 0
                0x25, // QUERYWAIT
                0x1C, 0x01, 0x80, // WAIT refs[1] (timed hold after the answer)
                0x21, // END
                      // research/XiEvents/OpCodes/0x0024.md
            ],
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 54,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };

        let Begin::Frame(_menu) = session.begin_ready(trigger).unwrap() else {
            panic!("the program produced no menu frame");
        };
        assert!(!session.take_frame_closed(), "no close before any answer");
        assert!(session.menu_displayed(), "the menu waits on its choice");

        for _ in 0..3 {
            let Advance::Waiting = session.tick(1.0 / 60.0) else {
                panic!("parked tick should wait");
            };
            assert!(
                !session.take_frame_closed(),
                "parked on the QUERYWAIT with the menu still displayed: ticks must not fire the detector"
            );
        }

        let Advance::Waiting = session.advance(Some(0)) else {
            panic!("the answer should park on the hold");
        };
        assert!(
            session.take_frame_closed(),
            "the answer closes the menu and parks on the timed WAIT — exactly one fire"
        );
        assert!(
            !session.menu_displayed(),
            "an answered menu no longer waits"
        );

        for _ in 0..3 {
            let Advance::Waiting = session.tick(1.0 / 60.0) else {
                panic!("parked tick should wait");
            };
            assert!(!session.take_frame_closed(), "no re-fire while parked");
        }
    }

    /// A minimal DAT root that resolves `dat_id` to ROM/21/39.DAT, which holds
    /// one scheduler chunk named `tag`: a single zero-delay stage of duration
    /// `frames`, so the authored end frame is exactly `frames`.
    fn motion_dat_root(dat_id: u32, tag: [u8; 4], frames: u16) -> (tempfile::TempDir, DatRoot) {
        let dir = tempfile::tempdir().unwrap();
        // VTABLE.DAT: byte[file_id] is the ROM index that claims it.
        // ffxi-dat/src/vtable.rs
        let mut vtable = vec![0u8; dat_id as usize + 1];
        vtable[dat_id as usize] = 1;
        std::fs::write(dir.path().join("VTABLE.DAT"), &vtable).unwrap();
        // FTABLE.DAT: one u16 word per file id, dir << 7 | file.
        // ffxi-dat/src/ftable.rs
        let mut ftable = vec![0u16; dat_id as usize + 1];
        ftable[dat_id as usize] = (21u16) << 7 | 39;
        std::fs::write(
            dir.path().join("FTABLE.DAT"),
            ftable
                .iter()
                .flat_map(|w| w.to_le_bytes())
                .collect::<Vec<_>>(),
        )
        .unwrap();
        // Chunk: a 64-byte scheduler header whose section table points at one
        // stage, that stage (0x59 AnimationLock, delay 0, duration `frames`),
        // then the end-of-section opcode.
        // research/XiEvents/OpCodes/0x0059.md
        let mut body = vec![0u8; 64];
        // The section table measures offsets from the chunk header
        // (ffxi-dat/src/scheduler.rs effect_section_start), so the stage at body
        // offset 64 sits at raw 80.
        body[0x14..0x18].copy_from_slice(&80u32.to_le_bytes());
        body.extend([0x59, 0x02, 0x00, 0x00]); // stage opcode + length (8 bytes)
        body.extend(0u16.to_le_bytes()); // delay
        body.extend(frames.to_le_bytes()); // duration
                                           // Retail chunks are a 16-byte header plus a body on the same stride; the
                                           // walker (ffxi-dat/src/chunk.rs walk) reads the name and size word out of the first
                                           // eight bytes and starts the body at offset 16, so the header's remaining
                                           // eight bytes must be written even though they are zero.
        const CHUNK_STRIDE: usize = 16;
        let total = CHUNK_STRIDE + body.len();
        let padded = total.div_ceil(CHUNK_STRIDE) * CHUNK_STRIDE;
        let mut chunk = Vec::with_capacity(padded);
        chunk.extend_from_slice(&tag);
        chunk.extend_from_slice(
            &(((padded / CHUNK_STRIDE) as u32) << 7 | ffxi_dat::ChunkKind::Scheduler as u32)
                .to_le_bytes(),
        );
        chunk.resize(CHUNK_STRIDE, 0);
        chunk.extend(body);
        chunk.resize(padded, 0);
        let rom = dir.path().join("ROM").join("21");
        std::fs::create_dir_all(&rom).unwrap();
        std::fs::write(rom.join("39.DAT"), &chunk).unwrap();
        let root = DatRoot::open(dir.path()).unwrap();
        (dir, root)
    }

    #[test]
    fn extscheduler_hold_parks_until_the_renderer_reports_done() {
        use crate::test_support::NPC;
        const EVENT: u16 = 503;
        use crate::test_support::ZONE;
        const KEY: [u8; 4] = *b"abcd";
        // 0x5B file operand 5 -> band 0 -> dat id 32109.
        // research/XiEvents/OpCodes/0x005B.md
        let (dat_id, frames) = (32_109u32, 60u16);
        let (_dir, root) = motion_dat_root(dat_id, KEY, frames);
        let mut program = vec![0x5B];
        program.extend(0x8000u16.to_le_bytes()); // file @1 -> references[0]
        program.extend(NPC.to_le_bytes()); // actor1 @3
        program.extend(0u32.to_le_bytes()); // actor2 @7
        program.extend(KEY); // key @11
        program.push(0x53); // WAITSCHEDULOR @15
        program.extend(NPC.to_le_bytes()); // actor1 @16
        program.extend(0u32.to_le_bytes()); // actor2 @20
        program.extend(KEY); // key @24
        program.push(0x21); // END @28
                            // research/XiEvents/OpCodes/0x005B.md
        let block = selected_event(NPC, EVENT, program, vec![5]);
        let mut session = DialogSession::new(Some(Arc::new(root)), "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        // The 0x5B gate loads only for entity Type {1,2,7,8}; feed the NPC's
        // Type the way a 0x0E CHAR_NPC would, under its target index (the
        // server id's low 10 bits, retail's GetActorIndex).
        // research/XiEvents/OpCodes/0x005B.md
        // Partial contract: docs/reference-citation-events-dialog-contracts.json.
        session.note_entity_type(NPC, (NPC & 1023) as u16, 2);
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
        // The cold motion file is ready three loader updates after the
        // request; the cue leaves when the load advances.
        for _ in 0..2 {
            assert!(matches!(session.tick(0.5), Advance::Waiting));
            assert!(take_scene_cues(&mut session).is_empty());
        }
        assert!(matches!(session.tick(0.5), Advance::Waiting));
        let cues = take_scene_cues(&mut session);
        let [ResolvedCue::Scene(CutsceneCue::ExtScheduler {
            motion, actor, key, ..
        })] = cues.as_slice()
        else {
            panic!("expected the ExtScheduler cue");
        };
        assert_eq!(
            *motion,
            Some(kuluu_snapshot::ExtSchedulerMotion::Event(dat_id))
        );
        assert_eq!(*actor, CutsceneActor::Entity { server_id: NPC });
        assert_eq!(*key, KEY);
        assert!(
            matches!(session.tick(0.5), Advance::Waiting),
            "the hold parks on the renderer's finish report; its deadline is the 60-frame = one-second DAT length plus the render grace"
        );
        let entry = session.pending_motion_holds.values().next().unwrap();
        assert_eq!(
            entry.3,
            std::time::Duration::from_secs(1) + MOTION_HOLD_RENDER_GRACE
        );
        session.motion_done(CutsceneActor::Entity { server_id: NPC }, KEY);
        assert!(matches!(session.tick(0.6), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Ended { .. }));
    }

    #[test]
    fn zone_scheduler_hold_parks_until_the_renderer_reports_done() {
        use crate::test_support::NPC;
        const EVENT: u16 = 503;
        use crate::test_support::ZONE;
        const KEY: [u8; 4] = *b"mov1";
        let frames = 60u16;
        let (_dir, root) = motion_dat_root(
            ffxi_dat::zone_dat::zone_id_to_mzb_file_id(ZONE).expect("zone 248"),
            KEY,
            frames,
        );
        let mut program = vec![0x2D];
        program.extend(NPC.to_le_bytes()); // actor1 @1
        program.extend(0u32.to_le_bytes()); // actor2 @5
        program.extend(KEY); // key @9
        program.push(0x54); // WAITMAPSCHEDULOR @13
        program.extend(0u32.to_le_bytes()); // actor1 @14 (retail's guard only, unverified)
        program.extend(0u32.to_le_bytes()); // actor2 @18
        program.extend(KEY); // key @22
        program.push(0x21); // END @26
                            // research/XiEvents/OpCodes/0x002D.md
        let block = selected_event(NPC, EVENT, program, vec![]);
        let mut session = DialogSession::new(Some(Arc::new(root)), "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
        let cues = take_scene_cues(&mut session);
        let [ResolvedCue::Scene(CutsceneCue::ZoneScheduler { key, actor, .. })] = cues.as_slice()
        else {
            panic!("expected the ZoneScheduler cue: {cues:?}");
        };
        assert_eq!(*key, KEY);
        assert_eq!(*actor, CutsceneActor::Entity { server_id: NPC });
        assert!(
            matches!(session.tick(0.5), Advance::Waiting),
            "the hold parks on the renderer's finish report; its deadline is the 60-frame = one-second DAT length plus the render grace"
        );
        let entry = session.pending_motion_holds.values().next().unwrap();
        assert_eq!(
            entry.3,
            std::time::Duration::from_secs(1) + MOTION_HOLD_RENDER_GRACE
        );
        // A report that lands after the authored length on wall time still releases the hold.
        let entry = session.pending_motion_holds.values_mut().next().unwrap();
        entry.2 -= std::time::Duration::from_millis(1500);
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        assert_eq!(
            session.pending_motion_holds.len(),
            1,
            "the sweep keeps the hold"
        );
        session.motion_done(CutsceneActor::Entity { server_id: NPC }, KEY);
        assert!(matches!(session.tick(0.6), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Ended { .. }));
    }

    /// An event whose tables come from a redirected id still plays zone routines out of the
    /// zone it runs in, on the first update and on each later one.
    #[test]
    fn a_redirected_event_keeps_its_own_zone_for_zone_routines() {
        use crate::test_support::{NPC, ZONE};
        const EVENT: u16 = 503;
        const KEY: [u8; 4] = *b"mov1";
        let table_id = event_table_id(ZONE, 0);
        assert_ne!(table_id, ZONE);
        let (_dir, root) = motion_dat_root(
            ffxi_dat::zone_dat::zone_id_to_mzb_file_id(ZONE).expect("zone 248"),
            KEY,
            60,
        );
        let zone_routine = |op: u8| {
            let mut data = vec![op];
            data.extend(NPC.to_le_bytes());
            data.extend(0u32.to_le_bytes());
            data.extend(KEY);
            data
        };
        let program = [
            vec![0x58], // YIELD: the 0x2D runs on a later update
            zone_routine(0x2D),
            zone_routine(0x54),
            vec![0x21],
        ]
        .concat();
        let mut session = DialogSession::new(Some(Arc::new(root)), "Test".into());
        session.loaded_event_zone = Some(table_id);
        session.loaded_string_zone = Some(table_id);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![selected_event(NPC, EVENT, program, vec![])],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let begin = session.begin_ready(EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id,
            unique_no: NPC,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        });
        assert!(matches!(begin, Ok(Begin::Waiting)));
        let mut cues = take_scene_cues(&mut session);
        for _ in 0..3 {
            assert!(matches!(session.tick(0.1), Advance::Waiting));
            cues.extend(take_scene_cues(&mut session));
        }
        assert!(
            matches!(
                cues.as_slice(),
                [ResolvedCue::Scene(CutsceneCue::ZoneScheduler {
                    zone_id: ZONE,
                    ..
                })]
            ),
            "{cues:?}"
        );
        let hold = session.pending_motion_holds.values().next().unwrap();
        assert_eq!(
            hold.3,
            std::time::Duration::from_secs(1) + MOTION_HOLD_RENDER_GRACE,
            "the hold takes the length of the zone's own routine"
        );
        let Advance::Ended { error, .. } = session.stall(StallReason::NoOpcodeCanAdvance) else {
            panic!("a stall ends the event");
        };
        let line = error.expect("a stall line");
        assert!(line.contains(&format!("in zone {ZONE} ")), "{line}");
    }

    /// A 0x51 on another actor stops the zone routine a 0x2D armed: the
    /// pending hold goes, the renderer gets a stop of that routine on the
    /// actor the 0x2D cue played it on, and the 0x54 behind it runs on
    /// (docs/reference-citation-events-vm2-contracts.json).
    #[test]
    fn zone_scheduler_stop_releases_the_hold_and_stops_the_routine_where_it_plays() {
        use crate::test_support::NPC;
        use crate::test_support::ZONE;
        const EVENT: u16 = 503;
        const KEY: [u8; 4] = *b"hshi";
        let (_dir, root) = motion_dat_root(
            ffxi_dat::zone_dat::zone_id_to_mzb_file_id(ZONE).expect("zone 248"),
            KEY,
            60,
        );
        let routine_op = |op: u8, actor1: u32, actor2: u32| {
            let mut data = vec![op];
            data.extend(actor1.to_le_bytes());
            data.extend(actor2.to_le_bytes());
            data.extend(KEY);
            data
        };
        let player = ActorLookup::LOCAL_PLAYER.0;
        let entity = ActorLookup::EVENT_ENTITY.0;
        let program = [
            routine_op(0x2D, NPC, 0),
            vec![0x58], // YIELD: the 0x51 runs on the next tick
            routine_op(0x51, player, entity),
            routine_op(0x54, 0, 0),
            vec![0x21],
        ]
        .concat();
        let block = selected_event(NPC, EVENT, program, vec![]);
        let mut session = DialogSession::new(Some(Arc::new(root)), "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
        let cues = take_scene_cues(&mut session);
        assert!(
            matches!(
                cues.as_slice(),
                [ResolvedCue::Scene(CutsceneCue::ZoneScheduler { .. })]
            ),
            "{cues:?}"
        );
        assert_eq!(session.pending_motion_holds.len(), 1);
        let mut stops = Vec::new();
        let mut ended = false;
        for _ in 0..4 {
            let advance = session.tick(0.1);
            stops.extend(take_scene_cues(&mut session));
            if matches!(advance, Advance::Ended { .. }) {
                ended = true;
                break;
            }
        }
        assert!(ended, "the 0x54 does not wait on the stopped routine");
        assert!(session.pending_motion_holds.is_empty());
        assert_eq!(
            stops,
            [ResolvedCue::Scene(CutsceneCue::ActorStopAction {
                actor: CutsceneActor::Entity { server_id: NPC },
                key: Some(KEY),
            })],
            "the stop names the 0x2D actor, not the player the 0x51 names"
        );
    }

    #[test]
    fn retired_tasks_keep_the_session_active_without_a_liveness_timeout() {
        let mut session = schedulor_session(vec![0]);
        assert!(matches!(
            session.begin(schedulor_trigger()).unwrap(),
            Begin::Waiting
        ));
        for _ in 0..3 {
            session.age_liveness_for_test(std::time::Duration::from_secs(3600));
            assert!(matches!(session.tick(3600.0), Advance::Waiting));
            assert!(session.active_end().is_some());
            assert!(!session.completion_is_prepared());
            assert!(session.take_scene_actions().is_empty());
        }
        session.clear();
        assert!(session.active_end().is_none());
        assert!(session.runner.is_none());
    }

    /// Drains the cues without the participant cues that every begin emits.
    fn take_scene_cues(session: &mut DialogSession) -> Vec<ResolvedCue> {
        session
            .take_cues()
            .into_iter()
            .filter(|cue| {
                !matches!(
                    cue,
                    ResolvedCue::Scene(CutsceneCue::EventParticipant { .. })
                )
            })
            .collect()
    }

    fn schedulor_session(program: Vec<u8>) -> DialogSession {
        use crate::test_support::NPC;
        const EVENT: u16 = 503;
        use crate::test_support::ZONE;
        let block = selected_event(NPC, EVENT, program, vec![]);
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test\x7f\x31"])).unwrap());
        session
    }

    fn schedulor_trigger() -> EventTrigger {
        use crate::test_support::NPC;
        const EVENT: u16 = 503;
        use crate::test_support::ZONE;
        EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        }
    }

    /// 0x2C names a routine in the actor's model DAT, which the session does
    /// not open: its 0x53 parks on the pending hold until the renderer's finish
    /// report, no matter how much host clock elapses.
    /// research/XiEvents/OpCodes/0x002C.md
    #[test]
    fn schedulor_hold_parks_until_the_renderer_reports_done() {
        use crate::test_support::NPC;
        const KEY: [u8; 4] = *b"kue0";
        let mut program = vec![0x2C];
        program.extend(NPC.to_le_bytes()); // actor1 @1
        program.extend(0u32.to_le_bytes()); // actor2 @5
        program.extend(KEY); // key @9
        program.push(0x53); // WAITSCHEDULOR @13
        program.extend(NPC.to_le_bytes()); // actor1 @14
        program.extend(0u32.to_le_bytes()); // actor2 @18
        program.extend(KEY); // key @22
        program.push(0x21); // END @26
                            // research/XiEvents/OpCodes/0x002C.md
        let mut session = schedulor_session(program);
        assert!(matches!(
            session.begin_ready(schedulor_trigger()).unwrap(),
            Begin::Waiting
        ));
        let cues = take_scene_cues(&mut session);
        let [ResolvedCue::Scene(CutsceneCue::ActorMotion { actor, key, .. })] = cues.as_slice()
        else {
            panic!("expected the ActorMotion cue: {cues:?}");
        };
        assert_eq!(*actor, CutsceneActor::Entity { server_id: NPC });
        assert_eq!(*key, KEY);
        assert!(
            matches!(session.tick(3600.0), Advance::Waiting),
            "the pending hold has no length: no ticking releases it"
        );
        session.motion_done(CutsceneActor::Entity { server_id: NPC }, KEY);
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        assert!(
            matches!(session.tick(0.0), Advance::Ended { .. }),
            "the renderer's finish report releases it; the 0x53 advances next tick"
        );
    }

    /// Event 758 stops each camera routine with 0x52 before it starts the next, so the stopped
    /// one is never reported. Its hold goes with the stop, and the 0x53 behind it runs on.
    #[test]
    fn a_stop_releases_the_hold_of_the_routine_it_kills() {
        use crate::test_support::NPC;
        const KEY: [u8; 4] = *b"kue0";
        let routine_op = |op: u8| {
            let mut data = vec![op];
            data.extend(NPC.to_le_bytes()); // actor1 @1
            data.extend(0u32.to_le_bytes()); // actor2 @5
            data.extend(KEY); // key @9
            data
        };
        let mut stop_all = vec![0x5F, 0x02]; // stops every routine, without a yield
        stop_all.extend(NPC.to_le_bytes()); // actor @2
        let mut kill_last = vec![0xC1];
        kill_last.extend(NPC.to_le_bytes()); // actor @1
        for stop in [routine_op(0x50), stop_all, kill_last] {
            let program = [
                routine_op(0x2C),
                vec![0x58], // YIELD: the stop runs on the next tick
                stop,
                routine_op(0x53),
                vec![0x21],
            ]
            .concat();
            let mut session = schedulor_session(program);
            // 0x5F 02 and 0xC1 emit nothing for an actor no 0x0E has published.
            session.note_entity_type(NPC, (NPC & 0xFFF) as u16, 2);
            assert!(matches!(
                session.begin_ready(schedulor_trigger()).unwrap(),
                Begin::Waiting
            ));
            assert_eq!(session.pending_motion_holds.len(), 1);
            let ended = (0..4).any(|_| matches!(session.tick(0.1), Advance::Ended { .. }));
            assert!(ended, "the 0x53 does not wait on the stopped routine");
            assert!(session.pending_motion_holds.is_empty());
        }
    }

    /// The gathering event 901 opens with 0x6E on the player and 0x99 after it
    /// (docs/gathering-event-emote-observations-20261215.json). The emote goes
    /// out with its cue actor, and the 0x99 parks until the renderer reports
    /// the emote routine's end.
    #[test]
    fn gathering_emote_parks_until_the_renderer_reports_its_routine() {
        use crate::test_support::{NPC, ZONE};
        const EVENT: u16 = 901;
        const LOGGING: u16 = 40;
        const PLAYER: u32 = 0x7FFF_FFF0;
        let mut program = vec![0x6E];
        program.extend(PLAYER.to_le_bytes()); // actor @1
        program.extend(0x8000u16.to_le_bytes()); // emote @5 -> references[0]
        program.push(0x99); // ANIMWAIT @7
        program.extend(PLAYER.to_le_bytes()); // actor @8
        program.push(0x21); // END @12
        let block = selected_event(NPC, EVENT, program, vec![u32::from(LOGGING)]);
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            event_id: EVENT,
            ..schedulor_trigger()
        };
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
        let cues = take_scene_cues(&mut session);
        let [ResolvedCue::Emote {
            wire,
            emote_id,
            param,
            ..
        }] = cues.as_slice()
        else {
            panic!("expected the Emote cue: {cues:?}");
        };
        assert_eq!(*wire, CutsceneActor::LocalPlayer);
        assert_eq!((*emote_id, *param), (LOGGING, 0));
        let (_, routine) = ffxi_vocab::emote_anim::emote_routine(LOGGING, 0).unwrap();
        assert!(
            matches!(session.tick(5.0), Advance::Waiting),
            "the 0x99 waits on the emote routine, not on a clock"
        );
        session.motion_done(CutsceneActor::LocalPlayer, routine);
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Ended { .. }));
    }

    /// Event 758's shape: 0x6E and 0x99 on the player, once per emote id.
    fn session_with_emotes(emotes: &[u16]) -> DialogSession {
        use crate::test_support::{NPC, ZONE};
        const EVENT: u16 = 758;
        const PLAYER: u32 = 0x7FFF_FFF0;
        let mut program = Vec::new();
        for index in 0..emotes.len() as u16 {
            program.push(0x6E);
            program.extend(PLAYER.to_le_bytes()); // actor @1
            program.extend((0x8000 | index).to_le_bytes()); // emote @5
            program.push(0x99); // ANIMWAIT
            program.extend(PLAYER.to_le_bytes()); // actor @1
        }
        program.push(0x21); // END
        let references = emotes.iter().map(|&id| u32::from(id)).collect();
        let block = selected_event(NPC, EVENT, program, references);
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        session.set_player_race(EMOTE_TEST_RACE);
        // No install is opened: the base names files that do not exist.
        session.set_emote_files(EmoteFiles(Arc::new([(EMOTE_TEST_RACE, 60_000)].into())));
        session
    }

    const EMOTE_TEST_RACE: u8 = 1;
    /// Emote 6 (/nod) and emote 7 share one file; emote 34 is in the next one.
    const NOD: u16 = 6;
    const SAME_FILE: u16 = 7;
    const OTHER_FILE: u16 = 34;

    fn begin_emote_event(session: &mut DialogSession) {
        let trigger = EventTrigger {
            event_id: 758,
            ..schedulor_trigger()
        };
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
    }

    fn sent_emotes(session: &mut DialogSession) -> Vec<u16> {
        take_scene_cues(session)
            .into_iter()
            .filter_map(|cue| match cue {
                ResolvedCue::Emote { emote_id, .. } => Some(emote_id),
                _ => None,
            })
            .collect()
    }

    /// Updates until the emote cue leaves. 0 is the update that ran the 0x6E.
    fn updates_until_sent(session: &mut DialogSession, emote: u16) -> u32 {
        for update in 0..8 {
            let sent = sent_emotes(session);
            if !sent.is_empty() {
                assert_eq!(sent, [emote]);
                return update;
            }
            assert!(matches!(session.tick(1.0 / 30.0), Advance::Waiting));
        }
        panic!("the emote cue never left");
    }

    fn report_emote(session: &mut DialogSession, emote: u16) {
        let (_, routine) = ffxi_vocab::emote_anim::emote_routine(emote, 0).unwrap();
        session.motion_done(CutsceneActor::LocalPlayer, routine);
    }

    #[test]
    fn a_cold_emote_file_sends_the_cue_three_updates_later() {
        let mut session = session_with_emotes(&[NOD]);
        begin_emote_event(&mut session);
        assert_eq!(updates_until_sent(&mut session, NOD), 3);
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        report_emote(&mut session, NOD);
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Ended { .. }));
    }

    #[test]
    fn a_resident_emote_file_sends_the_cue_at_once_and_a_second_file_loads() {
        let mut session = session_with_emotes(&[NOD, SAME_FILE, OTHER_FILE]);
        begin_emote_event(&mut session);
        assert_eq!(updates_until_sent(&mut session, NOD), 3);
        for (done, next, updates) in [(NOD, SAME_FILE, 0), (SAME_FILE, OTHER_FILE, 3)] {
            report_emote(&mut session, done);
            assert!(matches!(session.tick(1.0 / 30.0), Advance::Waiting));
            assert_eq!(updates_until_sent(&mut session, next), updates);
        }
    }

    #[test]
    fn a_zone_change_makes_the_emote_file_cold_again() {
        let mut session = session_with_emotes(&[NOD]);
        begin_emote_event(&mut session);
        assert_eq!(updates_until_sent(&mut session, NOD), 3);
        session.finish();
        begin_emote_event(&mut session);
        assert_eq!(updates_until_sent(&mut session, NOD), 0);
        session.finish();
        session.drop_event_motions();
        begin_emote_event(&mut session);
        assert_eq!(updates_until_sent(&mut session, NOD), 3);
    }

    /// A file that does not read gives no renderer report: the cue still
    /// leaves, and the hold deadline ends the 0x99.
    #[test]
    fn a_missing_emote_file_does_not_hold_the_event() {
        let mut session = session_with_emotes(&[NOD]);
        begin_emote_event(&mut session);
        assert_eq!(updates_until_sent(&mut session, NOD), 3);
        let hold = session.pending_motion_holds.values_mut().next().unwrap();
        hold.2 -= hold.3 + std::time::Duration::from_millis(1);
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Ended { .. }));
    }

    /// An install that names no emote files leaves the cue on its old timing.
    #[test]
    fn an_emote_with_no_known_file_is_sent_at_once() {
        let mut session = session_with_emotes(&[NOD]);
        session.set_emote_files(EmoteFiles::default());
        begin_emote_event(&mut session);
        assert_eq!(updates_until_sent(&mut session, NOD), 0);
    }

    /// Event 758's yaw and turn check on the event entity, run up to the 0x76.
    fn session_at_a_turn_check(heading: u32) -> DialogSession {
        use crate::test_support::{NPC, ZONE};
        const EVENT: u16 = 758;
        let mut program = vec![0x4B];
        program.extend(ActorLookup::EVENT_ENTITY.0.to_le_bytes()); // actor @1
        program.extend(0x8000u16.to_le_bytes()); // heading @5 -> references[0]
        program.push(0x76); // TURNCHECK @7
        program.extend(ActorLookup::EVENT_ENTITY.0.to_le_bytes()); // actor @8
        program.push(0x21); // END @12
        let block = selected_event(NPC, EVENT, program, vec![heading]);
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            event_id: EVENT,
            ..schedulor_trigger()
        };
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
        session
    }

    #[test]
    fn a_yaw_parks_the_turn_check_until_the_renderer_reports_the_turn() {
        use crate::test_support::NPC;
        const HEADING: u32 = 2700;
        let mut session = session_at_a_turn_check(HEADING);
        let cues = take_scene_cues(&mut session);
        let [ResolvedCue::Scene(CutsceneCue::ActorTurn { actor, heading })] = cues.as_slice()
        else {
            panic!("expected the ActorTurn cue: {cues:?}");
        };
        assert_eq!(*actor, CutsceneActor::Entity { server_id: NPC });
        assert_eq!(*heading, HEADING as i32);
        assert!(
            matches!(session.tick(1.0), Advance::Waiting),
            "0x76 waits on the turn report, not on a clock"
        );
        session.motion_done(*actor, ffxi_event::TURN_HOLD_KEY);
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Ended { .. }));
    }

    /// A session with no renderer, or a turn the renderer never reports: the hold ages out on its
    /// deadline, so the event still finishes.
    #[test]
    fn a_turn_check_with_no_report_ends_on_the_hold_deadline() {
        let mut session = session_at_a_turn_check(2700);
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        let hold = session.pending_motion_holds.values_mut().next().unwrap();
        assert_eq!(
            hold.3,
            std::time::Duration::from_secs(1) + MOTION_HOLD_RENDER_GRACE
        );
        hold.2 -= hold.3 + std::time::Duration::from_millis(1);
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Ended { .. }));
        assert!(session.pending_motion_holds.is_empty());
    }

    #[test]
    fn a_repeated_schedulor_issue_needs_one_report_per_issue() {
        use crate::test_support::NPC;
        const KEY: [u8; 4] = *b"kue0";
        // Two 0x2C issues of the same key, then the 0x53: each 13-byte opcode
        // carries its own actor1 @1 / actor2 @5 / key @9.
        // research/XiEvents/OpCodes/0x002C.md
        let mut program = Vec::new();
        for op in [0x2C, 0x2C, 0x53] {
            program.push(op);
            program.extend(NPC.to_le_bytes()); // actor1 @1
            program.extend(0u32.to_le_bytes()); // actor2 @5
            program.extend(KEY); // key @9
                                 // research/XiEvents/OpCodes/0x002C.md
        }
        program.push(0x21); // END @39 — research/XiEvents/OpCodes/0x0021.md
        let mut session = schedulor_session(program);
        assert!(matches!(
            session.begin_ready(schedulor_trigger()).unwrap(),
            Begin::Waiting
        ));
        let cues = take_scene_cues(&mut session);
        assert_eq!(cues.len(), 2, "both 0x2C cues drain in one pass");
        let actor = CutsceneActor::Entity { server_id: NPC };
        session.motion_done(actor, KEY);
        assert!(
            matches!(session.tick(0.1), Advance::Waiting),
            "the first report leaves the second issue still outstanding"
        );
        session.motion_done(actor, KEY);
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        assert!(
            matches!(session.tick(0.0), Advance::Ended { .. }),
            "the second report releases the hold"
        );
    }

    /// Stray reports (event ended, routine stopped) must not panic.
    #[test]
    fn motion_done_is_a_noop_for_an_unknown_pair() {
        let mut session = DialogSession::new(None, "Test".into());
        session.motion_done(CutsceneActor::Entity { server_id: 1 }, *b"kue0");
        session.motion_done(CutsceneActor::LocalPlayer, *b"kue0");
    }

    /// A stopped routine or a headless session does not get the renderer's
    /// report: the deadline sweep in the tick releases the hold instead.
    #[test]
    fn schedulor_hold_releases_on_its_deadline_without_a_report() {
        use crate::test_support::NPC;
        const KEY: [u8; 4] = *b"kue0";
        let mut program = vec![0x2C];
        program.extend(NPC.to_le_bytes()); // actor1 @1
        program.extend(0u32.to_le_bytes()); // actor2 @5
        program.extend(KEY); // key @9
        program.push(0x53); // WAITSCHEDULOR @13
        program.extend(NPC.to_le_bytes()); // actor1 @14
        program.extend(0u32.to_le_bytes()); // actor2 @18
        program.extend(KEY); // key @22
        program.push(0x21); // END @26
                            // research/XiEvents/OpCodes/0x002C.md
        let mut session = schedulor_session(program);
        assert!(matches!(
            session.begin_ready(schedulor_trigger()).unwrap(),
            Begin::Waiting
        ));
        let _ = session.take_cues();
        let entry = session.pending_motion_holds.values_mut().next().unwrap();
        entry.2 = std::time::Instant::now()
            - (PENDING_MOTION_HOLD_MAX + std::time::Duration::from_secs(1));
        assert!(matches!(session.tick(0.1), Advance::Waiting));
        assert!(
            matches!(session.tick(0.0), Advance::Ended { .. }),
            "aged past its deadline with no report: the sweep releases the hold"
        );
        assert!(session.pending_motion_holds.is_empty());
    }

    #[test]
    fn position_update_resumes_only_after_both_server_acknowledgements() {
        let (mut session, trigger) = position_update_session();
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
        let actions = session.take_scene_actions();
        let [ffxi_event::vm::scene::SceneAction::PositionUpdate { position, .. }] =
            actions.as_slice()
        else {
            panic!("{actions:?}")
        };
        session.acknowledge_position(*position);
        assert!(matches!(session.tick(0.2), Advance::Waiting));
        session.acknowledge_event();
        assert!(matches!(session.tick(0.2), Advance::Waiting));
        assert!(
            matches!(session.tick(0.0), Advance::Waiting),
            "the released 0x47 poll steps past and yields"
        );
        assert!(matches!(
            session.tick(0.0),
            Advance::Ended {
                end_para: 0,
                final_position: Some(final_position),
                ..
            } if final_position == *position
        ));
        assert!(session.active_end().is_some());
        accept_completion_for_test(&mut session);
        assert!(session.active_end().is_none());
    }

    #[test]
    fn request_status_waits_do_not_acquire_a_generic_hold_timeout() {
        let mut program = vec![0x29, 8];
        program.extend((NPC + 1).to_le_bytes());
        program.extend([0, 0x21]);
        let root = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![221],
            event_offsets: vec![0],
            references: vec![],
            event_data: program,
        };
        let target = ffxi_dat::event_dat::EventBlock {
            actor: NPC + 1,
            event_ids: vec![65535],
            event_offsets: vec![0],
            references: vec![],
            event_data: vec![0],
        };
        let mut session = contract_session(
            EventDat {
                blocks: vec![root, target],
            },
            248,
            248,
        );
        session.note_actor_table_position(NPC, 54);
        session.note_actor_table_position(NPC + 1, 55);
        session.set_player_position(Default::default());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: 248,
            table_id: 248,
            unique_no: NPC,
            act_index: 54,
            event_id: 221,
            params: vec![],
            npc_name: None,
        };
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
        for _ in 0..10 {
            assert!(matches!(session.tick(1.0), Advance::Waiting));
            assert_eq!(
                session.runner.as_ref().unwrap().park(),
                ffxi_event::Park::RequestWait
            );
            session.age_liveness_for_test(std::time::Duration::from_secs(3600));
        }
        assert!(session.active_end().is_some());
        session.clear();
        assert!(session.runner.is_none());
    }

    #[test]
    fn full_call_stacks_keep_the_session_open_until_explicit_cleanup() {
        use crate::test_support::NPC;
        const EVENT: u16 = 9002;
        use crate::test_support::ZONE;
        let trigger = || EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        let block = |actor, data| ffxi_dat::event_dat::EventBlock {
            actor,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![],
            event_data: data,
        };
        let mut recursive = Vec::new();
        for i in 0..9u16 {
            recursive.push(0x1A);
            recursive.extend_from_slice(&((i + 1) * 4).to_le_bytes());
            recursive.push(if i == 0 { 0 } else { 0x1B });
        }
        recursive.push(0x1B);
        for child in [false, true] {
            for clear in [false, true] {
                let blocks = if child {
                    vec![
                        block(NPC, vec![1, 3, 0, 0]),
                        block(NPC + 1, recursive.clone()),
                    ]
                } else {
                    vec![block(NPC, recursive.clone())]
                };
                let mut session = DialogSession::new(None, "Test".into());
                session.loaded_event_zone = Some(ZONE);
                session.loaded_string_zone = Some(ZONE);
                session.event_dat = Some(Arc::new(EventDat { blocks }));
                session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
                session.set_player_position(Default::default());
                assert!(matches!(session.begin(trigger()).unwrap(), Begin::Waiting));
                for _ in 0..10 {
                    assert!(matches!(session.tick(1.0), Advance::Waiting));
                    assert_eq!(
                        session.runner.as_ref().unwrap().park(),
                        ffxi_event::Park::CallStackFull
                    );
                    session.age_liveness_for_test(std::time::Duration::from_secs(3600));
                    assert!(matches!(session.tick(1.0), Advance::Waiting));
                    assert!(session.active_end().is_some());
                    assert!(!session.has_pending_tag());
                    assert!(take_scene_cues(&mut session).is_empty());
                }
                if clear {
                    session.clear();
                } else {
                    session.runner.as_mut().unwrap().force_cancel();
                    assert!(matches!(
                        session.drive(|runner, strings| runner.advance(None, strings)),
                        Advance::Ended {
                            end_para: ffxi_event::EVENT_CANCELLED_END_PARA,
                            ..
                        }
                    ));
                }
                if !clear {
                    accept_completion_for_test(&mut session);
                }
                assert!(session.runner.is_none());
                assert!(session.active_end().is_none());
                assert!(session.liveness.is_none());
                session.event_dat = Some(Arc::new(EventDat {
                    blocks: vec![block(NPC, vec![1, 3, 0, 0x21])],
                }));
                assert!(matches!(
                    session.begin(trigger()).unwrap(),
                    Begin::Ended { end_para: 0 }
                ));
                assert!(session.active_end().is_none());
            }
        }
    }

    /// Balga's Dais event 32000 lists the player alias and 0x7FFFFFF1..5 ahead
    /// of the entrance NPCs. Only real entities are waited on.
    #[test]
    fn participant_load_skips_alias_actors() {
        let actors = [
            0x7FFF_FFF0,
            0x7FFF_FFF1,
            0x7FFF_FFF5,
            0x7FFF_FFC0,
            17_375_821,
            17_375_848,
        ];
        let indices: Vec<Option<u16>> = actors.into_iter().map(participant_entity_index).collect();
        assert_eq!(indices, [None, None, None, None, Some(589), Some(616)]);
    }

    #[test]
    fn participant_cues_name_every_listing_actor_and_the_event_actor() {
        let listing = |actor, event_ids| ffxi_dat::event_dat::EventBlock {
            actor,
            event_ids,
            event_offsets: vec![0],
            references: vec![],
            event_data: vec![0],
        };
        let dat = EventDat {
            blocks: vec![
                listing(ffxi_dat::event_dat::ZONE_PLAYER_ACTOR, vec![821]),
                listing(0x010E_6124, vec![821]),
                listing(0x010E_602F, vec![820]),
                listing(0x010E_6112, vec![817, 821]),
            ],
        };
        let ids: Vec<u32> = event_participant_cues(&dat, 821, 0x010E_6112)
            .into_iter()
            .map(|cue| match cue {
                ResolvedCue::Scene(CutsceneCue::EventParticipant { server_id }) => server_id,
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(ids, vec![0x010E_6112, 0x010E_6124]);
    }

    #[test]
    fn session_plans_wildcard_participants_before_driving_the_scene() {
        use crate::test_support::NPC;
        let mut hide = vec![0x4E, 1];
        hide.extend((NPC + 1).to_le_bytes());
        hide.push(0);
        let mut session = contract_session(
            EventDat {
                blocks: vec![
                    ffxi_dat::event_dat::EventBlock {
                        actor: NPC,
                        event_ids: vec![221],
                        event_offsets: vec![0],
                        references: vec![],
                        event_data: vec![0x26],
                    },
                    ffxi_dat::event_dat::EventBlock {
                        actor: NPC + 1,
                        event_ids: vec![65534],
                        event_offsets: vec![0],
                        references: vec![],
                        event_data: hide,
                    },
                ],
            },
            248,
            248,
        );
        session.set_player_position(Default::default());
        assert!(matches!(
            session
                .begin_ready(EventTrigger {
                    mode: 0,
                    event_zone: 248,
                    table_id: 248,
                    unique_no: NPC,
                    act_index: 50,
                    event_id: 221,
                    params: vec![],
                    npc_name: None,
                })
                .unwrap(),
            Begin::Waiting
        ));
        let (participants, hides): (Vec<_>, Vec<_>) =
            session.take_cues().into_iter().partition(|cue| {
                matches!(
                    cue,
                    ResolvedCue::Scene(CutsceneCue::EventParticipant { .. })
                )
            });
        assert_eq!(
            participants,
            [NPC, NPC + 1]
                .map(|server_id| ResolvedCue::Scene(CutsceneCue::EventParticipant { server_id })),
            "the wildcard block takes part too"
        );
        assert_eq!(hides.len(), 2);
        assert!(hides.iter().all(|cue| matches!(
            cue,
            ResolvedCue::Scene(CutsceneCue::ActorHide {
                target: CutsceneActor::Entity { server_id },
                hide: true,
            }) if *server_id == NPC + 1
        )));
        assert!(session.active_end().is_some());
        session.clear();
        assert!(session.runner.is_none());
        assert!(session.take_cues().is_empty());
    }

    #[test]
    fn shared_cancel_policy_tracks_requests_and_refreshes_held_dialog() {
        for auto in [false, true] {
            let mut root = vec![0x27, 8];
            root.extend((NPC + 1).to_le_bytes());
            root.extend([0, 0x1D, 0, 0x80, 0x23, 0]);
            let block =
                |actor, event_ids, references, event_data| ffxi_dat::event_dat::EventBlock {
                    actor,
                    event_ids,
                    event_offsets: vec![0],
                    references,
                    event_data,
                };
            let mut session = contract_session(
                EventDat {
                    blocks: vec![
                        block(NPC, vec![221], vec![if auto { 3 } else { 0 }], root),
                        block(
                            NPC + 1,
                            vec![65535],
                            vec![1],
                            vec![0x1C, 0, 0x80, 0x42, 0x1C, 0, 0x80, 0x2E, 0],
                        ),
                    ],
                },
                248,
                248,
            );
            session.note_actor_table_position(NPC, 54);
            session.note_actor_table_position(NPC + 1, 55);
            session.set_player_position(Default::default());
            let Begin::Frame(initial) = session
                .begin_ready(EventTrigger {
                    mode: 0,
                    event_zone: 248,
                    table_id: 248,
                    unique_no: NPC,
                    act_index: 54,
                    event_id: 221,
                    params: vec![],
                    npc_name: None,
                })
                .unwrap()
            else {
                panic!("missing initial frame")
            };
            assert!(initial.cancel_armed);
            session.take_published_dialogs();
            let mut policies = Vec::new();
            for _ in 0..8 {
                assert!(matches!(session.tick(0.02), Advance::Waiting));
                if let Some(policy) = session.take_cancel_policy_update() {
                    assert_eq!(session.runner.as_ref().unwrap().cancel_armed(), policy);
                    policies.push(policy);
                }
                assert!(session.take_published_dialogs().is_empty());
                assert!(take_scene_cues(&mut session).is_empty());
                assert!(session.runner.as_ref().unwrap().frame_displayed());
            }
            assert_eq!(policies, vec![false, true]);
            assert!(session.runner.as_ref().unwrap().cancel_armed());
            if auto {
                assert!(session.segment_clock.as_ref().unwrap().ticks_left.unwrap() < 300);
            }
            session.clear();
            assert!(session.take_published_dialogs().is_empty());
        }
    }

    #[test]
    fn an_open_message_preserves_its_frame_while_an_unrelated_instruction_runs() {
        let mut program = vec![0x1D, 0, 0, 0x56];
        program.extend(0x010E_6032u32.to_le_bytes());
        program.extend([0x23, 0x21]);
        let mut session = schedulor_session(program);
        assert!(matches!(
            session.begin_ready(schedulor_trigger()).unwrap(),
            Begin::Frame(_)
        ));
        assert_eq!(session.runner.as_ref().unwrap().exec_pointer(), 8);
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        assert_eq!(session.runner.as_ref().unwrap().exec_pointer(), 8);
        assert!(session.runner.as_ref().unwrap().frame_displayed());
        assert!(!session.take_frame_closed());
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        assert_eq!(session.runner.as_ref().unwrap().exec_pointer(), 8);
        assert!(matches!(session.advance(None), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        assert!(matches!(
            session.tick(0.0),
            Advance::Ended { error: None, .. }
        ));
    }

    #[test]
    fn actor_early_exit_resumes_after_an_aged_update_yield_without_a_clock() {
        let mut program = vec![0x56];
        program.extend(0x010E_6032u32.to_le_bytes());
        program.push(0x21);
        let mut session = schedulor_session(program);
        assert!(matches!(
            session.begin_ready(schedulor_trigger()).unwrap(),
            Begin::Waiting
        ));
        assert_eq!(
            session.runner.as_ref().unwrap().park(),
            ffxi_event::Park::Yield
        );
        assert!(matches!(
            session.check_liveness(Advance::Waiting),
            Advance::Waiting
        ));
        session.age_liveness_for_test(std::time::Duration::from_secs(3600));
        assert!(matches!(
            session.check_liveness(Advance::Waiting),
            Advance::Waiting
        ));
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        assert!(matches!(
            session.tick(0.0),
            Advance::Ended { error: None, .. }
        ));
        assert!(session.active_end().is_some());
        accept_completion_for_test(&mut session);
        assert!(session.runner.is_none());
    }

    fn yield_forever_session(event: u16) -> (DialogSession, EventTrigger) {
        script_session(event, vec![0x26])
    }

    fn script_session(event: u16, event_data: Vec<u8>) -> (DialogSession, EventTrigger) {
        use crate::test_support::{NPC, ZONE};
        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![event],
            event_offsets: vec![0],
            references: vec![],
            event_data,
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0,
            event_id: event,
            params: vec![],
            npc_name: None,
        };
        (session, trigger)
    }

    /// The looks that `script` leaves on the event entity, which starts with `look`: while the event
    /// runs, and after it ends.
    fn event_looks_of_script(
        look: ffxi_proto::decode::LookData,
        script: Vec<u8>,
        references: Vec<u32>,
    ) -> [Option<ffxi_proto::decode::LookData>; 2] {
        use crate::test_support::NPC;
        let (mut session, trigger) = script_session(7, script);
        Arc::get_mut(session.event_dat.as_mut().unwrap())
            .unwrap()
            .blocks[0]
            .references = references;
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));

        let (tx, mut rx) = crate::event_bus::EventSender::channel(32);
        let mut state = crate::state::SessionState::default();
        let mut npc = crate::state::tests::make_test_entity(
            NPC,
            Some("Pale Eagle"),
            crate::state::EntityKind::Npc,
        );
        npc.look = Some(look);
        state.apply_event(&AgentEvent::EntityUpserted {
            entity: npc,
            pos_present: true,
        });
        let mut scope = CutsceneScope::default();
        scope.start(1, &tx);
        for cue in take_scene_cues(&mut session) {
            scope.push(cue, &tx);
        }
        let mut apply = |state: &mut crate::state::SessionState| {
            for event in drain(&mut rx) {
                state.apply_event(&event);
            }
            state.event_looks.get(&NPC).copied()
        };
        let running = apply(&mut state);
        scope.end(EventSessionExit::ScriptEnded, &tx);
        [running, apply(&mut state)]
    }

    /// 0xB6 case 0x11 changes the model of a furnishing prop, as zone 245 event 20089 does. The
    /// model outlasts the event and a repeat of the server's look, until the server names another.
    #[test]
    fn a_furnishing_opcode_changes_a_prop_until_the_server_names_another_model() {
        use crate::test_support::NPC;
        use ffxi_proto::decode::{LookData, NpcState};
        let prop = |model| LookData::Transport {
            size: ffxi_vocab::transport::MODEL_SHIP,
            model_id: Some(model),
            animation_start: None,
            travel_secs: None,
        };
        let drawn_after = |animation| {
            let (mut session, trigger) = script_session(7, vec![0xB6, 0x11, 0, 0x80, 0x26]);
            Arc::get_mut(session.event_dat.as_mut().unwrap())
                .unwrap()
                .blocks[0]
                .references = vec![3706];
            assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
            let mut state = crate::state::SessionState::default();
            let upsert = |state: &mut crate::state::SessionState, model| {
                let mut entity = crate::state::tests::make_test_entity(
                    NPC,
                    Some("kotatsu3"),
                    crate::state::EntityKind::Npc,
                );
                entity.look = Some(prop(model));
                entity.npc_state = Some(NpcState {
                    animation,
                    ..Default::default()
                });
                state.apply_event(&AgentEvent::EntityUpserted {
                    entity,
                    pos_present: true,
                });
                state.entities[state.entity_index[&NPC]].look
            };
            upsert(&mut state, 370);
            let (tx, mut rx) = crate::event_bus::EventSender::channel(32);
            let mut scope = CutsceneScope::default();
            scope.start(1, &tx);
            for cue in take_scene_cues(&mut session) {
                scope.push(cue, &tx);
            }
            scope.end(EventSessionExit::ScriptEnded, &tx);
            for event in drain(&mut rx) {
                state.apply_event(&event);
            }
            let after_event = state.entities[state.entity_index[&NPC]].look;
            [after_event, upsert(&mut state, 370), upsert(&mut state, 92)]
        };
        assert_eq!(
            drawn_after(ffxi_dat::vehicle::STATIC_MODEL_ANIMATION),
            [Some(prop(3706)), Some(prop(3706)), Some(prop(92))]
        );
        assert_eq!(
            drawn_after(0),
            [Some(prop(370)), Some(prop(370)), Some(prop(92))],
            "a ship on a route is no prop"
        );
    }

    /// 0xB6 case 0x0A changes the ranged word and no other, a second word keeps the first, and the
    /// event end drops both.
    #[test]
    fn a_look_word_opcode_replaces_only_its_word_until_the_event_ends() {
        use ffxi_proto::decode::LookData;
        let look = |sub, ranged| LookData::Equipped {
            face: 5,
            race: 3,
            head: 11,
            body: 12,
            hands: 13,
            legs: 14,
            feet: 15,
            main: 16,
            sub,
            ranged,
        };
        let script = vec![0xB6, 0x0A, 0, 0x80, 0xB6, 0x09, 1, 0x80, 0x26];
        let ranged_only = vec![0xB6, 0x0A, 0, 0x80, 0x26];
        assert_eq!(
            event_looks_of_script(look(0, 0), ranged_only, vec![0x1F]),
            [Some(look(0, 0x1F)), None]
        );
        assert_eq!(
            event_looks_of_script(look(0, 0), script, vec![0x1F, 0x13D]),
            [Some(look(0x13D, 0x1F)), None]
        );
    }

    /// The 0x59 rates reach the state that the renderer reads, and the event end drops them.
    #[test]
    fn actor_rate_opcodes_hold_their_percent_until_the_event_ends() {
        use crate::test_support::NPC;
        let (mut session, trigger) =
            script_session(7, vec![0x59, 0x00, 0, 0x80, 0x59, 0x02, 1, 0x80, 0x26]);
        Arc::get_mut(session.event_dat.as_mut().unwrap())
            .unwrap()
            .blocks[0]
            .references = vec![5, 200];
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
        let (tx, mut rx) = crate::event_bus::EventSender::channel(32);
        let mut state = crate::state::SessionState::default();
        let mut scope = CutsceneScope::default();
        scope.start(1, &tx);
        for cue in take_scene_cues(&mut session) {
            scope.push(cue, &tx);
        }
        let mut rates = |state: &mut crate::state::SessionState| {
            for event in drain(&mut rx) {
                state.apply_event(&event);
            }
            let flags = crate::wire_translate::state_to_snapshot(state).event_actor_flags_of(NPC);
            (flags.turn_rate_percent, flags.head_look_rate_percent)
        };
        assert_eq!(rates(&mut state), (5, 200));
        scope.end(EventSessionExit::ScriptEnded, &tx);
        assert_eq!(rates(&mut state), (0, 0));
    }

    /// An actor drawn with an NPC model has no equipment words to replace.
    #[test]
    fn a_look_word_opcode_leaves_an_npc_model_alone() {
        assert_eq!(
            event_looks_of_script(
                ffxi_proto::decode::LookData::Standard { modelid: 82 },
                vec![0xB6, 0x0A, 0, 0x80, 0x26],
                vec![0x1F],
            ),
            [None, None]
        );
    }

    /// 0x52 case 2: receipt keeps the event and its submission identity; the
    /// next tick's post-actor check starts the reset, and the tick after it
    /// stages the cancelled 0x05B result.
    #[test]
    fn server_cancel_ends_through_the_driver_with_the_cancel_result() {
        let (mut session, trigger) = yield_forever_session(7);
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
        assert!(
            !session.receive_server_cancel(65543),
            "24-bit key 65543 is not 7"
        );
        assert!(!session.receive_server_cancel(8));
        assert!(session.receive_server_cancel(7));
        assert!(session.active_end().is_some(), "receipt does not close");
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        let Advance::Ended {
            end_para, error, ..
        } = session.tick(0.0)
        else {
            panic!("the reset pass reports the cancelled result");
        };
        assert_eq!(end_para, ffxi_event::EVENT_CANCELLED_END_PARA);
        assert_eq!(error, None);
        assert!(
            session.active_end().is_some(),
            "submission still owns release"
        );
    }

    #[test]
    fn mismatched_server_cancel_leaves_the_event_running() {
        let (mut session, trigger) = yield_forever_session(7);
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
        assert!(!session.receive_server_cancel(65543));
        for _ in 0..3 {
            assert!(matches!(session.tick(0.0), Advance::Waiting));
        }
        assert!(session.active_end().is_some());
    }

    /// A key admitted during the participant load reaches the first actor pass.
    #[test]
    fn server_cancel_staged_before_begin_cancels_after_the_first_pass() {
        let (mut session, trigger) = yield_forever_session(7);
        session.set_start_server_cancel(Some(7));
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
        let Advance::Ended { end_para, .. } = session.tick(0.0) else {
            panic!("the staged request cancels on the next reset pass");
        };
        assert_eq!(end_para, ffxi_event::EVENT_CANCELLED_END_PARA);
    }

    /// A cancel input press with no frame shown ends the parked event with the
    /// cancel result on the tick after the post-actor check.
    #[test]
    fn cancel_input_ends_an_event_with_no_frame() {
        let (mut session, trigger) = yield_forever_session(7);
        assert!(!session.press_cancel_input(), "no event yet");
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
        assert!(session.press_cancel_input());
        assert!(session.active_end().is_some(), "the press does not close");
        assert!(message_sounds(&session).is_empty());
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        assert_eq!(message_sounds(&session), [EVENT_CANCEL_SOUND]);
        let Advance::Ended {
            end_para, error, ..
        } = session.tick(0.0)
        else {
            panic!("the reset pass reports the cancelled result");
        };
        assert_eq!(end_para, ffxi_event::EVENT_CANCELLED_END_PARA);
        assert_eq!(error, None);
    }

    /// Opcode 0x42 disables cancellation, so the press is read and dropped.
    #[test]
    fn cancel_input_is_ignored_while_cancellation_is_disabled() {
        let (mut session, trigger) = script_session(7, vec![0x42, 0x26]);
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
        assert!(session.press_cancel_input());
        for _ in 0..3 {
            assert!(matches!(session.tick(0.0), Advance::Waiting));
        }
        assert!(session.active_end().is_some());
        assert!(message_sounds(&session).is_empty());
    }

    /// The sounds that the session holds for the viewer.
    fn message_sounds(session: &DialogSession) -> Vec<u32> {
        session
            .cues
            .iter()
            .filter_map(|cue| match cue {
                ResolvedCue::MessageSound(se_id) => Some(*se_id),
                _ => None,
            })
            .collect()
    }

    /// A 0x26 yield-forever parks the VM with nothing that can move it: past
    /// the dead grace the session cancels the event with the cancel EndPara
    /// and the error line instead of pinning the player.
    #[test]
    fn yield_forever_stalls_and_cancels_with_the_error_line() {
        use crate::test_support::NPC;
        const EVENT: u16 = 9002;
        use crate::test_support::ZONE;
        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![],
            event_data: vec![0x26],
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        assert!(
            matches!(session.begin(trigger).unwrap(), Begin::Waiting),
            "the yield-forever parks the event"
        );
        // First tick: records the parked tuple, still within the grace.
        assert!(matches!(session.tick(0.5), Advance::Waiting));
        // Age the observation past STALL_GRACE_DEAD.
        let liveness = session
            .liveness
            .as_mut()
            .expect("the parked tick recorded the tuple");
        liveness.3 =
            std::time::Instant::now() - (STALL_GRACE_DEAD + std::time::Duration::from_secs(1));
        // The next tick: the event cancels itself.
        let Advance::Ended {
            end_para, error, ..
        } = session.tick(0.5)
        else {
            panic!("the stalled event must end");
        };
        assert_eq!(end_para, ffxi_event::EVENT_CANCELLED_END_PARA);
        let Some(line) = error else {
            panic!("the stall must carry the cancel line");
        };
        assert!(
            line.starts_with("Cutscene error: event 9002 in zone 248 stalled at 0x26"),
            "{line}"
        );
        assert!(line.contains("no opcode can advance"), "{line}");
        assert!(line.ends_with("; cancelled."), "{line}");
        assert!(session.active_end().is_some());
        accept_completion_for_test(&mut session);
        assert!(session.active_end().is_none());
    }

    /// A player walk parked on its MOVE case-1 hold is not a stall: the
    /// liveness tuple's move-units term drops every tick, so a walk longer
    /// than the hold grace runs to its goal instead of cancelling mid-walk
    /// (research/XiEvents/OpCodes/0x001F.md).
    #[test]
    fn a_walk_longer_than_the_hold_grace_runs_to_its_goal_instead_of_stalling() {
        use crate::test_support::ZONE;
        const EVENT: u16 = 9004;
        // Speed 13 (1.3 yalms/s) over a 13-yalm goal: a 10 s walk, well past
        // HOLD_FINISH_GRACE (5 s).
        const SPEED_REF: u32 = 13;
        const GOAL_X_REF: u32 = 13_000; // 13 yalms in event units
        let ref16 = |i: u32| (i as u16).to_le_bytes();
        let block = ffxi_dat::event_dat::EventBlock {
            actor: ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![SPEED_REF, GOAL_X_REF, 0, 0],
            event_data: vec![
                0x32,
                ref16(0)[0],
                ref16(0)[1], // SPEED = refs[0]
                0x1F,
                0x00,
                ref16(1)[0],
                ref16(1)[1],
                ref16(2)[0],
                ref16(2)[1],
                ref16(3)[0],
                ref16(3)[1], // MOVE case 0: goal x=refs[1], z=refs[2], y=refs[3]
                0x1F,
                0x01, // MOVE case 1 (park on the walk)
                0x21, // EXECEND
            ],
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        session.set_player_position(ffxi_event::vm::scene::EventPosition::default());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: ffxi_dat::event_dat::ZONE_PLAYER_ACTOR,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
        // Tick past the walk's 10 s duration (and the 5 s hold grace): the
        // event must end at its goal, not cancel mid-walk.
        let mut ended = false;
        for _ in 0..22 {
            match session.tick(0.5) {
                Advance::Ended { end_para, .. } => {
                    assert_ne!(
                        end_para,
                        ffxi_event::EVENT_CANCELLED_END_PARA,
                        "the walk must not stall-cancel"
                    );
                    ended = true;
                    break;
                }
                Advance::Waiting => {}
                _ => panic!("the walk parks until it finishes"),
            }
        }
        assert!(ended, "the walk must finish");
    }

    fn tag_session(program: Vec<u8>) -> DialogSession {
        use crate::test_support::{NPC, ZONE};
        const EVENT: u16 = 9003;
        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![],
            event_data: program,
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        assert!(
            matches!(session.begin(trigger).unwrap(), Begin::Waiting),
            "the request parks on its s2c answer"
        );
        // First tick: records the parked tuple, still within the grace.
        assert!(matches!(session.tick(0.5), Advance::Waiting));
        session
    }

    #[test]
    fn unanswered_request_stalls_and_cancels_with_the_error_line() {
        const OP_SUBMAP: u8 = 0xA6;
        let mut session = tag_session(vec![OP_SUBMAP, 0, 0x21]);
        session.age_liveness_for_test(std::time::Duration::from_secs(30));
        assert!(
            matches!(session.tick(0.5), Advance::Waiting),
            "a slow answer does not end the event"
        );
        session.age_liveness_for_test(REQUEST_ANSWER_LIMIT);
        // The next tick: the event cancels itself.
        let Advance::Ended {
            end_para, error, ..
        } = session.tick(0.5)
        else {
            panic!("the stalled event must end");
        };
        assert_eq!(end_para, ffxi_event::EVENT_CANCELLED_END_PARA);
        let Some(line) = error else {
            panic!("the stall must carry the cancel line");
        };
        assert!(line.contains("server did not answer"), "{line}");
        assert!(line.ends_with("; cancelled."), "{line}");
        assert!(session.take_scene_actions().is_empty());
        assert!(session.active_end().is_some());
        accept_completion_for_test(&mut session);
        assert!(session.active_end().is_none());
    }

    /// The reference waited through eight event 823 replies delayed by 8 s
    /// (docs/chocobo-retire-and-ack-wait-paired-20261208-survey-8d0c-w18.json
    /// part2_slow_ack): a 0x43 tag holds past any wall-clock grace and the
    /// late ack ends the event normally.
    #[test]
    fn send_tag_waits_through_a_late_ack() {
        let mut session = tag_session(vec![0x43, 0x00, 0x43, 0x01, 0x21]);
        for _ in 0..4 {
            session.age_liveness_for_test(std::time::Duration::from_secs(30));
            assert!(matches!(session.tick(0.5), Advance::Waiting));
            assert!(session.has_pending_tag());
        }
        let mut advance = session.ack_server();
        for _ in 0..8 {
            if matches!(advance, Advance::Ended { .. }) {
                break;
            }
            advance = session.tick(0.5);
        }
        let Advance::Ended {
            end_para, error, ..
        } = advance
        else {
            panic!("the acked tag must let the event end");
        };
        assert_eq!(end_para, 0);
        assert!(error.is_none(), "{error:?}");
    }

    /// The reference holds the 0x47 position tag on the same flag as 0x43, with no clock.
    #[test]
    fn position_tag_waits_through_a_late_ack() {
        let mut program = vec![0x47, 0x00];
        program.extend([0; 8]);
        program.extend([0x47, 0x01, 0x21]);
        let mut session = tag_session(program);
        for _ in 0..4 {
            session.age_liveness_for_test(std::time::Duration::from_secs(30));
            assert!(matches!(session.tick(0.5), Advance::Waiting));
            assert!(session.has_pending_tag());
        }
    }

    /// A dropped cancel press does not stop the stall clock: a lost World Pass
    /// reply still frees the player.
    #[test]
    fn world_pass_wait_drops_the_press_and_still_stalls() {
        let mut session = tag_session(vec![0x87, 0x00, 0x87, 0x01, 0x21]);
        assert!(session.press_cancel_input());
        assert!(matches!(session.tick(0.5), Advance::Waiting));
        assert!(message_sounds(&session).is_empty());
        session.age_liveness_for_test(REQUEST_ANSWER_LIMIT);
        let Advance::Ended { error, .. } = session.tick(0.5) else {
            panic!("the stalled event must end");
        };
        let line = error.expect("the stall carries the cancel line");
        assert!(line.contains("server did not answer"), "{line}");
    }

    /// A displayed menu frame is never stale: a minute of ticks parked on it
    /// produces no stall and no error line.
    #[test]
    fn displayed_menu_frame_does_not_stall() {
        use crate::test_support::NPC;
        const EVENT: u16 = 9004;
        use crate::test_support::ZONE;
        // 0x24 menu (ref0, default ref1) + QUERYWAIT + END.
        let program = vec![0x24, 0x00, 0x80, 0x01, 0x80, 0x00, 0x00, 0x25, 0x21];
        let block = ffxi_dat::event_dat::EventBlock {
            actor: NPC,
            event_ids: vec![EVENT],
            event_offsets: vec![0],
            references: vec![0, 0],
            event_data: program,
        };
        let mut session = DialogSession::new(None, "Test".into());
        session.loaded_event_zone = Some(ZONE);
        session.loaded_string_zone = Some(ZONE);
        session.event_dat = Some(Arc::new(EventDat {
            blocks: vec![block],
        }));
        session.strings = Some(StringDat::parse(&synth_dat(&[b"test"])).unwrap());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: ZONE,
            table_id: ZONE,
            unique_no: NPC,
            act_index: 0,
            event_id: EVENT,
            params: vec![],
            npc_name: None,
        };
        assert!(
            matches!(session.begin_ready(trigger).unwrap(), Begin::Frame(_)),
            "the menu opens on a frame"
        );
        for _ in 0..120 {
            assert!(
                matches!(session.tick(0.5), Advance::Waiting),
                "a frame waits on the player, not a stall"
            );
        }
        assert!(
            session.active_end().is_some(),
            "the menu is still open after a minute"
        );
    }

    #[test]
    fn companion_program_keeps_the_trigger_identity_for_server_replies() {
        let (mut session, trigger) = position_update_session();
        let original = (trigger.unique_no, trigger.act_index, trigger.event_id);
        let dat = Arc::make_mut(session.event_dat.as_mut().unwrap());
        let mut companion = dat.blocks[0].clone();
        companion.actor += 1;
        dat.blocks[0].event_data.fill(0);
        dat.blocks.push(companion);
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
        assert_eq!(session.active_end(), Some(original));
        assert_eq!(session.take_scene_actions().len(), 1);
    }

    /// Battlefield entry event 32000 has this shape: the entrance NPC's script
    /// ends at once, and the player's script sends the 0x47 position and polls.
    /// A slow server reply is not a missing animation.
    #[test]
    fn a_late_position_reply_does_not_stall_the_event() {
        let (mut session, trigger) = position_update_session();
        let dat = Arc::make_mut(session.event_dat.as_mut().unwrap());
        let mut player = dat.blocks[0].clone();
        player.actor = ffxi_dat::event_dat::ZONE_PLAYER_ACTOR;
        dat.blocks[0].event_data.fill(0);
        dat.blocks.push(player);
        assert!(matches!(
            session.begin_ready(trigger).unwrap(),
            Begin::Waiting
        ));
        let actions = session.take_scene_actions();
        let [ffxi_event::vm::scene::SceneAction::PositionUpdate { position, .. }] =
            actions.as_slice()
        else {
            panic!("{actions:?}")
        };
        let late = |session: &mut DialogSession| {
            for _ in 0..3 {
                assert!(matches!(session.tick(0.5), Advance::Waiting));
                assert_eq!(
                    session.runner.as_ref().unwrap().park(),
                    ffxi_event::Park::PositionReply
                );
                session.age_liveness_for_test(std::time::Duration::from_secs(3600));
            }
        };
        late(&mut session);
        session.acknowledge_position(*position);
        late(&mut session);
        session.acknowledge_event();
        let ended = (0..8).find_map(|_| match session.tick(0.5) {
            Advance::Ended {
                end_para, error, ..
            } => Some((end_para, error)),
            _ => None,
        });
        assert_eq!(ended, Some((0, None)));
    }

    /// 0x8A closes the event map and 0xB4 case 0x15 waits for the window to leave the screen.
    #[test]
    fn a_map_close_wait_holds_until_the_window_report() {
        let program = vec![0x8A, 0xB4, 0x15, 0x21];
        let mut session = schedulor_session(program);
        assert!(matches!(
            session.begin(schedulor_trigger()).unwrap(),
            Begin::Waiting
        ));
        for _ in 0..3 {
            assert!(matches!(session.tick(0.1), Advance::Waiting));
        }
        session.motion_done(CutsceneActor::LocalPlayer, ffxi_event::MAP_CLOSE_HOLD_KEY);
        let ended = (0..8).any(|_| matches!(session.tick(0.1), Advance::Ended { .. }));
        assert!(ended);
    }

    /// A motion wait that no report and no deadline can release still cancels
    /// the event, and the actions that were not sent go with it.
    #[test]
    fn a_motion_that_never_finishes_stalls_and_discards_unsent_actions() {
        use crate::test_support::NPC;
        const KEY: [u8; 4] = *b"kue0";
        let mut program = vec![0x53];
        program.extend(NPC.to_le_bytes());
        program.extend(0u32.to_le_bytes());
        program.extend(KEY);
        program.push(0x21);
        let mut session = schedulor_session(program);
        assert!(matches!(
            session.begin(schedulor_trigger()).unwrap(),
            Begin::Waiting
        ));
        session
            .runner
            .as_mut()
            .unwrap()
            .hold_action_pending(ActorLookup(NPC), KEY);
        for _ in 0..2 {
            assert!(matches!(session.tick(0.0), Advance::Waiting));
        }
        session
            .scene_actions
            .push(ffxi_event::vm::scene::SceneAction::PlayerPosition(
                Default::default(),
            ));
        session.age_liveness_for_test(HOLD_FINISH_GRACE + std::time::Duration::from_secs(1));
        let Advance::Ended {
            end_para,
            error: Some(line),
            ..
        } = session.tick(0.0)
        else {
            panic!("the motion wait must stall");
        };
        assert_eq!(end_para, ffxi_event::EVENT_CANCELLED_END_PARA);
        assert!(line.contains("animation never finished"), "{line}");
        assert!(session.take_scene_actions().is_empty());
    }

    #[test]
    fn clear_and_cancel_discard_unsent_position_updates() {
        let (mut session, trigger) = position_update_session();
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
        session.clear();
        assert!(session.take_scene_actions().is_empty());
        let (mut session, trigger) = position_update_session();
        assert!(matches!(session.begin(trigger).unwrap(), Begin::Waiting));
        assert!(matches!(session.cancel(), Advance::Ended { .. }));
        assert!(session.take_scene_actions().is_empty());
    }

    /// The landmark scan must find the block at its shifted position and
    /// reject a lone duplicate line.
    #[test]
    fn finds_the_fishing_block_by_landmarks() {
        let mut entries: Vec<&[u8]> = vec![b" filler"; 9000];
        // A duplicate of one landmark without the others proves nothing.
        entries[100] = b"You didn't catch anything.";
        let base = 7249usize;
        entries[base + 0x01] = b"You can't fish without a rod in your hands.";
        entries[base + 0x04] = b"You didn't catch anything.";
        entries[base + 0x08] = b"Something caught the hook!";
        let dat = StringDat::parse(&synth_dat(&entries)).expect("parse");
        assert_eq!(find_fishing_block(&dat), Some(base as u16));

        // Without the confirming landmarks there is no block.
        let mut bare: Vec<&[u8]> = vec![b" filler"; 100];
        bare[50] = b"You can't fish without a rod in your hands.";
        let dat = StringDat::parse(&synth_dat(&bare)).expect("parse");
        assert_eq!(find_fishing_block(&dat), None);
    }

    #[test]
    fn substitutes_player_and_speaker_names() {
        let text = "{SpeakerName}: Well met, {PlayerName}.".to_string();
        assert_eq!(
            substitute_names(text, &DialogPlayer::named("Zeid"), Some("Trion")),
            "Trion: Well met, Zeid."
        );
    }

    #[test]
    fn leaves_speaker_marker_when_name_unknown() {
        let text = "{SpeakerName} greets {PlayerName}.".to_string();
        assert_eq!(
            substitute_names(text, &DialogPlayer::named("Zeid"), None),
            "{SpeakerName} greets Zeid."
        );
    }

    #[test]
    fn substitutes_text_params_with_the_actor_name() {
        let text = "{ChocoboName:0} caught  {Item:0}!".to_string();
        assert_eq!(
            substitute_text_params(text, Some("Kuluu")),
            "Kuluu caught  {Item:0}!"
        );
        // No name: the marker stays visible rather than vanishing.
        assert_eq!(
            substitute_text_params("{ChocoboName:0} caught!".to_string(), None),
            "{ChocoboName:0} caught!"
        );
    }

    #[test]
    fn substitutes_num_markers_with_params() {
        let text = "You need {Num:0} gil (balance {Num:2}).".to_string();
        assert_eq!(
            substitute_nums(text, &[500, 7, -3]),
            "You need 500 gil (balance -3)."
        );
    }

    /// The reference printed "2028/10/15 17:44:34" for the staged lease value
    /// 845462674 at UTC-8.
    #[test]
    fn date_markers_print_the_timestamp_in_local_time() {
        let text = "until {DateYear:0}/{DateMonth:0}/{DateDay:0} {DateHour:0}:{DateMinute:0}:\
                    {DateSecond:0}, kupo."
            .to_string();
        assert_eq!(
            substitute_dates(text.clone(), &[845_462_674], -8 * 3600),
            "until 2028/10/15 17:44:34, kupo."
        );
        assert_eq!(
            substitute_dates(text.clone(), &[845_462_674], 0),
            "until 2028/10/16 1:44:34, kupo."
        );
        assert_eq!(substitute_dates(text.clone(), &[], 0), text);
    }

    /// Paired reference lines (docs/message-codes-item-help-paired-observations-20261202.json
    /// D1-D4, host at UTC-8): unpadded month, day, hour, minute and second;
    /// two-digit month, day and hour; and the Earth and Vana'diel strings.
    #[test]
    fn date_widths_and_strings_match_the_reference_lines() {
        let pst = -8 * 3600;
        assert_eq!(
            substitute_dates(
                "Month: {DateMonth:0}, Day: {DateDay:0}, Year: {DateYear:0} / Time: \
                 {DateHour:0}:{DateMinute1:0}:{DateSecond1:0}."
                    .to_string(),
                &[789_012_345],
                pst
            ),
            "Month: 1, Day: 1, Year: 2027 / Time: 9:5:45."
        );
        assert_eq!(
            substitute_dates(
                "now :{DateYear:0}/{DateMonth2:0}/{DateDay2:0} {DateHour2:0}:{DateMinute:0}:\
                 {DateSecond:0}"
                    .to_string(),
                &[789_012_345],
                pst
            ),
            "now :2027/01/01 09:05:45"
        );
        let sigil = "until {VanaTime:0} ({EarthTime:0} Earth time)".to_string();
        assert_eq!(
            substitute_dates(sigil.clone(), &[786_433_351], pst),
            "until 1518/2/6 22:42 (2026, Dec. 2 12:42:31 Earth time)"
        );
        assert_eq!(
            substitute_dates(sigil.clone(), &[789_012_345], pst),
            "until 1520/3/3 4:23 (2027, Jan. 1 9:05:45 Earth time)"
        );
        assert_eq!(
            substitute_dates(
                "{VanaTime:8} ({EarthTime:8} Earth time)".to_string(),
                &[0; 8],
                pst
            ),
            "886/1/1 0:00 (2001, Dec. 31 7:00:00 Earth time)"
        );
    }

    #[test]
    fn num_marker_with_absent_slot_reads_zero() {
        let text = || "For a mere {Num:6} gil.".to_string();
        assert_eq!(substitute_nums(text(), &[500]), "For a mere 0 gil.");
        assert_eq!(
            substitute_nums(text(), &[0, 0, 0, 0, 0, 0, 10]),
            "For a mere 10 gil."
        );
        assert_eq!(substitute_nums(text(), &[0; 8]), "For a mere 0 gil.");
    }

    #[test]
    fn substitutes_key_item_and_item_markers_with_scraped_names() {
        // Key item 1 = Zeruhn Report (vendor/server/data/enums/key_item.yaml),
        // item 4509 = Flask of Distilled Water (vendor/server/sql/item_basic.sql).
        let text = "Obtained key item: {KeyItem:0}. Also {Item:1}.".to_string();
        assert_eq!(
            substitute_entity_names(text, &[1, 4509], &ItemWording::default()),
            "Obtained key item: Zeruhn Report. Also Flask of Distilled Water."
        );
    }

    #[test]
    fn article_slot_prints_nothing_without_item_data() {
        let text = "It's {ItemArticle:1} {Item:1}.".to_string();
        assert_eq!(
            substitute_entity_names(text, &[0, 4509], &ItemWording::default()),
            "It's  Flask of Distilled Water."
        );
    }

    /// Gold World Pass item list I rows for a Hume male (items 14450 and
    /// 15408) use the install's log wording, not an article with no name.
    #[test]
    fn gold_world_pass_swimsuit_rows_use_the_hume_item_names() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let items = ItemWording::new(Some(Arc::new(root)));
        let row = "{Capitalize}{ItemArticle:0} {Item:0}.";
        assert_eq!(
            substitute_entity_names(row.to_string(), &[14450], &items),
            "A Hume gilet."
        );
        assert_eq!(
            substitute_entity_names(row.to_string(), &[15408], &items),
            "A pair of Hume trunks."
        );
    }

    /// Item 0 is unused and its DAT log name is a lone period. It must not
    /// print an article or a placeholder in front of that period.
    #[test]
    fn article_slot_prints_nothing_for_a_placeholder_item_name() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let items = ItemWording::new(Some(Arc::new(root)));
        let text = "{ItemArticle:0} {Item:0}.".to_string();
        assert_eq!(substitute_entity_names(text, &[0], &items), " .");
        assert_eq!(
            substitute_entity_names("Able to create {Item:0}.".to_string(), &[0], &items),
            "Able to create ."
        );
        assert_eq!(
            substitute_entity_names("Purchase 0 {ItemPlural}{Item:0}?".to_string(), &[0], &items),
            "Purchase 0 ?"
        );
        assert_eq!(
            substitute_entity_names("Got {Item:0}.".to_string(), &[60000], &items),
            "Got ."
        );
        let spans =
            spanned_entity_names("You cannot obtain the {Item:0}.\nCome back.", &[0], &items);
        assert_eq!(
            spans,
            [ffxi_dat::sysmes::Span {
                text: "You cannot obtain the .\nCome back.".to_string(),
                kind: ffxi_dat::sysmes::SpanKind::Text,
            }]
        );
    }

    /// An article at the start of a line or sentence is capitalised; one in
    /// the middle of a sentence stays lower case.
    #[test]
    fn item_article_at_a_sentence_start_is_capitalised() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let items = ItemWording::new(Some(Arc::new(root)));
        let line = |text: &str| substitute_entity_names(text.to_string(), &[536], &items);
        assert_eq!(
            line("{ItemArticle:0} {Item:0} will cost you."),
            "An adventurer coupon will cost you."
        );
        assert_eq!(
            line("Hello. {ItemArticle:0} {Item:0} is yours."),
            "Hello. An adventurer coupon is yours."
        );
        assert_eq!(
            line("First line.\n{ItemArticle:0} {Item:0} follows."),
            "First line.\nAn adventurer coupon follows."
        );
        assert_eq!(
            line("It's {ItemArticle:0} {Item:0}."),
            "It's an adventurer coupon."
        );
    }

    /// Fellow quest topic 2 opens its line with an ellipsis, then an article
    /// slot: zone 231 entry 14089.
    #[test]
    fn item_article_after_a_leading_ellipsis_stays_lower_case() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let root = Arc::new(root);
        let strings = load_strings(Some(&root), 231).expect("zone 231 dialog");
        let items = ItemWording::new(Some(root));
        let icecap_rolanberry = 4556;
        let text = strings.text(14089).expect("entry");
        let line = substitute_entity_names(text, &[icecap_rolanberry; 16], &items);
        assert!(
            line.starts_with("...a serving of icecap rolanberry, "),
            "{line:?}"
        );
    }

    /// Treasure Casket event 1001 rows (zone 101): the article and singular
    /// log name at sentence start, the lower-case article mid-sentence, and the
    /// item span that the choice window draws in the item colour.
    #[test]
    fn casket_item_choice_rows_capitalise_the_article_and_span_only_the_name() {
        use ffxi_dat::sysmes::SpanKind;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let items = ItemWording::new(Some(Arc::new(root)));
        let row = "{Capitalize}{ItemArticle:0} {Item:0}.";
        for (id, want) in [
            (4113, "A potion +1."),
            (4150, "A flask of eye drops."),
            (4423, "A bottle of apple juice."),
        ] {
            assert_eq!(
                substitute_entity_names(row.to_string(), &[id], &items),
                want
            );
            let spans = spanned_entity_names(row, &[id], &items);
            let item: Vec<&str> = spans
                .iter()
                .filter(|s| s.kind == SpanKind::Item)
                .map(|s| s.text.as_str())
                .collect();
            assert_eq!(item, [&want[2..want.len() - 1]]);
        }
        let mid = "You receive {ItemArticle:0} {Item:0}.";
        assert_eq!(
            substitute_entity_names(mid.to_string(), &[4150], &items),
            "You receive a flask of eye drops."
        );
        let spans = spanned_entity_names(mid, &[4150], &items);
        let item: Vec<&str> = spans
            .iter()
            .filter(|s| s.kind == SpanKind::Item)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(item, ["flask of eye drops"]);
    }

    /// The zone "You obtain" entry carries a counted item kind. The reference
    /// prints the plural log name for a stack ("You obtain 12 pickaxes!") and the
    /// article for a count of one. A plain number stays a number.
    #[test]
    fn counted_item_slots_take_the_plural_log_name_unless_the_count_is_one() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let items = ItemWording::new(Some(Arc::new(root)));
        let text = "You obtain {ItemCount:1} {ItemNumber:1}{Item:0}!";
        let line = |params: &[i32]| {
            let text = substitute_nums(text.to_string(), params);
            let spans = spanned_entity_names(&text, params, &items);
            let named: Vec<String> = spans
                .iter()
                .filter(|s| s.kind == ffxi_dat::sysmes::SpanKind::Item)
                .map(|s| s.text.clone())
                .collect();
            (substitute_entity_names(text, params, &items), named)
        };
        assert_eq!(
            line(&[605, 12]),
            ("You obtain 12 pickaxes!".into(), vec!["pickaxes".into()])
        );
        assert_eq!(
            line(&[605, 1]),
            ("You obtain a pickaxe!".into(), vec!["pickaxe".into()])
        );
        assert_eq!(line(&[4148, 1]).0, "You obtain an antidote!");
        assert_eq!(line(&[605]).0, "You obtain 0 pickaxes!");
        assert_eq!(
            substitute_nums("{Num:1} {ItemNumber:1}{Item:0}".into(), &[605, 1]),
            "1 {ItemNumber:1}{Item:0}"
        );
        assert_eq!(line(&[4112, 3]).0, "You obtain 3 potions!");
        assert_eq!(line(&[5196, 6]).0, "You obtain 6 strips of buffalo jerky!");
        assert_eq!(
            substitute_entity_names("{ItemPlural}{Item:0}".into(), &[605], &items),
            "pickaxes"
        );
        assert_eq!(
            substitute_entity_names("Obtained: {Capitalize}{Item:0}.".into(), &[28540], &items),
            "Obtained: Warp ring."
        );
    }

    #[test]
    fn a_numbered_member_name_follows_the_member_number() {
        let player = DialogPlayer {
            numbered_names: vec![(2, "Zeid".into()), (1, "Volker".into())],
            ..DialogPlayer::named("Daisy")
        };
        let line = |text: &str| substitute_numbered_names(text.to_string(), &player);
        assert_eq!(line("{NumberedMemberName:0} waits."), "Daisy waits.");
        assert_eq!(line("{NumberedMemberName:1} waits."), "Volker waits.");
        assert_eq!(line("{NumberedMemberName:3} waits."), " waits.");
    }

    /// Without the item table no article is known, so the count stays a digit.
    #[test]
    fn an_item_count_prints_its_number_without_an_article() {
        let line = |text: &str, params: &[i32]| {
            substitute_entity_names(text.to_string(), params, &ItemWording::default())
        };
        let obtain = "Got {ItemCount:1} {ItemNumber:1}{Item:0}.";
        assert!(line(obtain, &[605, 1]).starts_with("Got 1 "));
        assert!(line(obtain, &[605, 2]).starts_with("Got 2 "));
        assert_eq!(line("Got {ItemCount:0}.", &[1]), "Got 1.");
        assert_eq!(counted_item(" {ItemNumber:1}{Item:0}.", "1"), Some(0));
        assert_eq!(counted_item(" {ItemNumber:2}{Item:0}.", "1"), None);
        let mut out = "Got one. ".to_string();
        push_article(&mut out, "an");
        assert_eq!(out, "Got one. An");
    }

    /// The Mog House first-talk line names three items: one without an
    /// article slot and two behind one. The reference prints every name in its
    /// log form (kuluu-next-yxn4.25).
    #[test]
    fn plain_and_articled_item_slots_print_log_names() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let items = ItemWording::new(Some(Arc::new(root)));
        let text = "I figure all I'll need is a good {Item:0}, {ItemArticle:1} {Item:1}, and {ItemArticle:2} {Item:2} to have this fixed up good as new, kupo!";
        let params = [2757, 2758, 2759];
        assert_eq!(
            substitute_entity_names(text.to_string(), &params, &items),
            "I figure all I'll need is a good Orcish armor plate, a Quadav backscale, and a block of Yagudo caulk to have this fixed up good as new, kupo!"
        );
        let spans = spanned_entity_names(text, &params, &items);
        let named: Vec<&str> = spans
            .iter()
            .filter(|s| s.kind == ffxi_dat::sysmes::SpanKind::Item)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(
            named,
            [
                "Orcish armor plate",
                "Quadav backscale",
                "block of Yagudo caulk"
            ]
        );
    }

    /// The full-bag quest reward refusal at Olbergieut (Northern San d'Oria,
    /// zone 231 entry 6595) names the cotton cape in the install's log form
    /// (kuluu-next-0x8c.8).
    #[test]
    fn full_bag_refusal_prints_the_install_log_name() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry 6595 observed on retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Surveythrr".into());
        let (text, log_mode) = session
            .zone_chat_text(231, 6595, &[13584])
            .expect("refusal entry");
        assert_eq!(log_mode, None, "the packet Type supplies mode 142");
        let cleaned = ffxi_event::clean_display(&text, &[13584]);
        assert_eq!(
            cleaned,
            "You cannot obtain the {Item:0}.\nCome back after sorting your inventory."
        );
        let spans = spanned_entity_names(&cleaned, &[13584], session.item_wording());
        assert_eq!(
            spans,
            [
                ffxi_dat::sysmes::Span {
                    text: "You cannot obtain the ".to_string(),
                    kind: ffxi_dat::sysmes::SpanKind::Text,
                },
                ffxi_dat::sysmes::Span {
                    text: "cotton cape".to_string(),
                    kind: ffxi_dat::sysmes::SpanKind::Item,
                },
                ffxi_dat::sysmes::Span {
                    text: ".\nCome back after sorting your inventory.".to_string(),
                    kind: ffxi_dat::sysmes::SpanKind::Text,
                },
            ]
        );
    }

    /// The Bastok Mines coupon line as the reference prints it
    /// (docs/event-mines-opening-live-observations.json).
    #[test]
    fn article_slot_and_item_use_the_game_wording() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let items = ItemWording::new(Some(Arc::new(root)));
        let text = "It's {ItemArticle:7} {Item:7}.";
        let params = [0, 0, 0, 0, 0, 0, 0, 536];
        assert_eq!(
            substitute_entity_names(text.to_string(), &params, &items),
            "It's an adventurer coupon."
        );
        let spans = spanned_entity_names(text, &params, &items);
        let item: Vec<&str> = spans
            .iter()
            .filter(|s| s.kind == ffxi_dat::sysmes::SpanKind::Item)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(item, ["adventurer coupon"]);
    }

    /// The Mog Cowboy prize row (zone 100 entry 8329) starts with a capital
    /// article in the reference: "A drover's belt (10 brands)."
    #[test]
    fn a_capitalise_flag_before_the_article_slot_capitalises_the_article() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let items = ItemWording::new(Some(Arc::new(root)));
        let row = "{Capitalize}{ItemArticle:6} {Item:6} ({Num:7} brands).";
        let params = [0, 0, 0, 0, 0, 0, 15919, 10];
        assert_eq!(
            substitute_entity_names(row.to_string(), &params, &items),
            "A drover's belt ({Num:7} brands)."
        );
    }

    /// The Northern San d'Oria porter moogle lines (zone 231 entries 18169 and
    /// 18183) open with 7F 80 before the article slot; the reference printed
    /// "A moogle storage slip 01 will cost you" and "An Ares' mask, yes?".
    /// Entry 18183 with a consonant item checks the capitalised "A".
    #[test]
    fn porter_moogle_lines_capitalise_their_opening_article() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let root = Arc::new(root);
        let strings = load_strings(Some(&root), 231).expect("zone 231 dialog");
        let items = ItemWording::new(Some(root));
        let line = |entry: usize, params: &[i32]| {
            let text = strings.text(entry).expect("entry");
            substitute_entity_names(text, params, &items)
        };
        assert!(
            line(18183, &[15919]).starts_with("A drover's belt, yes?"),
            "{:?}",
            line(18183, &[15919])
        );
    }

    /// The Attohwa Chasm excavation lines (zone 7 entries 7232 and 7236) as
    /// the reference prints them: the article and the log form for both the
    /// articled slot and the plain tool slot.
    #[test]
    fn gathering_point_lines_use_the_game_wording() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let items = ItemWording::new(Some(Arc::new(root)));
        let pickaxe = 605;
        let little_worm = 17396;
        let examine = "Mining is possible here if you have {ItemArticle:0} {Item:0}.";
        assert_eq!(
            substitute_entity_names(examine.to_string(), &[pickaxe], &items),
            "Mining is possible here if you have a pickaxe."
        );
        let broke = "You dig up {ItemArticle:0} {Item:0}, but your {Item:7} breaks in the process.";
        let params = [little_worm, 0, 0, 0, 0, 0, 0, pickaxe];
        let spans = spanned_entity_names(broke, &params, &items);
        let text: String = spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            text,
            "You dig up a little worm, but your pickaxe breaks in the process."
        );
        let named: Vec<&str> = spans
            .iter()
            .filter(|s| s.kind == ffxi_dat::sysmes::SpanKind::Item)
            .map(|s| s.text.as_str())
            .collect();
        assert_eq!(named, ["little worm", "pickaxe"]);
    }

    fn forecast_wording() -> ItemWording {
        let mut forms: Vec<(String, String)> = (0..ffxi_dat::weather_names::WEATHER_COUNT)
            .map(|_| (String::new(), String::new()))
            .collect();
        forms[1] = ("sunshine".into(), "sunny".into());
        forms[8] = ("dust storms".into(), "dusty".into());
        ItemWording::with_weather(ffxi_dat::weather_names::WeatherNames::from_forms(forms))
    }

    /// The forecaster's lines as the reference printed them for Valkurm
    /// Dunes: the adjective slot, then the noun slot.
    #[test]
    fn weather_markers_print_the_adjective_and_the_noun() {
        let wording = forecast_wording();
        let today =
            "Today, that area's weather will be {WeatherAdjective:0} with a chance of {Weather:1}.";
        assert_eq!(
            substitute_weather_names(today.to_string(), &[8, 1], &wording),
            "Today, that area's weather will be dusty with a chance of sunshine."
        );
        assert_eq!(
            substitute_weather_names(today.to_string(), &[1, 8], &wording),
            "Today, that area's weather will be sunny with a chance of dust storms."
        );
    }

    #[test]
    fn leaves_weather_markers_when_unresolvable() {
        let text = "{WeatherAdjective:0} {Weather:1} {Weather:5}".to_string();
        assert_eq!(
            substitute_weather_names(text.clone(), &[-1, 20], &forecast_wording()),
            text
        );
        assert_eq!(
            substitute_weather_names(text.clone(), &[8, 1], &ItemWording::default()),
            text
        );
    }

    /// The installed zone-245 forecast entry decodes to weather markers and
    /// prints the reference wording. Self-skips without an install.
    #[test]
    fn installed_forecast_line_prints_the_reference_wording() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let root = Arc::new(root);
        let strings = load_strings(Some(&root), 245).expect("zone 245 dialog strings");
        let text = (0..strings.len())
            .filter_map(|i| strings.text(i))
            .find(|t| t.starts_with("Today, that area's weather will be"))
            .expect("forecast line");
        let wording = ItemWording::new(Some(root));
        let shown = substitute_weather_names(text, &[8, 1], &wording);
        assert!(
            shown
                .starts_with("Today, that area's weather will be dusty with a chance of sunshine."),
            "{shown:?}"
        );
    }

    /// A server zone message (TALKNUM) that names weathers takes the same
    /// resolver as the event dialog. Self-skips without an install.
    #[test]
    fn zone_message_with_weather_tags_prints_weather_names() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let root = Arc::new(root);
        let strings = load_strings(Some(&root), 245).expect("zone 245 dialog strings");
        let index = (0..strings.len())
            .find(|&i| {
                strings.text(i).is_some_and(|t| {
                    t.starts_with("Today, that area's weather will be {WeatherAdjective:0}")
                })
            })
            .expect("forecast entry");
        let mut session = DialogSession::new(Some(root), "Zeid".into());
        let (text, _) = session
            .zone_chat_text(245, index as u16, &[8, 1])
            .expect("zone chat text");
        assert_eq!(
            ffxi_event::clean_display(&text, &[8, 1]),
            "Today, that area's weather will be dusty with a chance of sunshine."
        );
    }

    #[test]
    fn leaves_an_entity_marker_for_a_negative_id() {
        let text = "Got {KeyItem:0}.".to_string();
        assert_eq!(
            substitute_entity_names(text, &[-1], &ItemWording::default()),
            "Got {KeyItem:0}."
        );
    }

    /// The reference prints no name for the key item of event 200 when a GM starts it without
    /// parameters (paired check of 2026-12-26).
    #[test]
    fn a_name_without_its_parameter_prints_nothing() {
        for marker in [
            "KeyItem",
            "KeyItemArticled",
            "KeyItemPlural",
            "Item",
            "ItemLog",
            "ItemPluralLog",
        ] {
            let text = format!("Got {{{marker}:0}}.");
            let items = ItemWording::default();
            assert_eq!(
                substitute_entity_names(text.clone(), &[], &items),
                "Got .",
                "{marker}"
            );
            let spans: String = spanned_entity_names(&text, &[], &items)
                .into_iter()
                .map(|span| span.text)
                .collect();
            assert_eq!(spans, "Got .", "{marker}");
        }
    }

    #[test]
    fn frame_log_mode_reaches_the_dialog() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 1,
            act_index: 1,
            event_id: 1038,
            agent_event_id: 1,
            npc_name: None,
        };
        let frame = ffxi_event::DialogFrame {
            placement: None,
            speaker_index: None,
            text: "Your  will be consumed.".to_string(),
            choices: Vec::new(),
            params: Vec::new(),
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            default_choice: 0,
            choice_ids: Vec::new(),
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_card: None,
            maze_view: None,
            query_serial: 0,
            string_slots: Default::default(),
            name_slots: Default::default(),
            log_mode: Some(123),
        };
        let dialog = frame_to_dialog(
            &active,
            frame,
            &DialogPlayer::named("Zeid"),
            &ItemWording::default(),
            &[],
            false,
        );
        assert_eq!(dialog.log_mode, std::num::NonZeroU8::new(123));
    }

    #[test]
    fn frame_params_reach_dialog_nums_and_text() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 0x0102,
            act_index: 4,
            event_id: 9,
            agent_event_id: (0x0102u32 << 16) | 9,
            npc_name: Some("Trion".to_string()),
        };
        let frame = ffxi_event::DialogFrame {
            placement: None,
            speaker_index: Some(4),
            text: "{SpeakerName}: {Num:1} gil, {PlayerName}.".to_string(),
            choices: vec!["Pay {Num:1}.".to_string(), "Decline.".to_string()],
            params: vec![0, 250],
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            default_choice: 1,
            choice_ids: vec![0, 1],
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_card: None,
            maze_view: None,
            query_serial: 1,
            string_slots: Default::default(),
            name_slots: Default::default(),
            log_mode: None,
        };
        let dialog = frame_to_dialog(
            &active,
            frame,
            &DialogPlayer::named("Zeid"),
            &ItemWording::default(),
            &[],
            true,
        );
        assert_eq!(dialog.default_choice, Some(1), "the script's opening row");
        assert_eq!(dialog.nums, vec![0, 250]);
        assert_eq!(dialog.prompt.as_deref(), Some("Trion: 250 gil, Zeid."));
        assert_eq!(dialog.choices, vec!["Pay 250.", "Decline."]);
        assert!(dialog.cancel_armed, "the VM's cancel flag rides the frame");
    }

    /// A speech frame keeps the runs its event string set with `{SetColor:n}`
    /// as offsets into the substituted prompt (kuluu-next-yxn4.84).
    #[test]
    fn frame_prompt_carries_its_colour_runs() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 0x0102,
            act_index: 4,
            event_id: 9,
            agent_event_id: (0x0102u32 << 16) | 9,
            npc_name: Some("Keturah".to_string()),
        };
        let frame = ffxi_event::DialogFrame {
            placement: None,
            speaker_index: Some(4),
            text: "the all \u{e305}new\u{e301}, completely \u{e305}original\u{e301} game"
                .to_string(),
            choices: Vec::new(),
            params: Vec::new(),
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            default_choice: 0,
            choice_ids: Vec::new(),
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_card: None,
            maze_view: None,
            query_serial: 1,
            string_slots: Default::default(),
            name_slots: Default::default(),
            log_mode: None,
        };
        let dialog = frame_to_dialog(
            &active,
            frame,
            &DialogPlayer::named("Zeid"),
            &ItemWording::default(),
            &[],
            false,
        );
        let prompt = dialog.prompt.as_deref().expect("prompt");
        assert_eq!(prompt, "the all new, completely original game");
        let runs: Vec<_> = dialog
            .prompt_colors
            .iter()
            .map(|run| (&prompt[run.start as usize..run.end as usize], run.code))
            .collect();
        assert_eq!(runs, [("new", 5), ("original", 5)]);
    }

    /// A query title that names a key item carries the key-item run over the
    /// name alone, so the article and the question stay in the body colour.
    #[test]
    fn a_query_title_carries_its_key_item_run() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 0x0102,
            act_index: 4,
            event_id: 9,
            agent_event_id: (0x0102u32 << 16) | 9,
            npc_name: Some("Phantom Gems".to_string()),
        };
        let frame = ffxi_event::DialogFrame {
            placement: None,
            speaker_index: Some(4),
            text: format!("Receive the {{{MARKER_KEY_ITEM}:0}}?"),
            choices: vec!["Yes.".to_string(), "No.".to_string()],
            params: vec![2544],
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            default_choice: 1,
            choice_ids: Vec::new(),
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_card: None,
            maze_view: None,
            query_serial: 0,
            string_slots: Default::default(),
            name_slots: Default::default(),
            log_mode: None,
        };
        let dialog = frame_to_dialog(
            &active,
            frame,
            &DialogPlayer::named("Zeid"),
            &two_key_item_wording(),
            &[],
            false,
        );
        let prompt = dialog.prompt.as_deref().expect("prompt");
        let runs: Vec<_> = dialog
            .prompt_colors
            .iter()
            .map(|run| (&prompt[run.start as usize..run.end as usize], run.code))
            .collect();
        let name = two_key_item_wording()
            .key_item_name(2544)
            .expect("fixture key item");
        assert_eq!(runs, [(name.as_str(), kuluu_snapshot::CHOICE_RUN_KEY_ITEM)]);
        assert!(prompt.starts_with("Receive the "), "{prompt}");
    }

    /// The event item-information card's item rides the frame to the viewer.
    #[test]
    fn frame_item_card_reaches_the_dialog() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 0x0102,
            act_index: 4,
            event_id: 9,
            agent_event_id: (0x0102u32 << 16) | 9,
            npc_name: Some("Temenos Furnace".to_string()),
        };
        let frame = ffxi_event::DialogFrame {
            placement: None,
            speaker_index: Some(4),
            text: "Able to create {Item:2}.".to_string(),
            choices: Vec::new(),
            params: vec![10018, 10019, 10022],
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            default_choice: 0,
            choice_ids: Vec::new(),
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_card: Some(10022),
            maze_view: None,
            query_serial: 0,
            string_slots: Default::default(),
            name_slots: Default::default(),
            log_mode: None,
        };
        let dialog = frame_to_dialog(
            &active,
            frame,
            &DialogPlayer::named("Zeid"),
            &ItemWording::default(),
            &[],
            true,
        );
        assert_eq!(dialog.item_card, Some(10022));
    }

    /// An item-aware query keeps the item of each shown row for the viewer's
    /// item help window.
    #[test]
    fn frame_item_rows_reach_the_dialog() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 0x0102,
            act_index: 4,
            event_id: 9,
            agent_event_id: (0x0102u32 << 16) | 9,
            npc_name: Some("Dremi".to_string()),
        };
        let frame = ffxi_event::DialogFrame {
            placement: None,
            speaker_index: Some(4),
            text: "Which would you like?".to_string(),
            choices: vec!["Nothing.".to_string(), "Potion: 30 silt.".to_string()],
            params: Vec::new(),
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            default_choice: 0,
            choice_ids: vec![0, 1],
            map_rows: Vec::new(),
            item_rows: vec![
                None,
                Some(ffxi_event::ItemRow {
                    item: 4112,
                    data: Some(ffxi_event::ItemRowData {
                        extdata: [2; 12],
                        opens_at_augments: true,
                    }),
                }),
            ],
            item_card: None,
            maze_view: None,
            query_serial: 1,
            string_slots: Default::default(),
            name_slots: Default::default(),
            log_mode: None,
        };
        let dialog = frame_to_dialog(
            &active,
            frame,
            &DialogPlayer::named("Zeid"),
            &ItemWording::default(),
            &[],
            true,
        );
        assert_eq!(dialog.item_rows, vec![None, Some(4112)]);
        let data = kuluu_snapshot::EventItemData {
            extdata: [2; 12],
            opens_at_augments: true,
        };
        assert_eq!(dialog.item_row_data, vec![None, Some(data)]);
    }

    /// A Magian trial row prints its item through a tag whose id rides the
    /// frame parameters, so the row names that item for the query window.
    #[test]
    fn item_tag_rows_name_their_item() {
        let tag = format!("{{{MARKER_ITEM}:1}}");
        let log = format!("{{{MARKER_ITEM_LOG}:0}}");
        let choices = vec![
            format!("Required item: {tag}."),
            "View details.".to_string(),
            format!("Reward item: {log}."),
            format!("Empty item: {{{MARKER_ITEM}:2}}."),
        ];
        let rows = tagged_item_rows(&choices, &[19333, 19334, 0]);
        assert_eq!(rows, vec![Some(19334), None, Some(19333), None]);
    }

    /// "Receive linkpearl." of the concierge detail names item 515 in its tag,
    /// not through a parameter. The reference draws that name green
    /// (docs/linkshell-concierge-pick-paired-observation-implement-084c-w294-20261225.json).
    #[test]
    fn a_literal_item_tag_row_names_its_item() {
        let entry: &[u8] = b"Which?\x07\x0bReceive \x01\x05 \x82\x83\x84\x80.\x07Back.";
        let strings = StringDat::parse(&synth_dat(&[entry])).unwrap();
        let (_, choices) = strings.menu(0).expect("a menu");
        assert_eq!(tagged_item_rows(&choices, &[]), [Some(515), None]);
    }

    /// A tagged row's item stays out of `item_rows`, which opens the item
    /// card only for an item-aware query.
    #[test]
    fn item_tag_rows_leave_item_rows_empty() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 0x0102,
            act_index: 4,
            event_id: 9,
            agent_event_id: (0x0102u32 << 16) | 9,
            npc_name: Some("Magian Moogle".to_string()),
        };
        let frame = ffxi_event::DialogFrame {
            placement: None,
            speaker_index: Some(4),
            text: "~Trial 3~".to_string(),
            choices: vec![
                format!("Required item: {{{MARKER_ITEM}:1}}."),
                "View details.".to_string(),
                format!("Reward item: {{{MARKER_ITEM}:0}}."),
            ],
            params: vec![19333, 19334],
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            default_choice: 0,
            choice_ids: vec![0, 1, 2],
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_card: None,
            maze_view: None,
            query_serial: 1,
            string_slots: Default::default(),
            name_slots: Default::default(),
            log_mode: None,
        };
        let dialog = frame_to_dialog(
            &active,
            frame,
            &DialogPlayer::named("Zeid"),
            &ItemWording::default(),
            &[],
            true,
        );
        assert!(dialog.item_rows.is_empty(), "no item-aware query");
        assert_eq!(
            dialog.choice_item_tags,
            vec![Some(19334), None, Some(19333)]
        );
    }

    /// The live frame shape of the naming word list: the header holds only
    /// the name slot, and the word rows are the choices
    /// (ffxi-event/tests/naming_word_list.rs drives the same frame from the DAT).
    #[test]
    fn the_naming_word_list_frame_prints_unknown_marks_in_its_header() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 0x0102,
            act_index: 4,
            event_id: 823,
            agent_event_id: (0x0102u32 << 16) | 823,
            npc_name: None,
        };
        let frame = ffxi_event::DialogFrame {
            placement: None,
            speaker_index: None,
            text: "Choose a word.({ChocoboName:0})".to_string(),
            choices: vec!["{NamingWord:0}".to_string(), "{NamingWord:1}".to_string()],
            params: vec![12, 13],
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            default_choice: 0,
            choice_ids: vec![0, 1],
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_card: None,
            maze_view: None,
            query_serial: 1,
            string_slots: [
                "???".to_string(),
                String::new(),
                String::new(),
                String::new(),
            ],
            name_slots: Default::default(),
            log_mode: None,
        };
        let dialog = frame_to_dialog(
            &active,
            frame,
            &DialogPlayer::named("Zeid"),
            &ItemWording::default(),
            &[],
            false,
        );
        assert_eq!(dialog.prompt.as_deref(), Some("Choose a word.(???)"));
    }

    fn chocobo_license_wording() -> ItemWording {
        let row = ffxi_dat::KeyItemText {
            category: 2,
            section: None,
            name: "chocobo license".to_string(),
            plural: String::new(),
            description: Vec::new(),
        };
        ItemWording::with_key_items(ffxi_dat::KeyItemTextTable::from_entries(
            [(138, row)].into_iter().collect(),
        ))
    }

    fn two_key_item_wording() -> ItemWording {
        let row = |name: &str| ffxi_dat::KeyItemText {
            category: 1,
            section: None,
            name: name.to_string(),
            plural: String::new(),
            description: Vec::new(),
        };
        ItemWording::with_key_items(ffxi_dat::KeyItemTextTable::from_entries(
            [(2544, row("job breaker")), (606, row("limit breaker"))]
                .into_iter()
                .collect(),
        ))
    }

    /// The Pilgrim Moogle's "I want a moglophone." row: the key-item name,
    /// without its article, is the one coloured run of the substituted row.
    #[test]
    fn choice_row_colours_the_key_item_name_without_its_article() {
        let wording = two_key_item_wording();
        let raw = "I want {KeyItemArticled:0}.";
        let names = key_item_names(raw, &[2544], &wording);
        assert_eq!(names, ["job breaker"]);
        let text = "I want a job breaker.";
        let runs = key_item_runs(text, &names);
        assert_eq!(runs.len(), 1);
        let run = runs[0];
        assert_eq!(&text[run.start as usize..run.end as usize], "job breaker");
        assert_eq!(run.code, kuluu_snapshot::CHOICE_RUN_KEY_ITEM);
        assert!(key_item_names("Tell me more.", &[2544], &wording).is_empty());
    }

    #[test]
    fn key_item_markers_print_the_install_log_form_in_each_span() {
        use ffxi_dat::sysmes::SpanKind;
        let wording = two_key_item_wording();
        let text = "You find {KeyItem:0}, {KeyItem:1} and {KeyItem:2}.";
        let params = [2544, 606, 2544];
        assert_eq!(
            substitute_entity_names(text.to_string(), &params, &wording),
            "You find job breaker, limit breaker and job breaker."
        );
        let kinds: Vec<_> = spanned_entity_names(text, &params, &wording)
            .into_iter()
            .map(|s| (s.text, s.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("You find ".to_string(), SpanKind::Text),
                ("job breaker".to_string(), SpanKind::KeyItem),
                (", ".to_string(), SpanKind::Text),
                ("limit breaker".to_string(), SpanKind::KeyItem),
                (" and ".to_string(), SpanKind::Text),
                ("job breaker".to_string(), SpanKind::KeyItem),
                (".".to_string(), SpanKind::Text),
            ]
        );
    }

    #[test]
    fn the_capitalise_flag_capitalises_only_the_name_it_precedes() {
        use ffxi_dat::sysmes::SpanKind;
        let wording = two_key_item_wording();
        let text = "Obtained key item: {Capitalize}{KeyItem:0}, not {KeyItem:1}.";
        let params = [2544, 606];
        assert_eq!(
            substitute_entity_names(text.to_string(), &params, &wording),
            "Obtained key item: Job breaker, not limit breaker."
        );
        let kinds: Vec<_> = spanned_entity_names(text, &params, &wording)
            .into_iter()
            .map(|s| (s.text, s.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("Obtained key item: ".to_string(), SpanKind::Text),
                ("Job breaker".to_string(), SpanKind::KeyItem),
                (", not ".to_string(), SpanKind::Text),
                ("limit breaker".to_string(), SpanKind::KeyItem),
                (".".to_string(), SpanKind::Text),
            ]
        );
        assert_eq!(
            substitute_entity_names("a{Capitalize}b".to_string(), &[], &wording),
            "ab",
            "a flag with no name after it prints nothing"
        );
    }

    #[test]
    fn key_item_id_zero_and_unknown_expand_to_empty() {
        let wording = ItemWording::default();
        let text = "I need to see your {KeyItem:7}. You will need {KeyItemArticled:7} to get in.";
        let params = [0, 0, 0, 0, 0, 0, 0, 0];
        let expected = "I need to see your . You will need  to get in.";
        assert_eq!(
            substitute_entity_names(text.to_string(), &params, &wording),
            expected
        );
        let spans = spanned_entity_names(text, &params, &wording);
        assert_eq!(
            spans,
            [ffxi_dat::sysmes::Span {
                text: expected.to_string(),
                kind: ffxi_dat::sysmes::SpanKind::Text,
            }]
        );
        let unknown = [0, 0, 0, 0, 0, 0, 0, 65535];
        assert_eq!(
            substitute_entity_names(text.to_string(), &unknown, &wording),
            expected
        );
    }

    #[test]
    fn articled_key_item_prints_the_install_article_and_name() {
        let wording = chocobo_license_wording();
        let text = "you must possess {KeyItemArticled:7} and have";
        let params = [0, 0, 0, 0, 0, 0, 0, 138];
        assert_eq!(
            substitute_entity_names(text.to_string(), &params, &wording),
            "you must possess a chocobo license and have"
        );
        let spans = spanned_entity_names(text, &params, &wording);
        let kinds: Vec<_> = spans.iter().map(|s| (s.text.as_str(), s.kind)).collect();
        use ffxi_dat::sysmes::SpanKind;
        assert_eq!(
            kinds,
            [
                ("you must possess a ", SpanKind::Text),
                ("chocobo license", SpanKind::KeyItem),
                (" and have", SpanKind::Text),
            ]
        );
        assert_eq!(
            substitute_entity_names(text.to_string(), &[], &wording),
            "you must possess  and have",
            "a missing parameter prints no name"
        );
    }

    #[test]
    fn event_text_flags_the_articled_key_item_and_clears_chocobo_names() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 17735730,
            act_index: 50,
            event_id: 1,
            agent_event_id: 1,
            npc_name: Some("Azette".to_string()),
        };
        let frame = |text: &str, params: Vec<i32>| ffxi_event::DialogFrame {
            speaker_index: Some(50),
            text: text.to_string(),
            choices: Vec::new(),
            params,
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            placement: None,
            default_choice: 0,
            choice_ids: Vec::new(),
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_card: None,
            maze_view: None,
            query_serial: 1,
            string_slots: Default::default(),
            name_slots: Default::default(),
            log_mode: None,
        };
        let wording = chocobo_license_wording();
        let license = frame(
            "you must possess {KeyItemArticled:7} and have",
            vec![0, 0, 0, 0, 0, 0, 0, 138],
        );
        let dialog = frame_to_dialog(
            &active,
            license,
            &DialogPlayer::named("Zeid"),
            &wording,
            &[],
            false,
        );
        assert_eq!(
            dialog.prompt.as_deref(),
            Some("you must possess a chocobo license and have")
        );
        assert!(dialog.contains_item, "the log colours the key item");

        let header = frame("Debug menu for {ChocoboName:0}{ChocoboName:1}:", Vec::new());
        let dialog = frame_to_dialog(
            &active,
            header,
            &DialogPlayer::named("Zeid"),
            &wording,
            &[],
            false,
        );
        assert_eq!(dialog.prompt.as_deref(), Some("Debug menu for :"));
    }

    /// The title changer Moozo-Koozo in zone 230 (event 675): the song opens
    /// with the title in parameter 6 and an empty string slot, and each menu
    /// row names the title in its own parameter. The reference prints
    /// "Fodderchief Flayer, a hero's story! The deeds of , in all their
    /// glory" and the row "New Adventurer."
    /// (docs/npc-title-selection-observations-20261122.json).
    #[test]
    fn event_text_names_titles_from_the_title_table() {
        let active = ActiveEvent {
            event_zone: 0,
            unique_no: 17719498,
            act_index: 202,
            event_id: 675,
            agent_event_id: 675,
            npc_name: Some("Moozo-Koozo".to_string()),
        };
        let mut names = vec![String::new(); 207];
        names[0] = "N/A".to_string();
        names[1] = "Fodderchief Flayer".to_string();
        names[206] = "New Adventurer".to_string();
        let wording = ItemWording::with_titles(ffxi_dat::MenuTextTable::from_entries(names));
        let params = vec![0, 206, 0, 0, 0, 0, 1, 0];
        let frame = ffxi_event::DialogFrame {
            placement: None,
            speaker_index: Some(202),
            text: "{Title:6}, a hero's story! The deeds of {ChocoboName:0}, in all their glory"
                .to_string(),
            choices: vec!["None.".to_string(), "{Title:1}.".to_string()],
            params,
            prompt: ffxi_dat::dmsg::DialogPrompt::Manual,
            segments: Vec::new(),
            segment: 0,
            appended_from: None,
            default_choice: 0,
            choice_ids: vec![0, 1],
            map_rows: Vec::new(),
            item_rows: Vec::new(),
            item_card: None,
            maze_view: None,
            query_serial: 1,
            string_slots: Default::default(),
            name_slots: Default::default(),
            log_mode: None,
        };
        let dialog = frame_to_dialog(
            &active,
            frame,
            &DialogPlayer::named("Surveynat"),
            &wording,
            &[],
            false,
        );
        assert_eq!(
            dialog.prompt.as_deref(),
            Some("Fodderchief Flayer, a hero's story! The deeds of , in all their glory")
        );
        assert_eq!(dialog.choices, ["None.", "New Adventurer."]);
    }

    /// Dremi (zone 289) event 9700 with the start flags in the high byte of
    /// parameter 2. It writes the gate of the `Check area blessings.` row only
    /// while flag bit 2 is clear, so a later event with the bit set reads the
    /// value the earlier one left (docs/dremi-query-menu-mask-research-20261202.md).
    /// Self-skips on another install.
    #[test]
    fn installed_dremi_menu_hides_the_row_an_earlier_event_gated() {
        const ROW: &str = "Check area blessings.";
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: event numbers observed on retail-2026-11 only");
            return;
        }
        let root = Arc::new(root);
        let menu = |session: &mut DialogSession, flags: i32| {
            let begin = session.begin_ready(EventTrigger {
                mode: 0,
                event_zone: 289,
                table_id: 289,
                unique_no: 17_961_711,
                act_index: 0,
                event_id: 9700,
                params: vec![0, 0, flags << 24 | 1 << 16],
                npc_name: None,
            });
            let mut advance = match begin.expect("no event is active") {
                Begin::Frame(frame) => Advance::Frame(frame),
                _ => Advance::Waiting,
            };
            for _ in 0..256 {
                advance = match advance {
                    Advance::Frame(frame) if !frame.choices.is_empty() => return frame.choices,
                    Advance::Frame(_) => session.advance(None),
                    Advance::Ended { .. } => panic!("the event ended before its menu"),
                    Advance::Waiting if session.pending_tag().is_some() => {
                        session.apply_pending_num(&[0, 0, 0x7FF << 10, 0, 0, 0, 0, 0]);
                        session.ack_server()
                    }
                    Advance::Waiting => session.tick(0.5),
                };
            }
            panic!("no menu opened");
        };
        let mut session = DialogSession::new(Some(root.clone()), "Test".into());
        menu(&mut session, 2);
        session.clear();
        let later = menu(&mut session, 6);
        assert!(!later.iter().any(|row| row == ROW), "{later:?}");

        let mut session = DialogSession::new(Some(root), "Test".into());
        let first = menu(&mut session, 6);
        assert!(first.iter().any(|row| row == ROW), "{first:?}");
        assert_eq!(first.len(), later.len() + 1);
    }

    /// Zone 232 event 710, Ambleon's Gold World Pass dealer, on the November
    /// install: the session sends c2s 0x01B and waits for the s2c 0x059 reply
    /// before it quotes 1000 gil, then accepts Yes and prints the issued pass.
    /// Self-skips on another install.
    #[test]
    fn installed_ambleon_world_pass_quotes_and_issues_a_pass() {
        use ffxi_event::vm::scene::SceneAction;
        use ffxi_event::{WorldPassReply, WorldPassRequest};

        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: event numbers observed on retail-2026-11 only");
            return;
        }
        let trigger = || EventTrigger {
            mode: 0,
            event_zone: 232,
            table_id: 232,
            unique_no: 17_727_573,
            act_index: 0,
            event_id: 710,
            params: vec![],
            npc_name: None,
        };
        let mut session = DialogSession::new(Some(Arc::new(root)), "Test".into());
        let Begin::Frame(intro) = session.begin_ready(trigger()).unwrap() else {
            panic!("the event should open on the Gold World Pass introduction");
        };
        let intro_text = intro.prompt.clone().unwrap_or_default();
        assert!(intro_text.contains("Gold World Pass"), "{intro_text:?}");
        session.take_scene_actions();
        assert!(matches!(session.advance(None), Advance::Waiting));
        let Advance::Frame(menu) = session.tick(0.0) else {
            panic!("the introduction should lead to the service menu");
        };
        assert!(
            menu.choices
                .iter()
                .any(|choice| choice.contains("Purchase a Gold World Pass")),
            "{:?}",
            menu.choices
        );
        assert!(matches!(session.advance(Some(2)), Advance::Waiting));
        assert!(
            matches!(session.tick(0.0), Advance::Waiting),
            "the taken choice yields"
        );
        assert_eq!(
            session.take_scene_actions(),
            [SceneAction::WorldPassRequest(WorldPassRequest { mode: 2 })]
        );
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        session.apply_world_pass_reply(&WorldPassReply {
            left_num: 0,
            left_hours: 0,
            pass_pop: 1000,
            code: [0; 16],
            reply_type: 3,
            unknown21: 1,
        });
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        let Advance::Frame(quote) = session.tick(0.0) else {
            panic!("the price quote should follow the reply");
        };
        let quote_text = quote.prompt.clone().unwrap_or_default();
        assert!(quote_text.contains("1000 gil"), "{quote_text:?}");
        assert!(quote_text.contains("Gold World Pass"), "{quote_text:?}");
        assert!(matches!(session.advance(None), Advance::Waiting));
        let Advance::Frame(confirm) = session.tick(0.0) else {
            panic!("the quote should lead to the purchase menu");
        };
        let confirm_text = confirm.prompt.clone().unwrap_or_default();
        assert!(
            confirm_text.contains("Purchase a Gold World Pass"),
            "{confirm_text:?}"
        );
        assert_eq!(confirm.choices, ["Yes.", "No."]);
        assert!(matches!(session.advance(Some(0)), Advance::Waiting));
        assert!(
            matches!(session.tick(0.0), Advance::Waiting),
            "the taken choice yields"
        );
        assert_eq!(
            session.take_scene_actions(),
            [SceneAction::WorldPassRequest(WorldPassRequest { mode: 3 })]
        );
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        let mut code = [0u8; 16];
        code[..10].copy_from_slice(b"4082293717");
        session.apply_world_pass_reply(&WorldPassReply {
            left_num: 1,
            left_hours: 167,
            pass_pop: 1000,
            code,
            reply_type: 6,
            unknown21: 1,
        });
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        let Advance::Frame(issued) = session.tick(0.0) else {
            panic!("the issued pass lines should follow the reply");
        };
        let issued_text = issued.prompt.clone().unwrap_or_default();
        assert!(issued_text.contains("4082293717"), "{issued_text:?}");
        assert!(
            issued_text.contains("Number of uses left: 1"),
            "{issued_text:?}"
        );
        assert!(issued_text.contains("167 hours"), "{issued_text:?}");
        assert!(matches!(session.advance(None), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Waiting));
        assert!(matches!(session.tick(0.0), Advance::Ended { .. }));
    }

    /// The installed zone 230 text of the title changer, entries 8984 and
    /// 8991 of the November build, prints the reference's song and menu row.
    /// Self-skips on another install.
    #[test]
    fn installed_title_changer_text_names_the_titles() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let dat = load_strings(Some(&root), 230).expect("zone 230 text");
        let wording = ItemWording::new(Some(Arc::new(root)));
        let params = [0, 206, 0, 0, 0, 0, 1, 0];
        let song = dat.text(8984).expect("song entry");
        let song = substitute_event_strings(
            substitute_title_names(song, &params, &wording),
            &Default::default(),
        );
        assert!(
            song.starts_with("Fodderchief Flayer, a hero's story!"),
            "{song:?}"
        );
        assert!(
            song.contains("The deeds of , in all their glory"),
            "{song:?}"
        );
        let menu = dat.text(8991).expect("menu entry");
        let rows: Vec<String> = menu
            .split('\n')
            .map(|row| substitute_title_names(row.to_string(), &params, &wording))
            .collect();
        assert_eq!(rows[0], "Which title do you return to?");
        assert_eq!(rows[2], "New Adventurer.");
    }

    fn assault_wording() -> ItemWording {
        let row = |progress_id, title: &str| ffxi_dat::journal_metadata::MissionMetadataRow {
            source_row: progress_id,
            progress_id,
            title: title.to_string(),
            detail: String::new(),
        };
        let mut groups: Vec<Option<MissionMetadataTable>> = vec![None; 5];
        groups.push(Some(MissionMetadataTable::from_rows(
            55720,
            vec![
                row(0, "AS"),
                row(1, "Leujaoam Cleansing"),
                row(2, "__Nested"),
            ],
        )));
        ItemWording::with_missions(groups)
    }

    #[test]
    fn a_mission_name_prints_the_title_of_its_group_and_id() {
        let wording = assault_wording();
        let line = "Commencing {MissionName:0:5}!".to_string();
        assert_eq!(
            substitute_mission_names(line.clone(), &[1], &wording),
            "Commencing Leujaoam Cleansing!"
        );
        assert_eq!(
            substitute_mission_names("{MissionName:1:5}.".to_string(), &[0, 2], &wording),
            "Nested."
        );
        // An unknown id, a group without a table, a missing or negative
        // parameter, and no install all print an empty name.
        for (line, params) in [
            (line.clone(), vec![9]),
            ("Commencing {MissionName:0:4}!".to_string(), vec![1]),
            ("Commencing {MissionName:0:200}!".to_string(), vec![1]),
            (line.clone(), vec![]),
            (line.clone(), vec![-1]),
        ] {
            assert_eq!(
                substitute_mission_names(line, &params, &wording),
                "Commencing !"
            );
        }
        assert_eq!(
            substitute_mission_names(line, &[1], &ItemWording::default()),
            "Commencing !"
        );
        assert_eq!(
            substitute_mission_names("No {MissionName:0:5".to_string(), &[1], &wording),
            "No {MissionName:0:5"
        );
    }

    #[test]
    fn a_quest_name_prints_the_title_without_one_plus() {
        let row = |progress_id, title: &str| ffxi_dat::journal_metadata::MissionMetadataRow {
            source_row: progress_id,
            progress_id,
            title: title.to_string(),
            detail: String::new(),
        };
        let mut areas: Vec<Option<MissionMetadataTable>> = vec![None; 7];
        areas.push(Some(MissionMetadataTable::from_rows(
            55722,
            vec![row(0, "Lost in Translocation"), row(1, "+Plus")],
        )));
        let wording = ItemWording::with_quests(areas);
        let line = "{QuestName:0:7}. {QuestName:1:7}. {QuestName:0:6}.".to_string();
        assert_eq!(
            substitute_mission_names(line, &[0, 1], &wording),
            "Lost in Translocation. Plus. ."
        );
    }

    #[test]
    fn bonanza_greeting_and_winning_digits_use_the_installed_entries() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            return;
        }
        let loc = root
            .resolve(ffxi_dat::zone_dat::string_dat_file_id(232))
            .unwrap();
        let bytes = std::fs::read(loc.path_under(&root)).unwrap();
        let dat = ffxi_dat::dmsg::StringDat::parse(&bytes).unwrap();
        let greeting = dat.text(8105).unwrap();
        assert!(greeting.contains("{EventName:2} here"), "{greeting:?}");
        assert_eq!(dat.param_slots(8105), Some(4));
        let wording = ItemWording::new(Some(Arc::new(root)));
        assert!(substitute_event_names(greeting, &[0, 0, 92], &wording)
            .contains("21st Vana'versary Nomad Mog Bonanza here"));
        let (_, rows) = dat.menu(8108).unwrap();
        let mut params = [0; 17];
        params[1] = 2;
        params[2] = 1;
        params[9] = 1;
        params[13] = 1;
        for (row, digits) in rows[..3].iter().zip(["“001”", "“01”", "“0”"]) {
            assert!(
                substitute_nums(row.clone(), &params).contains(digits),
                "{row}"
            );
        }
    }

    /// Zone 246 event 451 (Shami's Coffer, zero parameters) plays its motion,
    /// then sends a 0x43 tag. The survey server answered it 10.6 s after the
    /// event opened; the reference holds a 0x43 tag through such a delay
    /// (docs/chocobo-retire-and-ack-wait-paired-20261208-survey-8d0c-w18.json
    /// part2_slow_ack). Zone 291 event 9100 (Ethereal Ingress) polls the same
    /// tag form at offset 6000, where Kuluu cancelled it.

    #[test]
    fn installed_shami_coffer_waits_for_a_late_tag_ack() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: event offsets observed on retail-2026-11 only");
            return;
        }
        let root = Arc::new(root);
        let ingress = load_event_dat(Some(&root), 291).expect("zone 291 events");
        let (block, _) = ingress
            .block_for_event(0x0112_3344, 9100)
            .expect("Ethereal Ingress block");
        assert_eq!(block.event_data[5998..6002], [0x43, 0x00, 0x43, 0x01]);

        let mut session = DialogSession::new(Some(root), "Test".into());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: 246,
            table_id: 246,
            unique_no: 0x010F_609E,
            act_index: 0x9E,
            event_id: 451,
            params: vec![],
            npc_name: None,
        };
        assert!(session.begin(trigger).is_ok());
        for _ in 0..64 {
            if session.has_pending_tag() {
                break;
            }
            assert!(matches!(session.tick(0.5), Advance::Waiting));
        }
        assert_eq!(
            session.pending_tag(),
            Some(ffxi_event::PendingTag::SendTag { end_para: 0 })
        );
        for _ in 0..3 {
            session.age_liveness_for_test(std::time::Duration::from_secs(30));
            assert!(matches!(session.tick(0.5), Advance::Waiting));
        }
        let mut advance = session.ack_server();
        for _ in 0..64 {
            if matches!(advance, Advance::Ended { .. }) {
                break;
            }
            advance = session.tick(0.5);
        }
        let Advance::Ended {
            end_para, error, ..
        } = advance
        else {
            panic!("the acked tag must let event 451 end");
        };
        assert_eq!(end_para, 0);
        assert!(error.is_none(), "{error:?}");
    }

    /// Zone 246 event 324 is the Port Jeuno Abyssea zone-in (real LSB script
    /// behaviour). The zone-master block resolves to its wildcard END entry.
    /// The participant block 0x010F6090 runs the storyline and sends two 0x43
    /// tags before the line and the "Start Abyssea?" offer. The reference
    /// waits for the server answer. A late answer must not trip the root's
    /// Park::Hold watchdog (docs/synthetic-provider-paired-observations-
    /// 20261201b.json, event 324 row).
    #[test]
    fn installed_port_jeuno_event_324_offers_abyssea_after_a_late_tag_ack() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: event offsets observed on retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Test".into());
        session.set_player_position(Default::default());
        let trigger = EventTrigger {
            mode: 0,
            event_zone: 246,
            table_id: 246,
            unique_no: 0x17,
            act_index: 0,
            event_id: 324,
            params: vec![],
            npc_name: None,
        };
        assert!(session.begin(trigger).is_ok());
        for _ in 0..64 {
            if session.has_pending_tag() {
                break;
            }
            assert!(matches!(session.tick(0.5), Advance::Waiting));
        }
        assert_eq!(
            session.pending_tag(),
            Some(ffxi_event::PendingTag::SendTag { end_para: 0 })
        );
        for _ in 0..3 {
            session.age_liveness_for_test(std::time::Duration::from_secs(30));
            assert!(matches!(session.tick(0.5), Advance::Waiting));
        }
        let mut advance = session.ack_server();
        for _ in 0..64 {
            if matches!(advance, Advance::Frame(_)) {
                break;
            }
            assert!(
                matches!(advance, Advance::Waiting),
                "the acked tag must release the storyline line"
            );
            advance = session.tick(0.5);
        }
        let Advance::Frame(line) = advance else {
            panic!("the storyline line should follow the ack");
        };
        let line_text = line.prompt.clone().unwrap_or_default();
        assert!(
            line_text.contains("You are now able to enjoy a new storyline, Abyssea."),
            "{line_text:?}"
        );
        assert!(line.choices.is_empty(), "{:?}", line.choices);
        assert!(matches!(session.advance(None), Advance::Waiting));
        let Advance::Frame(offer) = session.tick(0.5) else {
            panic!("the offer should follow the storyline line");
        };
        let offer_text = offer.prompt.clone().unwrap_or_default();
        assert!(offer_text.contains("Start Abyssea?"), "{offer_text:?}");
        assert_eq!(offer.choices, ["Yes (View cutscene).", "Maybe later."]);
        let mut advance = session.advance(Some(1));
        let mut ended = None;
        for _ in 0..64 {
            match advance {
                Advance::Frame(frame) => {
                    let text = frame.prompt.clone().unwrap_or_default();
                    eprintln!("frame: {text:?} {:?}", frame.choices);
                    advance = session.advance(None);
                }
                Advance::Ended {
                    end_para, error, ..
                } => {
                    ended = Some((end_para, error));
                    break;
                }
                Advance::Waiting => advance = session.tick(0.5),
            }
        }
        let Some((end_para, error)) = ended else {
            panic!("Maybe later should end event 324");
        };
        assert_eq!(end_para, 0);
        assert!(error.is_none(), "{error:?}");
    }

    /// Hazhalm Testing Grounds director 17097390 event 19 (real LSB script
    /// behaviour; docs/einherjar-lock-paired-observations-zz71-20261202.json).
    /// The director places actor 17097391 and requests its walk routine.
    /// The bounded walk lets the script reach the "What do you know?" menu
    /// and end on the Rishfee choice. A walk from an unplaced origin once
    /// streamed transforms without bound.
    #[test]
    fn installed_einherjar_event_19_walks_bounded_and_reaches_the_question_menu() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: event offsets observed on retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Test".into());
        session.set_player_position(Default::default());
        for (actor, table_position) in [
            (17097390_u32, 686_u16),
            (17097391, 687),
            (17097392, 688),
            (17097393, 689),
            (17097394, 690),
        ] {
            session.note_actor_table_position(actor, table_position);
            session.note_entity_position(actor, Default::default());
        }
        let trigger = EventTrigger {
            mode: 0,
            event_zone: 78,
            table_id: 78,
            unique_no: 17097391,
            act_index: 687,
            event_id: 19,
            params: vec![],
            npc_name: None,
        };
        assert!(session.begin(trigger).is_ok());
        let mut prompts = Vec::new();
        let mut menu = Vec::new();
        let mut transforms = Vec::new();
        let mut ended = None;
        let mut advance = session.tick(0.5);
        for _ in 0..400 {
            // Stand in for the renderer: every started motion finishes at once.
            for cue in session.take_cues() {
                let ResolvedCue::Scene(cue) = cue else {
                    continue;
                };
                match cue {
                    crate::state::CutsceneCue::ActorTurn { actor, .. }
                    | crate::state::CutsceneCue::ActorLookAt {
                        actor,
                        heading: Some(_),
                        ..
                    } => session.motion_done(actor, ffxi_event::TURN_HOLD_KEY),
                    crate::state::CutsceneCue::Scheduler { actor, tag, .. } => {
                        session.motion_done(actor, tag);
                    }
                    crate::state::CutsceneCue::ExtScheduler { actor, key, .. }
                    | crate::state::CutsceneCue::ZoneScheduler { actor, key, .. }
                    | crate::state::CutsceneCue::ActorMotion { actor, key, .. } => {
                        session.motion_done(actor, key);
                    }
                    crate::state::CutsceneCue::ActorTransform {
                        actor:
                            crate::state::CutsceneActor::Entity {
                                server_id: 17097391,
                            },
                        x,
                        y,
                        z,
                        ..
                    } => transforms.push((x, y, z)),
                    _ => {}
                }
            }
            match advance {
                Advance::Frame(frame) => {
                    let prompt = frame.prompt.clone().unwrap_or_default();
                    if prompt == "What do you know?" {
                        menu = frame.choices.clone();
                    }
                    prompts.push(prompt);
                    let choice = if frame.choices.iter().any(|c| c.contains("Rishfee")) {
                        Some(1)
                    } else {
                        None
                    };
                    advance = session.advance(choice);
                }
                Advance::Ended {
                    end_para, error, ..
                } => {
                    ended = Some((end_para, error));
                    break;
                }
                Advance::Waiting => advance = session.tick(0.5),
            }
        }
        transforms.extend(session.take_cues().into_iter().filter_map(|cue| match cue {
            ResolvedCue::Scene(crate::state::CutsceneCue::ActorTransform {
                actor:
                    crate::state::CutsceneActor::Entity {
                        server_id: 17097391,
                    },
                x,
                y,
                z,
                ..
            }) => Some((x, y, z)),
            _ => None,
        }));
        let Some((end_para, error)) = ended else {
            panic!("event 19 must end within the bounded walk; prompts {prompts:?}");
        };
        assert_eq!(end_para, 0);
        assert!(error.is_none(), "{error:?}");
        assert_eq!(menu, ["Nothing really.", "Talk about Rishfee."]);
        assert!(prompts.iter().any(|p| p == "Hraaah!"), "{prompts:?}");
        assert_eq!(
            prompts.last().map(String::as_str),
            Some("Let's catch the fiend and find out."),
            "{prompts:?}"
        );
        let Some(&(first_x, _, _)) = transforms.first() else {
            panic!("the walk must report its reached position");
        };
        assert!(
            (492_858..=497_791).contains(&first_x),
            "the walk starts from the placed position, not the origin: {transforms:?}"
        );
        let goal = (492_858, -226_075, -20_169);
        let arrival = transforms
            .iter()
            .position(|&p| p == goal)
            .unwrap_or_else(|| panic!("the first walk reaches its goal: {transforms:?}"));
        assert!(arrival < 16, "the walk ends bounded: {transforms:?}");
        assert!(
            transforms[..=arrival]
                .iter()
                .all(|&(x, _, _)| (492_858..=497_791).contains(&x)),
            "the first walk stays between the placed position and its goal: {transforms:?}"
        );
        assert!(
            transforms.len() < 64
                && transforms
                    .iter()
                    .all(|&(x, _, _)| (490_000..510_000).contains(&x)),
            "the event's walks stay bounded: {transforms:?}"
        );
    }

    /// Kuftal Tunnel cs 14 (zone 174, player block event 14). Offset 945 is the
    /// MESWAIT after actor 17490304's line 7370, whose entry ends in the manual
    /// prompt `7F 31`. The event holds there until the player advances, with or
    /// without a party member behind the member selectors, and then ends.
    #[test]
    fn installed_kuftal_cs14_holds_its_first_line_until_input_then_ends() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: event offsets observed on retail-2026-11 only");
            return;
        }
        let root = Arc::new(root);
        for party in [false, true] {
            let (prompts, held, final_position) = walk_kuftal_cs14(Arc::clone(&root), party);
            assert!(held, "party {party}: the first line waits for input");
            assert_eq!(prompts.len(), 4, "party {party}: {prompts:?}");
            assert_eq!(
                prompts[0], "Hey! What the hell do you think you're doing up here?",
                "party {party}"
            );
            assert!(
                prompts[3].starts_with("Who'd be crazy enough"),
                "party {party}: {prompts:?}"
            );
            eprintln!("party {party}: final position {final_position:?}");
        }
    }

    /// Walk Kuftal Tunnel cs 14 to its end. Returns the lines, whether the first
    /// line held through idle ticks, and the final player position.
    fn walk_kuftal_cs14(
        root: Arc<ffxi_dat::DatRoot>,
        party: bool,
    ) -> (
        Vec<String>,
        bool,
        Option<ffxi_event::vm::scene::EventPosition>,
    ) {
        const PLAYER: u32 = 15;
        const MATE: u32 = 16;
        const SPEAKER: u32 = 17490304;
        let mut session = DialogSession::new(Some(root), "Test".into());
        session.set_player_position(Default::default());
        session.note_actor_table_position(PLAYER, 1024);
        session.note_player_id(PLAYER);
        session.note_actor_table_position(SPEAKER, (SPEAKER & 0xFFF) as u16);
        session.note_entity_position(SPEAKER, Default::default());
        if party {
            session.note_actor_table_position(MATE, 1025);
            session.note_entity_position(MATE, Default::default());
            let entry = |identity, table_position| group_roster::GroupTableEntry {
                identity,
                table_position,
                party_no: 0,
                zone: 174,
            };
            session.note_group_table(0, &[entry(PLAYER, 1024), entry(MATE, 1025)]);
            assert_eq!(session.group_roster().members.len(), 2);
        }
        let trigger = EventTrigger {
            mode: 0,
            event_zone: 174,
            table_id: 174,
            unique_no: PLAYER,
            act_index: 1024,
            event_id: 14,
            params: vec![],
            npc_name: None,
        };
        match session.begin(trigger) {
            Ok(Begin::Undriveable { stopped_op, reason }) => {
                panic!("cs 14 must drive: {stopped_op:?} {reason:?}")
            }
            Ok(_) => {}
            Err(_) => panic!("cs 14 must begin"),
        }
        let mut prompts = Vec::new();
        let mut held = false;
        let mut advance = session.tick(0.5);
        for _ in 0..400 {
            // Stand in for the renderer: every started motion finishes at once.
            for cue in session.take_cues() {
                let ResolvedCue::Scene(cue) = cue else {
                    continue;
                };
                match cue {
                    crate::state::CutsceneCue::Scheduler { actor, tag, .. } => {
                        session.motion_done(actor, tag);
                    }
                    crate::state::CutsceneCue::ExtScheduler { actor, key, .. }
                    | crate::state::CutsceneCue::ZoneScheduler { actor, key, .. }
                    | crate::state::CutsceneCue::ActorMotion { actor, key, .. } => {
                        session.motion_done(actor, key);
                    }
                    _ => {}
                }
            }
            match advance {
                Advance::Frame(frame) => {
                    let prompt = frame.prompt.clone().unwrap_or_default();
                    if prompts.is_empty() {
                        assert_eq!(frame.auto_advance, None, "the first line is manual");
                        held = (0..20).all(|_| matches!(session.tick(0.5), Advance::Waiting));
                    }
                    prompts.push(prompt);
                    advance = session.advance(None);
                }
                Advance::Ended {
                    end_para,
                    error,
                    final_position,
                } => {
                    assert_eq!(end_para, 0);
                    assert!(error.is_none(), "{error:?}");
                    return (prompts, held, final_position);
                }
                Advance::Waiting => advance = session.tick(0.5),
            }
        }
        panic!("cs 14 must end bounded; party {party}, prompts {prompts:?}");
    }

    /// Northern San d'Oria cs 70 (zone 231 event 70, real LSB script
    /// behaviour; docs/cutscene-music-paired-observations-20261201.json case
    /// kuluu_cutscene_stuck_move_hold). The zone-master script requests actor
    /// 17723443's walk routines. Each walk starts from the actor's real
    /// position and ends bounded; the event ends with five lines. A session
    /// once armed a 179.82 s MOVE hold from entity positions for this walk.
    #[test]
    fn installed_northern_san_doria_cs70_walks_end_bounded() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: event offsets observed on retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Test".into());
        session.set_player_position(Default::default());
        for (actor, table_position) in [
            (0x7FFF_FFF0_u32, 0_u16),
            (17723442, (17723442 & 0x3FF) as u16),
            (17723443, (17723443 & 0x3FF) as u16),
        ] {
            session.note_actor_table_position(actor, table_position);
            session.note_entity_position(actor, Default::default());
        }
        let trigger = EventTrigger {
            mode: 0,
            event_zone: 231,
            table_id: 231,
            unique_no: 0x0100_0001,
            act_index: 1,
            event_id: 70,
            params: vec![],
            npc_name: None,
        };
        match session.begin(trigger) {
            Ok(Begin::Undriveable { stopped_op, reason }) => {
                panic!("cs 70 must drive: {stopped_op:?} {reason:?}")
            }
            Ok(_) => {}
            Err(_) => panic!("cs 70 must begin"),
        }
        let mut prompts = Vec::new();
        let mut moves = Vec::new();
        let mut transforms = Vec::new();
        let mut max_hold = std::time::Duration::ZERO;
        let mut ended = None;
        let mut advance = session.tick(0.5);
        for _ in 0..400 {
            for (_, _, _, deadline) in session.pending_motion_holds.values() {
                max_hold = max_hold.max(*deadline);
            }
            for cue in session.take_cues() {
                let ResolvedCue::Scene(cue) = cue else {
                    continue;
                };
                match cue {
                    crate::state::CutsceneCue::ActorTurn { actor, .. }
                    | crate::state::CutsceneCue::ActorLookAt {
                        actor,
                        heading: Some(_),
                        ..
                    } => session.motion_done(actor, ffxi_event::TURN_HOLD_KEY),
                    crate::state::CutsceneCue::Scheduler { actor, tag, .. } => {
                        session.motion_done(actor, tag);
                    }
                    crate::state::CutsceneCue::ExtScheduler { actor, key, .. } => {
                        session.motion_done(actor, key);
                    }
                    crate::state::CutsceneCue::ZoneScheduler { actor, key, .. } => {
                        session.motion_done(actor, key);
                    }
                    crate::state::CutsceneCue::ActorMotion { actor, key, .. } => {
                        session.motion_done(actor, key);
                    }
                    crate::state::CutsceneCue::ActorMove {
                        actor:
                            crate::state::CutsceneActor::Entity {
                                server_id: 17723443,
                            },
                        x,
                        y,
                        z,
                        ..
                    } => moves.push((x, y, z)),
                    crate::state::CutsceneCue::ActorTransform {
                        actor:
                            crate::state::CutsceneActor::Entity {
                                server_id: 17723443,
                            },
                        x,
                        y,
                        z,
                        ..
                    } => transforms.push((x, y, z)),
                    _ => {}
                }
            }
            match advance {
                Advance::Frame(frame) => {
                    prompts.push(frame.prompt.clone().unwrap_or_default());
                    advance = session.advance(None);
                }
                Advance::Ended {
                    end_para, error, ..
                } => {
                    ended = Some((end_para, error));
                    break;
                }
                Advance::Waiting => advance = session.tick(0.5),
            }
        }
        let Some((end_para, error)) = ended else {
            panic!("cs 70 must end bounded; prompts {prompts:?}");
        };
        assert_eq!(end_para, 0);
        assert!(error.is_none(), "{error:?}");
        assert_eq!(prompts.len(), 5, "{prompts:?}");
        assert!(
            prompts[0].starts_with("So this is the Altepa polishing stone"),
            "{prompts:?}"
        );
        assert_eq!(prompts[4], "I'm most grateful to you!");
        assert_eq!(
            moves,
            [(-171_151, 3_999, 159_235), (-177_963, 3_999, 161_135)]
        );
        assert!(transforms.len() < 32, "{transforms:?}");
        assert!(
            transforms.contains(&moves[0]),
            "the first walk reaches its goal {:?}: {transforms:?}",
            moves[0]
        );
        assert!(
            transforms.iter().all(|&(x, y, z)| x >= moves[1].0
                && x <= moves[0].0
                && y == 3_999
                && z >= moves[0].2
                && z <= moves[1].2),
            "the walks stay between their starts and goals: {transforms:?}"
        );
        assert!(
            max_hold <= PENDING_MOTION_HOLD_MAX,
            "no motion hold exceeds the fallback bound: {max_hold:?}"
        );
        assert!(session.pending_motion_holds.is_empty());
    }

    /// Gaol amplifier line 7259 in instance 12900 (zone 129, ZoneSubNo 1025): the
    /// overlay table answers it, not the zone's own table.
    #[test]
    fn instance_overlay_table_answers_the_gaol_amplifier_line() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Zeid".into());
        let (zone_line, _) = session
            .zone_chat_text(129, 7259, &[6608, 0])
            .expect("zone table line");
        assert!(!zone_line.contains("RP"), "{zone_line}");
        session.set_zone_sub_no(129, Some(1025));
        let (line, _) = session
            .zone_chat_text(129, 7259, &[6608, 0])
            .expect("overlay line");
        assert!(line.contains("receive more RP"), "{line}");
        session.set_zone_sub_no(129, None);
        let (back, _) = session
            .zone_chat_text(129, 7259, &[6608, 0])
            .expect("zone table line");
        assert_eq!(back, zone_line);
    }

    /// Zhayolm Remnants instance 7300 zone-in (zone 73, ZoneSubNo absent or 0)
    /// reads zone 73's own dialog table. The Salvage failure message 7428
    /// with spare parameters (10, 10) prints the failure line, not the
    /// neighbouring Rune of Release line.
    #[test]
    fn an_instance_zone_in_reads_the_underlying_zone_table() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !matches!(root.profile().name(), "retail-2026-09" | "retail-2026-11") {
            eprintln!("skipping: entry numbers observed on retail-2026-09 and retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Zeid".into());
        session.set_zone_sub_no(73, None);
        let (minutes, _) = session
            .zone_chat_text(73, 7427, &[100])
            .expect("minute line");
        assert!(minutes.contains("minute"), "{minutes}");
        let (rune, _) = session
            .zone_chat_text(73, 7429, &[10, 10])
            .expect("rune line");
        assert!(rune.contains("Rune of Release"), "{rune}");
        let (line, _) = session
            .zone_chat_text(73, 7428, &[10, 10, 0, 0])
            .expect("failure line");
        assert_eq!(
            ffxi_event::clean_display(&line, &[10, 10, 0, 0]),
            "The mission has failed. Leaving area."
        );
    }

    /// Salvage fail() as the first zone 73 message of a session: with no
    /// settled skew, an install that numbers zone text as the server does
    /// still prints the wire entry 7428, which LSB's Zhayolm Remnants
    /// IDs.lua names MISSION_FAILED, not its spare-parameter neighbour.
    #[test]
    fn a_first_salvage_failure_message_prints_the_failure_line() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if !matches!(root.profile().name(), "retail-2026-09" | "retail-2026-11") {
            eprintln!("skipping: entry numbers observed on retail-2026-09 and retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Zeid".into());
        session.set_zone_sub_no(73, None);
        let (line, _) = session
            .zone_chat_text(73, 7428, &[10, 10, 0, 0])
            .expect("failure line");
        assert_eq!(
            ffxi_event::clean_display(&line, &[10, 10, 0, 0]),
            "The mission has failed. Leaving area."
        );
    }

    /// Nyzul Isle zone 77 entry 7504 reads one of the two numbers the packet
    /// fills. It is the arrival line the reference printed, not the floor
    /// record one entry before it.
    #[test]
    fn a_nyzul_arrival_prints_the_welcome_line() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Zeid".into());
        let (line, _) = session
            .zone_chat_text(77, 7504, &[1, 1])
            .expect("welcome line");
        assert!(
            line.starts_with("Transfer complete. Welcome to Floor"),
            "{line}"
        );
    }

    /// The Rabao greeting of the dice-game trial: the reference greets a male character as "mister"
    /// where Kuluu printed "[mister/lady]". Zone 247 entry 10330 of the November build.
    #[test]
    fn installed_rabao_greeting_follows_the_player_gender() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Zeid".into());
        let (text, _) = session.zone_chat_text(247, 10330, &[]).expect("greeting");
        let greeting = |race| {
            let player = DialogPlayer {
                name: "Zeid".into(),
                race,
                member_names: Vec::new(),
                numbered_names: Vec::new(),
            };
            substitute_names(ffxi_event::clean_display(&text, &[]), &player, None)
        };
        let male = greeting(Some(1));
        assert!(male.starts_with("Hey, mister. You look like"), "{male}");
        assert!(greeting(Some(7)).starts_with("Hey, lady. You look"));
        assert!(greeting(None).starts_with("Hey, [mister/lady]. You look"));
    }

    /// The Pilgrim Moogle's Gaol line (zone 247 entry 12230 of the November
    /// build) opens with a plural key-item tag. The reference prints
    /// "Moglophones II" there; Kuluu dropped the tag and printed no name.
    #[test]
    fn installed_gaol_line_names_the_plural_key_item() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let root = Arc::new(root);
        let mut session = DialogSession::new(Some(root.clone()), "Zeid".into());
        let (text, _) = session.zone_chat_text(247, 12230, &[]).expect("gaol line");
        assert!(text.contains("{KeyItemPlural:0}"), "{text}");
        let wording = ItemWording::new(Some(root));
        let line =
            substitute_entity_names(ffxi_event::clean_display(&text, &[]), &[3234], &wording);
        assert!(
            line.starts_with("Moglophones II are designed to withstand"),
            "{line}"
        );
        let spans = spanned_entity_names(&text, &[3234], &wording);
        assert_eq!(spans[0].text, "Moglophones II");
        assert_eq!(spans[0].kind, ffxi_dat::sysmes::SpanKind::KeyItem);
    }

    #[test]
    fn player_gender_follows_the_race_code() {
        let gender = |race| {
            DialogPlayer {
                name: String::new(),
                race,
                member_names: Vec::new(),
                numbered_names: Vec::new(),
            }
            .is_female()
        };
        for race in [1, 3, 5, 8] {
            assert_eq!(gender(Some(race)), Some(false), "race {race}");
        }
        for race in [2, 4, 6, 7] {
            assert_eq!(gender(Some(race)), Some(true), "race {race}");
        }
        assert_eq!(gender(Some(0)), None);
        assert_eq!(gender(None), None);
    }

    /// Explorer Moogle event 10111 carries `7F 85` then `[Mister/Miss]`; the
    /// reference prints the first option for a male Hume and the second for a
    /// female one.
    #[test]
    fn gender_choice_code_takes_the_branch_for_the_player_race() {
        let line = || "{PlayerGender}[Mister/Miss]...Surveysevr!".to_string();
        let male = DialogPlayer {
            name: "Surveysevr".to_string(),
            race: Some(1),
            member_names: Vec::new(),
            numbered_names: Vec::new(),
        };
        let female = DialogPlayer {
            name: "Surveysevr".to_string(),
            race: Some(2),
            member_names: Vec::new(),
            numbered_names: Vec::new(),
        };
        assert_eq!(
            substitute_names(line(), &male, None),
            "Mister...Surveysevr!"
        );
        assert_eq!(
            substitute_names(line(), &female, None),
            "Miss...Surveysevr!"
        );
    }

    #[test]
    fn dialog_text_takes_the_branch_for_the_player_race() {
        let mut session = DialogSession::new(None, "Zeid".into());
        let line = || "Well done, {PlayerGender}[sir/milady], {PlayerName}.".to_string();
        assert_eq!(
            substitute_names(line(), session.player(), None),
            "Well done, [sir/milady], Zeid."
        );
        session.set_player_race(4);
        assert_eq!(
            substitute_names(line(), session.player(), None),
            "Well done, milady, Zeid."
        );
    }

    /// The Assault start line through the zone-message path, zone 69 entry
    /// 7468 of the November build with the server's parameter (assault id 1).
    /// The reference prints "Commencing Leujaoam Cleansing!" where Kuluu
    /// printed "Commencing !". Self-skips on another install.
    #[test]
    fn installed_assault_start_line_names_the_mission() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Zeid".into());
        let (text, _) = session
            .zone_chat_text(69, 7468, &[1])
            .expect("assault start line");
        assert_eq!(
            ffxi_event::clean_display(&text, &[1]),
            "Commencing Leujaoam Cleansing!\nObjective: Remove all threats"
        );
    }

    /// Nashmau zone 53 entry 11281 through the zone-message path: the quest
    /// id 101 of area 6 prints its title without the leading '+' that the
    /// table row carries (kuluu-next-yxn4.52). Self-skips on another install.
    #[test]
    fn installed_mercenary_line_names_the_quest_without_one_plus() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let mut session = DialogSession::new(Some(Arc::new(root)), "Zeid".into());
        let params = [1173, 1, 101];
        let (text, _) = session
            .zone_chat_text(53, 11281, &params)
            .expect("nashmau mercenary line");
        let shown = substitute_nums(
            substitute_entity_names(
                ffxi_event::clean_display(&text, &params),
                &params,
                session.item_wording(),
            ),
            &params,
        );
        assert_eq!(
            shown,
            "Right, so I'm takin' yer 1 hiraishin in exchange fer lettin' you take on \u{201c}Scouting the Ashu Talif.\u{201d}"
        );
    }

    /// East Ronfaure [S] zone 81 entry 7659: the objective menu names its
    /// two missions and six Crystal War quests from the installed tables
    /// (kuluu-next-yxn4.52). Self-skips on another install.
    #[test]
    fn installed_objective_menu_resolves_its_quests() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let dat = load_strings(Some(&root), 81).expect("zone 81 dialog strings");
        let wording = ItemWording::new(Some(Arc::new(root)));
        let params = [1, 1, 0, 1, 2, 3, 4, 5];
        let shown =
            substitute_mission_names(dat.text(7659).expect("entry 7659"), &params, &wording);
        assert!(
            shown.starts_with(
                "Attempt which objective?\n{Selection}None.\nSmokescreen I (S).\nBack to the Beginning.\nLost in Translocation.\nMessage on the Wind.\nThe Weekly Adventurer.\nHealing Herbs.\nRedeeming Rocks.\nThe Dawn of Delectability."
            ),
            "{shown:?}"
        );
    }

    /// The installed Synergy furnace claim line, zone 230 entry 63 of the
    /// November build. The reference prints "within 1 minute." where Kuluu
    /// printed "1 minute[/s]." (kuluu-next-yxn4.4). Self-skips on another
    /// install.
    #[test]
    fn installed_synergy_claim_line_resolves_the_plural() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        if root.profile().name() != "retail-2026-11" {
            eprintln!("skipping: entry numbers observed on retail-2026-11 only");
            return;
        }
        let dat = load_strings(Some(&root), 230).expect("zone 230 text");
        let raw = dat.text(63).expect("claim entry");
        let one = substitute_nums(ffxi_event::clean_display(&raw, &[0, 1]), &[0, 1]);
        assert!(
            one.ends_with("initiate the synergy process within 1 minute."),
            "{one:?}"
        );
        let two = substitute_nums(ffxi_event::clean_display(&raw, &[0, 2]), &[0, 2]);
        assert!(two.ends_with("within 2 minutes."), "{two:?}");
    }

    /// The delivery line of event 3581 names zone 100 itself; the parameters
    /// do not select it (docs/escutcheon-proximity-observations-20261122.json).
    #[test]
    fn a_zone_marker_names_the_zone_without_a_parameter() {
        let mut names = vec![String::new(); 101];
        names[2] = "Carpenters' Landing".to_string();
        names[100] = "West Ronfaure".to_string();
        let wording = ItemWording::with_areas(names);
        let text = "the watch tower in {ZoneName:100}. {AreaName:0}";
        assert_eq!(
            substitute_area_names(text.to_string(), &[2], &wording),
            "the watch tower in West Ronfaure. Carpenters' Landing"
        );
    }

    #[test]
    fn an_unknown_title_id_leaves_its_marker() {
        let wording = ItemWording::with_titles(ffxi_dat::MenuTextTable::from_entries(vec![
            "N/A".to_string(),
            String::new(),
        ]));
        for params in [vec![1], vec![5], vec![-1], vec![]] {
            assert_eq!(
                substitute_title_names("{Title:0}.".to_string(), &params, &wording),
                "{Title:0}."
            );
        }
    }

    #[test]
    fn roe_objective_marker_names_the_objective_in_the_objective_colour() {
        let objective = |id: u16, name: &str| ffxi_dat::roe_objective::RoeObjective {
            id,
            date: 0,
            repeatable: true,
            name: name.to_string(),
            description: String::new(),
            next_page: String::new(),
            required: 1,
            sparks: 0,
            exp: 0,
            capacity_points: 0,
            accolades: 0,
        };
        let wording = ItemWording::with_roe_objectives(
            ffxi_dat::roe_objective::RoeObjectiveTable::from_objectives([objective(
                5,
                "All for One",
            )]),
        );
        let text = substitute_roe_objective_names(
            "is that {RoeObjective:1} you have set?".to_string(),
            &[0, 5],
            &wording,
        );
        let (plain, runs) = ffxi_event::split_color_runs(&text);
        assert_eq!(plain, "is that All for One you have set?");
        assert_eq!(runs.len(), 1);
        assert_eq!(&plain[runs[0].start..runs[0].end], "All for One");
        assert_eq!(runs[0].code, kuluu_snapshot::CHOICE_RUN_OBJECTIVE);
        assert_eq!(
            substitute_roe_objective_names("{RoeObjective:1}".to_string(), &[0, 9], &wording),
            "{RoeObjective:1}",
            "an unknown objective id stays visible"
        );
    }

    #[test]
    fn title_marker_reads_the_low_sixteen_bits_and_prints_na_for_slot_zero() {
        let wording = ItemWording::with_titles(ffxi_dat::MenuTextTable::from_entries(vec![
            "N/A".to_string(),
            "Fodderchief Flayer".to_string(),
        ]));
        assert_eq!(
            substitute_title_names(
                "{Title:0}, a hero's story!".to_string(),
                &[i32::MIN],
                &wording
            ),
            "N/A, a hero's story!",
            "bit 31 of the parameter leaves title id 0"
        );
        assert_eq!(
            substitute_title_names("{Title:0}, a hero's story!".to_string(), &[0], &wording),
            "N/A, a hero's story!"
        );
        assert_eq!(
            substitute_title_names("{Title:0}!".to_string(), &[0x8000_0001u32 as i32], &wording),
            "Fodderchief Flayer!"
        );
    }

    fn name_slots(named: &[(&str, i32)]) -> [ffxi_event::NameSlot; ffxi_event::NAME_SLOTS] {
        let mut slots = [ffxi_event::NameSlot::default(); ffxi_event::NAME_SLOTS];
        for (slot, &(name, number)) in slots.iter_mut().zip(named) {
            slot.name[..name.len()].copy_from_slice(name.as_bytes());
            slot.number = number;
        }
        slots
    }

    /// Zone 230 entries 11194 and 11196, for an unnamed chick of each sex.
    #[test]
    fn name_slot_markers_print_the_chocobo_name_and_sex() {
        let line = |text: &str, params: &[i32], slots: &[(&str, i32)]| {
            substitute_name_slots(text.to_string(), params, &name_slots(slots))
        };
        assert_eq!(
            line(
                "Let us analyze {SlotName:0}'s current condition...",
                &[0],
                &[("Chocobo", 0)]
            ),
            "Let us analyze Chocobo's current condition..."
        );
        for (number, sex) in [(0, "male"), (1, "female"), (2, ""), (0x100, "male")] {
            assert_eq!(
                line(
                    "a {SlotChoice:0}[male/female]!",
                    &[0],
                    &[("Chocobo", number)]
                ),
                format!("a {sex}!")
            );
        }
    }

    /// The parameter's value is the slot, not the tag operand.
    #[test]
    fn a_name_slot_marker_reads_the_slot_its_parameter_numbers() {
        let slots = name_slots(&[("Ace", 0), ("Rival", 1)]);
        let line =
            |text: &str, params: &[i32]| substitute_name_slots(text.to_string(), params, &slots);
        assert_eq!(
            line("winner is...{SlotName:0}!", &[1]),
            "winner is...Rival!"
        );
        assert_eq!(line("{SlotName:2}{SlotChoice:2}[a/b]", &[1]), "Acea");
        assert_eq!(line("{SlotName:0}{SlotChoice:0}[a/b].", &[8]), ".");
        assert_eq!(line("{SlotName:0}{SlotChoice:0}[a/b].", &[-1]), ".");
        assert_eq!(line("{SlotName:8}{SlotChoice:8}[a/b].", &[1]), "[a/b].");
    }

    #[test]
    fn event_string_markers_print_their_slot() {
        let slots = [
            "Ace".to_string(),
            "Air".to_string(),
            String::new(),
            String::new(),
        ];
        assert_eq!(
            substitute_event_strings("{ChocoboName:0} {ChocoboName:1}? Yes!".into(), &slots),
            "Ace Air? Yes!"
        );
        assert_eq!(
            substitute_event_strings(
                "Debug menu for {ChocoboName:2}{ChocoboName:9}:".into(),
                &slots
            ),
            "Debug menu for :"
        );
    }

    #[test]
    fn naming_words_print_the_table_entry_each_parameter_indexes() {
        let wording = ItemWording::with_naming_words(ffxi_dat::MenuTextTable::from_entries(vec![
            "G".to_string(),
            "Ace".to_string(),
            "Zero".to_string(),
        ]));
        let text = "{NamingWord:0}|{NamingWord:1}|{NamingWord:2}|{NamingWord:3}|{NamingWord:4}";
        // Parameter 2 is past the table, 3 is negative, 4 is not carried.
        let params = [2, 0, 99, -1];
        assert_eq!(
            substitute_naming_words(text.to_string(), &params, &wording),
            "Zero|G|||{NamingWord:4}"
        );
    }

    fn drain(rx: &mut tokio::sync::broadcast::Receiver<AgentEvent>) -> Vec<AgentEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = rx.try_recv() {
            out.push(ev);
        }
        out
    }

    fn camera_locks(events: &[AgentEvent]) -> Vec<bool> {
        events
            .iter()
            .filter_map(|ev| match ev {
                AgentEvent::CutsceneCue {
                    cue: CutsceneCue::CameraLock { lock },
                } => Some(*lock),
                _ => None,
            })
            .collect()
    }

    /// 0x46 case 1 with no matching case 0 is the norm (1310 of 5269 installed
    /// event bodies), so the scope — not the bytecode — has to give the camera
    /// back, on every way out of the session. Each variant here is a real call
    /// site in `session::keepalive_loop`.
    #[test]
    fn the_camera_lock_is_released_on_every_exit_without_a_case_zero() {
        const EVENT_ID: u32 = 0x010E_602F;
        for exit in [
            EventSessionExit::ScriptEnded,
            EventSessionExit::Cancelled,
            EventSessionExit::WatchdogReleased,
            EventSessionExit::ZoneChanged,
            EventSessionExit::Disconnected,
        ] {
            let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
            let mut scope = CutsceneScope::default();
            scope.start(EVENT_ID, &tx);
            scope.push(
                ResolvedCue::Scene(CutsceneCue::CameraLock { lock: true }),
                &tx,
            );
            assert!(scope.camera_locked(), "{exit:?}");
            let _ = drain(&mut rx);

            scope.end(exit, &tx);
            assert!(!scope.camera_locked(), "{exit:?} left the camera locked");
            let events = drain(&mut rx);
            assert_eq!(
                camera_locks(&events),
                vec![false],
                "{exit:?} must publish exactly one release: {events:?}"
            );
            assert!(
                matches!(events.last(), Some(AgentEvent::CutsceneEnded)),
                "{exit:?} must close the session last: {events:?}"
            );
            assert!(!scope.is_open(), "{exit:?}");
        }
    }

    #[test]
    fn a_server_release_keeps_the_camera_the_script_took() {
        for (exit, kept) in [
            (EventSessionExit::ScriptEnded, true),
            (EventSessionExit::ZoneChanged, false),
        ] {
            let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
            let mut scope = CutsceneScope::default();
            scope.start(1, &tx);
            scope.push(
                ResolvedCue::Scene(CutsceneCue::CameraLock { lock: true }),
                &tx,
            );
            scope.server_release();
            scope.end(exit, &tx);
            let events = drain(&mut rx);
            let cues = events
                .iter()
                .filter(|event| {
                    matches!(
                        event,
                        AgentEvent::CutsceneCue {
                            cue: CutsceneCue::CameraKept
                        }
                    )
                })
                .count();
            assert_eq!(cues, usize::from(kept), "{exit:?}: {events:?}");
            assert_eq!(camera_locks(&events).contains(&false), !kept, "{exit:?}");
        }
    }

    fn screen_colour_holds(events: &[AgentEvent]) -> usize {
        events
            .iter()
            .filter(|ev| {
                matches!(
                    ev,
                    AgentEvent::CutsceneCue {
                        cue: CutsceneCue::ScreenColourHold
                    }
                )
            })
            .count()
    }

    /// Only a session that the server released marks the screen colour to be held. A script
    /// that ends by itself does not, and a zone change or session loss never does.
    #[test]
    fn only_a_server_released_session_holds_the_screen_colour() {
        for (released, exit, holds) in [
            (false, EventSessionExit::ScriptEnded, 0),
            (false, EventSessionExit::Cancelled, 0),
            (false, EventSessionExit::WatchdogReleased, 0),
            (true, EventSessionExit::ScriptEnded, 1),
            (true, EventSessionExit::ZoneChanged, 0),
            (true, EventSessionExit::Disconnected, 0),
        ] {
            let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
            let mut scope = CutsceneScope::default();
            scope.start(1, &tx);
            if released {
                scope.server_release();
            }
            scope.end(exit, &tx);
            let events = drain(&mut rx);
            assert_eq!(
                screen_colour_holds(&events),
                holds,
                "{released} {exit:?}: {events:?}"
            );
            assert!(
                matches!(events.last(), Some(AgentEvent::CutsceneEnded)),
                "{exit:?} must close the session last: {events:?}"
            );

            scope.start(2, &tx);
            scope.end(EventSessionExit::ScriptEnded, &tx);
            let events = drain(&mut rx);
            assert_eq!(
                screen_colour_holds(&events),
                0,
                "the next session starts unreleased: {events:?}"
            );
        }
    }

    /// A second exit on the same session (the watchdog firing behind an
    /// already-sent 0x05B) must not re-announce anything.
    #[test]
    fn ending_an_already_closed_session_is_silent() {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
        let mut scope = CutsceneScope::default();
        scope.start(1, &tx);
        scope.push(
            ResolvedCue::Scene(CutsceneCue::CameraLock { lock: true }),
            &tx,
        );
        scope.end(EventSessionExit::ScriptEnded, &tx);
        let _ = drain(&mut rx);

        scope.end(EventSessionExit::ZoneChanged, &tx);
        assert!(drain(&mut rx).is_empty());
    }

    /// Case 0 mid-event gives the camera back early; the exit must not send a
    /// second release for a lock nobody holds.
    #[test]
    fn a_mid_event_case_zero_releases_early_and_only_once() {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
        let mut scope = CutsceneScope::default();
        scope.start(1, &tx);
        for lock in [true, false] {
            scope.push(ResolvedCue::Scene(CutsceneCue::CameraLock { lock }), &tx);
        }
        assert!(!scope.camera_locked());
        scope.end(EventSessionExit::ScriptEnded, &tx);

        let events = drain(&mut rx);
        assert_eq!(camera_locks(&events), vec![true, false], "{events:?}");
    }

    fn camera_seats(events: &[AgentEvent]) -> Vec<bool> {
        events
            .iter()
            .filter_map(|event| match event {
                AgentEvent::CutsceneCue {
                    cue: CutsceneCue::CameraSeat { at_end },
                } => Some(*at_end),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_scripts_case_zero_seats_the_camera_and_the_exit_release_does_not() {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
        let mut scope = CutsceneScope::default();
        scope.start(1, &tx);
        for lock in [true, false] {
            scope.push(ResolvedCue::Scene(CutsceneCue::CameraLock { lock }), &tx);
        }
        assert_eq!(camera_seats(&drain(&mut rx)), vec![false]);

        scope.push(
            ResolvedCue::Scene(CutsceneCue::CameraLock { lock: true }),
            &tx,
        );
        let _ = drain(&mut rx);
        scope.end(EventSessionExit::ScriptEnded, &tx);
        assert!(camera_seats(&drain(&mut rx)).is_empty());
    }

    #[test]
    fn either_mode_word_with_the_return_bit_seats_the_camera_at_the_end() {
        for (server, local, exit, seats) in [
            (1, None, EventSessionExit::ScriptEnded, true),
            (8, Some(0x2013), EventSessionExit::ScriptEnded, true),
            (8, Some(0x2013), EventSessionExit::Cancelled, true),
            (8, Some(0x2012), EventSessionExit::ScriptEnded, false),
            (8, None, EventSessionExit::ScriptEnded, false),
            (1, None, EventSessionExit::ZoneChanged, false),
            (1, None, EventSessionExit::Disconnected, false),
        ] {
            let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
            let mut scope = CutsceneScope::default();
            scope.set_server_mode(server, &tx);
            scope.start(1, &tx);
            if let Some(mode) = local {
                scope.push(ResolvedCue::Scene(CutsceneCue::LocalMode { mode }), &tx);
            }
            scope.end(exit, &tx);
            let expected = if seats { vec![true] } else { Vec::new() };
            assert_eq!(
                camera_seats(&drain(&mut rx)),
                expected,
                "{server} {local:?} {exit:?}"
            );

            // The next event of a chain starts with its own mode words.
            scope.start(2, &tx);
            scope.end(EventSessionExit::ScriptEnded, &tx);
            assert!(camera_seats(&drain(&mut rx)).is_empty());
        }
    }

    #[test]
    fn map_marker_label_keeps_fifteen_bytes_or_stops_at_the_first_nul() {
        for (name, expected) in [
            (*b"0123456789abcdef", "0123456789abcde"),
            (*b" A  \0after label", " A  "),
        ] {
            let cue = EventCue::MapMarker {
                map_id: 234,
                slot: 0,
                x_milli: -40211,
                y_milli: -8110,
                name,
            };
            let ResolvedCue::Map(MapOp::Marker { label, .. }) = resolve_cue(cue, 0, 234, 0) else {
                panic!("expected the marker cue");
            };
            assert_eq!(label, expected);
        }
    }

    /// A member selector that missed the roster names no actor; it never becomes the owner.
    #[test]
    fn a_missed_member_selector_resolves_to_no_actor_not_the_owner() {
        const OWNER: u32 = 0x0100_0001;
        for selector in [0x7FFF_FFC1, 0x7FFF_FFD1, 0x7FFF_FFF1, 0x7FFF_FFF5] {
            assert_eq!(
                resolve_actor(ActorLookup(selector), OWNER),
                CutsceneActor::Entity {
                    server_id: NO_ACTOR_SERVER_ID
                }
            );
        }
        assert_eq!(
            resolve_actor(ActorLookup(0x0100_0005), OWNER),
            CutsceneActor::Entity {
                server_id: 0x0100_0005
            }
        );
    }

    #[test]
    fn opcode_0x20_gives_the_controls_back_and_takes_them_again() {
        let control = |locked| EventCue::PlayerControl { locked };
        let mut released = false;
        note_player_control(&mut released, &[EventCue::PresentationKeep]);
        assert!(!released);
        note_player_control(&mut released, &[control(false)]);
        assert!(released);
        note_player_control(&mut released, &[control(false), control(true)]);
        assert!(!released);
    }

    /// 0x20 carries no actor: the flag write crosses the boundary as-is.
    /// research/XiEvents/OpCodes/0x0020.md
    #[test]
    fn the_player_control_cue_resolves_without_an_actor() {
        for locked in [true, false] {
            assert_eq!(
                resolve_cue(EventCue::PlayerControl { locked }, 0, 1, 0),
                ResolvedCue::Scene(CutsceneCue::PlayerControl { locked })
            );
        }
    }

    /// 0x34 and 0x35 both start the scene their operand selects. The zone 31
    /// !cs 15 event ends on a start of selector 31, its own zone
    /// (docs/mapload-live-provider-observations-20261215.json).
    #[test]
    fn a_scene_start_of_the_event_zone_restores_the_zone_map() {
        assert_eq!(
            resolve_cue(EventCue::SceneMapLoad { map: 6 }, 0, 31, 0),
            ResolvedCue::Scene(CutsceneCue::SceneMapLoad { map: 6 })
        );
        assert_eq!(
            resolve_cue(EventCue::SceneMapLoad { map: 31 }, 0, 31, 0),
            ResolvedCue::Scene(CutsceneCue::SceneMapRestore)
        );
        // Zone 261 event 36 returns to its own zone with selector 705.
        assert_eq!(
            resolve_cue(EventCue::SceneMapLoad { map: 705 }, 0, 261, 0),
            ResolvedCue::Scene(CutsceneCue::SceneMapRestore)
        );
        assert_eq!(
            resolve_cue(EventCue::SceneMapLoad { map: 712 }, 0, 261, 0),
            ResolvedCue::Scene(CutsceneCue::SceneMapLoad { map: 712 })
        );
    }

    /// The MAPLOAD pass 1 release and pass 3 reset cross to the renderer as
    /// scene cues, whatever the zone
    /// (docs/mapload-actor-attachment-map-20261216.json).
    #[test]
    fn map_load_release_and_reset_resolve_to_scene_cues() {
        assert_eq!(
            resolve_cue(EventCue::ActorAttachmentsReleased, 0, 31, 0),
            ResolvedCue::Scene(CutsceneCue::ActorAttachmentsReleased)
        );
        assert_eq!(
            resolve_cue(EventCue::SceneReset, 0, 31, 0),
            ResolvedCue::Scene(CutsceneCue::SceneReset)
        );
    }

    /// 0xB6 case 0 on an entity actor reaches the session state as an
    /// entity-model event, not a renderer cue.
    #[test]
    fn actor_model_rides_the_entity_model_event() {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(8);
        let mut scope = CutsceneScope::default();
        scope.start(1, &tx);
        scope.push(
            ResolvedCue::ActorModel {
                actor: CutsceneActor::Entity {
                    server_id: 17789080,
                },
                model: 82,
            },
            &tx,
        );
        assert!(drain(&mut rx).into_iter().any(|ev| matches!(
            ev,
            AgentEvent::EventActorModel {
                id: 17789080,
                modelid: 82
            }
        )));
    }

    #[test]
    fn an_event_music_volume_reaches_the_viewer_for_the_playing_stream_only() {
        const VOLUME: u8 = 40;
        const FRAMES: u16 = 30;
        let (tx, mut rx) = crate::event_bus::EventSender::channel(32);
        let mut scope = CutsceneScope::default();
        scope.start(1, &tx);
        drain(&mut rx);
        let cue = EventCue::MusicVolume {
            volume: VOLUME,
            fade_frames: FRAMES,
        };
        scope.push(resolve_cue(cue, 0x010E_80C8, 232, 1), &tx);
        let sent: Vec<_> = drain(&mut rx)
            .into_iter()
            .filter_map(crate::wire_translate::event_to_viewer_event)
            .collect();
        assert!(matches!(
            sent.as_slice(),
            [kuluu_snapshot::ViewerEvent::MusicVolumeChanged {
                slot: kuluu_snapshot::MUSIC_LIVE_STREAM_SLOT,
                volume: VOLUME,
                fade_frames: FRAMES,
            }]
        ));
    }

    #[test]
    fn a_music_restart_reaches_the_viewer_as_its_own_event() {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
        let mut scope = CutsceneScope::default();
        scope.start(1, &tx);
        drain(&mut rx);
        scope.push(
            resolve_cue(EventCue::MusicRestart, 0x010E_80C8, 232, 1),
            &tx,
        );
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentEvent::EventMusicRestart]
        ));
    }

    /// 0x69/0x6A reach the viewer as their own event, and a session closed by any exit still
    /// ends with `CutsceneEnded`, which restores the gains.
    #[test]
    fn sound_volume_rides_its_own_event_and_the_session_still_closes() {
        let (tx, mut rx) = crate::event_bus::EventSender::channel(16);
        let mut scope = CutsceneScope::default();
        scope.push(
            ResolvedCue::SoundVolume {
                mask: ffxi_event::SOUND_TYPE_MASTER,
                permille: 0,
                fade_frames: 60,
            },
            &tx,
        );
        assert!(matches!(
            drain(&mut rx).as_slice(),
            [AgentEvent::EventSoundVolume {
                mask: ffxi_event::SOUND_TYPE_MASTER,
                permille: 0,
                fade_frames: 60
            }]
        ));
        scope.end(EventSessionExit::Cancelled, &tx);
        assert!(matches!(
            drain(&mut rx).last(),
            Some(AgentEvent::CutsceneEnded)
        ));
    }

    /// The VM leaves its actor operands unresolved on purpose: the local
    /// player, the event's own entity and a named entity all have to stay
    /// distinguishable here (hiding the posed NPC vs mounting the player).
    #[test]
    fn actor_lookups_resolve_against_the_running_events_entity() {
        const EVENT_ENTITY: u32 = 0x010E_602F;
        const POSED_NPC: u32 = 0x010E_6032;

        let hide = |lookup| {
            resolve_cue(
                EventCue::ActorHide {
                    target: lookup,
                    hide: true,
                },
                EVENT_ENTITY,
                0,
                0,
            )
        };
        let target = |cue| match cue {
            ResolvedCue::Scene(CutsceneCue::ActorHide { target, .. }) => target,
            other => panic!("not a hide cue: {other:?}"),
        };

        assert_eq!(
            target(hide(ActorLookup::LOCAL_PLAYER)),
            CutsceneActor::LocalPlayer
        );
        assert_eq!(
            target(hide(ActorLookup::EVENT_ENTITY)),
            CutsceneActor::Entity {
                server_id: EVENT_ENTITY
            }
        );
        assert_eq!(
            target(hide(ActorLookup(POSED_NPC))),
            CutsceneActor::Entity {
                server_id: POSED_NPC
            }
        );
    }

    /// 0x6C rides the same actor resolution as the other actor cues: the fade
    /// targets the running event's entity, not the VM's own sentinel
    /// (research/XiEvents/OpCodes/0x006C.md).
    #[test]
    fn transpar_cue_resolves_its_actor_against_the_running_event() {
        const EVENT_ENTITY: u32 = 0x010E_602F;
        let cue = resolve_cue(
            EventCue::Transpar {
                actor: ActorLookup::EVENT_ENTITY,
                end_alpha: 0,
                duration_frames: 60,
            },
            EVENT_ENTITY,
            0,
            0,
        );
        match cue {
            ResolvedCue::Scene(CutsceneCue::Transpar {
                target,
                end_alpha,
                duration_frames,
            }) => {
                assert_eq!(
                    target,
                    CutsceneActor::Entity {
                        server_id: EVENT_ENTITY
                    }
                );
                assert_eq!(end_alpha, 0);
                assert_eq!(duration_frames, 60);
            }
            other => panic!("not a transpar cue: {other:?}"),
        }
    }

    /// 0xB5 names the event entity by default: the rename cue rides the
    /// running event's own server id.
    /// research/XiEvents/OpCodes/0x00B5.md
    #[test]
    fn entity_name_cue_resolves_to_the_running_events_entity() {
        const EVENT_ENTITY: u32 = 0x010E_602F;
        let name: [u8; 16] = *b"Sajj'aka\0\0\0\0\0\0\0\0";
        let cue = resolve_cue(
            EventCue::EntityName {
                actor: ActorLookup::EVENT_ENTITY,
                name,
            },
            EVENT_ENTITY,
            0,
            0,
        );
        match cue {
            ResolvedCue::Scene(CutsceneCue::EntityName { actor, name: got }) => {
                assert_eq!(
                    actor,
                    CutsceneActor::Entity {
                        server_id: EVENT_ENTITY
                    }
                );
                assert_eq!(got, name);
            }
            other => panic!("not a name cue: {other:?}"),
        }
    }

    /// An emote cue resolves its actor to a wire id: the LocalPlayer lookup to
    /// the session's player id, a named entity to its own server id.
    #[test]
    fn emote_cue_resolves_the_actor_to_a_wire_id() {
        const EVENT_ENTITY: u32 = 0x010E_602F;
        const PLAYER: u32 = 0x010E_0001;
        let player_emote = resolve_cue(
            EventCue::Emote {
                actor: ActorLookup::LOCAL_PLAYER,
                emote_id: 7,
                param: 0,
            },
            EVENT_ENTITY,
            0,
            PLAYER,
        );
        assert_eq!(
            player_emote,
            ResolvedCue::Emote {
                actor_id: PLAYER,
                wire: CutsceneActor::LocalPlayer,
                emote_id: 7,
                param: 0,
            }
        );
        let npc_emote = resolve_cue(
            EventCue::Emote {
                actor: ActorLookup::EVENT_ENTITY,
                emote_id: 1,
                param: 0,
            },
            EVENT_ENTITY,
            0,
            PLAYER,
        );
        assert_eq!(
            npc_emote,
            ResolvedCue::Emote {
                actor_id: EVENT_ENTITY,
                wire: CutsceneActor::Entity {
                    server_id: EVENT_ENTITY,
                },
                emote_id: 1,
                param: 0,
            }
        );
    }

    /// A talk start's listener resolves to a server id like an emote actor:
    /// the LocalPlayer lookup to the player id, the event entity to its own.
    #[test]
    fn talk_start_cue_resolves_the_listener_to_a_server_id() {
        const EVENT_ENTITY: u32 = 0x0106_6284;
        const PLAYER: u32 = 0x0106_0001;
        let talk = |listener| {
            resolve_cue(
                EventCue::ActorFlag {
                    target: ActorLookup::EVENT_ENTITY,
                    flag: ffxi_event::EventActorFlag::Talk { word: 6, listener },
                    set: true,
                },
                EVENT_ENTITY,
                102,
                PLAYER,
            )
        };
        let flag_of = |listener| match talk(listener) {
            ResolvedCue::Scene(CutsceneCue::ActorFlag { flag, .. }) => flag,
            other => panic!("not an actor flag cue: {other:?}"),
        };
        assert_eq!(
            flag_of(ActorLookup::LOCAL_PLAYER),
            kuluu_snapshot::EventActorFlag::Talk {
                word: 6,
                listener: PLAYER
            }
        );
        assert_eq!(
            flag_of(ActorLookup::EVENT_ENTITY),
            kuluu_snapshot::EventActorFlag::Talk {
                word: 6,
                listener: EVENT_ENTITY
            }
        );
    }

    /// PENDINGSTR can land before the event's VM exists: it is accepted and
    /// dropped, not an error.
    #[test]
    fn apply_pending_str_without_a_runner_is_a_noop() {
        let mut session = DialogSession::new(None, "tester".into());
        session.apply_pending_str(&[[0u8; 16]; 4]);
        assert!(session.runner.is_none());
    }

    /// s2c 0x05D fills both string tables; s2c 0x059 fills event string slot 0
    /// and leaves the pending-string table alone
    /// (docs/packet-audit-pending-str-tables-implement-5f9d-w58-20261228.json).
    #[test]
    fn world_pass_reply_leaves_the_pending_string_table_unchanged() {
        let mut session = DialogSession::new(None, "tester".into());
        let mut pending = [[0u8; 16]; 4];
        pending[0] = *b"old-pending\0\0\0\0\0";
        session.apply_pending_str(&pending);
        assert_eq!(session.event_strings, pending);
        assert_eq!(session.pending_strings, pending);
        session.apply_world_pass_reply(&ffxi_event::WorldPassReply {
            code: *b"4082293717\0\0\0\0\0\0",
            ..Default::default()
        });
        assert_eq!(&session.event_strings[0][..10], b"4082293717");
        assert_eq!(session.event_strings[1][0], 0);
        assert_eq!(session.pending_strings, pending);
    }
}

#[cfg(test)]
mod home_point_menu_tests {
    use super::*;

    /// Runs the Home Point event of Bastok Markets against the installed game
    /// data. `crystal` is the last start parameter. `answers` holds the reply
    /// to each frame in order; the frames come back as (question, rows, map
    /// marker ids).
    fn frames(
        crystal: i32,
        answers: &[Option<u32>],
    ) -> Vec<(String, Vec<String>, Vec<Option<u16>>)> {
        const HOME_POINT_1: u32 = 17739860;
        const EVENT: u16 = 8700;
        let root = ffxi_dat::archive::open_test_install().expect("game install");
        let dat = load_event_dat(Some(&root), 235).expect("event data");
        let strings = load_strings(Some(&root), 235).expect("dialog strings");
        let wording = ItemWording::new(Some(Arc::new(
            ffxi_dat::archive::open_test_install().expect("game install"),
        )));
        let (block, _) = dat
            .block_for_event(HOME_POINT_1, EVENT)
            .expect("event block");
        // The start parameters of a character whose one registered crystal
        // is this one, as the server sent them.
        let params = vec![1, 0x800, 0, 0, 0, 3422, 0xFFF, crystal];
        let mut runner = DialogRunner::start(block, EVENT, 84, params).expect("event entry");
        runner.set_current_zone(235);
        let mut answers = answers.iter();
        let mut seen = Vec::new();
        let mut step = runner.advance(None, &strings);
        for _ in 0..64 {
            step = match step {
                DialogStep::Frame(frame) => {
                    let markers = frame
                        .map_rows
                        .iter()
                        .map(|row| row.map(|marker| marker.id))
                        .collect();
                    // The text as the dialog shows it; no raw token may remain.
                    let shown = |text: String| {
                        let text = substitute_nums(text, &frame.params);
                        let text = substitute_entity_names(text, &frame.params, &wording);
                        let text = substitute_area_names(text, &frame.params, &wording);
                        assert!(!text.contains('{'), "raw token in {text:?}");
                        text
                    };
                    let rows = frame.choices.into_iter().map(shown).collect();
                    seen.push((shown(frame.text), rows, markers));
                    let Some(answer) = answers.next() else {
                        return seen;
                    };
                    runner.advance(*answer, &strings)
                }
                // The server answers the first request with eight zero parameters.
                DialogStep::AwaitServerAck(_) => {
                    runner.apply_pending_num(&[0; 8]);
                    runner.ack_server(&strings)
                }
                DialogStep::Waiting => runner.tick(0.5, &strings),
                other => panic!("the event stopped: {other:?}"),
            };
        }
        panic!("the event did not reach the expected frames: {seen:?}");
    }

    /// The rows the reference showed for this character
    /// (docs/home-point-menu-observations.json).
    #[test]
    #[ignore = "needs the game install (FFXI_DAT_PATH)"]
    fn canonical_home_point_menus_hide_the_rows_the_reference_hides() {
        // The first touch sets the new-registration flag above the crystal
        // index and adds one message frame. The menus are the same.
        let visits: [(i32, &[Option<u32>]); 2] = [
            (0x1_000B, &[None, None, Some(0), None, Some(1)]),
            (11, &[None, Some(0), None, Some(1)]),
        ];
        for (crystal, answers) in visits {
            let travel = frames(crystal, answers);
            let registered = travel[0]
                .0
                .starts_with("You have registered a new home point!");
            assert_eq!(registered, crystal != 11);
            let (question, rows, _) = &travel[travel.len() - 2];
            assert_eq!(question, "Teleport to which region?");
            assert_eq!(
                rows,
                &[
                    "On second thought, none.",
                    "Select from favorites.",
                    "Next page."
                ]
            );
            let (question, rows, markers) = &travel[travel.len() - 1];
            assert_eq!(question, "Teleport where?");
            assert_eq!(rows.len(), 11);
            assert_eq!(rows[0], "None of these.");
            assert!(rows[1..10]
                .iter()
                .all(|row| row == "Southern San d'Oria #1."));
            assert_eq!(rows[10], "Add to favorites.");
            // An unset favorite names home point 0. Rows without a destination
            // have no marker.
            let mut expected = vec![Some(0); 11];
            expected[0] = None;
            expected[10] = None;
            assert_eq!(markers, &expected);
        }

        let settings = frames(11, &[None, Some(2), None]);
        let (question, rows, _) = settings.last().unwrap();
        assert_eq!(question, "Which setting would you like?");
        assert_eq!(rows, &["Select by region.", "Select by expansion."]);
    }
}

#[cfg(test)]
mod delivery_feed_tests {
    use super::*;

    /// The clock is whole sixtieths with the remainder carried; zero is valid.
    #[test]
    fn publishes_whole_sixtieths_and_carries_the_fraction() {
        let mut feed = DeliveryFeed::default();
        assert_eq!(feed.publish(0.0), 0, "no time publishes zero, not one");
        let published: Vec<u32> = (0..25).map(|_| feed.publish(0.034)).collect();
        assert!(published.iter().all(|&ticks| ticks == 2 || ticks == 3));
        assert_eq!(
            published.iter().sum::<u32>(),
            51,
            "25 frames of 2.04 carry to 51"
        );
    }

    /// A long stall publishes every elapsed sixtieth; no 20-unit cap applies.
    #[test]
    fn a_stall_publishes_without_a_cap() {
        let mut feed = DeliveryFeed::default();
        assert_eq!(feed.publish(0.8), 48);
    }

    /// The first publication uses the nominal period; later ones measure wall time.
    #[test]
    fn measured_wall_time_drives_later_publications() {
        let mut feed = DeliveryFeed::default();
        let start = std::time::Instant::now();
        feed.publish_after_pass(start, 0.5);
        assert_eq!(feed.ticks, 30);
        feed.publish_after_pass(start + std::time::Duration::from_millis(100), 0.5);
        assert_eq!(feed.ticks, 6);
        feed.publish_after_pass(start + std::time::Duration::from_millis(100), 0.5);
        assert_eq!(feed.ticks, 0, "no wall time passed");
    }
}

#[cfg(test)]
mod text_input_prompt_tests {
    use super::text_input_prompt;

    #[test]
    fn prompt_follows_window_type() {
        assert_eq!(text_input_prompt(0), "Password:");
        assert_eq!(text_input_prompt(1), "Enter quill amount:");
        assert_eq!(text_input_prompt(2), "Enter number:");
        assert_eq!(text_input_prompt(4), "Enter password:");
        assert_eq!(text_input_prompt(5), "Enter name:");
    }
}

#[cfg(test)]
mod mog_cowboy_prompt_tests {
    use super::*;

    /// Event 72 of the Mog Cowboy prints the count line, which holds on the
    /// advance arrow; the prize query opens only after the player advances.
    #[test]
    #[ignore = "needs the game install (FFXI_DAT_PATH)"]
    fn event_72_count_line_holds_until_input_then_opens_the_query() {
        const NPC: u32 = 17187573;
        let root = ffxi_dat::archive::open_test_install().expect("game install");
        let dat = load_event_dat(Some(&root), 100).expect("event data");
        let strings = load_strings(Some(&root), 100).expect("dialog strings");
        let (block, _) = dat.block_for_event(NPC, 72).expect("event block");
        let params = vec![12, 0, 0, 0, 0, 0, 0, 0];
        let mut runner = DialogRunner::start(block, 72, 84, params).expect("event entry");
        runner.set_current_zone(100);
        let DialogStep::Frame(count) = runner.advance(None, &strings) else {
            panic!("the count line is the first frame");
        };
        assert_eq!(count.prompt, ffxi_dat::dmsg::DialogPrompt::Manual);
        assert!(count.choices.is_empty());
        assert_eq!(runner.tick(0.5, &strings), DialogStep::Waiting);
        let DialogStep::Frame(query) = runner.advance(None, &strings) else {
            panic!("the query follows the advance");
        };
        assert_eq!(query.text, "Trade in for a prize?");
    }
}
