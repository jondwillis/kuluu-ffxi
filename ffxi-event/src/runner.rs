//! Drives an [`EventVm`] against a zone's dialog strings to produce renderable
//! dialog frames — the bridge the session holds across player interactions.

use std::time::Duration;

use ffxi_dat::dmsg::{DialogPrompt, SegmentWait, StringDat, TextPlacement};
use ffxi_dat::event_dat::EventBlock;

use crate::cue::{ActorLookup, EventCue, FourCc};
use crate::dialog_text::{clean_display, clean_display_marked, message_sounds, split_color_runs};
use crate::vm::{
    AreaPicker, EventMessage, EventTextInput, EventVm, ListSelection, NameSlot, PendingTag,
    StepResult, NAME_SLOTS,
};

/// 0x05B `EndPara` the client returns for a cancelled event in place of
/// `Work_Zone[1]` (research/XiPackets/world/client/0x005B); LSB scripts match
/// it as `utils.EVENT_CANCELLED_OPTION` (vendor/server/scripts/utils/utils.lua).
pub const EVENT_CANCELLED_END_PARA: u32 = 1 << 30;

/// The chat mode the reference logs an event narration line under
/// (docs/lock-bundle-4y3c-paired-observations-20261203.json member A4).
const EVENT_NARRATION_LOG_MODE: u8 = 190;

/// The chat-log message type of a message frame: the entry's own, else the
/// narration mode for a line its opcode prints as narration.
fn message_log_mode(strings: &StringDat, message_id: u32, narration: bool) -> Option<u8> {
    strings
        .log_mode(message_id as usize)
        .or(narration.then_some(EVENT_NARRATION_LOG_MODE))
}

/// One renderable dialog frame: NPC speech (and, for a menu, the selectable
/// `choices`). `text` is already decoded from the dialog DAT.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogFrame {
    /// Speaking entity's target index, `None` for a line the bytecode prints
    /// with no speaker ([`ffxi_event::EventMessage::speaker_index`]).
    ///
    /// [`ffxi_event::EventMessage::speaker_index`]: crate::EventMessage::speaker_index
    pub speaker_index: Option<u16>,
    pub text: String,
    pub choices: Vec<String>,
    /// Event numeric parameters from the trigger packet (0x33/0x34 `num[8]`);
    /// the render layer substitutes `{Num:N}` with `params[N]`. Empty for a
    /// 0x32 trigger.
    pub params: Vec<i32>,
    /// How the retail message box waits past this frame's text — the
    /// continue-prompt code ending the entry (research/cexi-docs/dialog/
    /// format.md). Choice frames are always [`DialogPrompt::Manual`]: a menu
    /// is a branch the player must pick, and the zone-235 census found no
    /// auto-prompt menu among its 560.
    pub prompt: DialogPrompt,
    /// The prompt segments of the entry, in order. Empty for a frame with no
    /// entry text (a menu, or one built by hand). `text` and `prompt` describe
    /// the segment at `segment`.
    pub segments: Vec<FrameSegment>,
    /// Index into `segments` of the segment this frame shows.
    pub segment: usize,
    /// Byte offset in `text` of the row break before the segment the frame
    /// just appended; `None` when the frame shows its first rows.
    pub appended_from: Option<usize>,
    /// Where the line is placed: the entry's `0x02`/`0x03` codes, else the
    /// event's current message position. `None` when neither set one and for
    /// choice frames.
    pub placement: Option<TextPlacement>,
    /// Row the selection opens on: the QUERY instruction's authored default
    /// when that option is shown, else the first row. Zero for a frame with
    /// no choices.
    pub default_choice: u32,
    /// The answer each shown row gives: its option index in the message. The
    /// query hides options by a mask, and a hidden option keeps its index.
    pub choice_ids: Vec<u32>,
    /// For a map query, the map marker of each shown row, `None` for a row
    /// without one. Empty for other frames.
    pub map_rows: Vec<Option<crate::vm::MapMarkerRef>>,
    /// For an item-aware query, the item of each shown row, `None` for a row
    /// without one. Empty when no shown row has an item.
    pub item_rows: Vec<Option<u16>>,
    /// The item the event's item-information card shows (opcode 0x93 and
    /// 0xCC cases 0/1/3), or `None` when the card is closed.
    pub item_card: Option<u16>,
    /// The Maze tabula the event shows view only.
    pub maze_view: Option<crate::vm::MazeTabulaView>,
    /// Counts the selections this event has opened, from 1. A script can
    /// open the same question again; the count tells the two apart. Zero for
    /// a frame with no choices.
    pub query_serial: u32,
    /// The four event string slots as they stood when the frame opened, each
    /// up to its first NUL. A `{ChocoboName:N}` marker (text code `<1c><N>`)
    /// prints slot N.
    pub string_slots: [String; 4],
    /// The event name slots as they stood when the frame opened. `{SlotName:N}`
    /// and `{SlotChoice:N}` print from the slot that parameter N numbers.
    pub name_slots: [NameSlot; NAME_SLOTS],
    /// The chat-log message type (`0x1F <mode>`) of the entry the frame shows.
    /// `None` for an entry without one and for choice frames.
    pub log_mode: Option<u8>,
}

/// One prompt segment of a message entry, cleaned for display
/// (docs/event-prompt-codes-research-20261202.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameSegment {
    pub text: String,
    pub wait: SegmentWait,
    pub clear_after: bool,
    /// The sound effect ids that the segment requests when it is first shown
    /// ([`crate::message_sounds`]).
    pub sounds: Vec<u32>,
}

impl DialogFrame {
    /// The wait that ends the segment this frame shows. A frame without
    /// segments waits as its `prompt` says.
    pub fn wait(&self) -> SegmentWait {
        match self.segments.get(self.segment) {
            Some(segment) => segment.wait,
            None => match self.prompt {
                DialogPrompt::Manual => SegmentWait::Confirm,
                DialogPrompt::Unprompted => SegmentWait::TicksOrConfirm(0),
                DialogPrompt::Auto { seconds } => SegmentWait::Ticks(u32::from(seconds) * 60),
            },
        }
    }

    /// Whether a segment follows the one this frame shows.
    pub fn has_next_segment(&self) -> bool {
        self.segment + 1 < self.segments.len()
    }

    /// The frame as it looks while segment `index` waits: the rows since the
    /// last clear, each segment on its own row. `None` past the last segment.
    pub fn at_segment(&self, index: usize) -> Option<DialogFrame> {
        let shown = self.segments.get(index)?;
        let first = self.segments[..index]
            .iter()
            .rposition(|segment| segment.clear_after)
            .map_or(0, |cleared| cleared + 1);
        let mut text = String::new();
        let mut appended_from = None;
        for segment in &self.segments[first..=index] {
            if !text.is_empty() {
                appended_from = Some(text.len());
                text.push('\n');
            }
            text.push_str(&segment.text);
        }
        Some(DialogFrame {
            text,
            prompt: shown.wait.prompt(),
            segment: index,
            appended_from,
            ..self.clone()
        })
    }

    /// The frame with every segment shown: how a message the script ran past
    /// reads in the log. No segment of it was logged before, so it has no
    /// appended part.
    pub fn finished(self) -> DialogFrame {
        match self.segments.len().checked_sub(1) {
            Some(last) if last > 0 => match self.at_segment(last) {
                Some(shown) => DialogFrame {
                    appended_from: None,
                    ..shown
                },
                None => self,
            },
            _ => self,
        }
    }
}

/// Result of advancing the dialog one step. Not `Eq`: [`PendingTag::SendXzy`]
/// carries floats.
#[derive(Debug, Clone, PartialEq)]
pub enum DialogStep {
    /// Show this frame and wait for the player; pass their response to the next
    /// [`DialogRunner::advance`].
    Frame(Box<DialogFrame>),
    /// The event finished — the session sends EVENT_END with `end_para`, the
    /// value the client returns in the 0x05B `EndPara`: `Work_Zone[1]` for a
    /// normal end, [`EVENT_CANCELLED_END_PARA`] for a cancel
    /// (research/XiPackets/world/client/0x005B).
    Ended { end_para: u32 },
    /// Hit an opcode the VM can't run; the session falls back (EVENT_END) rather
    /// than render a wrong frame. `op` is the opcode value.
    Stopped(u8),
    /// No new scalar frame; the event remains active and the host drives [`DialogRunner::tick`].
    /// Earlier frames can still be available through [`DialogRunner::take_frames`].
    Waiting,
    /// Execution is waiting for pending-request acknowledgement.
    /// Commands use [`DialogRunner::take_scene_actions`]; this result must not trigger submission.
    AwaitServerAck(PendingTag),
    /// The script opened a text-input window and holds until the player
    /// answers. Pass the typed text to [`DialogRunner::submit_text`];
    /// [`DialogRunner::cancel`] answers with no text, which the script reads
    /// as 0 or as an empty string.
    TextInput(EventTextInput),
    /// 0x71 0x40 opened the list window and the script holds until the player
    /// picks. Pass the pick to [`DialogRunner::submit_list`];
    /// [`DialogRunner::cancel`] answers with no pick.
    ListSelect,
    /// The zone window is open. [`DialogRunner::advance`] takes the picked
    /// zone id, `None` to cancel.
    AreaPick(AreaPicker),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    Start,
    Message,
    Choice,
    TextInput,
    ListSelect,
    AreaPick,
}

/// The result a zone window stores: the zone id, or 0 for a cancel. The
/// script leaves its window loop on any result of 0 or less.
fn area_pick_result(choice: Option<u32>) -> i16 {
    choice
        .and_then(|zone| i16::try_from(zone).ok())
        .unwrap_or(0)
}

/// A line's own position codes replace the event's message position from that
/// line on, until a later 0x67 or 0x68 bumps `MessagePosition::serial`.
fn line_placement(
    held: &mut Option<(u32, TextPlacement)>,
    strings: &StringDat,
    message: &EventMessage,
) -> Option<TextPlacement> {
    if let Some(own) = strings.placement(message.message_id as usize) {
        *held = Some((message.position.serial, own));
        return Some(own);
    }
    match *held {
        Some((serial, own)) if serial == message.position.serial => Some(own),
        _ => message.position.placement,
    }
}

/// Long-lived per-event driver. The `StringDat` is passed to [`advance`] rather
/// than owned so the session can keep one zone string table cached and shared.
/// Drain [`Self::take_frames`] after each drive, including terminal outcomes, before consuming the returned outcome.
///
/// [`advance`]: Self::advance
pub struct DialogRunner {
    vm: EventVm,
    pending: Pending,
    published_frames: Vec<DialogFrame>,
    /// The selection frame last handed to the host and still unanswered.
    shown_choice: Option<DialogFrame>,
    /// Selections opened so far.
    queries: u32,
    /// A message the host closed through [`DialogRunner::answer`]; the next
    /// [`DialogRunner::tick`] runs the script past it.
    dismissed: bool,
    /// The position the last coded line set, with the
    /// `MessagePosition::serial` it opened under.
    line_position: Option<(u32, TextPlacement)>,
}

impl DialogRunner {
    /// Start `event_id` from `block` with `speaker_index` (the NPC's target
    /// index) and `params` the trigger packet's numeric parameters (empty for
    /// a 0x32 trigger). `None` if the block has no such event.
    pub fn start(
        block: &EventBlock,
        event_id: u16,
        speaker_index: u16,
        params: Vec<i32>,
    ) -> Option<Self> {
        Self::start_with_elapsed(block, event_id, speaker_index, params, Duration::ZERO)
    }

    /// Supply the host event-clock interval for the initial entries of all admitted participants.
    pub fn start_with_elapsed(
        block: &EventBlock,
        event_id: u16,
        speaker_index: u16,
        params: Vec<i32>,
        elapsed: Duration,
    ) -> Option<Self> {
        Self::start_configured(block, event_id, speaker_index, params, elapsed, |_| {})
    }

    /// Bind host providers before the initial entry can issue actions or request completion.
    pub fn start_configured(
        block: &EventBlock,
        event_id: u16,
        speaker_index: u16,
        params: Vec<i32>,
        elapsed: Duration,
        configure: impl FnOnce(&mut Self),
    ) -> Option<Self> {
        Self::start_inner(
            block,
            event_id,
            speaker_index,
            params,
            elapsed,
            configure,
            false,
        )
    }

    /// Like [`Self::start_configured`], but entry zero waits for [`Self::finish_bootstrap`].
    /// Call it after every admitted participant is spawned.
    pub fn start_staged(
        block: &EventBlock,
        event_id: u16,
        speaker_index: u16,
        params: Vec<i32>,
        elapsed: Duration,
        configure: impl FnOnce(&mut Self),
    ) -> Option<Self> {
        Self::start_inner(
            block,
            event_id,
            speaker_index,
            params,
            elapsed,
            configure,
            true,
        )
    }

    /// Run every staged entry zero in actor-table order.
    pub fn finish_bootstrap(&mut self) {
        self.vm.finish_bootstrap();
    }

    fn start_inner(
        block: &EventBlock,
        event_id: u16,
        speaker_index: u16,
        params: Vec<i32>,
        elapsed: Duration,
        configure: impl FnOnce(&mut Self),
        staged: bool,
    ) -> Option<Self> {
        let mut runner = Self {
            vm: EventVm::prepare(block, event_id, speaker_index, params, elapsed)?,
            pending: Pending::Start,
            published_frames: Vec::new(),
            shown_choice: None,
            queries: 0,
            dismissed: false,
            line_position: None,
        };
        configure(&mut runner);
        if staged {
            runner.vm.stage_bootstrap(block);
        } else {
            runner.vm.run_initial_entry(block);
        }
        Some(runner)
    }

    /// Publish or revoke one current full actor identity and its table position.
    pub fn set_actor_presence(&mut self, actor: u32, table_position: Option<u16>) {
        self.vm.set_actor_presence(actor, table_position);
    }

    /// Replace the party and alliance roster that member selectors resolve through.
    pub fn set_group_roster(&mut self, roster: crate::vm::scene::GroupRoster) {
        self.vm.set_group_roster(roster);
    }

    /// Apply the host actor-table order and dispatch admission.
    pub fn set_actor_dispatch(&mut self, actor: u32, dispatch: crate::vm::scene::ActorDispatch) {
        self.vm.set_actor_dispatch(actor, dispatch);
    }

    pub fn attach_scene(
        &mut self,
        dat: std::sync::Arc<ffxi_dat::event_dat::EventDat>,
        actor: u32,
        player: crate::vm::scene::EventPosition,
    ) {
        self.vm.attach_scene(dat, actor, player);
    }

    /// Seed a participant using its directory ordinal rather than a bytecode offset.
    pub fn spawn_owner(&mut self, block: &ffxi_dat::event_dat::EventBlock, ordinal: usize) {
        self.vm.spawn_owner(block, ordinal);
    }

    pub fn controls_player_position(&self) -> bool {
        self.vm.controls_player_position()
    }

    pub fn controlled_position(&self) -> Option<crate::vm::scene::EventPosition> {
        self.vm.controlled_position()
    }

