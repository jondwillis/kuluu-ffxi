//! Client-side delivery box driver on top of the c2s 0x04D / s2c 0x04B
//! sub-protocol (vendor/server/src/map/packets/c2s/0x04d_pbx.cpp,
//! utils/dboxutils.cpp). Opening a box sends Work (list all 8 slots) and Check
//! in one datagram; a positive inbox Check asks for one Recv per waiting
//! parcel, and taking an item chains Accept → Get. The request order is the
//! pinned reference's for the Receive box
//! (docs/delivery-search-paired-observations-survey-b64a-w40-20261227.json);
//! the outbox Check → Confirm loop is LSB's contract only. This machine holds
//! the requests; the session sends one queued datagram on each periodic send.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use ffxi_proto::decode::PbxResult;
use ffxi_proto::map::pbx;

use crate::state::{DeliveryBoxNo, DeliveryBoxOp, DeliveryBoxUpdate, DeliveryItem, DeliverySale};

/// What a [`PbxResult`] asks of the session: `sends` are 0x04D datagrams for
/// [`DeliveryBoxSession::queue`], in order, `updates` fan out as [`AgentEvent::DeliveryBoxUpdated`], `notices` as
/// [`ChatLine::client_diagnostic`] lines (the reference logs nothing for them)
/// and `parcel_lines` as lines worded from the install. `settled`
/// marks the end of an auto-sequence (menu-driven flows re-render the box menu
/// then).
///
/// [`AgentEvent::DeliveryBoxUpdated`]: crate::state::AgentEvent::DeliveryBoxUpdated
/// [`ChatLine::client_diagnostic`]: crate::state::ChatLine::client_diagnostic
#[derive(Debug, Default, PartialEq)]
pub struct PbxOutcome {
    pub sends: Vec<Vec<DeliveryBoxOp>>,
    pub updates: Vec<(DeliveryBoxNo, DeliveryBoxUpdate)>,
    pub notices: Vec<String>,
    pub parcel_lines: Vec<ParcelLine>,
    pub refusals: Vec<DeliveryRefusal>,
    pub settled: bool,
}

/// A line the reference words from the install's client strings, in its own
/// log colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryRefusal {
    RecipientFull,
    /// A command refused with [`pbx::result::TRY_LATER`].
    TryLater,
    /// A command refused with [`pbx::result::SERVICE_UNAVAILABLE`].
    ServiceUnavailable,
    /// A recipient check that had no reply in [`RECIPIENT_REPLY_TIMEOUT`].
    Congested,
    /// A Get refused with [`pbx::result::INVENTORY_FULL`].
    InventoryFull,
    /// A Get refused with [`pbx::result::TAKE_FAILED`], which LSB answers for
    /// a Rare item already held.
    RareHeld,
    /// A Send box command refused with [`pbx::result::BACKLOGGED`].
    Backlogged,
}

/// The install table a [`DeliveryRefusal`] is read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalTable {
    /// [`ffxi_dat::xistring::REFUSAL_TEXT_FILE_ID`].
    Refusals,
    /// [`ffxi_dat::menu_text::ERROR_MESSAGE_FILE_ID`].
    Errors,
    /// [`ffxi_dat::menu_text::NOTICE_MESSAGE_FILE_ID`].
    Notices,
}

impl DeliveryRefusal {
    /// The install table and entry that hold the line.
    pub fn table_entry(self) -> (RefusalTable, usize) {
        match self {
            Self::RecipientFull => (
                RefusalTable::Refusals,
                ffxi_dat::xistring::refusal_text::RECIPIENT_DELIVERY_BOX_FULL,
            ),
            Self::TryLater => (RefusalTable::Notices, TRY_LATER_ENTRY),
            Self::ServiceUnavailable => (RefusalTable::Errors, SERVICE_UNAVAILABLE_ENTRY),
            Self::Congested => (RefusalTable::Errors, CONGESTED_ENTRY),
            Self::InventoryFull => (RefusalTable::Errors, INVENTORY_FULL_ENTRY),
            Self::RareHeld => (RefusalTable::Errors, RARE_HELD_ENTRY),
            Self::Backlogged => (RefusalTable::Errors, BACKLOGGED_ENTRY),
        }
    }

    /// The same words for an install without that table.
    pub fn fallback_text(self) -> &'static str {
        match self {
            Self::RecipientFull => "Recipient's delivery box is full.",
            Self::TryLater => "Please try again in a little while.",
            Self::ServiceUnavailable => "(The delivery service is currently unavailable.)",
            Self::Congested => "Communications seem to be congested.",
            Self::InventoryFull => "Your inventory is full.",
            Self::RareHeld => "You can only hold one item of that type.",
            Self::Backlogged => "Delivery orders are currently backlogged.",
        }
    }

    pub fn log_mode(self) -> u8 {
        match self.table_entry().0 {
            RefusalTable::Notices => NOTICE_LOG_MODE,
            RefusalTable::Refusals | RefusalTable::Errors => REFUSAL_LOG_MODE,
        }
    }
}

/// The log mode the reference gives these refusals.
pub const REFUSAL_LOG_MODE: u8 = 123;

/// The log mode of a notice table line.
pub const NOTICE_LOG_MODE: u8 = 121;

// Entries of the notice and error tables (docs/charts/session-unanswered-requests.md,
// "Delivery recipient lookup").
const TRY_LATER_ENTRY: usize = 45;
const CONGESTED_ENTRY: usize = 133;
const SERVICE_UNAVAILABLE_ENTRY: usize = 185;
// Static reads of the two box windows (FFXiMain). The Send window
// (0x10131690) prints an error entry for a refused command of any kind: 0xB9
// entry 136, 0xBA entry 137, 0xFF entry 134. The Receive window (0x1014EF00)
// prints entries 136 and 137 for a refused Get only.
const BACKLOGGED_ENTRY: usize = 134;
const INVENTORY_FULL_ENTRY: usize = 136;
const RARE_HELD_ENTRY: usize = 137;

/// Whether the reference plays the menu error sound when `command` is refused while
/// the `window` box is open: for each command of the Send window (0x1012FC80), and for
/// a Get only of the Receive window (0x1014EBB0).
pub(crate) fn refusal_is_audible(window: DeliveryBoxNo, command: u8) -> bool {
    window == DeliveryBoxNo::Outgoing || command == pbx::command::GET
}

/// The line the reference logs when `command` is refused while the `window` box
/// is open, or `None` where it logs none.
fn refusal_for(window: DeliveryBoxNo, command: u8, result: u8) -> Option<DeliveryRefusal> {
    let send_window = window == DeliveryBoxNo::Outgoing;
    let get = command == pbx::command::GET;
    match result {
        pbx::result::TRY_LATER => Some(DeliveryRefusal::TryLater),
        pbx::result::SERVICE_UNAVAILABLE => Some(DeliveryRefusal::ServiceUnavailable),
        pbx::result::INVENTORY_FULL if send_window || get => Some(DeliveryRefusal::InventoryFull),
        pbx::result::TAKE_FAILED if send_window || get => Some(DeliveryRefusal::RareHeld),
        pbx::result::RECIPIENT_FULL if send_window => Some(DeliveryRefusal::RecipientFull),
        pbx::result::BACKLOGGED if send_window => Some(DeliveryRefusal::Backlogged),
        _ => None,
    }
}

/// Letters a recipient name may hold.
pub const RECIPIENT_NAME_LENGTH: std::ops::RangeInclusive<usize> = 3..=15;

/// The name a recipient Query sends for what was typed: letters only, within
/// [`RECIPIENT_NAME_LENGTH`], the first upper-cased and the rest lower-cased.
/// `None` for anything else, which the reference never sends.
pub fn recipient_name(entry: &str) -> Option<String> {
    let letters = entry.chars().all(|c| c.is_ascii_alphabetic());
    if !letters || !RECIPIENT_NAME_LENGTH.contains(&entry.len()) {
        return None;
    }
    let (first, rest) = entry.split_at(1);
    Some(format!(
        "{}{}",
        first.to_ascii_uppercase(),
        rest.to_ascii_lowercase()
    ))
}