    pub fn take_scene_actions(&mut self) -> Vec<crate::vm::scene::SceneAction> {
        self.vm.take_scene_actions()
    }

    pub fn correct_player_walk(
        &mut self,
        resolved: crate::vm::scene::EventPosition,
        blocked: bool,
    ) -> Option<crate::vm::scene::EventPosition> {
        self.vm.correct_player_walk(resolved, blocked)
    }

    pub fn acknowledge_position(&mut self, position: crate::vm::scene::EventPosition) {
        self.vm.acknowledge_position(position);
    }

    pub fn reject_position(&mut self) {
        self.vm.reject_position();
    }

    pub fn acknowledge_event(&mut self) {
        self.vm.acknowledge_event();
    }

    /// s2c 0x052 case 3 clears the string text-input server wait; see
    /// [`EventVm::acknowledge_text_server_wait`].
    pub fn acknowledge_text_server_wait(&mut self) {
        self.vm.acknowledge_text_server_wait();
    }

    /// Apply the player's response to the previous frame and run to the next one.
    /// `choice` is the selected option index for a menu frame (`None` cancels);
    /// it is ignored for a message frame and on the first call.
    pub fn advance(&mut self, choice: Option<u32>, strings: &StringDat) -> DialogStep {
        let shown = self.shown_choice.take();
        match self.pending {
            Pending::Message => self.vm.dismiss_message(),
            // The host answers with a shown row; the script wants the option's
            // index in the message.
            Pending::Choice => self.vm.select_choice(choice.map(|row| {
                shown
                    .as_ref()
                    .and_then(|frame| frame.choice_ids.get(row as usize).copied())
                    .unwrap_or(row)
            })),
            Pending::TextInput => self.vm.submit_text_input(None),
            // A pick comes through `answer_list`; a plain answer names no record.
            Pending::ListSelect => self.vm.submit_list_selection(None),
            // The host answers a zone window with the picked zone id.
            Pending::AreaPick => self.vm.answer_area_picker(area_pick_result(choice)),
            Pending::Start => {}
        }
        self.run(strings)
    }

    /// Apply the player's response like [`Self::advance`], except that closing a
    /// message frame does not run the script. The next [`Self::tick`] runs it
    /// with that update's elapsed time.
    /// Reference observation (docs/event-wait-arm-after-scheduler-20261215.json
    /// dismissal_wait): the message closes on one frame and the script runs
    /// past it on the next.
    pub fn answer(&mut self, choice: Option<u32>, strings: &StringDat) -> DialogStep {
        if self.dismissed {
            return DialogStep::Waiting;
        }
        if self.pending != Pending::Message {
            return self.advance(choice, strings);
        }
        self.vm.dismiss_message();
        self.dismissed = true;
        DialogStep::Waiting
    }

    /// Answer the open text-input window with the player's text, or `None`
    /// for the cancel path, and run to the next step.
    pub fn submit_text(&mut self, text: Option<&str>, strings: &StringDat) -> DialogStep {
        self.vm.submit_text_input(text);
        self.run(strings)
    }

    /// Answer the open list window with the picked record, or `None` for the
    /// cancel path, and run to the next step. With no window open, nothing runs.
    pub fn answer_list(&mut self, pick: Option<ListSelection>, strings: &StringDat) -> DialogStep {
        if !self.list_window_pending() {
            return DialogStep::Waiting;
        }
        self.vm.submit_list_selection(pick);
        self.run(strings)
    }

    /// Drain the choreography cues the last [`advance`](Self::advance) /
    /// [`cancel`](Self::cancel) produced, in execution order — the staging half
    /// of a step, which [`DialogStep`] (the dialog half) cannot carry because
    /// one step emits any number of them.
    pub fn take_cues(&mut self) -> Vec<EventCue> {
        self.vm.take_cues()
    }

    /// Arm a host-armed action hold the WAIT* family parks on; see
    /// [`EventVm::hold_action`]. The session calls this from the DAT-authored
    /// routine length when it publishes a motion cue.
    pub fn hold_action(&mut self, actor: ActorLookup, key: FourCc, units: f32) {
        self.vm.hold_action(actor, key, units);
    }

    pub fn set_entity_positions(
        &mut self,
        positions: &std::collections::HashMap<u32, crate::vm::scene::EventPosition>,
    ) {
        self.vm.set_entity_positions(positions);
    }

    /// Replace the entity Type table the LOADEXTSCHEDULER/LOADEXTSCHEDULER2 gate
    /// reads; see [`EventVm::set_actor_types`]. The session calls this with its
    /// current map before every drive.
    pub fn set_actor_types(&mut self, types: &std::collections::HashMap<u32, u8>) {
        self.vm.set_actor_types(types);
    }

    /// Install the global weather forecast table 0x72 GETWEATHER reads
    /// (research/XiEvents/OpCodes/0x0072.md); see
    /// [`EventVm::set_weather_forecast`]. The session loads it once and shares
    /// the same `Arc` across every runner it drives.
    pub fn set_weather_forecast(
        &mut self,
        forecast: std::sync::Arc<ffxi_dat::weather::WeatherForecast>,
    ) {
        self.vm.set_weather_forecast(forecast);
    }

    /// Install the zone's range rects 0x82 RANGE_RECT hit-tests against
    /// (research/XiEvents/OpCodes/0x0082.md); see [`EventVm::set_zone_rects`].
    /// The session loads the event zone's RID table once and shares the same
    /// `Arc` across every runner it drives.
    pub fn set_zone_rects(
        &mut self,
        rects: std::sync::Arc<Vec<ffxi_dat::zone_interaction::ZoneInteraction>>,
    ) {
        self.vm.set_zone_rects(rects);
    }

    /// Install the event zone's floor query; see [`EventVm::set_event_ground`].
    pub fn set_event_ground(
        &mut self,
        ground: Option<std::sync::Arc<dyn crate::vm::scene::EventGround>>,
    ) {
        self.vm.set_event_ground(ground);
    }

    /// Name the actors that keep their server height; see
    /// [`EventVm::set_server_height_holds`].
    pub fn set_server_height_holds(
        &mut self,
        holds: std::sync::Arc<std::collections::HashSet<u32>>,
    ) {
        self.vm.set_server_height_holds(holds);
    }

    /// Install the zone number 0xD4 case 0 opens the map on
    /// (research/XiEvents/OpCodes/0x00D4.md); see [`EventVm::set_current_zone`].
    /// The session injects the event zone before driving.
    pub fn set_current_zone(&mut self, zone: i32) {
        self.vm.set_current_zone(zone);
    }

    /// Install the client game clock 0x83 stores; see [`EventVm::set_game_clock`].
    pub fn set_game_clock(&mut self, clock: crate::vm::ClientGameClock) {
        self.vm.set_game_clock(clock);
    }

    /// Name the song that plays when the event starts; see [`EventVm::set_playing_song`].
    pub fn set_playing_song(&mut self, track: u16) {
        self.vm.set_playing_song(track);
    }

    /// [`EventVm::seed_random`].
    pub fn seed_random(&mut self, seed: u64) {
        self.vm.seed_random(seed);
    }

    /// [`EventVm::set_music_readout`].
    pub fn set_music_readout(&mut self, readout: crate::MusicReadout) {
        self.vm.set_music_readout(readout);
    }

    /// Install the local player's display name; see [`EventVm::set_player_name`].
    pub fn set_player_name(&mut self, name: &str) {
        self.vm.set_player_name(name);
    }

    /// Install the actors' display names; see [`EventVm::set_actor_names`].
    pub fn set_actor_names(
        &mut self,
        names: std::sync::Arc<std::collections::HashMap<u16, String>>,
    ) {
        self.vm.set_actor_names(names);
    }

    /// Install the members with an open Mog House; see [`EventVm::set_mog_visit_members`].
    pub fn set_mog_visit_members(&mut self, members: crate::vm::MogVisitMembers) {
        self.vm.set_mog_visit_members(members);
    }

    /// Install the local player's race code for the VM's player-data operand;
    /// see [`EventVm::set_player_race`].
    pub fn set_player_race(&mut self, race: u8) {
        self.vm.set_player_race(race);
    }

    /// Run the event in the session's work store; see
    /// [`EventVm::set_event_work`].
    pub fn set_event_work(&mut self, work: &crate::EventWork) {
        self.vm.set_event_work(work);
    }

    /// Install event-data provider entry 67; see
    /// [`EventVm::set_event_data_entry_67`].
    pub fn set_event_data_entry_67(&mut self, value: Option<u32>) {
        self.vm.set_event_data_entry_67(value);
    }

    /// Install the Casting Time pane readout; see
    /// [`EventVm::set_casting_time_readout`].
    pub fn set_casting_time_readout(&mut self, readout: crate::CastingTimeReadout) {
        self.vm.set_casting_time_readout(readout);
    }

    /// Install the install's DAT root the VM resolves motion DATs against to
    /// read authored routine lengths; see [`EventVm::set_dat_root`]. The
    /// session shares its `Arc<DatRoot>` across every runner it drives so the
    /// VM reads the same install the event DAT came from.
    pub fn set_dat_root(&mut self, root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) {
        self.vm.set_dat_root(root);
    }

    /// The authored length of scheduler `tag` in DAT file `dat_id`, in WAIT*
    /// hold units (1/60 s); see [`EventVm::routine_length`]. This is the event
    /// system reading the motion DATs itself: the session no longer measures
    /// routine lengths on the VM's behalf.
    pub fn routine_length(
        &mut self,
        dat_id: u32,
        tag: FourCc,
        duration_override: u16,
    ) -> Option<u32> {
        self.vm.routine_length(dat_id, tag, duration_override)
    }

    /// Arm the SCHEDULOR hold the WAIT* family parks on until the renderer
    /// reports the routine finished; see [`EventVm::hold_action_pending`]. The
    /// session calls this when it publishes a SCHEDULOR motion cue, whose
    /// routine this host does not read.
    pub fn hold_action_pending(&mut self, actor: ActorLookup, key: FourCc) {
        self.vm.hold_action_pending(actor, key);
    }

    /// Release the SCHEDULOR hold the renderer's finish report names; see
    /// [`EventVm::release_action_hold`].
    pub fn release_action_hold(&mut self, actor: ActorLookup, key: FourCc) {
        self.vm.release_action_hold(actor, key);
    }

    /// Arm the move hold a scene-less non-player MOVE case 1 parks on; see
    /// [`EventVm::hold_move`]. A scene VM walks its actors itself.
    pub fn hold_move(&mut self, actor: ActorLookup, units: f32) {
        self.vm.hold_move(actor, units);
    }

    /// Advance a held wait by `dt_secs` of host clock and run on if it expired.
    /// Cheap to call every tick: it is a no-op unless a wait is actually held.
    pub fn tick(&mut self, dt_secs: f32, strings: &StringDat) -> DialogStep {
        // After staged initialization the next tick is the readiness update,
        // which opens selected dispatch (`docs/event-global-init-observations.json`).
        let dismissed = std::mem::take(&mut self.dismissed);
        if !dismissed
            && !self.vm.readiness_pending()
            && !self.vm.is_waiting()
            && !self.vm.server_cancel_pending()
            && !self.vm.cancel_input_pending()
        {
            return DialogStep::Waiting;
        }
        self.vm.tick(dt_secs);
        // Other event tasks can keep the VM runnable while a selection is open.
        // The open selection is already on screen; only a changed frame is news.
        let shown = self.shown_choice.clone();
        let input_shown = self.pending == Pending::TextInput;
        let list_shown = self.pending == Pending::ListSelect;
        let areas_shown = self.pending == Pending::AreaPick;
        match self.run(strings) {
            DialogStep::Frame(frame) if shown.as_ref() == Some(&frame) => {
                self.shown_choice = shown;
                DialogStep::Waiting
            }
            DialogStep::TextInput(_) if input_shown => DialogStep::Waiting,
            DialogStep::ListSelect if list_shown => DialogStep::Waiting,
            DialogStep::AreaPick(_) if areas_shown => DialogStep::Waiting,
            step => step,
        }
    }

    /// Whether the readiness update after staged initialization has yet to run.
    /// The host's next [`Self::tick`] runs it and opens selected dispatch.
    pub fn readiness_pending(&self) -> bool {
        self.vm.readiness_pending()
    }

    /// The server acknowledged the pending tag (s2c PENDINGNUM/PENDINGSTR):
    /// release the VM's hold and run on to the next frame. No-op advance if
    /// nothing is pending.
    pub fn ack_server(&mut self, strings: &StringDat) -> DialogStep {
        self.vm.ack_server();
        self.run(strings)
    }

    /// s2c PENDINGNUM's num[8] into the VM's Work_Zone from index 2; lands
    /// before the next step even while a tag is held.
    pub fn apply_pending_num(&mut self, num: &[i32; 8]) {
        self.vm.apply_pending_num(num);
    }

    /// s2c 0x031's recipe into Work_Zone; releases the 0x8C poll on the next
    /// step.
    pub fn apply_recipe_reply(&mut self, reply: &crate::vm::RecipeReply) {
        self.vm.apply_recipe_reply(reply);
    }

    /// s2c 0x059's World Pass reply into Work_Zone and event string slot 0;
    /// releases the 0x87/0x88 poll on the next step.
    pub fn apply_world_pass_reply(&mut self, reply: &crate::vm::WorldPassReply) {
        self.vm.apply_world_pass_reply(reply);
    }

    /// s2c 0x04D's Fish Ranking reply into the descriptor and row buffer;
    /// releases the 0xB3 poll on the next step.
    pub fn apply_ranking_reply(&mut self, reply: &crate::vm::RankingReply) {
        self.vm.apply_ranking_reply(reply);
    }

    /// s2c PENDINGSTR's four strings into the VM's event string table; lands
    /// before the next step even while a tag is held, like
    /// [`Self::apply_pending_num`].
    pub fn apply_pending_str(&mut self, strings: &[[u8; 16]; 4]) {
        self.vm.apply_pending_str(strings);
    }

    /// The event string table as the program left it; the host carries it into
    /// the next event.
    pub fn event_strings(&self) -> [[u8; 16]; 4] {
        self.vm.event_strings()
    }

    pub fn set_registration_result(&mut self, result: u16) {
        self.vm.set_registration_result(result);
    }

    /// s2c 0x10E REQSUBMAPNUM's MapNum into the VM's 0xA6 result slot
    /// (research/XiEvents/OpCodes/0x00A6.md); lands before the next step even
    /// while the SubMapNum tag is held, like [`Self::apply_pending_num`].
    pub fn set_submap_num(&mut self, num: u32) {
        self.vm.set_submap_num(num);
    }

    /// The pending tag the VM holds on its case-1 poll, if any.
    pub fn pending_tag(&self) -> Option<PendingTag> {
        self.vm.pending_tag()
    }

    pub fn progress_stamp(&self) -> u64 {
        self.vm.progress_stamp()
    }

    /// Publish the integer delivery clock for the next event pass; see
    /// [`EventVm::set_delivery_clock`].
    pub fn set_delivery_clock(&mut self, ticks: crate::vm::DeliveryClockTicks) {
        self.vm.set_delivery_clock(ticks);
    }

    /// Publish the delivery readiness for the next event pass; see
    /// [`EventVm::set_delivery_readiness`].
    pub fn set_delivery_readiness(&mut self, readiness: crate::vm::DeliveryReadiness) {
        self.vm.set_delivery_readiness(readiness);
    }

    /// Supply this update's motion residency; see [`EventVm::set_motion_residency`].
    pub fn set_motion_residency(&mut self, residency: crate::vm::MotionResidency) {
        self.vm.set_motion_residency(residency);
    }

    /// Install the race data that opcode 0xBF reads; see
    /// [`EventVm::set_chocobo_race_data`].
    pub fn set_chocobo_race_data(&mut self, data: crate::ChocoboRaceData) {
        self.vm.set_chocobo_race_data(data);
    }

    /// Drain the loads that found their motion not resident; see
    /// [`EventVm::take_motion_requests`].
    pub fn take_motion_requests(&mut self) -> Vec<crate::ExtSchedulerMotion> {
        self.vm.take_motion_requests()
    }

    /// Supply this update's model residency; see [`EventVm::set_model_residency`].
    pub fn set_model_residency(&mut self, residency: crate::ModelResidency) {
        self.vm.set_model_residency(residency);
    }

    /// Drain the model loads the event started; see [`EventVm::take_model_requests`].
    pub fn take_model_requests(&mut self) -> Vec<crate::ModelRequest> {
        self.vm.take_model_requests()
    }

    /// Why the VM is not advancing right now, for the host's liveness check;
    /// see [`EventVm::park`].
    pub fn park(&self) -> crate::vm::Park {
        self.vm.park()
    }

    /// The opcode byte the VM is parked on (0 past the end of the bytecode),
    /// for the host's stall diagnostics.
    pub fn current_opcode(&self) -> u8 {
        self.vm.current_opcode()
    }

    /// The VM's exec pointer, for the host's stall diagnostics.
    pub fn exec_pointer(&self) -> usize {
        self.vm.exec_pointer()
    }

    /// The timed wait's remaining units, 0 when no wait is held: the host's
    /// liveness check watches it move on every tick.
    pub fn wait_units_remaining(&self) -> f32 {
        self.vm.wait_units_remaining()
    }

    /// The remaining units of the move this event is parked on; see
    /// [`EventVm::move_units_remaining`].
    pub fn move_units_remaining(&self) -> f32 {
        self.vm.move_units_remaining()
    }

    pub fn acknowledge_completion(&mut self) -> bool {
        self.vm.acknowledge_completion()
    }

    /// Incoming 0x52 case 2; see [`EventVm::receive_server_cancel`](crate::vm::EventVm::receive_server_cancel).
    /// The next [`Self::tick`] runs the post-actor check.
    pub fn receive_server_cancel(&mut self, incoming_key: u32) -> bool {
        self.vm.receive_server_cancel(incoming_key)
    }

    pub fn server_cancel_pending(&self) -> bool {
        self.vm.server_cancel_pending()
    }

    /// A fresh press of the event cancel input; see [`EventVm::press_cancel_input`](crate::vm::EventVm::press_cancel_input).
    /// The next [`Self::tick`] reads it after the actor pass.
    pub fn press_cancel_input(&mut self) {
        self.vm.press_cancel_input();
    }

    /// Force-cancel the event from the host side (the liveness stall): the
    /// next step reports Cancelled, which [`Self::run`] maps to
    /// [`DialogStep::Ended`] with [`EVENT_CANCELLED_END_PARA`].
    pub fn force_cancel(&mut self) {
        self.vm.force_cancel();
        self.published_frames.clear();
    }

    /// The whole cancel enable state, for the session that outlives this event.
    pub fn cancel_enable(&self) -> crate::CancelEnable {
        self.vm.cancel_enable()
    }

    /// Start this event from the session's cancel enable state.
    pub fn set_cancel_enable(&self, state: crate::CancelEnable) {
        self.vm.set_cancel_enable(state);
    }

    /// Whether ESC may cancel this event right now (retail's `CliEventCancelFlag`;
    /// armed at start, flipped by the CANCEL_ARM/CANCEL_DISARM opcodes).
    pub fn cancel_armed(&self) -> bool {
        self.vm.cancel_armed()
    }

    /// True while a dialog frame (message or choice menu) is displayed and parked
    /// on its wait — retail's CliEventMessOpenFlag up. The host shows the box for
    /// exactly this span; dismissal clears it, so the box hides until the next
    /// message opcode reopens it.
    pub fn frame_displayed(&self) -> bool {
        self.vm.frame_displayed() || self.vm.list_window_open() || self.vm.area_picker().is_some()
    }

    /// Whether the last outcome was [`DialogStep::ListSelect`] and the window is
    /// still open. The window's own cancel answers it even while the event
    /// cancel enable is off.
    pub fn list_window_pending(&self) -> bool {
        self.pending == Pending::ListSelect && self.vm.list_window_open()
    }

    /// True while a menu frame is displayed and unanswered; see
    /// [`EventVm::menu_displayed`](crate::vm::EventVm::menu_displayed).
    pub fn menu_displayed(&self) -> bool {
        self.vm.menu_displayed()
    }

    /// Cancel out of the current frame (the Esc path): a menu reports the
    /// cancel selection, a message invalidates the open dialog; either way the
    /// VM ends the event with [`EVENT_CANCELLED_END_PARA`].
    pub fn cancel(&mut self, strings: &StringDat) -> DialogStep {
        if self.pending == Pending::TextInput {
            self.vm.submit_text_input(None);
            return self.run(strings);
        }
        if self.pending == Pending::ListSelect {
            self.vm.submit_list_selection(None);
            return self.run(strings);
        }
        // Closing the zone window answers it; the script decides what follows.
        if self.pending == Pending::AreaPick {
            self.vm.answer_area_picker(area_pick_result(None));
            return self.run(strings);
        }
        if self.vm.controls_player_position() && self.vm.is_waiting() {
            self.vm.cancel_message();
            return self.run(strings);
        }
        match self.pending {
            Pending::Message | Pending::Start => self.vm.cancel_message(),
            Pending::Choice => self.vm.select_choice(None),
            Pending::TextInput => self.vm.submit_text_input(None),
            Pending::ListSelect => self.vm.submit_list_selection(None),
            Pending::AreaPick => self.vm.answer_area_picker(area_pick_result(None)),
        }
        self.run(strings)
    }

    /// Drain frames published before the returned outcome, in interpreter order.
    pub fn take_frames(&mut self) -> Vec<DialogFrame> {
        std::mem::take(&mut self.published_frames)
    }