/// What the player did with a Receive-box parcel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParcelAction {
    Take,
    Return,
    Drop,
}

/// The line a taken or returned parcel prints. The session words it from the
/// install's system-message table (`ffxi_dat::sysmes::delivery`), which also
/// colours the item name; [`Self::fallback_text`] serves an install without
/// that table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParcelLine {
    pub action: ParcelAction,
    /// 0-based inbox slot.
    pub slot: u8,
    pub item: DeliveryItem,
}

impl ParcelLine {
    pub fn fallback_text(&self) -> String {
        let name = parcel_name(&self.item);
        let slot = self.slot + 1;
        match self.action {
            ParcelAction::Take => format!("You take the {name} out of delivery slot {slot}."),
            ParcelAction::Return => {
                format!("You return the {name} in delivery slot {slot} to its sender.")
            }
            ParcelAction::Drop => {
                format!("You dispose of the {name} in delivery slot {slot}.")
            }
        }
    }
}

/// How long one Take may wait for its Accept → Get acknowledgements before a
/// new Take can replace it. A lost reply would otherwise block takes until the
/// box is reopened.
pub const TAKE_REPLY_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TakeStage {
    Accept,
    Get,
}

/// The one Take in flight. Accept and Get acknowledgements are matched to it
/// by slot, so a stray or duplicate ack cannot dispatch Get for another slot.
#[derive(Debug, Clone, Copy)]
struct PendingTake {
    slot: u8,
    stage: TakeStage,
    requested_at: Instant,
}

impl PendingTake {
    /// LSB's short PBX_RESULT form leaves `PostWorkNo` at -1
    /// (0x04b_pbx_result.cpp); only a named slot can contradict the take.
    fn answers(&self, r: &PbxResult) -> bool {
        r.post_work_no < 0 || r.post_work_no as u8 == self.slot
    }
}

#[derive(Debug, Default)]
pub struct DeliveryBoxSession {
    open: Option<DeliveryBoxNo>,
    menu_driven: bool,
    slots: [Option<DeliveryItem>; pbx::SLOT_COUNT],
    /// Inbox slot awaiting the Accept → Get chain.
    pending_take: Option<PendingTake>,
    /// An open request is outstanding. The in-window Receive/Send switch closes
    /// one box and opens the other, so a PostClose ack alone does not mean the
    /// player left the delivery screen.
    reopening: bool,
    /// Datagrams that wait for a periodic send, oldest first.
    outbound: VecDeque<Vec<DeliveryBoxOp>>,
    /// Recv requests of the current drain that have no reply yet.
    recvs_due: usize,
    /// The last Check's count, less the parcels received since.
    waiting: u8,
}

/// The typed facts behind the 0xB2 mode 1 poll. One provider composes them
/// once per event update, before the event pass. The delivery-box session owns
/// the service state; the menu, selection and entity owners supply the rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryReadinessFacts {
    pub service_present: bool,
    pub service_idle: bool,
    pub no_blocking_menu: bool,
    pub no_pending_selection: bool,
    pub local_player_present: bool,
    pub local_actor_allows_delivery: bool,
}

impl DeliveryReadinessFacts {
    /// Three outcomes: no service, a service blocked by any fact, or ready.
    pub fn readiness(self) -> ffxi_event::DeliveryReadiness {
        use ffxi_event::DeliveryReadiness;
        if !self.service_present {
            return DeliveryReadiness::ServiceAbsent;
        }
        let ready = self.service_idle
            && self.no_blocking_menu
            && self.no_pending_selection
            && self.local_player_present
            && self.local_actor_allows_delivery;
        if ready {
            DeliveryReadiness::Ready
        } else {
            DeliveryReadiness::NotReady
        }
    }
}

impl DeliveryBoxSession {
    /// The open request for `box_no`. `menu_driven` flags flows started from
    /// the Mog Menu, which re-render a dialog menu on [`PbxOutcome::settled`].
    pub fn request_open(&mut self, box_no: DeliveryBoxNo, menu_driven: bool) -> DeliveryBoxOp {
        self.menu_driven = menu_driven;
        self.pending_take = None;
        self.reopening = true;
        self.drop_queued();
        match box_no {
            DeliveryBoxNo::Incoming => DeliveryBoxOp::PostOpen,
            DeliveryBoxNo::Outgoing => DeliveryBoxOp::DeliOpen,
        }
    }

    /// The player left the box: nothing queued for it may still go out.
    pub fn request_close(&mut self) {
        self.reopening = false;
        self.drop_queued();
    }

    /// A recipient check that had no reply: each staged item goes back to the
    /// inventory and then the box closes, one datagram each. Returns `false`, and
    /// queues nothing, when the Send box is no longer open.
    pub fn abandon_box(&mut self) -> bool {
        if self.open != Some(DeliveryBoxNo::Outgoing) {
            return false;
        }
        let staged = (0..).zip(&self.slots).filter_map(|(slot, cell)| {
            cell.as_ref()
                .filter(|item| item.stat != pbx::stat::SENT)
                .map(|_| {
                    vec![DeliveryBoxOp::Get {
                        box_no: DeliveryBoxNo::Outgoing,
                        slot,
                    }]
                })
        });
        let mut datagrams: Vec<_> = staged.collect();
        datagrams.push(vec![DeliveryBoxOp::PostClose {
            box_no: DeliveryBoxNo::Outgoing,
        }]);
        self.outbound.extend(datagrams);
        true
    }

    /// Holds `datagrams` for the next periodic sends, one each.
    pub fn queue(&mut self, datagrams: Vec<Vec<DeliveryBoxOp>>) {
        self.outbound.extend(datagrams);
    }

    /// The requests of the next periodic send.
    pub fn next_datagram(&mut self) -> Option<Vec<DeliveryBoxOp>> {
        self.outbound.pop_front()
    }

    fn drop_queued(&mut self) {
        self.outbound.clear();
        self.recvs_due = 0;
        self.waiting = 0;
    }

    /// Server contract: Accept first, Get on its ack (dboxutils.cpp
    /// UpdateDeliveryCellBeforeRemoving → TakeItemFromCell). Takes are
    /// serialized: `None` while another take awaits its acknowledgements and
    /// is younger than [`TAKE_REPLY_TIMEOUT`].
    pub fn request_take(&mut self, slot: u8, now: Instant) -> Option<DeliveryBoxOp> {
        if let Some(p) = self.pending_take {
            if now.saturating_duration_since(p.requested_at) < TAKE_REPLY_TIMEOUT {
                return None;
            }
        }
        self.pending_take = Some(PendingTake {
            slot,
            stage: TakeStage::Accept,
            requested_at: now,
        });
        Some(DeliveryBoxOp::Accept { slot })
    }

    /// Whether the box that just closed is being swapped for the other one
    /// rather than left.
    pub fn reopening(&self) -> bool {
        self.reopening
    }

    /// No box is open and no open request is outstanding.
    pub fn is_idle(&self) -> bool {
        self.open.is_none() && !self.reopening
    }

    pub fn open(&self) -> Option<DeliveryBoxNo> {
        self.open
    }

    pub fn menu_driven(&self) -> bool {
        self.menu_driven
    }

    pub fn slots(&self) -> &[Option<DeliveryItem>; pbx::SLOT_COUNT] {
        &self.slots
    }