    fn run(&mut self, strings: &StringDat) -> DialogStep {
        loop {
            let result = self.vm.step();
            let messages = self.vm.take_message_publications();
            let published = !messages.is_empty();
            let string_slots = self.vm.event_strings().map(|slot| slot_text(&slot));
            let name_slots = self.vm.name_slots();
            self.published_frames.extend(messages.into_iter().map(|m| {
                let (text, prompt, segments) = message_segments(strings, m.message_id, &m.params);
                DialogFrame {
                    speaker_index: m.speaker_index,
                    text,
                    choices: Vec::new(),
                    prompt,
                    segments,
                    segment: 0,
                    appended_from: None,
                    placement: line_placement(&mut self.line_position, strings, &m),
                    params: m.params,
                    default_choice: 0,
                    choice_ids: Vec::new(),
                    map_rows: Vec::new(),
                    item_rows: Vec::new(),
                    item_card: self.vm.item_card(),
                    maze_view: self.vm.maze_view(),
                    query_serial: 0,
                    string_slots: string_slots.clone(),
                    name_slots,
                    log_mode: message_log_mode(strings, m.message_id, m.narration),
                }
            }));
            if published {
                self.pending = Pending::Message;
                if matches!(
                    result,
                    StepResult::Waiting
                        | StepResult::AwaitServerAck(_)
                        | StepResult::AwaitMessageAck
                ) {
                    return DialogStep::Frame(Box::new(self.published_frames.pop().unwrap()));
                }
            }
            match result {
                StepResult::AwaitMessage(m) => {
                    self.pending = Pending::Message;
                    let (text, prompt, segments) =
                        message_segments(strings, m.message_id, &m.params);
                    let placement = line_placement(&mut self.line_position, strings, &m);
                    return DialogStep::Frame(Box::new(DialogFrame {
                        speaker_index: m.speaker_index,
                        text,
                        choices: Vec::new(),
                        params: m.params,
                        prompt,
                        segments,
                        segment: 0,
                        appended_from: None,
                        placement,
                        default_choice: 0,
                        choice_ids: Vec::new(),
                        map_rows: Vec::new(),
                        item_rows: Vec::new(),
                        item_card: self.vm.item_card(),
                        maze_view: self.vm.maze_view(),
                        query_serial: 0,
                        string_slots,
                        name_slots,
                        log_mode: message_log_mode(strings, m.message_id, m.narration),
                    }));
                }
                StepResult::AwaitMessageAck
                    if self.pending == Pending::Message && self.vm.frame_displayed() =>
                {
                    return DialogStep::Waiting;
                }
                StepResult::AwaitMessageAck => self.vm.dismiss_message(),
                StepResult::AwaitChoice(c) => {
                    self.pending = Pending::Choice;
                    let (text, options) = choice_text(strings, c.message_id, &c.params);
                    let shown = shown_rows(options, c.hide_mask);
                    let default_choice = shown
                        .iter()
                        .position(|(id, _)| *id == c.default_index)
                        .unwrap_or(0) as u32;
                    let map_rows = if c.map_preview {
                        shown
                            .iter()
                            .map(|(id, _)| {
                                c.map_rows
                                    .iter()
                                    .find(|(row, _)| u32::from(*row) == *id)
                                    .map(|(_, marker)| *marker)
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    let item_of = |id: &u32| {
                        c.item_rows
                            .iter()
                            .find(|(row, _)| u32::from(*row) == *id)
                            .map(|(_, item)| *item)
                    };
                    let item_rows = if shown.iter().any(|(id, _)| item_of(id).is_some()) {
                        shown.iter().map(|(id, _)| item_of(id)).collect()
                    } else {
                        Vec::new()
                    };
                    let (choice_ids, choices) = shown.into_iter().unzip();
                    // A selection that is still open reports itself again
                    // on each run; only a newly opened one counts.
                    let query_serial = match &self.shown_choice {
                        Some(open) => open.query_serial,
                        None => {
                            self.queries += 1;
                            self.queries
                        }
                    };
                    let frame = DialogFrame {
                        speaker_index: Some(c.speaker_index),
                        text,
                        choices,
                        params: c.params,
                        prompt: DialogPrompt::Manual,
                        segments: Vec::new(),
                        segment: 0,
                        appended_from: None,
                        placement: None,
                        default_choice,
                        choice_ids,
                        map_rows,
                        item_rows,
                        item_card: self.vm.item_card(),
                        maze_view: self.vm.maze_view(),
                        query_serial,
                        string_slots,
                        name_slots,
                        log_mode: None,
                    };
                    self.shown_choice = Some(frame.clone());
                    return DialogStep::Frame(Box::new(frame));
                }
                // Any task can open the window; the reference keeps one per
                // client, so the runner reports it whichever task polls.
                StepResult::Waiting | StepResult::Idle if self.vm.text_input().is_some() => {
                    self.pending = Pending::TextInput;
                    return DialogStep::TextInput(self.vm.text_input().unwrap());
                }
                StepResult::Waiting | StepResult::Idle if self.vm.list_window_open() => {
                    self.pending = Pending::ListSelect;
                    return DialogStep::ListSelect;
                }
                StepResult::Waiting | StepResult::Idle if self.vm.area_picker().is_some() => {
                    self.pending = Pending::AreaPick;
                    return DialogStep::AreaPick(self.vm.area_picker().unwrap());
                }
                StepResult::Done => {
                    return match self.vm.completion_result() {
                        Some(end_para) => DialogStep::Ended { end_para },
                        None => DialogStep::Waiting,
                    };
                }
                StepResult::Idle => return DialogStep::Waiting,
                StepResult::Cancelled => {
                    return DialogStep::Ended {
                        end_para: EVENT_CANCELLED_END_PARA,
                    }
                }
                StepResult::Unimplemented(op) | StepResult::Spun(op) => {
                    return DialogStep::Stopped(op)
                }
                StepResult::Waiting => return DialogStep::Waiting,
                StepResult::AwaitServerAck(tag) => {
                    return DialogStep::AwaitServerAck(tag);
                }
            }
        }
    }
}

/// An event string slot up to its first NUL. The traced slot writers carry
/// ASCII words; a byte outside UTF-8 prints as U+FFFD.
impl NameSlot {
    /// The slot's name up to its first NUL.
    pub fn text(&self) -> String {
        slot_text(&self.name)
    }
}

fn slot_text(slot: &[u8; 16]) -> String {
    let len = slot.iter().position(|&b| b == 0).unwrap_or(slot.len());
    String::from_utf8_lossy(&slot[..len]).into_owned()
}

/// The text, wait and segments a message frame opens with. A one-segment
/// entry keeps the whole entry text; a longer one opens on its first segment.
fn message_segments(
    strings: &StringDat,
    message_id: u32,
    params: &[i32],
) -> (String, DialogPrompt, Vec<FrameSegment>) {
    let id = message_id as usize;
    let cut = strings.prompt_segments(id).unwrap_or_default();
    let mut segments: Vec<FrameSegment> = cut
        .into_iter()
        .map(|segment| FrameSegment {
            text: clean_display_marked(&segment.text, params),
            wait: segment.wait,
            clear_after: segment.clear_after,
            sounds: message_sounds(&segment.text, params),
        })
        .collect();
    let prompt = segments
        .first()
        .map_or(DialogPrompt::Manual, |segment| segment.wait.prompt());
    if segments.len() > 1 {
        let text = segments[0].text.clone();
        return (text, prompt, segments);
    }
    let text = message_text(strings, message_id, params);
    if let Some(only) = segments.first_mut() {
        only.text = text.clone();
    }
    (text, prompt, segments)
}

fn message_text(strings: &StringDat, message_id: u32, params: &[i32]) -> String {
    clean_display_marked(
        &strings.text(message_id as usize).unwrap_or_default(),
        params,
    )
}

/// Rows the hide mask leaves visible. The mask is 32 bits wide. A script
/// that arms any hide bit has chosen its visible rows, so a row past the
/// mask's width stays hidden: the Burning Circle entry menu draws its
/// trailing "." filler row (id 32) in Kuluu but not in the reference
/// (kuluu-next-yxn4.3, yxn4.97). The reference's rule for rows past bit 31
/// is inferred from those pairs, not observed directly. A zero mask hides
/// nothing, so a long list keeps every row.
fn shown_rows(options: Vec<(u32, String)>, hide_mask: u32) -> Vec<(u32, String)> {
    options
        .into_iter()
        .filter(|(id, _)| {
            if *id >= u32::BITS {
                hide_mask == 0
            } else {
                hide_mask & (1 << id) == 0
            }
        })
        .collect()
}

/// Split a menu entry into its prompt and selectable options via the faithful
/// Selection marker (`StringDat::menu`); falls back to the first-line-is-prompt
/// heuristic for entries that lack it. Each option carries its row index in
/// the message. Blank rows are not shown, but they keep their index, so the
/// hide mask and the reply address the same row as the menu data.
fn choice_text(
    strings: &StringDat,
    message_id: u32,
    params: &[i32],
) -> (String, Vec<(u32, String)>) {
    if let Some((prompt, options)) = strings.menu(message_id as usize) {
        let options = options
            .iter()
            .map(|o| clean_display_marked(o, params))
            .zip(0u32..)
            .filter(|(o, _)| !split_color_runs(o).0.is_empty())
            .map(|(option, id)| (id, option))
            .collect();
        return (clean_display(&prompt, params), options);
    }
    let numbered = |options: Vec<String>| {
        options
            .into_iter()
            .filter(|o| !o.is_empty())
            .zip(0u32..)
            .map(|(option, id)| (id, option))
            .collect()
    };
    let raw = clean_display(
        &strings.text(message_id as usize).unwrap_or_default(),
        params,
    );
    let mut lines = raw.split('\n').filter(|l| !l.trim().is_empty());
    let prompt = lines.next().unwrap_or_default().to_string();
    (prompt, numbered(lines.map(str::to_string).collect()))
}

#[cfg(test)]
mod tests {
    mod input_tests;

    fn finish_after_input(
        runner: &mut super::DialogRunner,
        strings: &ffxi_dat::dmsg::StringDat,
    ) -> super::DialogStep {
        assert_eq!(runner.advance(None, strings), super::DialogStep::Waiting);
        runner.tick(0.0, strings)
    }

    use super::*;
    use crate::dialog_text::{
        clean_log_line, resolve_choice_brackets, resolve_gender_brackets, ColorRun,
    };
    use crate::test_support::ZONE_WINDURST_WOODS;
    use ffxi_dat::dmsg::CHOICE_MARKER_PREFIX;
    use ffxi_dat::event_dat::{EventDat, ZONE_PLAYER_ACTOR};
    use ffxi_dat::DatRoot;

    /// The session ticks the runner unconditionally every 100ms, including
    /// while a frame is displayed awaiting the player. That tick must be a
    /// no-op — a `tick` that re-runs the VM would auto-answer every dialog.
    #[test]
    fn ticking_a_displayed_frame_neither_advances_nor_re_emits() {
        let strings = empty_strings();
        let data = vec![OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, 0x21];
        let mut runner = DialogRunner::start(&one_event_block(data, vec![10]), 1, 0, vec![])
            .expect("synthetic block has event 1");
        assert!(matches!(
            runner.advance(None, &strings),
            DialogStep::Frame(_)
        ));
        for _ in 0..5 {
            assert_eq!(runner.tick(10.0, &strings), DialogStep::Waiting);
        }
        assert!(matches!(
            finish_after_input(&mut runner, &strings),
            DialogStep::Ended { .. }
        ));
    }

    /// Zone 230 event 22 closes a message, runs 0x45 and arms a 20-unit 0x1C.
    /// The reference runs the script on the frame after the close and charges
    /// that frame's delta twice, so 16 units remain. The wait releases nine
    /// frames later (docs/event-wait-arm-after-scheduler-20261215.json).
    #[test]
    fn a_dismissed_message_runs_on_at_the_next_tick() {
        const FRAME: f32 = 1.0 / 30.0;
        let strings = empty_strings();
        let data = vec![
            OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, 0x45, 0x01, 0x80, 0xF8, 0xFF, 0xFF, 0x7F, 0xF8,
            0xFF, 0xFF, 0x7F, b's', b'2', b'2', b'0', 0x02, 0x80, 0x1C, 0x03, 0x80, 0x21,
        ];
        let mut runner =
            DialogRunner::start(&one_event_block(data, vec![10, 200, 0, 20]), 1, 0, vec![])
                .expect("synthetic block has event 1");
        assert!(matches!(
            runner.advance(None, &strings),
            DialogStep::Frame(_)
        ));
        let at_message = runner.exec_pointer();
        assert_eq!(runner.answer(None, &strings), DialogStep::Waiting);
        assert_eq!(runner.answer(None, &strings), DialogStep::Waiting);
        assert_eq!(runner.exec_pointer(), at_message, "the close runs nothing");

        assert_eq!(runner.tick(FRAME, &strings), DialogStep::Waiting);
        assert!((runner.wait_units_remaining() - 16.0).abs() < 1.0e-3);
        let at_wait = runner.exec_pointer();
        let released = (2..=12)
            .find(|_| {
                runner.tick(FRAME, &strings);
                runner.exec_pointer() != at_wait
            })
            .expect("the wait releases");
        assert_eq!(released, 10, "arm on the first tick, release on the tenth");
    }

    /// A ninth nested call yields without ending the event: the runner keeps
    /// reporting Waiting, never Ended, and parks as CallStackFull.
    #[test]
    fn a_full_call_stack_keeps_the_runner_alive() {
        let strings = empty_strings();
        let mut data = Vec::new();
        for i in 0..9u16 {
            data.push(0x1A);
            data.extend_from_slice(&((i + 1) * 4).to_le_bytes());
            data.push(if i == 0 { 0 } else { 0x1B });
        }
        data.push(0x1B);
        let mut runner = DialogRunner::start(&one_event_block(data, vec![]), 1, 0, vec![])
            .expect("synthetic block has event 1");
        for _ in 0..10 {
            assert_eq!(runner.advance(None, &strings), DialogStep::Waiting);
            assert_eq!(runner.tick(1.0, &strings), DialogStep::Waiting);
            assert_eq!(runner.park(), crate::Park::CallStackFull);
        }
    }

    /// The Bastok narration opens a line, runs a timed wait, then reaches
    /// MESWAIT. The frame is emitted once, at the opening instruction.
    #[test]
    fn a_meswait_reached_after_a_timed_wait_does_not_emit_the_frame_again() {
        let strings = empty_strings();
        let data = vec![OP_MESSAGE, 0x00, 0x80, 0x1C, 0x00, 0x80, OP_MESWAIT, 0x21];
        let mut runner = DialogRunner::start(&one_event_block(data, vec![10]), 1, 0, vec![])
            .expect("synthetic block has event 1");
        assert!(matches!(
            runner.advance(None, &strings),
            DialogStep::Frame(_)
        ));
        for _ in 0..10 {
            assert_eq!(runner.tick(0.1, &strings), DialogStep::Waiting);
        }
        assert!(matches!(
            finish_after_input(&mut runner, &strings),
            DialogStep::Ended { .. }
        ));
    }

    /// A message frame carries the continue-prompt code of its entry: the
    /// Bastok narration's `7F 34 NN` auto-advances after NN seconds, a `7F 31`
    /// line waits for a key press (research/cexi-docs/dialog/format.md), and a
    /// line with no prompt code does not hold for input.
    #[test]
    fn message_frames_carry_the_entry_prompt() {
        let strings = strings_with(&[
            b"The year is 1156.\x7f\x34\x05\x00",
            b"\x02\x50\x00\x03\x54\x01Will you come with me?\x7f\x31\x00",
            b"no prompt code at all\x00",
        ]);
        let data = vec![
            OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, OP_MESSAGE, 0x01, 0x80, OP_MESWAIT, OP_MESSAGE,
            0x02, 0x80, OP_MESWAIT, 0x21,
        ];
        let mut r =
            DialogRunner::start(&one_event_block(data, vec![0, 1, 2]), 1, 0, vec![]).unwrap();
        let DialogStep::Frame(frame) = r.advance(None, &strings) else {
            panic!("the auto-prompt line should be a frame");
        };
        assert_eq!(frame.prompt, DialogPrompt::Auto { seconds: 5 });
        assert_eq!(frame.placement, None);
        let DialogStep::Frame(frame) = r.advance(None, &strings) else {
            panic!("the manual line should be a frame");
        };
        assert_eq!(frame.prompt, DialogPrompt::Manual);
        assert_eq!(frame.placement, Some(TextPlacement { x: 80, y: 340 }));
        let DialogStep::Frame(frame) = r.advance(None, &strings) else {
            panic!("the prompt-less line should be a frame");
        };
        assert_eq!(frame.prompt, DialogPrompt::Unprompted);
        assert!(matches!(
            finish_after_input(&mut r, &strings),
            DialogStep::Ended { .. }
        ));
    }

    /// 0x67 sets the position of the following message frames, a line's own
    /// `0x02`/`0x03` codes replace it for that line and later ones, and 0x68
    /// clears it (docs/event-message-position-0x67-observation-implement-084c-w259-20261225.json).
    #[test]
    fn message_frames_carry_the_0x67_position_until_0x68() {
        let strings = strings_with(&[
            b"narration\x7f\x31\x00",
            b"\x02\x56\x00\x03\x50\x00own codes\x7f\x31\x00",
        ]);
        // References: 0 = -50, 1 = -85, 2 = plain line, 3 = coded line.
        let data = vec![
            0x67, 0x00, 0x80, 0x01, 0x80, // position (-50, -85)
            0x48, 0x02, 0x80, OP_MESWAIT, // takes it
            0x48, 0x03, 0x80, OP_MESWAIT, // own codes (86, 80)
            0x48, 0x02, 0x80, OP_MESWAIT, // keeps them
            0x68,       // clears
            0x48, 0x02, 0x80, OP_MESWAIT, // none
            0x67, 0x00, 0x80, 0x00, 0x80, // position (-50, -50)
            0x48, 0x02, 0x80, OP_MESWAIT, 0x21,
        ];
        let references = vec![-50i32 as u32, -85i32 as u32, 0, 1];
        let mut r = DialogRunner::start(&one_event_block(data, references), 1, 0, vec![]).unwrap();
        let mut positions = Vec::new();
        for _ in 0..5 {
            let DialogStep::Frame(frame) = r.advance(None, &strings) else {
                panic!("each line should be a frame");
            };
            positions.push(frame.placement.map(|p| (i32::from(p.x), i32::from(p.y))));
        }
        assert_eq!(
            positions,
            [
                Some((-50, -85)),
                Some((86, 80)),
                Some((86, 80)),
                None,
                Some((-50, -50)),
            ]
        );
    }

    /// A message line whose plural marker has a zero operand still ends on its
    /// manual prompt. The frame holds for one confirm, and the query behind it
    /// opens only after that confirm.
    #[test]
    fn a_plural_zero_operand_keeps_the_message_holding_before_its_query() {
        let strings = strings_with(&[
            b"You have 400 credits\x7f\x92\x00[credit/credits].\x7f\x31\x00",
            b"Spend them?\x07\x0bNo.\x07Yes.\x7f\x31\x00",
        ]);
        let data = vec![
            OP_MESSAGE,
            0x00,
            0x80,
            OP_MESWAIT,
            OP_QUERY,
            0x01,
            0x80,
            0x00,
            0x80,
            0x00,
            0x00,
            OP_QUERYWAIT,
            0x21,
        ];
        let mut r = DialogRunner::start(&one_event_block(data, vec![0, 1]), 1, 0, vec![]).unwrap();
        let DialogStep::Frame(message) = r.advance(None, &strings) else {
            panic!("the message is the first frame");
        };
        assert_eq!(message.prompt, DialogPrompt::Manual);
        assert!(message.choices.is_empty());
        assert_eq!(r.tick(1.0, &strings), DialogStep::Waiting);
        let DialogStep::Frame(query) = r.advance(None, &strings) else {
            panic!("the query opens after one confirm");
        };
        assert_eq!(query.text, "Spend them?");
        assert_eq!(query.choices, ["No.", "Yes."]);
    }

    /// One input answers one waiting line. An input that arrives while the
    /// script runs a timed wait between two lines answers nothing: the next
    /// line still waits for its own input, as on the pinned reference
    /// (docs/event-dialogue-pacing-observations.json).
    #[test]
    fn an_input_between_two_waiting_lines_answers_neither() {
        let strings = strings_with(&[b"First.\x7f\x31\x00", b"Second.\x7f\x31\x00"]);
        let data = vec![
            OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, 0x1C, 0x02, 0x80, OP_MESSAGE, 0x01, 0x80,
            OP_MESWAIT, 0x21,
        ];
        let mut r =
            DialogRunner::start(&one_event_block(data, vec![0, 1, 30]), 1, 0, vec![]).unwrap();
        let DialogStep::Frame(first) = r.advance(None, &strings) else {
            panic!("the first line should be a frame");
        };
        assert_eq!(first.text, "First.");
        assert_eq!(r.advance(None, &strings), DialogStep::Waiting);
        assert_eq!(r.tick(0.0, &strings), DialogStep::Waiting);
        assert!(!r.frame_displayed(), "the timed wait runs with no line up");
        assert_eq!(r.advance(None, &strings), DialogStep::Waiting);
        let mut second = None;
        for _ in 0..40 {
            if let DialogStep::Frame(frame) = r.tick(0.1, &strings) {
                second = Some(frame);
                break;
            }
        }
        assert_eq!(second.expect("the wait expires").text, "Second.");
        for _ in 0..20 {
            assert_eq!(r.tick(0.5, &strings), DialogStep::Waiting);
        }
        assert!(r.frame_displayed(), "the second line still waits for input");
        assert!(matches!(
            finish_after_input(&mut r, &strings),
            DialogStep::Ended { .. }
        ));
    }

    /// A script that opens the same question twice gives two frames the host
    /// can tell apart.
    #[test]
    fn each_opened_selection_has_its_own_serial() {
        let strings = strings_with(&[b"Choose?\x0bA\x07B\x00"]);
        let query = [OP_QUERY, 0x00, 0x80, 0x00, 0x80, 0x00, 0x80, OP_QUERYWAIT];
        let data = [&query[..], &query[..], &[OP_END]].concat();
        let block = one_event_block(data, vec![0]);
        let mut r = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
        let serial = |step: DialogStep| match step {
            DialogStep::Frame(frame) => frame.query_serial,
            other => panic!("the query should be a frame: {other:?}"),
        };
        assert_eq!(serial(r.advance(None, &strings)), 1);
        assert_eq!(r.tick(0.5, &strings), DialogStep::Waiting);
        assert_eq!(
            r.advance(Some(0), &strings),
            DialogStep::Waiting,
            "the taken choice yields"
        );
        assert_eq!(serial(r.tick(0.0, &strings)), 2);
    }

    /// The mask hides the second option. The shown rows keep their message
    /// indexes, the cursor opens on the authored default, and the answer is
    /// the message index of the chosen row.
    #[test]
    fn a_hidden_option_keeps_the_indexes_of_the_rows_after_it() {
        let strings = strings_with(&[b"Choose?\x0bA\x07B\x07C\x00"]);
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x02,
            0x80,
            OP_QUERYWAIT,
            OP_END,
        ];
        let block = one_event_block(data, vec![0, 2, 0b010]);
        let mut r = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
        let DialogStep::Frame(frame) = r.advance(None, &strings) else {
            panic!("the query should be a frame");
        };
        assert_eq!(frame.choices, ["A", "C"]);
        assert_eq!(frame.choice_ids, [0, 2]);
        assert_eq!(frame.default_choice, 1);
        assert!(frame.map_rows.is_empty());
        r.advance(Some(1), &strings);
        assert_eq!(r.vm.work_zone(0), 2);
    }

    /// 0xD4 case 3 gives option C its item. The item-aware query (case 2)
    /// hides B, and the item follows C to the second shown row.
    #[test]
    fn an_item_row_keeps_its_item_on_the_shown_row() {
        let strings = strings_with(&[b"Choose?\x0bA\x07B\x07C\x00"]);
        let data = vec![
            0xD4, 0x03, 0x02, 0x80, 0x03, 0x80, // slot #2 gets item #3
            0xD4, 0x02, 0x00, 0x80, 0x01, 0x80, 0x04, 0x80, OP_END,
        ];
        let block = one_event_block(data, vec![0, 0, 2, 4181, 0b010]);
        let mut r = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
        let DialogStep::Frame(frame) = r.advance(None, &strings) else {
            panic!("the query should be a frame");
        };
        assert_eq!(frame.choices, ["A", "C"]);
        assert_eq!(frame.item_rows, [None, Some(4181)]);
        assert!(frame.map_rows.is_empty());
    }

    /// A Burning Circle entry menu with "." filler rows past the real rows
    /// shows only the rows its hide mask leaves clear (survey-5ef9-w17).
    #[test]
    fn a_battlefield_menu_with_dot_fillers_shows_only_the_unmasked_rows() {
        let strings = strings_with(&[
            b"Which battlefield?\x0bNone.\x07Beyond Infinity.\x07.\x07.\x07.\x07.\x00",
        ]);
        let (prompt, options) = choice_text(&strings, 0, &[]);
        assert_eq!(prompt, "Which battlefield?");
        assert_eq!(options.len(), 6);
        assert_eq!(
            shown_rows(options, !((1u32 << 0) | (1 << 1))),
            vec![
                (0, "None.".to_string()),
                (1, "Beyond Infinity.".to_string())
            ]
        );
    }

    /// Menu 12941 has 21 rows and a full 32-bit hide mask: a zero mask shows
    /// every row, bit 5 hides row 5 and bit 20 hides row 20 (survey-e1c4).
    #[test]
    fn a_twenty_one_row_menu_filters_a_full_u32_hide_mask() {
        let rows: Vec<String> = (0..21).map(|i| format!("Row {i}.")).collect();
        let menu = format!("Which list?\x0b{}\x00", rows.join("\x07"));
        let strings = strings_with(&[menu.as_bytes()]);
        let (_, options) = choice_text(&strings, 0, &[]);
        assert_eq!(options.len(), 21);
        let shown = shown_rows(options.clone(), 0);
        assert_eq!(shown.len(), 21);
        assert_eq!(shown[20], (20, "Row 20.".to_string()));
        let hidden5 = shown_rows(options.clone(), 1 << 5);
        assert_eq!(hidden5.len(), 20);
        assert!(hidden5.iter().all(|(id, _)| *id != 5));
        assert_eq!(hidden5[5], (6, "Row 6.".to_string()));
        let hidden20 = shown_rows(options, 1 << 20);
        assert_eq!(hidden20.len(), 20);
        assert!(hidden20.iter().all(|(id, _)| *id != 20));
        assert_eq!(hidden20[19], (19, "Row 19.".to_string()));
    }

    /// Entry zero runs before the selected event on the same actor context.
    /// The hide mask the selected query reads from actor-local work 0 is
    /// stored there by entry zero, so the masked rows stay hidden.
    #[test]
    fn entry_zero_work_reaches_the_selected_query_mask() {
        let strings = strings_with(&[b"Choose?\x0bA\x07B\x07C\x00"]);
        let bootstrap = [OP_GET_STORE, 0x00, 0x00, 0x01, 0x80, OP_END];
        let selected = [
            OP_QUERY,
            0x00,
            0x80,
            0x00,
            0x00,
            0x00,
            0x00,
            OP_QUERYWAIT,
            OP_END,
        ];
        let mut block = one_event_block([&bootstrap[..], &selected[..]].concat(), vec![0, 0b010]);
        block.event_ids = vec![u16::MAX, 1];
        block.event_offsets = vec![0, bootstrap.len() as u16];
        let mut r = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
        let DialogStep::Frame(frame) = r.advance(None, &strings) else {
            panic!("the query should be a frame");
        };
        assert_eq!(frame.choices, ["A", "C"]);
        assert_eq!(frame.choice_ids, [0, 2]);
    }

    /// With the selected event at entry zero there is no earlier pass, so
    /// the query reads the unset work and shows every row.
    #[test]
    fn selected_entry_zero_shows_every_row() {
        let strings = strings_with(&[b"Choose?\x0bA\x07B\x07C\x00"]);
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x00,
            0x00,
            0x00,
            0x00,
            OP_QUERYWAIT,
            OP_END,
        ];
        let block = one_event_block(data, vec![0]);
        let mut r = DialogRunner::start(&block, 1, 0, vec![]).unwrap();
        let DialogStep::Frame(frame) = r.advance(None, &strings) else {
            panic!("the query should be a frame");
        };
        assert_eq!(frame.choices, ["A", "B", "C"]);
    }

    /// A choice frame is a branch the player must pick: even when the menu
    /// entry carries an auto-prompt code, the frame waits manually (the
    /// zone-235 census found no auto-prompt menu among its 560).
    #[test]
    fn choice_frames_wait_manually_even_with_an_auto_prompt_entry() {
        let strings = strings_with(&[b"Choose?\x0bYes\x07No\x7f\x34\x05\x00"]);
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x00,
            0x00,
            OP_QUERYWAIT,
            OP_END,
        ];
        let mut r = DialogRunner::start(&one_event_block(data, vec![0, 0]), 1, 0, vec![]).unwrap();
        let DialogStep::Frame(frame) = r.advance(None, &strings) else {
            panic!("the menu should be a frame");
        };
        assert_eq!(frame.prompt, DialogPrompt::Manual);
        assert_eq!(frame.choices, vec!["Yes".to_string(), "No".to_string()]);
    }