    pub fn on_result(&mut self, r: &PbxResult) -> PbxOutcome {
        let mut out = PbxOutcome::default();
        let Some(box_no) = DeliveryBoxNo::from_wire(r.box_no).or(self.open) else {
            return out;
        };

        // Most commands answer twice (Result=PENDING then OK/error); the
        // PENDING push carries no state change worth acting on.
        if r.result == pbx::result::PENDING {
            return out;
        }

        if r.result != pbx::result::OK {
            self.on_error(r, box_no, &mut out);
            return out;
        }

        match r.command {
            pbx::command::DELI_OPEN | pbx::command::POST_OPEN => {
                self.open = Some(box_no);
                self.reopening = false;
                self.slots = Default::default();
                out.updates.push((box_no, DeliveryBoxUpdate::Opened));
                out.sends.push(vec![
                    DeliveryBoxOp::Work { box_no },
                    DeliveryBoxOp::Check { box_no },
                ]);
            }
            pbx::command::WORK => {
                let slot = r.post_work_no.max(0) as u8;
                self.set_slot(box_no, slot, item_of(r), &mut out);
            }
            pbx::command::CHECK => {
                // Count lands in ResParam2 (Incoming) / ResParam3 (Outgoing)
                // (0x04b_pbx_result.cpp GP_SERV_COMMAND_PBX_RESULT::GP_SERV_COMMAND_PBX_RESULT).
                let count = match box_no {
                    DeliveryBoxNo::Incoming => r.res_param2.max(0) as u8,
                    DeliveryBoxNo::Outgoing => r.res_param3.max(0) as u8,
                };
                self.waiting = count;
                out.updates
                    .push((box_no, DeliveryBoxUpdate::PendingCount { count }));
                if count == 0 {
                    out.settled = true;
                } else {
                    match box_no {
                        DeliveryBoxNo::Incoming => self.drain_inbox(count, &mut out),
                        DeliveryBoxNo::Outgoing => out.sends.push(vec![DeliveryBoxOp::Confirm]),
                    }
                }
            }
            pbx::command::RECV => {
                let slot = r.post_work_no.max(0) as u8;
                self.set_slot(box_no, slot, item_of(r), &mut out);
                self.recvs_due = self.recvs_due.saturating_sub(1);
                self.waiting = self.waiting.saturating_sub(1);
                out.updates.push((
                    box_no,
                    DeliveryBoxUpdate::PendingCount {
                        count: self.waiting,
                    },
                ));
                out.settled = self.recvs_due == 0;
            }
            pbx::command::CONFIRM => {
                let slot = r.post_work_no.max(0) as u8;
                if let Some(item) = item_of(r) {
                    out.notices.push(format!(
                        "The {} you sent to {} was delivered.",
                        parcel_name(&item),
                        item.counterpart.as_deref().unwrap_or("someone"),
                    ));
                }
                self.set_slot(box_no, slot, None, &mut out);
                out.sends.push(vec![DeliveryBoxOp::Check { box_no }]);
            }
            pbx::command::ACCEPT => match &mut self.pending_take {
                Some(p) if p.stage == TakeStage::Accept && p.answers(r) => {
                    p.stage = TakeStage::Get;
                    out.sends.push(vec![DeliveryBoxOp::Get {
                        box_no,
                        slot: p.slot,
                    }]);
                }
                // A duplicate or stray ack must not disturb the take in flight.
                Some(_) => {}
                None => out.settled = true,
            },
            pbx::command::GET => {
                if self
                    .pending_take
                    .is_some_and(|p| p.stage == TakeStage::Get && p.answers(r))
                {
                    self.pending_take = None;
                }
                let slot = r.post_work_no.max(0) as u8;
                // The Send window prints this line when the item is taken
                // back, with the item's log name, so only the Receive box
                // prints it here.
                let item = item_of(r).or_else(|| self.cached_slot(slot));
                if let Some(item) = item.filter(|_| box_no == DeliveryBoxNo::Incoming) {
                    out.parcel_lines.push(ParcelLine {
                        action: ParcelAction::Take,
                        slot,
                        item,
                    });
                }
                self.set_slot(box_no, slot, None, &mut out);
                out.settled = true;
            }
            pbx::command::REJECT => {
                let slot = r.post_work_no.max(0) as u8;
                if let Some(item) = item_of(r).or_else(|| self.cached_slot(slot)) {
                    out.parcel_lines.push(ParcelLine {
                        action: ParcelAction::Return,
                        slot,
                        item,
                    });
                }
                self.set_slot(box_no, slot, None, &mut out);
                out.settled = true;
            }
            pbx::command::CLEAR => {
                let slot = r.post_work_no.max(0) as u8;
                if let Some(item) = item_of(r).or_else(|| self.cached_slot(slot)) {
                    out.parcel_lines.push(ParcelLine {
                        action: ParcelAction::Drop,
                        slot,
                        item,
                    });
                }
                self.set_slot(box_no, slot, None, &mut out);
                out.settled = true;
            }
            pbx::command::SET | pbx::command::SEND | pbx::command::CANCEL => {
                let slot = r.post_work_no.max(0) as u8;
                self.set_slot(box_no, slot, item_of(r), &mut out);
                out.settled = true;
            }
            pbx::command::QUERY => {
                // An OK Query means the name resolved; a nonexistent name
                // answers Result 0xFB instead. ResParam1 is 1 only for a
                // recipient on the sender's own account (dboxutils.cpp
                // ConfirmNameBeforeSending) — it is NOT an existence flag.
                out.updates.push((
                    box_no,
                    DeliveryBoxUpdate::RecipientCheck {
                        ok: true,
                        same_account: r.res_param1 == 1,
                    },
                ));
                out.settled = true;
            }
            pbx::command::POST_CLOSE => {
                self.open = None;
                self.slots = Default::default();
                self.pending_take = None;
                // In the Receive/Send switch the other box's open is queued
                // already, and it outlives this acknowledgement.
                if !self.reopening {
                    self.drop_queued();
                }
                out.updates.push((box_no, DeliveryBoxUpdate::Closed));
                out.settled = true;
            }
            _ => {}
        }
        out
    }

    fn on_error(&mut self, r: &PbxResult, box_no: DeliveryBoxNo, out: &mut PbxOutcome) {
        // Only a rejected Accept or Get ends the take; an unrelated failure
        // (e.g. a Check) leaves its Get still due.
        if matches!(r.command, pbx::command::ACCEPT | pbx::command::GET)
            && self.pending_take.is_some_and(|p| p.answers(r))
        {
            self.pending_take = None;
        }
        // The reference answers a rejected Get by re-listing the box with
        // Work (kuluu-next-vyf, delivery-take-20261027 observation 4).
        if r.command == pbx::command::GET {
            out.sends.push(vec![DeliveryBoxOp::Work { box_no }]);
        }
        // A refused Recv ends the drain.
        if r.command == pbx::command::RECV {
            self.recvs_due = 0;
            self.outbound
                .retain(|ops| !matches!(ops[..], [DeliveryBoxOp::Recv { .. }]));
        }
        if r.command == pbx::command::QUERY {
            out.updates.push((
                box_no,
                DeliveryBoxUpdate::RecipientCheck {
                    ok: false,
                    same_account: false,
                },
            ));
        }
        out.updates.push((
            box_no,
            DeliveryBoxUpdate::Failed {
                command: r.command,
                result: r.result,
            },
        ));
        let refusal = refusal_for(self.open.unwrap_or(box_no), r.command, r.result);
        // A refused recipient check goes back to the name field, which lists the
        // box again. An unknown name logs nothing.
        if r.command == pbx::command::QUERY {
            out.sends.push(vec![DeliveryBoxOp::Work { box_no }]);
            out.refusals.extend(refusal);
            out.settled = true;
            return;
        }
        // LSB's refused Send carries the parcel with its undispatched state
        // (dboxutils.cpp SendConfirmation), which the window labels.
        if r.command == pbx::command::SEND && r.state.is_some() {
            let slot = r.post_work_no.max(0) as u8;
            self.set_slot(box_no, slot, item_of(r), out);
        }
        match refusal {
            Some(refusal) => out.refusals.push(refusal),
            // A failure with no client line stays in the log, not in chat.
            None => tracing::debug!(
                command = r.command,
                result = r.result,
                "delivery box request failed"
            ),
        }
        out.settled = true;
    }

    /// `slot` is `PostWorkNo` straight off the wire, so it is not bounded by
    /// `pbx::SLOT_COUNT` until something checks it.
    fn cached_slot(&self, slot: u8) -> Option<DeliveryItem> {
        self.slots.get(slot as usize).and_then(Clone::clone)
    }

    fn set_slot(
        &mut self,
        box_no: DeliveryBoxNo,
        slot: u8,
        item: Option<DeliveryItem>,
        out: &mut PbxOutcome,
    ) {
        let Some(cell) = self.slots.get_mut(slot as usize) else {
            return;
        };
        if *cell != item {
            *cell = item.clone();
            out.updates
                .push((box_no, DeliveryBoxUpdate::SlotChanged { slot, item }));
        }
    }

    /// One Recv datagram into a free slot for each of `count` waiting
    /// parcels, with no Check between or after them.
    fn drain_inbox(&mut self, count: u8, out: &mut PbxOutcome) {
        // A drain in flight already owns the waiting parcels.
        if self.recvs_due > 0 {
            return;
        }
        let free: Vec<u8> = (0..)
            .zip(&self.slots)
            .filter(|(_, cell)| cell.is_none())
            .map(|(slot, _)| slot)
            .take(usize::from(count))
            .collect();
        let left_over = usize::from(count) - free.len();
        if left_over > 0 {
            out.notices.push(format!(
                "{left_over} more item(s) are waiting — free a delivery box slot to receive them."
            ));
        }
        self.recvs_due = free.len();
        out.settled = free.is_empty();
        out.sends.extend(
            free.into_iter()
                .map(|slot| vec![DeliveryBoxOp::Recv { slot }]),
        );
    }
}

fn item_of(r: &PbxResult) -> Option<DeliveryItem> {
    let s = r.state.as_ref()?;
    (s.item_no != 0).then(|| DeliveryItem {
        item_no: s.item_no,
        quantity: s.stack,
        counterpart: s.counterpart.clone(),
        stat: s.stat,
        sale: (s.sold_item_no != 0).then_some(DeliverySale {
            item_no: s.sold_item_no,
            count: s.sold_count,
        }),
    })
}

pub fn item_name(item_no: u16) -> String {
    ffxi_vocab::item_names::lookup(item_no)
        .map(str::to_string)
        .unwrap_or_else(|| format!("item #{item_no}"))
}

/// How a parcel reads in a chat line. Gil is one delivery cell holding an
/// amount rather than a countable item (LSB item 65535), so the bare name
/// would say nothing about how much arrived.
fn parcel_name(item: &DeliveryItem) -> String {
    if item.item_no == ffxi_proto::map::GIL_ITEM_NO {
        format!("{} gil", ffxi_vocab::gil::group_digits(item.quantity))
    } else {
        item_name(item.item_no)
    }
}

/// How long a recipient Query may wait for its PBX_RESULT before the box is
/// abandoned.
pub const RECIPIENT_REPLY_TIMEOUT: Duration = Duration::from_secs(5);

/// One owner for delivery recipient checks (kuluu-next-2b4). The reply to a
/// Query carries no name, so at most one Query is in flight, and a second name
/// is refused until it settles.
#[derive(Debug, Default)]
pub struct RecipientLookup {
    in_flight: Option<(String, Instant)>,
}

/// What a Query reply means for the current lookup.
#[derive(Debug, PartialEq, Eq)]
pub enum RecipientReply {
    /// The reply answers this name.
    Current(String),
    /// No Query is in flight; the reply is stale or stray.
    Stray,
    /// The first of the two pushes that answer a Query. The result follows.
    Interim,
}

impl RecipientLookup {
    /// Ask for `name`. Returns the name to send, or `None` while another
    /// Query waits.
    pub fn request(&mut self, name: String, now: Instant) -> Option<String> {
        if self.in_flight.is_some() {
            return None;
        }
        self.in_flight = Some((name.clone(), now));
        Some(name)
    }

    /// Classify a Query reply. The server answers a Query twice; the PENDING
    /// push must not use up the name that the result settles.
    pub fn on_reply(&mut self, result: &PbxResult) -> RecipientReply {
        if result.result == pbx::result::PENDING {
            return RecipientReply::Interim;
        }
        match self.in_flight.take() {
            Some((name, _)) => RecipientReply::Current(name),
            None => RecipientReply::Stray,
        }
    }

    /// Expire a Query whose reply never came and return its name.
    pub fn expire(&mut self, now: Instant) -> Option<String> {
        let (_, sent) = self.in_flight.as_ref()?;
        if now.saturating_duration_since(*sent) < RECIPIENT_REPLY_TIMEOUT {
            return None;
        }
        self.in_flight.take().map(|(name, _)| name)
    }

    /// A Query that could not be sent has no reply to wait for, so the next
    /// [`Self::expire`] ends it.
    pub fn send_failed(&mut self, now: Instant) {
        if let Some((_, sent)) = self.in_flight.as_mut() {
            *sent = now.checked_sub(RECIPIENT_REPLY_TIMEOUT).unwrap_or(*sent);
        }
    }