    /// A scene that opens on a fade: `advance` yields `Waiting`, the host
    /// clock carries it to the frame, and the player's answer ends it. Pins
    /// the runner plumbing between [`EventVm::tick`] and the session.
    #[test]
    fn a_scene_opening_on_a_wait_carries_to_its_frame_and_end() {
        use crate::vm::OP_WAIT;
        let strings = empty_strings();
        let data = vec![
            OP_WAIT, 0x01, 0x80, OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, 0x21,
        ];
        let mut runner = DialogRunner::start(&one_event_block(data, vec![10, 30]), 1, 0, vec![])
            .expect("synthetic block has event 1");
        assert_eq!(runner.advance(None, &strings), DialogStep::Waiting);
        assert_eq!(
            runner.tick(0.1, &strings),
            DialogStep::Waiting,
            "0.5s authored, 0.1s elapsed"
        );
        assert_eq!(runner.tick(1.0, &strings), DialogStep::Waiting);
        assert!(matches!(runner.tick(0.0, &strings), DialogStep::Frame(_)));
        assert!(matches!(
            finish_after_input(&mut runner, &strings),
            DialogStep::Ended { .. }
        ));
    }

    /// Advance, running any timed wait to expiry — the tests have no host
    /// clock, so an authored fade is skipped rather than slept through. Pending
    /// tags are answered immediately the way the server would (a unit test has
    /// no c2s/s2c round-trip).
    fn advance_past_waits(
        runner: &mut DialogRunner,
        choice: Option<u32>,
        strings: &StringDat,
    ) -> DialogStep {
        const WAIT_SKIP_SECS: f32 = 3600.0;
        let mut step = runner.advance(choice, strings);
        const MAX_PARK_STEPS: usize = 100;
        for _ in 0..MAX_PARK_STEPS {
            if !matches!(step, DialogStep::Waiting | DialogStep::AwaitServerAck(_)) {
                return step;
            }
            if runner.vm.waiting_for_completion_request() {
                assert_eq!(step, DialogStep::Waiting);
                assert_eq!(runner.vm.completion_result(), None);
                return step;
            }
            step = if matches!(step, DialogStep::Waiting) {
                runner.tick(WAIT_SKIP_SECS, strings)
            } else {
                runner.ack_server(strings)
            };
        }
        panic!(
            "runner stalled: {step:?}, park={:?}, opcode={:#x}, pc={}",
            runner.park(),
            runner.current_opcode(),
            runner.exec_pointer(),
        )
    }

    #[test]
    fn menu_option_keeps_its_colour_runs() {
        // ROM/25/41.DAT of game 30261102_0: the Ancestry Moogle's "Selected"
        // marker is `{SetColor:5}` text then `{SetColor:1}`.
        let option = "Galka (male).  {Choice:1}[/{SetColor:5}\u{81}\u{9a}Selected{SetColor:1}/(race before)]";
        let params = [0, 1];
        let (text, runs) = split_color_runs(&clean_display_marked(option, &params));
        let start = "Galka (male).  ".len();
        assert_eq!(text, "Galka (male).  \u{81}\u{9a}Selected");
        assert_eq!(
            runs,
            [ColorRun {
                start,
                end: text.len(),
                code: 5
            }]
        );
        assert_eq!(clean_display(option, &params), text);
        assert_eq!(split_color_runs("plain"), ("plain".to_string(), Vec::new()));
    }

    #[test]
    fn each_message_segment_carries_its_own_sound_requests() {
        // `0E 00 7F 31` then `0E 1E`: one cue on each side of a confirm prompt.
        let strings = strings_with(&[b"one\x0e\x00\x7f\x31two\x0e\x1e\x00"]);
        let mut params = vec![0; 40];
        params[0] = 11;
        params[30] = 130;
        let (text, _, segments) = message_segments(&strings, 0, &params);
        assert_eq!(text, "one");
        let sounds: Vec<_> = segments.iter().map(|s| s.sounds.clone()).collect();
        assert_eq!(sounds, [vec![11], vec![130]]);
    }

    #[test]
    fn message_text_keeps_its_colour_runs() {
        // Keturah's Chocobo Hot and Cold line in zone 234: `\x1e\x05` is
        // {SetColor:5}, `\x1e\x01` is {SetColor:1}.
        let strings = strings_with(&[
            b"the all \x1e\x05new\x1e\x01, completely \x1e\x05original\x1e\x01 game\x00",
        ]);
        let (text, runs) = split_color_runs(&message_text(&strings, 0, &[]));
        assert_eq!(text, "the all new, completely original game");
        let run = |word: &str| {
            let start = text.find(word).unwrap();
            ColorRun {
                start,
                end: start + word.len(),
                code: 5,
            }
        };
        assert_eq!(runs, [run("new"), run("original")]);
    }

    #[test]
    fn clean_display_strips_formatting_but_keeps_substitutions() {
        assert_eq!(
            clean_log_line("\n  Flamme{Auto:1} lit. \n", &[]),
            "  Flamme lit."
        );
        assert_eq!(clean_display("Nothing.{Auto:49}", &[]), "Nothing.");
        assert_eq!(clean_display("a{Auto:1}b{Auto:2}c", &[]), "abc");
        // {SetColor:N} is a text-color code, not visible text.
        assert_eq!(clean_display("red{SetColor:5}text", &[]), "redtext");
        // {MessageCue:N} is a sound cue, not visible text.
        assert_eq!(
            clean_display("You hear{MessageCue:0} a thud", &[]),
            "You hear a thud"
        );
        // Name substitutions are the caller's job (runtime names); left intact.
        assert_eq!(
            clean_display("Hello, {PlayerName}.", &[]),
            "Hello, {PlayerName}."
        );
        // A {Choice:N} with no following bracket has nothing to resolve.
        assert_eq!(
            clean_display("Good luck, {Choice:0}!", &[]),
            "Good luck, {Choice:0}!"
        );
    }

    #[test]
    fn clean_display_resolves_choice_alternatives() {
        assert_eq!(
            clean_display("Good luck, {Choice:0}[citizen/comrade]. See you.", &[]),
            "Good luck, citizen. See you."
        );
    }

    /// Zone 230 Synergy lines: "within 1 minute." and "2 minutes have
    /// elapsed." as the reference prints them, from `7F 92 01` runs.
    #[test]
    fn clean_display_resolves_plural_alternatives_by_their_number() {
        let claim = "within {Num:1} minute{Plural:1}[/s].{Auto:49}";
        assert_eq!(clean_display(claim, &[0, 1]), "within {Num:1} minute.");
        assert_eq!(clean_display(claim, &[0, 2]), "within {Num:1} minutes.");
        assert_eq!(clean_display(claim, &[0, 0]), "within {Num:1} minutes.");
        let elapsed = "{Num:0} {Plural:0}[minute has/minutes have] elapsed.";
        assert_eq!(clean_display(elapsed, &[1]), "{Num:0} minute has elapsed.");
        assert_eq!(
            clean_display(elapsed, &[3]),
            "{Num:0} minutes have elapsed."
        );
    }

    #[test]
    fn choice_with_a_space_before_its_bracket_picks_by_parameter() {
        let line = "in {Num:0} {Choice:1} [a/b/c] x.";
        assert_eq!(clean_display(line, &[28, 0]), "in {Num:0} a x.");
        assert_eq!(clean_display(line, &[3, 1]), "in {Num:0} b x.");
    }

    #[test]
    fn plural_without_its_parameter_keeps_the_bracket_and_a_bare_marker_drops() {
        assert_eq!(clean_display("day{Plural:4}[/s]", &[1]), "day[/s]");
        assert_eq!(clean_display("days{Plural:0}.", &[2]), "days.");
    }

    #[test]
    fn a_space_before_the_plural_bracket_goes_with_the_marker() {
        let line = "You've got yerself {Num:0} bovine {Plural:0} [brand/brands], pardner.";
        assert_eq!(
            clean_display(line, &[12]),
            "You've got yerself {Num:0} bovine brands, pardner."
        );
        assert_eq!(
            clean_display(line, &[1]),
            "You've got yerself {Num:0} bovine brand, pardner."
        );
        assert_eq!(
            clean_display(line, &[]),
            "You've got yerself {Num:0} bovine [brand/brands], pardner."
        );
    }

    #[test]
    fn gender_brackets_follow_the_local_player() {
        let line = "Hey, {PlayerGender}[mister/lady]!";
        assert_eq!(resolve_gender_brackets(line, Some(false)), "Hey, mister!");
        assert_eq!(resolve_gender_brackets(line, Some(true)), "Hey, lady!");
        assert_eq!(resolve_gender_brackets(line, None), "Hey, [mister/lady]!");
        // ROM/337/63.DAT puts a space between the code and the bracket.
        assert_eq!(
            resolve_gender_brackets("{PlayerGender} [Lord/Lady] Zeid", Some(true)),
            "Lady Zeid"
        );
        assert_eq!(
            resolve_gender_brackets("bare {PlayerGender}.", Some(false)),
            "bare ."
        );
    }