    /// Whether a name is still being checked.
    pub fn pending(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Box close or reopen: no earlier lookup may settle the next one.
    pub fn cancel(&mut self) {
        self.in_flight = None;
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;
    use ffxi_proto::decode::PbxBoxState;

    fn facts() -> DeliveryReadinessFacts {
        DeliveryReadinessFacts {
            service_present: true,
            service_idle: true,
            no_blocking_menu: true,
            no_pending_selection: true,
            local_player_present: true,
            local_actor_allows_delivery: true,
        }
    }

    #[test]
    fn readiness_has_three_outcomes() {
        use ffxi_event::DeliveryReadiness;
        assert_eq!(facts().readiness(), DeliveryReadiness::Ready);
        let absent = DeliveryReadinessFacts {
            service_present: false,
            ..facts()
        };
        assert_eq!(absent.readiness(), DeliveryReadiness::ServiceAbsent);
        for blocked in [
            DeliveryReadinessFacts {
                service_idle: false,
                ..facts()
            },
            DeliveryReadinessFacts {
                no_blocking_menu: false,
                ..facts()
            },
            DeliveryReadinessFacts {
                no_pending_selection: false,
                ..facts()
            },
            DeliveryReadinessFacts {
                local_player_present: false,
                ..facts()
            },
            DeliveryReadinessFacts {
                local_actor_allows_delivery: false,
                ..facts()
            },
        ] {
            assert_eq!(blocked.readiness(), DeliveryReadiness::NotReady);
        }
    }

    fn result(command: u8, box_no: DeliveryBoxNo, result: u8) -> PbxResult {
        PbxResult {
            command,
            box_no: box_no.wire(),
            post_work_no: -1,
            item_work_no: -1,
            item_stacks: -1,
            result,
            res_param1: -1,
            res_param2: -1,
            res_param3: -1,
            state: None,
        }
    }

    fn with_item(mut r: PbxResult, slot: u8, item_no: u16, stack: u32, from: &str) -> PbxResult {
        r.post_work_no = slot as i8;
        r.state = Some(PbxBoxState {
            stat: pbx::stat::INCOMING,
            counterpart: Some(from.to_string()),
            sold_item_no: 0,
            sold_count: 0,
            item_no,
            kind: 0,
            stack,
            extra: [0; 28],
        });
        r
    }

    fn check_count(count: i8) -> PbxResult {
        let mut r = result(
            pbx::command::CHECK,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        );
        r.res_param2 = count;
        r
    }

    fn recv_ok(slot: u8) -> PbxResult {
        with_item(
            result(pbx::command::RECV, DeliveryBoxNo::Incoming, pbx::result::OK),
            slot,
            4869,
            2,
            "Atti",
        )
    }

    fn drain_queue(s: &mut DeliveryBoxSession) -> Vec<Vec<DeliveryBoxOp>> {
        std::iter::from_fn(|| s.next_datagram()).collect()
    }

    /// The open reply asks for Work and Check in one datagram, and the Work
    /// replies ask for nothing more.
    #[test]
    fn open_sends_work_and_check_together() {
        let mut s = DeliveryBoxSession::default();
        assert_eq!(
            s.request_open(DeliveryBoxNo::Incoming, true),
            DeliveryBoxOp::PostOpen
        );

        let out = s.on_result(&result(
            pbx::command::POST_OPEN,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        ));
        assert_eq!(
            out.sends,
            vec![vec![
                DeliveryBoxOp::Work {
                    box_no: DeliveryBoxNo::Incoming
                },
                DeliveryBoxOp::Check {
                    box_no: DeliveryBoxNo::Incoming
                },
            ]]
        );
        assert_eq!(s.open(), Some(DeliveryBoxNo::Incoming));

        for slot in 0..8u8 {
            let mut r = result(pbx::command::WORK, DeliveryBoxNo::Incoming, pbx::result::OK);
            r.post_work_no = slot as i8;
            let r = if slot == 2 {
                with_item(r, slot, 5075, 1, "Atti")
            } else {
                r
            };
            assert!(s.on_result(&r).sends.is_empty(), "slot {slot}");
        }
        assert_eq!(s.slots()[2].as_ref().map(|i| i.item_no), Some(5075));
    }

    /// A count of N asks for N Recvs, one datagram each, into the free slots;
    /// no Check comes between them or after the last.
    #[test]
    fn check_count_drains_with_one_recv_per_datagram() {
        let mut s = opened_incoming();
        s.slots[0] = item_of(&recv_ok(0));

        let out = s.on_result(&check_count(2));
        assert_eq!(
            out.sends,
            vec![
                vec![DeliveryBoxOp::Recv { slot: 1 }],
                vec![DeliveryBoxOp::Recv { slot: 2 }],
            ]
        );
        assert!(!out.settled);

        let out = s.on_result(&recv_ok(1));
        assert!(out.sends.is_empty());
        assert!(!out.settled);
        assert!(out.updates.contains(&(
            DeliveryBoxNo::Incoming,
            DeliveryBoxUpdate::PendingCount { count: 1 }
        )));

        let out = s.on_result(&recv_ok(2));
        assert!(out.sends.is_empty());
        assert!(out.settled, "the last Recv settles the flow");
    }

    #[test]
    fn an_empty_check_settles() {
        let out = opened_incoming().on_result(&check_count(0));
        assert!(out.sends.is_empty());
        assert!(out.settled);
    }

    #[test]
    fn parcels_past_the_free_slots_are_named_once() {
        let mut s = opened_incoming();
        s.slots[1..].fill(item_of(&recv_ok(0)));
        let out = s.on_result(&check_count(3));
        assert_eq!(out.sends, vec![vec![DeliveryBoxOp::Recv { slot: 0 }]]);
        assert_eq!(out.notices.len(), 1);
        assert!(out.notices[0].starts_with("2 more item(s)"));
    }

    /// The Send window words a refusal of any command; the Receive window words
    /// only a refused Get, and neither words a failed database write.
    #[test]
    fn a_refusal_is_worded_only_where_the_reference_words_it() {
        use pbx::{command, result as code};
        let refuse = |box_no: DeliveryBoxNo, command: u8, code: u8| {
            let mut s = DeliveryBoxSession {
                open: Some(box_no),
                ..Default::default()
            };
            s.on_result(&result(command, box_no, code))
        };

        let out = refuse(DeliveryBoxNo::Outgoing, command::CANCEL, code::BACKLOGGED);
        assert_eq!(out.refusals, vec![DeliveryRefusal::Backlogged]);
        assert_eq!(
            out.refusals[0].table_entry(),
            (RefusalTable::Errors, BACKLOGGED_ENTRY)
        );
        assert!(out.notices.is_empty());

        for (box_no, command, code) in [
            (DeliveryBoxNo::Incoming, command::RECV, code::DB_ERROR),
            (DeliveryBoxNo::Incoming, command::RECV, code::BACKLOGGED),
            (
                DeliveryBoxNo::Incoming,
                command::REJECT,
                code::RECIPIENT_FULL,
            ),
            (DeliveryBoxNo::Outgoing, command::SEND, code::DB_ERROR),
        ] {
            let out = refuse(box_no, command, code);
            assert!(out.refusals.is_empty(), "{command:#x} {code:#x}");
            assert!(out.notices.is_empty(), "{command:#x} {code:#x}");
        }
    }

    #[test]
    fn a_refused_recv_drops_the_queued_recvs() {
        let mut s = opened_incoming();
        let out = s.on_result(&check_count(3));
        s.queue(out.sends);
        assert!(s.next_datagram().is_some());
        s.on_result(&result(
            pbx::command::RECV,
            DeliveryBoxNo::Incoming,
            pbx::result::BACKLOGGED,
        ));
        assert_eq!(s.next_datagram(), None);
    }

    #[test]
    fn closing_the_box_drops_the_queued_recvs() {
        let mut s = opened_incoming();
        let out = s.on_result(&check_count(3));
        s.queue(out.sends);
        s.request_close();
        assert_eq!(s.next_datagram(), None);

        let out = s.on_result(&check_count(2));
        s.queue(out.sends);
        s.on_result(&result(
            pbx::command::POST_CLOSE,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        ));
        assert_eq!(s.next_datagram(), None);
    }

    /// The Receive/Send switch queues the other box's open before the close
    /// is acknowledged.
    #[test]
    fn a_switch_keeps_the_queued_open() {
        let mut s = opened_incoming();
        let out = s.on_result(&check_count(2));
        s.queue(out.sends);
        s.request_close();
        let open = s.request_open(DeliveryBoxNo::Outgoing, false);
        s.queue(vec![vec![open]]);
        s.on_result(&result(
            pbx::command::POST_CLOSE,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        ));
        assert_eq!(drain_queue(&mut s), vec![vec![DeliveryBoxOp::DeliOpen]]);
    }

    /// LSB refuses a Send at the recipient's cap with the parcel attached
    /// and marked undispatched; the window keeps it labelled canceled and the
    /// refusal is worded from the install, not as a client notice.
    #[test]
    fn a_refused_send_keeps_the_parcel_canceled_and_refuses_in_the_reference_words() {
        let mut s = DeliveryBoxSession {
            open: Some(DeliveryBoxNo::Outgoing),
            ..Default::default()
        };
        let mut r = with_item(
            result(
                pbx::command::SEND,
                DeliveryBoxNo::Outgoing,
                pbx::result::RECIPIENT_FULL,
            ),
            3,
            ffxi_proto::map::GIL_ITEM_NO,
            3,
            "Shadenative",
        );
        r.state.as_mut().unwrap().stat = pbx::stat::CANCELED;
        let out = s.on_result(&r);
        assert_eq!(out.refusals, vec![DeliveryRefusal::RecipientFull]);
        assert!(out.notices.is_empty());
        assert_eq!(
            s.slots()[3].as_ref().map(|i| (i.quantity, i.stat)),
            Some((3, pbx::stat::CANCELED))
        );
        assert_eq!(
            DeliveryRefusal::RecipientFull.fallback_text(),
            "Recipient's delivery box is full."
        );
    }

    /// Take chains Accept → Get; Get success clears the slot.
    #[test]
    fn take_chains_accept_then_get() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        s.slots[3] = Some(DeliveryItem {
            item_no: 4869,
            quantity: 1,
            counterpart: Some("Atti".into()),
            stat: pbx::stat::INCOMING,
            sale: None,
        });

        assert_eq!(
            s.request_take(3, Instant::now()),
            Some(DeliveryBoxOp::Accept { slot: 3 })
        );

        let mut accept = result(
            pbx::command::ACCEPT,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        );
        accept.post_work_no = 3;
        let out = s.on_result(&accept);
        assert_eq!(out.sends, vec![vec![get(3)]]);

        let mut get = result(pbx::command::GET, DeliveryBoxNo::Incoming, pbx::result::OK);
        get.post_work_no = 3;
        let out = s.on_result(&get);
        assert!(s.slots()[3].is_none(), "Get success empties the slot");
        assert!(out.settled);
        // Unverified lead: 1-based slot number in the message; no tracked observation.
        assert_eq!(out.parcel_lines.len(), 1);
        let line = &out.parcel_lines[0];
        assert_eq!((line.action, line.slot), (ParcelAction::Take, 3));
        assert!(line.fallback_text().ends_with("out of delivery slot 4."));
    }

    /// A gil parcel is one cell holding an amount, so the take line has to name
    /// the amount — "the Gil" tells the player nothing.
    #[test]
    fn taking_gil_names_the_amount() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        s.slots[0] = Some(DeliveryItem {
            item_no: ffxi_proto::map::GIL_ITEM_NO,
            quantity: 1_250_000,
            counterpart: Some("Oldman".into()),
            stat: pbx::stat::INCOMING,
            sale: None,
        });

        let mut get = result(pbx::command::GET, DeliveryBoxNo::Incoming, pbx::result::OK);
        get.post_work_no = 0;
        let out = s.on_result(&get);
        assert!(out.notices.is_empty());
        assert_eq!(
            out.parcel_lines
                .iter()
                .map(ParcelLine::fallback_text)
                .collect::<Vec<_>>(),
            ["You take the 1,250,000 gil out of delivery slot 1."]
        );
    }