    #[test]
    fn resolve_choice_brackets_takes_first_alternative_without_params() {
        // The baked N is the parameter index, not the alternative; without the
        // parameter we take the first alternative.
        assert_eq!(
            resolve_choice_brackets("a {Choice:3}[x/y/z] b", &[]),
            "a x b"
        );
        assert_eq!(resolve_choice_brackets("{Choice:0}[only]", &[]), "only");
    }

    #[test]
    fn resolve_choice_brackets_selects_by_param() {
        // params[N] picks the alternative.
        assert_eq!(
            resolve_choice_brackets("a {Choice:1}[x/y/z] b", &[9, 2]),
            "a z b"
        );
        assert_eq!(
            resolve_choice_brackets("{Choice:0}[he/she] told {Choice:0}[him/her]", &[1]),
            "she told her"
        );
        // A param past the last alternative prints nothing; a negative one
        // takes the first.
        assert_eq!(resolve_choice_brackets("{Choice:0}[x/y]", &[5]), "");
        assert_eq!(resolve_choice_brackets("{Choice:0}[x/y]", &[-1]), "x");
        // The Dynamis-Divergence entry title with a city past the fourth
        // (docs/dynamis-divergence-survey-131d-w139-20261205.json).
        for city in [4, 9] {
            assert_eq!(
                resolve_choice_brackets(
                    "Enter {Choice:0}[D. San d'Oria/D. Bastok/D. Windurst/D. Jeuno] (Shared)?",
                    &[city]
                ),
                "Enter  (Shared)?"
            );
        }
    }

    #[test]
    fn resolve_choice_brackets_handles_multiple_and_bare_markers() {
        assert_eq!(
            resolve_choice_brackets("{Choice:0}[he/she] told {Choice:0}[him/her]", &[]),
            "he told him"
        );
        // No bracket -> marker left verbatim.
        assert_eq!(
            resolve_choice_brackets("plain {Choice:1} end", &[]),
            "plain {Choice:1} end"
        );
    }

    use crate::vm::{OP_END, OP_GET_STORE, OP_MESSAGE, OP_MESWAIT, OP_QUERY, OP_QUERYWAIT};

    fn one_event_block(
        event_data: Vec<u8>,
        references: Vec<u32>,
    ) -> ffxi_dat::event_dat::EventBlock {
        ffxi_dat::event_dat::EventBlock {
            actor: ZONE_PLAYER_ACTOR,
            event_ids: vec![1],
            event_offsets: vec![0],
            references,
            event_data,
        }
    }

    /// 0xC1 yields its frame (docs/reference-citation-events-vm2-contracts.json), so the
    /// host's next tick must run the VM on, whether or not the actor resolves.
    #[test]
    fn a_tick_resumes_the_event_after_the_0xc1_yield() {
        const NPC: u32 = 0x010E_6032;
        const OP_KILL_LAST_ACTION: u8 = 0xC1;
        let strings = empty_strings();
        for published in [true, false] {
            let mut data = vec![OP_KILL_LAST_ACTION];
            data.extend_from_slice(&NPC.to_le_bytes());
            data.push(0x21); // ENDEVENT
            let mut runner = DialogRunner::start(&one_event_block(data, vec![]), 1, 0, vec![])
                .expect("synthetic block has event 1");
            if published {
                runner.set_actor_types(&std::collections::HashMap::from([(NPC, 2u8)]));
            }
            assert_eq!(runner.advance(None, &strings), DialogStep::Waiting);
            assert_eq!(!runner.take_cues().is_empty(), published);
            let ended =
                (0..4).any(|_| matches!(runner.tick(0.1, &strings), DialogStep::Ended { .. }));
            assert!(ended, "published {published}: the event never resumes");
        }
    }

    /// Minimal valid DialogTable with a single zero-length entry, in the dmsg
    /// header layout ([`StringDat::parse`] validating it pins the format —
    /// magic = 0x1000_0000 + data_len, offsets XOR 0x8080_8080).
    fn empty_strings() -> StringDat {
        const DMSG_MAGIC_BASE: u32 = 0x1000_0000;
        let data_len = 4u32;
        let mut buf = Vec::new();
        buf.extend_from_slice(&(DMSG_MAGIC_BASE + data_len).to_le_bytes());
        buf.extend_from_slice(&(4u32 ^ ffxi_dat::dmsg::OFFSET_XOR).to_le_bytes());
        StringDat::parse(&buf).expect("synthetic DialogTable")
    }

    /// A synthetic DialogTable with per-entry plain text bytes, same header
    /// layout as [`empty_strings`] plus the text XOR 0x80.
    fn strings_with(entries: &[&[u8]]) -> StringDat {
        const DMSG_MAGIC_BASE: u32 = 0x1000_0000;
        const DMSG_TEXT_XOR: u8 = 0x80;
        let table_size = 4 * entries.len();
        let data_len = table_size as u32 + entries.iter().map(|e| e.len() as u32).sum::<u32>();
        let mut buf = Vec::new();
        buf.extend_from_slice(&(DMSG_MAGIC_BASE + data_len).to_le_bytes());
        let mut running = table_size as u32;
        for e in entries {
            buf.extend_from_slice(&((running ^ ffxi_dat::dmsg::OFFSET_XOR).to_le_bytes()));
            running += e.len() as u32;
        }
        for e in entries {
            buf.extend(e.iter().map(|b| b ^ DMSG_TEXT_XOR));
        }
        StringDat::parse(&buf).expect("synthetic DialogTable")
    }

    /// Regression: Esc on a message frame must genuinely cancel — advance would
    /// dismiss and surface the second message frame (Esc == Enter, kuluu-76z).
    #[test]
    fn cancel_on_message_frame_ends_cancelled_not_next_frame() {
        let data = vec![
            OP_MESSAGE, 0x00, 0x80, OP_MESWAIT, OP_MESSAGE, 0x01, 0x80, OP_MESWAIT, OP_END,
        ];
        let strings = empty_strings();
        let mut r =
            DialogRunner::start(&one_event_block(data, vec![10, 11]), 1, 0, vec![]).unwrap();
        assert!(matches!(r.advance(None, &strings), DialogStep::Frame(_)));
        assert_eq!(r.cancel(&strings), DialogStep::Waiting);
        assert_eq!(
            r.tick(0.0, &strings),
            DialogStep::Ended {
                end_para: EVENT_CANCELLED_END_PARA,
            }
        );
    }

    /// Regression: a bare QUERYWAIT used to yield AwaitMessageAck without moving
    /// EP, and this loop answered it with dismiss_message and stepped onto the
    /// same opcode forever (8700's favorites branch). Task retirement leaves global completion to its separate request.
    #[test]
    fn bare_querywait_does_not_spin_the_runner() {
        let strings = empty_strings();
        let mut r = DialogRunner::start(
            &one_event_block(vec![OP_QUERYWAIT, OP_END], vec![]),
            1,
            0,
            vec![],
        )
        .unwrap();
        assert_eq!(r.advance(None, &strings), DialogStep::Waiting);
        assert_eq!(
            r.vm.exec_pointer(),
            1,
            "the bare QUERYWAIT steps past and yields"
        );
        assert_eq!(r.tick(0.0, &strings), DialogStep::Waiting);
        assert!(r.vm.waiting_for_completion_request());
    }

    #[test]
    fn cancel_on_choice_frame_ends_cancelled() {
        let data = vec![
            OP_QUERY,
            0x00,
            0x80,
            0x01,
            0x80,
            0x00,
            0x00,
            OP_QUERYWAIT,
            OP_END,
        ];
        let strings = empty_strings();
        let mut r =
            DialogRunner::start(&one_event_block(data, vec![500, 0]), 1, 0, vec![]).unwrap();
        assert!(matches!(r.advance(None, &strings), DialogStep::Frame(_)));
        assert_eq!(
            r.cancel(&strings),
            DialogStep::Ended {
                end_para: EVENT_CANCELLED_END_PARA,
            }
        );
    }

    /// Guard: the cancel sentinel is the exact value LSB scripts branch on
    /// (utils.EVENT_CANCELLED_OPTION = bit.lshift(1, 30),
    /// vendor/server/scripts/utils/utils.lua utils.EVENT_CANCELLED_OPTION).
    #[test]
    fn cancel_sentinel_is_lsb_event_cancelled_option() {
        assert_eq!(EVENT_CANCELLED_END_PARA, 0x4000_0000);
    }

    fn install() -> Option<DatRoot> {
        ffxi_dat::archive::open_test_install()
    }

    #[test]
    fn installed_herd_slot_names() {
        let Some(root) = install() else { return };
        let eloc = root
            .resolve(ffxi_dat::event_locate::event_dat_file_id(100))
            .unwrap();
        let edat = EventDat::parse(&std::fs::read(eloc.path_under(&root)).unwrap()).unwrap();
        let sloc = root
            .resolve(ffxi_dat::zone_dat::string_dat_file_id(100))
            .unwrap();
        let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).unwrap()).unwrap();
        let (block, _) = crate::EventVm::driving_block(&edat, 17187573, 76).unwrap();
        let mut runner = DialogRunner::start(block, 76, 757, vec![0, 0, 0, 0, 0, 0, 1, 2]).unwrap();
        runner.set_current_zone(100);
        let mut step = runner.advance(None, &strings);
        let mut names = Vec::new();
        for _ in 0..12 {
            step = match step {
                DialogStep::Frame(f) => {
                    if !f.choices.is_empty() {
                        break;
                    }
                    if f.text.contains("{ChocoboName:0}") {
                        names.push(
                            f.text
                                .replace("{ChocoboName:0}", &f.string_slots[0])
                                .replace("{ChocoboName:1}", &f.string_slots[1]),
                        );
                    }
                    runner.advance(None, &strings)
                }
                DialogStep::Waiting => runner.tick(0.5, &strings),
                _ => break,
            };
        }
        assert_eq!(names, ["Cow [Herd1]", "Bull [Herd1]."]);
    }

    /// Runic Portal event 101 (zone 50): the destination menu opens, and its
    /// Azouph answer shows the Imperial Standing cost line with its manual
    /// prompt. The spend query waits for one confirm after the cost line.
    #[test]
    fn installed_runic_portal_cost_line_holds_until_one_confirm() {
        let Some(root) = install() else { return };
        let eloc = root
            .resolve(ffxi_dat::event_locate::event_dat_file_id(50))
            .unwrap();
        let edat = EventDat::parse(&std::fs::read(eloc.path_under(&root)).unwrap()).unwrap();
        let sloc = root
            .resolve(ffxi_dat::zone_dat::string_dat_file_id(50))
            .unwrap();
        let strings = StringDat::parse(&std::fs::read(sloc.path_under(&root)).unwrap()).unwrap();
        let Some((block, _)) = edat.block_for_event(16982076, 101) else {
            return;
        };
        let mut runner =
            DialogRunner::start(block, 101, 60, vec![0, 2, 0, 400, 0, 1, 0, 0]).unwrap();
        runner.set_current_zone(50);
        let DialogStep::Frame(menu) = runner.advance(None, &strings) else {
            panic!("the destination menu is the first frame");
        };
        assert_eq!(menu.text, "Choose your destination.");
        assert_eq!(
            menu.choices,
            ["I've changed my mind.", "Azouph Isle (Leujaoam Sanctum)."]
        );
        assert_eq!(runner.advance(Some(1), &strings), DialogStep::Waiting);
        let DialogStep::Frame(cost) = runner.tick(0.0, &strings) else {
            panic!("the cost line follows the destination choice");
        };
        assert_eq!(cost.prompt, DialogPrompt::Manual);
        assert!(cost.choices.is_empty());
        assert!(cost.text.contains("Proceed?"));
        assert_eq!(runner.tick(1.0, &strings), DialogStep::Waiting);
        let DialogStep::Frame(query) = runner.advance(None, &strings) else {
            panic!("the spend query opens after one confirm");
        };
        assert_eq!(query.text, "Spend Imperial Standing?");
        assert_eq!(query.choices, ["No, cancel.", "Yes, proceed."]);
    }

    /// The zone's dialog entry at `index`, when the install's DAT has one
    /// whose text contains `marker`. Older installs number or lack it.
    fn installed_menu(root: &DatRoot, zone: u16, index: usize, marker: &str) -> Option<StringDat> {
        let loc = root
            .resolve(ffxi_dat::zone_dat::string_dat_file_id(zone))
            .ok()?;
        let strings = StringDat::parse(&std::fs::read(loc.path_under(root)).ok()?).ok()?;
        if strings.text(index)?.contains(marker) {
            Some(strings)
        } else {
            eprintln!("skipping: zone {zone} entry {index} is not {marker:?} in this install");
            None
        }
    }

    /// Shabi's menu 12784 in zone 256 has two U+3000 rows before
    /// "Never mind.", which keeps row id 3 (game 30261102_0).
    #[test]
    fn installed_menu_with_blank_rows_keeps_raw_row_ids() {
        let Some(strings) = install().and_then(|r| installed_menu(&r, 256, 12784, "What say you?"))
        else {
            return;
        };
        let (_, options) = choice_text(&strings, 12784, &[1]);
        let ids: Vec<u32> = options.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, vec![0, 3], "{options:?}");
        assert_eq!(options[1].1, "Never mind.");
    }

    /// The Burning Circle entry menu (zone 146, entry 7611) has four "."
    /// filler rows at ids 29-32. A mask that leaves only None and one
    /// battlefield shows exactly those two rows (game 30261102_0).
    #[test]
    fn installed_battlefield_menu_hides_filler_rows() {
        let Some(strings) =
            install().and_then(|r| installed_menu(&r, 146, 7611, "Which battlefield"))
        else {
            return;
        };
        let (_, options) = choice_text(&strings, 7611, &[]);
        let allowed = (1u32 << 0) | (1 << 21);
        let shown = shown_rows(options.clone(), !allowed);
        assert_eq!(
            shown,
            vec![
                (0, "None.".to_string()),
                (21, "Beyond Infinity.".to_string())
            ]
        );
        assert_eq!(
            shown_rows(options, 0).len(),
            33,
            "a zero mask hides nothing"
        );
    }

    /// The Erudite Moogle reward list 16768 in zone 230 has 12 rows; rows 2-4
    /// carry `{Num:7}`, whose parameter byte is the newline byte
    /// (game 30261102_0).
    #[test]
    fn installed_menu_keeps_num_seven_inside_its_row() {
        let Some(strings) =
            install().and_then(|r| installed_menu(&r, 230, 16768, "Purchase which?"))
        else {
            return;
        };
        let (_, options) = choice_text(&strings, 16768, &[]);
        let ids: Vec<u32> = options.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids, (0..12).collect::<Vec<u32>>(), "{options:?}");
        assert_eq!(options[11].1, "Back.");
    }

    /// Run real event bytecode from the install through the VM + dialog DAT and
    /// confirm the pipeline drives without panicking, reporting how far the
    /// implemented opcode subset gets. Self-skips without an install.
    #[test]
    fn drives_real_zone_events() {
        let Some(root) = install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };

        // Walk a handful of early zones; for each, run the zone/player block's
        // events (and the first NPC block's) and tally outcomes.
        let mut frames = 0usize;
        let mut ended = 0usize;
        let mut awaiting_completion = 0usize;
        let mut stopped: std::collections::BTreeMap<u8, usize> = Default::default();

        for zone in 1u16..60 {
            let Ok(eloc) = root.resolve(ffxi_dat::event_locate::event_dat_file_id(zone)) else {
                continue;
            };
            let Ok(ebytes) = std::fs::read(eloc.path_under(&root)) else {
                continue;
            };
            let Ok(edat) = EventDat::parse(&ebytes) else {
                continue;
            };
            let Ok(sloc) = root.resolve(ffxi_dat::zone_dat::string_dat_file_id(zone)) else {
                continue;
            };
            let Ok(sbytes) = std::fs::read(sloc.path_under(&root)) else {
                continue;
            };
            let Ok(strings) = StringDat::parse(&sbytes) else {
                continue;
            };

            for block in edat
                .blocks
                .iter()
                .filter(|b| b.actor != ZONE_PLAYER_ACTOR)
                .take(2)
            {
                for &eid in block.event_ids.iter().take(2) {
                    let Some(mut runner) = DialogRunner::start(block, eid, 0, vec![]) else {
                        continue;
                    };
                    // Bound the interaction loop; auto-pick option 0 for menus.
                    for _ in 0..16 {
                        match advance_past_waits(&mut runner, Some(0), &strings) {
                            DialogStep::Frame(_) => frames += 1,
                            DialogStep::Ended { .. } => {
                                ended += 1;
                                break;
                            }
                            DialogStep::TextInput(input) => {
                                panic!("unexpected text input {input:?}")
                            }
                            DialogStep::ListSelect => panic!("unexpected list window"),
                            DialogStep::AreaPick(_) => panic!("unexpected zone window"),
                            DialogStep::Stopped(op) => {
                                *stopped.entry(op).or_default() += 1;
                                break;
                            }
                            DialogStep::Waiting => {
                                assert!(runner.vm.waiting_for_completion_request());
                                assert_eq!(runner.vm.completion_result(), None);
                                awaiting_completion += 1;
                                break;
                            }
                            DialogStep::AwaitServerAck(_) => {
                                unreachable!("consumed by advance_past_waits")
                            }
                        }
                    }
                }
            }
        }

        eprintln!(
            "real-event drive: {frames} frames, {ended} ended cleanly,              {awaiting_completion} awaiting completion request, stopped on opcodes {stopped:?}"
        );
        // The pipeline must at least produce real dialog frames from real bytecode.
        assert!(frames > 0, "no dialog frames produced from real event DATs");
    }

    #[test]
    fn retired_real_actor_task_does_not_complete_the_event() {
        let Some(root) = install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let location = root
            .resolve(ffxi_dat::event_locate::event_dat_file_id(2))
            .unwrap();
        let bytes = std::fs::read(location.path_under(&root)).unwrap();
        let dat = EventDat::parse(&bytes).unwrap();
        let block = dat.block_for_actor(16_785_749).unwrap();
        let mut runner = DialogRunner::start(block, 37, 0, vec![]).unwrap();
        let strings = empty_strings();
        assert_eq!(
            advance_past_waits(&mut runner, Some(0), &strings),
            DialogStep::Waiting
        );
        let retired_at = runner.exec_pointer();
        assert!(runner.vm.waiting_for_completion_request());
        assert_eq!(runner.vm.completion_result(), None);
        assert_eq!(runner.tick(3600.0, &strings), DialogStep::Waiting);
        assert_eq!(runner.exec_pointer(), retired_at);
        assert!(!runner.acknowledge_completion());
    }

    /// Regression for the trigger-field + opcode fixes: a known live talk NPC —
    /// Harara, W.W. in Windurst Woods (zone 241, server id 0x010F10BF, a Conquest
    /// Overseer whose talk event is `EventPara` = 32759, not the zone-valued
    /// `EventNum`). The VM must drive event 32759 to real, non-empty dialog text
    /// and end cleanly (no `Stopped`). Self-skips without an install.
    #[test]
    fn drives_harara_windurst_woods() {
        let Some(root) = install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        const HARARA: u32 = 17_764_543; // 0x010F10BF
        const TALK_EVENT: u16 = 32759; // guardEvent (Harara_WW.lua), sent as EventPara
        const ACT_INDEX: u16 = 0xBF;

        let eloc = root
            .resolve(ffxi_dat::event_locate::event_dat_file_id(
                ZONE_WINDURST_WOODS,
            ))
            .expect("resolve event DAT");
        let ebytes = std::fs::read(eloc.path_under(&root)).expect("read event dat");
        let edat = EventDat::parse(&ebytes).expect("parse event dat");
        let sfid = ffxi_dat::zone_dat::string_dat_file_id(ZONE_WINDURST_WOODS);
        let sloc = root.resolve(sfid).expect("resolve string dat");
        let sbytes = std::fs::read(sloc.path_under(&root)).expect("read string dat");
        let strings = StringDat::parse(&sbytes).expect("parse string dat");

        let block = edat
            .block_for_actor(HARARA)
            .unwrap_or_else(|| panic!("no event block for Harara 0x{HARARA:08X}"));
        let mut runner = DialogRunner::start(block, TALK_EVENT, ACT_INDEX, vec![])
            .expect("Harara has talk event 32759");

        let mut frames = Vec::new();
        let mut ended = false;
        for _ in 0..16 {
            match advance_past_waits(&mut runner, Some(0), &strings) {
                DialogStep::Frame(f) => frames.push(f.text),
                DialogStep::Ended { .. } => {
                    ended = true;
                    break;
                }
                DialogStep::TextInput(input) => panic!("unexpected text input {input:?}"),
                DialogStep::ListSelect => panic!("unexpected list window"),
                DialogStep::AreaPick(_) => panic!("unexpected zone window"),
                DialogStep::Stopped(op) => panic!("event 32759 stopped on opcode 0x{op:02X}"),
                DialogStep::Waiting | DialogStep::AwaitServerAck(_) => {
                    unreachable!("consumed by advance_past_waits")
                }
            }
        }
        assert!(ended, "event 32759 did not end cleanly within 16 steps");
        assert!(
            frames.iter().any(|f| !f.trim().is_empty()),
            "event 32759 produced no real dialog text: {frames:?}"
        );
        assert!(
            frames.iter().all(|f| !f.contains(CHOICE_MARKER_PREFIX)),
            "unresolved {{Choice:N}} marker leaked into Harara's dialog: {frames:?}"
        );
    }

    /// Picking the first option of Harara's menu ("Would you cast Signet on me?")
    /// must end the event with `end_para == 1` — the `Work_Zone[1]` the client
    /// returns in the 0x05B `EndPara`, which is the exact value
    /// vendor/server/scripts/globals/conquest.lua (overseerOnEventFinish:
    /// `if option == 1`) requires to grant Signet. Self-skips without an install.
    #[test]
    fn harara_signet_pick_returns_option_1() {
        let Some(root) = install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        const HARARA: u32 = 17_764_543;
        const TALK_EVENT: u16 = 32759;
        const ACT_INDEX: u16 = 0xBF;

        let eloc = root
            .resolve(ffxi_dat::event_locate::event_dat_file_id(
                ZONE_WINDURST_WOODS,
            ))
            .expect("resolve event DAT");
        let edat = EventDat::parse(&std::fs::read(eloc.path_under(&root)).expect("read"))
            .expect("parse event dat");
        let sfid = ffxi_dat::zone_dat::string_dat_file_id(ZONE_WINDURST_WOODS);
        let sloc = root.resolve(sfid).expect("resolve string dat");
        let strings =
            StringDat::parse(&std::fs::read(sloc.path_under(&root)).expect("read string dat"))
                .expect("parse string dat");

        let block = edat.block_for_actor(HARARA).expect("harara block");
        let mut runner =
            DialogRunner::start(block, TALK_EVENT, ACT_INDEX, vec![]).expect("event 32759");

        let mut end_para = None;
        for _ in 0..32 {
            match advance_past_waits(&mut runner, Some(0), &strings) {
                DialogStep::Frame(_) => {}
                DialogStep::Ended { end_para: ep } => {
                    end_para = Some(ep);
                    break;
                }
                DialogStep::TextInput(input) => panic!("unexpected text input {input:?}"),
                DialogStep::ListSelect => panic!("unexpected list window"),
                DialogStep::AreaPick(_) => panic!("unexpected zone window"),
                DialogStep::Stopped(op) => panic!("event 32759 stopped on opcode 0x{op:02X}"),
                DialogStep::Waiting | DialogStep::AwaitServerAck(_) => {
                    unreachable!("consumed by advance_past_waits")
                }
            }
        }
        assert_eq!(end_para, Some(1), "Signet pick must return EndPara == 1");
    }

    /// The chocobo rental in Southern San d'Oria (zone 230, event 599) is the
    /// reference staged cutscene: the renter sits the player down, the screen
    /// fades out, the renter is hidden, the player is put on a chocobo, and the
    /// screen fades back in. Every one of those beats is a cue, and none of
    /// them is a dialog frame. Self-skips without an install.
    #[test]
    fn chocobo_rental_emits_its_staging_cues() {
        use crate::cue::{
            ActorLookup, EventCue, SCHEDULER_DURATION_FROM_DAT, SCHEDULER_FADE_DAT_ID,
            SCHEDULER_TAG_FADE_IN, SCHEDULER_TAG_FADE_OUT, STATUS_EVENT_CHOCOBO,
        };

        let Some(root) = install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        const ZONE: u16 = 230;
        const RENTAL_EVENT: u16 = 599;
        /// The chocobo renter (Southern San d'Oria stables), who owns event 599.
        const RENTER: u32 = 0x010E_602F;
        /// The entity the renter poses and then hides as the player mounts.
        const POSED_ACTOR: u32 = 0x010E_6032;
        /// The rental's "yes" menu option.
        const RENT_OPTION: u32 = 0;

        let eloc = root
            .resolve(ffxi_dat::event_locate::event_dat_file_id(ZONE))
            .expect("resolve event DAT");
        let edat = EventDat::parse(&std::fs::read(eloc.path_under(&root)).expect("read"))
            .expect("parse event dat");
        let sfid = ffxi_dat::zone_dat::string_dat_file_id(ZONE);
        let sloc = root.resolve(sfid).expect("resolve string dat");
        let strings =
            StringDat::parse(&std::fs::read(sloc.path_under(&root)).expect("read string dat"))
                .expect("parse string dat");

        let block = edat.block_for_actor(RENTER).expect("renter block");
        let mut runner =
            DialogRunner::start(block, RENTAL_EVENT, 0, vec![]).expect("rental event 599");

        let mut cues = Vec::new();
        for _ in 0..32 {
            let step = advance_past_waits(&mut runner, Some(RENT_OPTION), &strings);
            cues.extend(runner.take_cues());
            match step {
                DialogStep::Frame(_) => {}
                DialogStep::Ended { .. } => break,
                DialogStep::TextInput(input) => panic!("unexpected text input {input:?}"),
                DialogStep::ListSelect => panic!("unexpected list window"),
                DialogStep::AreaPick(_) => panic!("unexpected zone window"),
                DialogStep::Stopped(op) => panic!("rental stopped on opcode 0x{op:02X}"),
                DialogStep::Waiting | DialogStep::AwaitServerAck(_) => {
                    unreachable!("consumed by advance_past_waits")
                }
            }
        }

        let fade = |tag| EventCue::Scheduler {
            dat_id: SCHEDULER_FADE_DAT_ID,
            actor1: ActorLookup::EVENT_ENTITY,
            actor2: ActorLookup::EVENT_ENTITY,
            tag,
            duration: SCHEDULER_DURATION_FROM_DAT,
        };
        let staging = [
            fade(SCHEDULER_TAG_FADE_OUT),
            EventCue::ActorHide {
                target: ActorLookup(POSED_ACTOR),
                hide: true,
            },
            EventCue::Mount {
                target: ActorLookup::LOCAL_PLAYER,
                status_event: STATUS_EVENT_CHOCOBO,
                mount_id: None,
            },
            fade(SCHEDULER_TAG_FADE_IN),
        ];
        let observed: Vec<EventCue> = cues
            .iter()
            .copied()
            .filter(|c| staging.contains(c))
            .collect();
        assert_eq!(
            observed, staging,
            "rental staging cues\nall cues: {cues:#?}"
        );

        // The renter also poses the player: "kue0" (kneel) before the menu,
        // "sit0" once the rental is agreed.
        let motion_keys: Vec<[u8; 4]> = cues
            .iter()
            .filter_map(|c| match c {
                EventCue::ActorMotion { key, .. } => Some(*key),
                _ => None,
            })
            .collect();
        assert_eq!(motion_keys, [*b"kue0", *b"sit0"], "rental actor motions");

        assert!(
            cues.contains(&EventCue::CameraLock { lock: true }),
            "the rental takes the camera: {cues:#?}"
        );

        // The authored duck-under: volume table index 32 eased over 120 frames.
        assert!(
            cues.contains(&EventCue::MusicVolume {
                volume: 32,
                fade_frames: 120,
            }),
            "the rental ducks the music: {cues:#?}"
        );
    }

    /// The Upper Jeuno rental (Mairee, event 10002) with a live scene: the
    /// player walks the authored approach to the chocobo and the mount cue
    /// fires. A y/z slip between the session and the scene turns that
    /// four-yalm walk into a hundred-yalm jog, so the final position is
    /// pinned to the authored goal.
    #[test]
    fn upper_jeuno_rental_walks_the_authored_approach() {
        let Some(root) = install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        const ZONE: u16 = 244;
        const EVENT: u16 = 10002;
        const MAIREE: u32 = 0x010F_4048;

        let eloc = root
            .resolve(ffxi_dat::event_locate::event_dat_file_id(ZONE))
            .expect("resolve event DAT");
        let edat = EventDat::parse(&std::fs::read(eloc.path_under(&root)).expect("read"))
            .expect("parse event dat");
        let sfid = ffxi_dat::zone_dat::string_dat_file_id(ZONE);
        let sloc = root.resolve(sfid).expect("resolve string dat");
        let strings =
            StringDat::parse(&std::fs::read(sloc.path_under(&root)).expect("read string dat"))
                .expect("parse string dat");

        let block = edat.block_for_actor(MAIREE).expect("mairee block");
        let mut runner =
            DialogRunner::start(block, EVENT, 0, vec![160, 10000, 0]).expect("rental event 10002");
        // Mairee stands at wire (-56.308, 109.080 ground, 7.999 height);
        // the event VM is (x, y = height, z = ground), so the start position
        // carries height in y and ground in z (event units = coords * 1000).
        use crate::cue::STATUS_EVENT_CHOCOBO;
        use crate::vm::scene::EventPosition;
        let start = EventPosition {
            x: -56308,
            y: 7999,
            z: 109080,
            heading: 0,
        };
        runner.attach_scene(std::sync::Arc::new(edat.clone()), MAIREE, start);

        const DT: f32 = 1.0 / 30.0;
        let mut response = None;
        let mut cues = Vec::new();
        let mut last_player = start;
        let mut furthest = 0.0_f32;
        let mut ended: Option<u32> = None;
        let mut ticks = 0u32;
        let mut track = |p: EventPosition| {
            let dx = (p.x - start.x) as f32;
            let dz = (p.z - start.z) as f32;
            furthest = furthest.max(dx.hypot(dz) / 1000.0);
            p
        };
        while ended.is_none() && ticks < 6000 {
            let step = runner.advance(response.take(), &strings);
            cues.extend(runner.take_cues());
            for action in runner.take_scene_actions() {
                if let crate::vm::scene::SceneAction::PlayerPosition(p)
                | crate::vm::scene::SceneAction::PlayerSnap(p) = action
                {
                    last_player = track(p);
                }
            }
            match step {
                DialogStep::Frame(f) => {
                    response = if f.choices.is_empty() { None } else { Some(0) };
                    ticks += 1;
                }
                DialogStep::Ended { end_para } => {
                    ended = Some(end_para);
                }
                DialogStep::TextInput(input) => panic!("unexpected text input {input:?}"),
                DialogStep::ListSelect => panic!("unexpected list window"),
                DialogStep::AreaPick(_) => panic!("unexpected zone window"),
                DialogStep::Stopped(op) => {
                    panic!("event 10002 stopped on opcode 0x{op:02X}");
                }
                DialogStep::Waiting => {
                    ticks += 1;
                    let step = runner.tick(DT, &strings);
                    cues.extend(runner.take_cues());
                    for action in runner.take_scene_actions() {
                        if let crate::vm::scene::SceneAction::PlayerPosition(p)
                        | crate::vm::scene::SceneAction::PlayerSnap(p) = action
                        {
                            last_player = track(p);
                        }
                    }
                    match step {
                        DialogStep::Frame(f) => {
                            response = if f.choices.is_empty() { None } else { Some(0) };
                        }
                        DialogStep::Ended { end_para } => {
                            ended = Some(end_para);
                        }
                        DialogStep::TextInput(input) => panic!("unexpected text input {input:?}"),
                        DialogStep::ListSelect => panic!("unexpected list window"),
                        DialogStep::AreaPick(_) => panic!("unexpected zone window"),
                        DialogStep::Stopped(op) => {
                            panic!("event 10002 stopped on opcode 0x{op:02X}");
                        }
                        DialogStep::Waiting => {}
                        DialogStep::AwaitServerAck(_) => {
                            let _ = runner.ack_server(&strings);
                        }
                    }
                }
                DialogStep::AwaitServerAck(_) => {
                    let _ = runner.ack_server(&strings);
                }
            }
        }
        assert!(
            ended.is_some(),
            "event 10002 did not end within {ticks} ticks"
        );
        assert_eq!(
            ended,
            Some(0),
            "the rental's \"yes\" choice must end with EndPara 0"
        );
        assert!(
            cues.iter().any(|c| matches!(
                c,
                EventCue::Mount {
                    target: ActorLookup(ZONE_PLAYER_ACTOR),
                    status_event: STATUS_EVENT_CHOCOBO,
                    mount_id: None
                }
            )),
            "the rental must mount the player: {cues:#?}"
        );
        // The authored end of the rental: the mount position the tag-24
        // program writes after the SMOVE approach to the chocobo (the player
        // block's refs 415..417, right after the SMOVE goal's 412..414).
        let goal = EventPosition {
            x: -72299,
            y: 7999,
            z: 120506,
            heading: 0,
        };
        let dx = (last_player.x - goal.x) as f32;
        let dz = (last_player.z - goal.z) as f32;
        assert!(
            dx.hypot(dz) < 100.0,
            "the player must finish at the authored mount position, got {:?}",
            last_player
        );
        assert!(
            furthest < 25.0,
            "the rental is a short approach to the stable, the player wandered {furthest} yalms"
        );
    }

    /// The event system reads the motion DATs itself: the authored routine
    /// lengths of the rental cutscene's scheduler chunks as this install lays
    /// them out, the 0x45 duration-operand semantics (0/1 play the authored
    /// timing, anything else IS the total frame count), and the fall-through
    /// on a tag or file the install does not carry. Self-skips without an
    /// install. research/XiEvents/OpCodes/0x0045.md
    #[test]
    fn routine_length_reads_the_authored_end_frame_from_the_install() {
        use crate::cue::SCHEDULER_FADE_DAT_ID;

        let Some(root) = install() else {
            eprintln!("skipping: no FFXI install");
            return;
        };
        let block = ffxi_dat::event_dat::EventBlock {
            actor: 1,
            event_ids: vec![7],
            event_offsets: vec![0],
            references: vec![],
            event_data: vec![0x21], // END
        };
        let mut runner = DialogRunner::start(&block, 7, 0, vec![]).expect("END block");
        runner.set_dat_root(Some(std::sync::Arc::new(root)));

        // The rental's motion DATs and the frame counts their schedulers
        // author (the 0x45 cues of zone 230's rental, event 599).
        for (dat_id, tag, frames) in [
            (30_834u32, *b"s082", 5u32),
            (30_834, *b"s026", 180),
            (30_906, *b"c00i", 60),
            (SCHEDULER_FADE_DAT_ID, *b"fdo1", 60),
            (SCHEDULER_FADE_DAT_ID, *b"fdi0", 30),
            (SCHEDULER_FADE_DAT_ID, *b"fdo0", 30),
            (30_905, *b"chco", 40),
        ] {
            assert_eq!(
                runner.routine_length(dat_id, tag, 0),
                Some(frames),
                "dat {dat_id} tag {tag:?}"
            );
            assert_eq!(
                runner.routine_length(dat_id, tag, 1),
                Some(frames),
                "duration 1 also plays the authored timing: dat {dat_id} tag {tag:?}"
            );
        }

        // A duration operand past 1 IS the total frame count the host
        // overrides; it does not re-measure the routine.
        assert_eq!(runner.routine_length(30_834, *b"s082", 120), Some(120));

        // A tag no scheduler in the file carries, and a file id the install
        // does not carry, measure nothing: the WAIT* hold falls through.
        assert_eq!(runner.routine_length(30_834, *b"zzzz", 0), None);
        assert_eq!(runner.routine_length(0xDEAD_0001, *b"s082", 0), None);
    }
    #[test]
    fn message_publication_decodes_both_initial_and_selected_passes() {
        let strings = strings_with(&[b"first\x00", b"second\x00"]);
        let block = one_event_block(
            vec![OP_MESSAGE, 0, 0x80, OP_MESSAGE, 1, 0x80, OP_MESWAIT, OP_END],
            vec![0, 1],
        );
        let mut runner = DialogRunner::start(&block, 1, 5, vec![]).unwrap();
        let DialogStep::Frame(last) = runner.advance(None, &strings) else {
            panic!("missing final frame");
        };
        assert_eq!(last.text, "second");
        let earlier = runner.take_frames();
        assert_eq!(
            earlier.iter().map(|f| f.text.as_str()).collect::<Vec<_>>(),
            ["first", "second", "first"]
        );
        assert_eq!(runner.tick(0.0, &strings), DialogStep::Waiting);
        assert!(runner.take_frames().is_empty());
        assert!(matches!(
            runner.advance(None, &strings),
            DialogStep::Waiting
        ));
        assert!(runner.vm.waiting_for_completion_request());
    }

    /// The reference logs a 0x48 line as narration (190) and every other
    /// message line as dialogue, so only the 0x48 frame carries the mode.
    #[test]
    fn narration_opcode_gives_its_frame_the_narration_log_mode() {
        const OP_MESSAGE_UNNAMED: u8 = 0x48;
        let strings = strings_with(&[b"beastmen\x00"]);
        let log_mode = |op: u8| {
            let block = one_event_block(vec![op, 0, 0x80, OP_MESWAIT, OP_END], vec![0]);
            let mut runner = DialogRunner::start(&block, 1, 5, vec![]).unwrap();
            let DialogStep::Frame(frame) = runner.advance(None, &strings) else {
                panic!("missing frame");
            };
            frame.log_mode
        };
        assert_eq!(log_mode(OP_MESSAGE_UNNAMED), Some(EVENT_NARRATION_LOG_MODE));
        assert_eq!(log_mode(OP_MESSAGE), None);
    }

    #[test]
    fn selected_entry_waits_for_the_bootstrap_message() {
        let strings = strings_with(&[b"opening\x00", b"continued\x00"]);
        let bootstrap = [OP_MESSAGE, 0, 0x80, OP_MESWAIT];
        let selected = [OP_MESWAIT, OP_MESSAGE, 1, 0x80, OP_MESWAIT, OP_END];
        let mut block = one_event_block([bootstrap.as_slice(), &selected].concat(), vec![0, 1]);
        block.actor = 0x0100_0013;
        block.event_ids = vec![0, 7];
        block.event_offsets = vec![0, bootstrap.len() as u16];
        let mut runner = DialogRunner::start(&block, 7, 5, vec![]).unwrap();

        let DialogStep::Frame(opening) = runner.advance(None, &strings) else {
            panic!("expected the bootstrap message");
        };
        assert_eq!(opening.text, "opening");
        assert_eq!(opening.speaker_index, Some(19));
        assert!(runner.take_frames().is_empty());
        assert_eq!(runner.tick(0.0, &strings), DialogStep::Waiting);
        let DialogStep::Frame(continued) = runner.advance(None, &strings) else {
            panic!("expected the selected entry to continue after dismissal");
        };
        assert_eq!(continued.text, "continued");
        assert!(runner.take_frames().is_empty());
    }

    #[test]
    fn bootstrap_sendtag_reaches_the_selected_poll_without_resubmission() {
        use crate::vm::{scene::SceneAction, OP_SENDTAG};

        let bootstrap = [OP_SENDTAG, 0, OP_SENDTAG, 1];
        let selected = [OP_SENDTAG, 1, OP_END];
        let mut block = one_event_block([bootstrap.as_slice(), &selected].concat(), vec![]);
        block.event_ids = vec![0, 7];
        block.event_offsets = vec![0, bootstrap.len() as u16];
        let mut runner = DialogRunner::start(&block, 7, 5, vec![]).unwrap();
        let strings = empty_strings();
        let request = PendingTag::SendTag { end_para: 0 };
        assert_eq!(runner.pending_tag(), Some(request.clone()));
        assert_eq!(
            runner.advance(None, &strings),
            DialogStep::AwaitServerAck(request.clone())
        );
        assert_eq!(
            runner.take_scene_actions(),
            [SceneAction::PendingTag(request)]
        );
        assert_eq!(runner.ack_server(&strings), DialogStep::Waiting);
        assert!(runner.pending_tag().is_none());
        assert!(runner.take_scene_actions().is_empty());
    }

    #[test]
    fn message_publication_is_available_alongside_task_retirement() {
        let strings = strings_with(&[b"last words\x00"]);
        let block = one_event_block(vec![OP_MESSAGE, 0, 0x80, OP_END], vec![0]);
        let mut runner = DialogRunner::start(&block, 1, 5, vec![]).unwrap();
        assert!(matches!(
            runner.advance(None, &strings),
            DialogStep::Waiting
        ));
        assert_eq!(runner.take_frames()[0].text, "last words");
        assert!(runner.take_frames().is_empty());
    }
    /// A message with no MESWAIT, then a bare 0x25. The 0x25 tests the menu,
    /// not the message frame, so it closes the frame and yields instead of
    /// holding for input (docs/reference-citation-events-vm2-contracts.json).
    #[test]
    fn message_publication_then_bare_querywait_closes_the_frame() {
        let strings = strings_with(&[b"closed by the querywait\x00"]);
        let block = one_event_block(vec![OP_MESSAGE, 0, 0x80, 0x25, 0x21], vec![0]);
        let mut runner = DialogRunner::start(&block, 1, 5, vec![]).unwrap();
        let first = runner.advance(None, &strings);
        assert!(
            !matches!(first, DialogStep::Ended { .. }),
            "the 0x25 yields before END: {first:?}"
        );
        assert!(!runner.frame_displayed());
        assert_eq!(runner.tick(0.0, &strings), DialogStep::Waiting);
        assert!(matches!(
            runner.tick(0.0, &strings),
            DialogStep::Ended { .. }
        ));
    }

    /// An outbox MESSAGE opens the shared message marker, then a 0xD4 menu
    /// follows and takes the choice. The QUERYWAIT behind it finds no menu,
    /// closes the marker and yields, and the next pass runs on to SENDTAG
    /// (docs/reference-citation-events-vm2-contracts.json).
    #[test]
    fn a_scene_root_querywait_closes_an_open_message_before_the_choice_is_sent() {
        use crate::vm::scene::{EventPosition, SceneAction};
        use crate::vm::OP_SENDTAG;

        let strings = strings_with(&[b"Trade?\x0bYes.\x07No.\x00"]);
        let data = vec![
            OP_MESSAGE,
            0x00,
            0x80,
            0xD4,
            0x02,
            0x00,
            0x80,
            0x00,
            0x80,
            0x00,
            0x80,
            OP_QUERYWAIT,
            OP_SENDTAG,
            0x00,
            OP_SENDTAG,
            0x01,
            OP_END,
        ];
        let init = [OP_END];
        let selected_offset = init.len() as u16;
        let mut block = one_event_block([init.as_slice(), &data].concat(), vec![0]);
        block.event_ids = vec![0, 1];
        block.event_offsets = vec![0, selected_offset];
        let dat = std::sync::Arc::new(EventDat {
            blocks: vec![block.clone()],
        });
        let mut runner =
            DialogRunner::start_staged(&block, 1, 0, vec![], std::time::Duration::ZERO, |runner| {
                runner.attach_scene(dat, ZONE_PLAYER_ACTOR, EventPosition::default());
            })
            .unwrap();
        runner.finish_bootstrap();
        assert_eq!(runner.advance(None, &strings), DialogStep::Waiting);
        let DialogStep::Frame(confirm) = runner.tick(1.0 / 30.0, &strings) else {
            panic!("the confirm menu should be a frame");
        };
        assert_eq!(confirm.choices, ["Yes.", "No."]);
        assert!(runner.frame_displayed());

        let tag = PendingTag::SendTag { end_para: 0 };
        assert_eq!(runner.advance(Some(0), &strings), DialogStep::Waiting);
        assert!(!runner.frame_displayed(), "the QUERYWAIT closed the marker");
        assert_eq!(
            runner.tick(1.0 / 30.0, &strings),
            DialogStep::AwaitServerAck(tag.clone())
        );
        assert_eq!(runner.pending_tag(), Some(tag.clone()));
        assert_eq!(runner.take_scene_actions(), [SceneAction::PendingTag(tag)]);
    }
}