    /// The Send window prints the take-back line itself, with the log name,
    /// so the session's Get reply for the outgoing box adds no second line.
    #[test]
    fn taking_back_a_staged_item_prints_no_session_line() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Outgoing);
        s.slots[0] = Some(DeliveryItem {
            item_no: 4096,
            quantity: 1,
            counterpart: None,
            stat: pbx::stat::STAGED,
            sale: None,
        });
        let mut get = result(pbx::command::GET, DeliveryBoxNo::Outgoing, pbx::result::OK);
        get.post_work_no = 0;
        let out = s.on_result(&get);
        assert!(s.slots()[0].is_none());
        assert!(out.notices.is_empty() && out.parcel_lines.is_empty());
    }

    /// Inventory-full Get (0xB9) keeps the slot and prints the error table line.
    #[test]
    fn get_inventory_full_keeps_slot() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        s.slots[0] = Some(DeliveryItem {
            item_no: 4869,
            quantity: 1,
            counterpart: None,
            stat: pbx::stat::INCOMING,
            sale: None,
        });

        let mut get = result(
            pbx::command::GET,
            DeliveryBoxNo::Incoming,
            pbx::result::INVENTORY_FULL,
        );
        get.post_work_no = 0;
        let out = s.on_result(&get);
        assert!(s.slots()[0].is_some(), "error keeps the item in the box");
        assert_eq!(out.refusals, vec![DeliveryRefusal::InventoryFull]);
        assert_eq!(out.refusals[0].log_mode(), REFUSAL_LOG_MODE);
        assert!(out.notices.is_empty());
        assert!(out.settled);
        assert_eq!(
            out.sends,
            vec![vec![DeliveryBoxOp::Work {
                box_no: DeliveryBoxNo::Incoming
            }]],
            "a rejected Get re-lists the box like the reference, with no Check"
        );
    }

    /// Reference observation 4 (delivery-take-20261027): a Get of an owned
    /// Rare coupon failed with 0xBA, printed the one-item notice, and re-listed.
    #[test]
    fn rare_duplicate_get_prints_reference_notice_and_relists() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        let mut get = result(
            pbx::command::GET,
            DeliveryBoxNo::Incoming,
            pbx::result::TAKE_FAILED,
        );
        get.post_work_no = 1;
        let out = s.on_result(&get);
        assert_eq!(out.refusals, vec![DeliveryRefusal::RareHeld]);
        assert_eq!(out.refusals[0].log_mode(), REFUSAL_LOG_MODE);
        assert_eq!(
            out.refusals[0].table_entry(),
            (RefusalTable::Errors, RARE_HELD_ENTRY)
        );
        assert!(out.notices.is_empty());
        assert_eq!(
            out.sends,
            vec![vec![DeliveryBoxOp::Work {
                box_no: DeliveryBoxNo::Incoming
            }]]
        );
    }

    /// A positive outbox Check auto-Confirms delivered items (unverified lead: the
    /// "was delivered" clearing message is not observed on the pinned executable).
    #[test]
    fn outbox_check_confirms_delivered() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Outgoing);
        s.slots[1] = Some(DeliveryItem {
            item_no: 4869,
            quantity: 1,
            counterpart: Some("Atti".into()),
            stat: pbx::stat::SENT,
            sale: None,
        });

        let mut check = result(
            pbx::command::CHECK,
            DeliveryBoxNo::Outgoing,
            pbx::result::OK,
        );
        check.res_param3 = 1;
        let out = s.on_result(&check);
        assert_eq!(out.sends, vec![vec![DeliveryBoxOp::Confirm]]);

        let mut confirm = with_item(
            result(
                pbx::command::CONFIRM,
                DeliveryBoxNo::Outgoing,
                pbx::result::OK,
            ),
            1,
            4869,
            1,
            "Atti",
        );
        confirm.state.as_mut().unwrap().stat = pbx::stat::SENT;
        let out = s.on_result(&confirm);
        assert!(s.slots()[1].is_none(), "delivered item leaves the outbox");
        assert!(out.notices.iter().any(|n| n.contains("was delivered")));
        assert_eq!(
            out.sends,
            vec![vec![DeliveryBoxOp::Check {
                box_no: DeliveryBoxNo::Outgoing
            }]]
        );
    }

    /// Pins LSB's Query contract (dboxutils.cpp ConfirmNameBeforeSending): an
    /// OK result means the name resolved — ResParam1 is a same-account flag,
    /// not existence — and only Result 0xFB means "no such character".
    #[test]
    fn query_ok_means_name_exists_regardless_of_res_param1() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Outgoing);

        // Cross-account recipient: OK with ResParam1 = 0.
        let mut q = result(
            pbx::command::QUERY,
            DeliveryBoxNo::Outgoing,
            pbx::result::OK,
        );
        q.res_param1 = 0;
        let out = s.on_result(&q);
        assert!(out.updates.iter().any(|(_, u)| matches!(
            u,
            DeliveryBoxUpdate::RecipientCheck {
                ok: true,
                same_account: false
            }
        )));
        assert!(out.notices.is_empty(), "existing recipient gets no error");

        // Nonexistent name: 0xFB.
        let out = s.on_result(&result(
            pbx::command::QUERY,
            DeliveryBoxNo::Outgoing,
            pbx::result::NO_SUCH_CHAR,
        ));
        assert!(out.updates.iter().any(|(_, u)| matches!(
            u,
            DeliveryBoxUpdate::RecipientCheck {
                ok: false,
                same_account: false
            }
        )));
        assert!(
            out.notices.is_empty(),
            "an unknown recipient prints no chat line"
        );
    }

    /// The PENDING half of the dual push must not double-drive the sequence.
    #[test]
    fn pending_results_are_inert() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        let out = s.on_result(&result(
            pbx::command::CHECK,
            DeliveryBoxNo::Incoming,
            pbx::result::PENDING,
        ));
        assert_eq!(out, PbxOutcome::default());
    }

    #[test]
    fn post_close_resets() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        s.slots[0] = Some(DeliveryItem {
            item_no: 1,
            quantity: 1,
            counterpart: None,
            stat: pbx::stat::INCOMING,
            sale: None,
        });
        let out = s.on_result(&result(
            pbx::command::POST_CLOSE,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        ));
        assert_eq!(s.open(), None);
        assert!(s.slots().iter().all(Option::is_none));
        assert!(out
            .updates
            .iter()
            .any(|(_, u)| matches!(u, DeliveryBoxUpdate::Closed)));
    }

    /// `PostWorkNo` is a signed byte the server chooses, so a Get/Reject ack
    /// can name a slot past the eight the box holds.
    #[test]
    fn slot_past_the_box_does_not_panic() {
        for command in [pbx::command::GET, pbx::command::REJECT, pbx::command::CLEAR] {
            let mut s = DeliveryBoxSession::default();
            s.open = Some(DeliveryBoxNo::Incoming);
            let mut r = result(command, DeliveryBoxNo::Incoming, pbx::result::OK);
            r.post_work_no = i8::MAX;
            let out = s.on_result(&r);
            assert!(out.notices.is_empty() && out.parcel_lines.is_empty());
            assert!(s.slots().iter().all(Option::is_none));
        }
    }

    /// The reference printed "You return the antidote in delivery slot 3 to
    /// its sender." after Return; it names neither sender nor recipient.
    #[test]
    fn a_returned_parcel_prints_the_return_line() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        s.slots[2] = Some(DeliveryItem {
            item_no: 4148,
            quantity: 1,
            counterpart: Some("Shadecheck".into()),
            stat: pbx::stat::INCOMING,
            sale: None,
        });
        let mut r = result(
            pbx::command::REJECT,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        );
        r.post_work_no = 2;
        let out = s.on_result(&r);
        assert!(s.slots()[2].is_none());
        assert!(out.notices.is_empty());
        let [line] = &out.parcel_lines[..] else {
            panic!("one return line");
        };
        assert_eq!((line.action, line.slot), (ParcelAction::Return, 2));
        assert_eq!(line.item.item_no, 4148);
    }

    /// Drop clears the inbox slot and prints the dispose line, worded from the
    /// slot's cached parcel when the reply carries no item state.
    #[test]
    fn a_dropped_parcel_prints_the_dispose_line() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        s.slots[1] = Some(DeliveryItem {
            item_no: 4096,
            quantity: 1,
            counterpart: Some("Shadecheck".into()),
            stat: pbx::stat::INCOMING,
            sale: None,
        });
        let mut r = result(
            pbx::command::CLEAR,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        );
        r.post_work_no = 1;
        let out = s.on_result(&r);
        assert!(s.slots()[1].is_none());
        assert!(out.notices.is_empty());
        let [line] = &out.parcel_lines[..] else {
            panic!("one dispose line");
        };
        assert_eq!((line.action, line.slot), (ParcelAction::Drop, 1));
        assert_eq!(line.item.item_no, 4096);
        assert_eq!(
            line.fallback_text(),
            "You dispose of the Fire Crystal in delivery slot 2."
        );
    }

    /// A failure with no observed client line goes to the log, not to chat.
    #[test]
    fn an_unmapped_failure_prints_no_chat_line() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        let mut r = result(
            pbx::command::REJECT,
            DeliveryBoxNo::Incoming,
            pbx::result::DB_ERROR,
        );
        r.post_work_no = 2;
        let out = s.on_result(&r);
        assert!(out.notices.is_empty());
        assert!(out.parcel_lines.is_empty());
        assert!(out.updates.iter().any(|(_, u)| matches!(
            u,
            DeliveryBoxUpdate::Failed {
                command: pbx::command::REJECT,
                ..
            }
        )));
    }

    /// An auction-proceeds parcel carries its sold item and count; any other
    /// parcel carries none.
    #[test]
    fn auction_proceeds_keep_their_sale() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        let mut r = with_item(
            result(pbx::command::WORK, DeliveryBoxNo::Incoming, pbx::result::OK),
            0,
            ffxi_proto::map::GIL_ITEM_NO,
            15,
            "AH-Jeuno",
        );
        let state = r.state.as_mut().unwrap();
        state.sold_item_no = 4148;
        state.sold_count = 3;
        s.on_result(&r);
        assert_eq!(
            s.slots()[0].as_ref().unwrap().sale,
            Some(DeliverySale {
                item_no: 4148,
                count: 3
            })
        );
        let r = with_item(
            result(pbx::command::WORK, DeliveryBoxNo::Incoming, pbx::result::OK),
            1,
            ffxi_proto::map::GIL_ITEM_NO,
            300,
            "Shadenative",
        );
        s.on_result(&r);
        assert_eq!(s.slots()[1].as_ref().unwrap().sale, None);
    }
    /// The in-window Receive/Send switch closes one box and opens the other, so
    /// a PostClose ack with an open already in flight must not read as the
    /// player leaving the delivery screen.
    #[test]
    fn a_receive_send_switch_is_not_a_close() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);

        s.request_open(DeliveryBoxNo::Outgoing, false);
        let out = s.on_result(&result(
            pbx::command::POST_CLOSE,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        ));
        assert!(out.settled);
        assert_eq!(s.open(), None);
        assert!(s.reopening(), "the other box is still coming");

        s.on_result(&result(
            pbx::command::DELI_OPEN,
            DeliveryBoxNo::Outgoing,
            pbx::result::OK,
        ));
        assert!(!s.reopening(), "and the switch is done once it lands");
    }

    /// Leaving the screen is a PostClose with nothing in flight behind it.
    #[test]
    fn a_plain_close_is_not_a_switch() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        let out = s.on_result(&result(
            pbx::command::POST_CLOSE,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        ));
        assert!(out.settled);
        assert!(!s.reopening());
    }

    fn take_ack(command: u8, slot: i8, code: u8) -> PbxResult {
        let mut r = result(command, DeliveryBoxNo::Incoming, code);
        r.post_work_no = slot;
        r
    }

    fn opened_incoming() -> DeliveryBoxSession {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Incoming);
        s
    }

    fn get(slot: u8) -> DeliveryBoxOp {
        DeliveryBoxOp::Get {
            box_no: DeliveryBoxNo::Incoming,
            slot,
        }
    }

    /// A second Take while the first awaits its acks is refused, so the slot-1
    /// Accept ack can only dispatch Get for slot 1.
    #[test]
    fn overlapping_take_is_refused_until_the_first_completes() {
        let now = Instant::now();
        let mut s = opened_incoming();
        assert!(s.request_take(1, now).is_some());
        assert_eq!(s.request_take(6, now), None);

        let out = s.on_result(&take_ack(pbx::command::ACCEPT, 1, pbx::result::OK));
        assert_eq!(out.sends, vec![vec![get(1)]]);
        assert_eq!(s.request_take(6, now), None, "Get is still due");

        s.on_result(&take_ack(pbx::command::GET, 1, pbx::result::OK));
        assert_eq!(
            s.request_take(6, now),
            Some(DeliveryBoxOp::Accept { slot: 6 })
        );
    }

    /// An Accept ack naming another slot cannot drive this take's Get.
    #[test]
    fn accept_ack_for_another_slot_dispatches_nothing() {
        let mut s = opened_incoming();
        s.request_take(1, Instant::now());
        let out = s.on_result(&take_ack(pbx::command::ACCEPT, 6, pbx::result::OK));
        assert!(out.sends.is_empty());

        let out = s.on_result(&take_ack(pbx::command::ACCEPT, 1, pbx::result::OK));
        assert_eq!(out.sends, vec![vec![get(1)]]);
    }

    /// LSB's short result form carries `PostWorkNo` -1; it still answers the
    /// one take in flight.
    #[test]
    fn accept_ack_without_a_slot_answers_the_pending_take() {
        let mut s = opened_incoming();
        s.request_take(4, Instant::now());
        let out = s.on_result(&take_ack(pbx::command::ACCEPT, -1, pbx::result::OK));
        assert_eq!(out.sends, vec![vec![get(4)]]);
    }

    /// A repeated Accept ack sends Get once; a repeated Get ack sends nothing.
    #[test]
    fn duplicate_take_acks_send_get_once() {
        let mut s = opened_incoming();
        s.request_take(2, Instant::now());
        let first = s.on_result(&take_ack(pbx::command::ACCEPT, 2, pbx::result::OK));
        let second = s.on_result(&take_ack(pbx::command::ACCEPT, 2, pbx::result::OK));
        assert_eq!(first.sends, vec![vec![get(2)]]);
        assert!(second.sends.is_empty());

        s.on_result(&take_ack(pbx::command::GET, 2, pbx::result::OK));
        let again = s.on_result(&take_ack(pbx::command::GET, 2, pbx::result::OK));
        assert!(again.sends.is_empty());
        let late = s.on_result(&take_ack(pbx::command::ACCEPT, 2, pbx::result::OK));
        assert!(late.sends.is_empty(), "no take is pending");
    }

    /// A rejected Accept or Get ends the take; an unrelated failure does not.
    #[test]
    fn rejected_take_frees_the_next_take() {
        let now = Instant::now();
        for command in [pbx::command::ACCEPT, pbx::command::GET] {
            let mut s = opened_incoming();
            s.request_take(3, now);
            if command == pbx::command::GET {
                s.on_result(&take_ack(pbx::command::ACCEPT, 3, pbx::result::OK));
            }
            s.on_result(&result(
                pbx::command::CHECK,
                DeliveryBoxNo::Incoming,
                pbx::result::BACKLOGGED,
            ));
            assert_eq!(s.request_take(5, now), None, "Check failure keeps the take");

            s.on_result(&take_ack(command, 3, pbx::result::INVENTORY_FULL));
            assert_eq!(
                s.request_take(5, now),
                Some(DeliveryBoxOp::Accept { slot: 5 }),
                "command 0x{command:02X}"
            );
        }
    }

    /// A take with no reply blocks others only until the timeout. A late ack
    /// for the abandoned slot then cannot drive the replacement's Get.
    #[test]
    fn missing_take_reply_expires() {
        let now = Instant::now();
        let mut s = opened_incoming();
        s.request_take(1, now);
        let almost = now + TAKE_REPLY_TIMEOUT - Duration::from_millis(1);
        assert_eq!(s.request_take(6, almost), None);

        let expired = now + TAKE_REPLY_TIMEOUT;
        assert_eq!(
            s.request_take(6, expired),
            Some(DeliveryBoxOp::Accept { slot: 6 })
        );
        let late = s.on_result(&take_ack(pbx::command::ACCEPT, 1, pbx::result::OK));
        assert!(late.sends.is_empty());
        let out = s.on_result(&take_ack(pbx::command::ACCEPT, 6, pbx::result::OK));
        assert_eq!(out.sends, vec![vec![get(6)]]);
    }

    /// Reopening or closing the box abandons the take.
    #[test]
    fn open_and_close_abandon_the_take() {
        let now = Instant::now();
        let mut s = opened_incoming();
        s.request_take(1, now);
        s.request_open(DeliveryBoxNo::Incoming, false);
        assert!(s.request_take(2, now).is_some());

        s.on_result(&result(
            pbx::command::POST_CLOSE,
            DeliveryBoxNo::Incoming,
            pbx::result::OK,
        ));
        assert!(s.request_take(3, now).is_some());
    }

    fn query_ok() -> PbxResult {
        result(
            pbx::command::QUERY,
            DeliveryBoxNo::Outgoing,
            pbx::result::OK,
        )
    }

    /// The server answers a Query with a PENDING push and then the result.
    #[test]
    fn the_pending_push_leaves_the_name_for_the_result() {
        let t0 = Instant::now();
        let mut l = RecipientLookup::default();
        assert_eq!(l.request("Alice".into(), t0), Some("Alice".into()));
        let pending = result(
            pbx::command::QUERY,
            DeliveryBoxNo::Outgoing,
            pbx::result::PENDING,
        );
        assert_eq!(l.on_reply(&pending), RecipientReply::Interim);
        assert_eq!(
            l.on_reply(&query_ok()),
            RecipientReply::Current("Alice".into())
        );
    }

    #[test]
    fn a_second_name_is_refused_while_one_waits() {
        let t0 = Instant::now();
        let mut l = RecipientLookup::default();
        assert_eq!(l.request("Alice".into(), t0), Some("Alice".into()));
        assert_eq!(l.request("Bob".into(), t0), None);
        assert_eq!(
            l.on_reply(&query_ok()),
            RecipientReply::Current("Alice".into())
        );
        assert_eq!(
            l.on_reply(&query_ok()),
            RecipientReply::Stray,
            "a duplicate reply is stray"
        );
        assert_eq!(l.request("Bob".into(), t0), Some("Bob".into()));
    }

    #[test]
    fn a_lost_reply_expires_within_the_timeout() {
        let t0 = Instant::now();
        let mut l = RecipientLookup::default();
        l.request("Alice".into(), t0);
        assert_eq!(l.expire(t0 + Duration::from_secs(1)), None);
        assert_eq!(l.expire(t0 + RECIPIENT_REPLY_TIMEOUT), Some("Alice".into()));
        assert_eq!(
            l.on_reply(&query_ok()),
            RecipientReply::Stray,
            "a late reply is stray"
        );
    }

    #[test]
    fn close_and_failed_sends_end_the_lookup() {
        let t0 = Instant::now() + RECIPIENT_REPLY_TIMEOUT;
        let mut l = RecipientLookup::default();
        l.request("Alice".into(), t0);
        l.cancel();
        assert_eq!(
            l.on_reply(&query_ok()),
            RecipientReply::Stray,
            "pre-close reply is stray"
        );
        assert_eq!(l.request("Dave".into(), t0), Some("Dave".into()));
        l.send_failed(t0);
        assert_eq!(l.expire(t0), Some("Dave".into()));
        assert!(!l.pending());
    }

    #[test]
    fn a_recipient_name_is_three_to_fifteen_letters_in_title_case() {
        assert_eq!(recipient_name("bOB").as_deref(), Some("Bob"));
        assert_eq!(
            recipient_name("abcdefghijklmno").as_deref(),
            Some("Abcdefghijklmno")
        );
        for refused in [
            "",
            "Al",
            "abcdefghijklmnop",
            "Bob1",
            "Bo b",
            " Bob",
            "B\u{f6}b",
        ] {
            assert_eq!(recipient_name(refused), None, "{refused:?}");
        }
    }

    /// A refused check lists the box again; only two results print a line.
    #[test]
    fn a_refused_recipient_check_sends_work_again() {
        let mut s = DeliveryBoxSession::default();
        s.open = Some(DeliveryBoxNo::Outgoing);
        for (code, want) in [
            (pbx::result::NO_SUCH_CHAR, vec![]),
            (pbx::result::TRY_LATER, vec![DeliveryRefusal::TryLater]),
            (
                pbx::result::SERVICE_UNAVAILABLE,
                vec![DeliveryRefusal::ServiceUnavailable],
            ),
        ] {
            let out = s.on_result(&result(pbx::command::QUERY, DeliveryBoxNo::Outgoing, code));
            assert_eq!(
                out.sends,
                vec![vec![DeliveryBoxOp::Work {
                    box_no: DeliveryBoxNo::Outgoing
                }]]
            );
            assert_eq!(out.refusals, want, "result {code:#04x}");
            assert!(out.notices.is_empty());
        }
    }

    #[test]
    fn abandoning_the_box_returns_staged_items_and_closes_it() {
        let mut s = DeliveryBoxSession::default();
        let item = |stat| DeliveryItem {
            item_no: 4096,
            quantity: 1,
            counterpart: None,
            stat,
            sale: None,
        };
        s.slots[1] = Some(item(pbx::stat::STAGED));
        s.slots[2] = Some(item(pbx::stat::SENT));
        s.slots[5] = Some(item(pbx::stat::CANCELED));
        assert!(!s.abandon_box(), "a closed box is not abandoned");
        assert!(drain_queue(&mut s).is_empty());
        s.open = Some(DeliveryBoxNo::Outgoing);
        assert!(s.abandon_box());
        let get = |slot| {
            vec![DeliveryBoxOp::Get {
                box_no: DeliveryBoxNo::Outgoing,
                slot,
            }]
        };
        assert_eq!(
            drain_queue(&mut s),
            vec![
                get(1),
                get(5),
                vec![DeliveryBoxOp::PostClose {
                    box_no: DeliveryBoxNo::Outgoing
                }]
            ]
        );
    }
}
