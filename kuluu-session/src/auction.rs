//! Client-side Auction House driver for the map-side sub-protocol (c2s 0x04E /
//! s2c 0x04C, vendor/server/src/map/packets/{c2s/0x04e_auc,s2c/0x04c_auc}.cpp,
//! utils/auctionutils.cpp). Mirrors [`crate::delivery_box`]: the session owns
//! the sends — this machine turns decoded [`Auction`] pushes into
//! [`AgentEvent`]s and follow-up sends, and sequences the two-phase sell
//! (AskCommit fee quote → LotIn confirm).

use std::time::{Duration, Instant};

use ffxi_proto::decode::{
    Auction, AuctionCommand, AuctionParam, AUCTION_RESULT_BID_NO_ROOM, AUCTION_RESULT_BID_SILENT,
    AUCTION_RESULT_OPEN, AUCTION_RESULT_REFUSED, AUCTION_RESULT_SALES_FULL,
    AUCTION_RESULT_STOP_NO_ROOM, AUCTION_RESULT_TRY_LATER, AUCTION_RESULT_UNAVAILABLE,
    AUCTION_SLOT_COUNT, AUCTION_STACKS_SINGLE, AUCTION_STACKS_STACK,
};

use crate::delivery_box::RefusalTable;
use crate::state::{AgentEvent, AhFeeQuote, AhSaleStatus, AUCTION_SLOTS};

// Entries of the error and notice tables that answer a result.
const SALES_FULL_ERROR: usize = 109;
const STOP_NO_ROOM_ERROR: usize = 111;
const UNAVAILABLE_ERROR: usize = 186;
const TRY_LATER_NOTICE: usize = 45;
const REFUSED_NOTICE: usize = 62;
const BID_NO_ROOM_ERROR: usize = 112;
const BID_UNANSWERED_ERROR: usize = 110;

/// The errors entry that takes the place of the bid line once the hold is over.
pub fn bid_refusal_entry(result: u8) -> Option<usize> {
    AUCTION_RESULT_BID_NO_ROOM
        .contains(&result)
        .then_some(BID_NO_ROOM_ERROR)
}

/// Whether the client prints "buy" or "unable to buy" for a Bid result.
pub fn prints_bid_line(result: u8) -> bool {
    result != AUCTION_RESULT_BID_SILENT && bid_refusal_entry(result).is_none()
}

/// The lines that the client prints for a result byte, in print order: first
/// the line for any command, then the line of this command
/// (docs/charts/chat-client-side-lines.md#auction-house-result-lines).
pub fn result_lines(command: AuctionCommand, result: u8) -> [Option<(RefusalTable, usize)>; 2] {
    use RefusalTable::{Errors, Notices};
    let any = match result {
        AUCTION_RESULT_REFUSED => Some((Notices, REFUSED_NOTICE)),
        AUCTION_RESULT_UNAVAILABLE => Some((Errors, UNAVAILABLE_ERROR)),
        _ => None,
    };
    let own = match (command, result) {
        (AuctionCommand::Open, AUCTION_RESULT_OPEN) => None,
        (AuctionCommand::Open | AuctionCommand::Info, AUCTION_RESULT_TRY_LATER) => {
            Some((Notices, TRY_LATER_NOTICE))
        }
        (AuctionCommand::Open, _) => Some((Notices, REFUSED_NOTICE)),
        (AuctionCommand::AskCommit, AUCTION_RESULT_SALES_FULL) => Some((Errors, SALES_FULL_ERROR)),
        (AuctionCommand::LotCancel, code) if AUCTION_RESULT_STOP_NO_ROOM.contains(&code) => {
            Some((Errors, STOP_NO_ROOM_ERROR))
        }
        _ => None,
    };
    [any, own]
}

/// auctionutils::CancelSale success push (Result 0 with keepItem=false); every
/// other s2c success uses Result 1.
pub const AUCTION_CANCEL_OK: u8 = 0;

/// GP_CLI_COMMAND_AUC::validate ranges Bid's AucWorkIndex 0..=6 but
/// PurchasingItems never reads it, so any in-range value is equivalent.
pub const AUCTION_BID_WORK_INDEX: i8 = 0;

/// Bound on a lost AskCommit or LotIn reply. Until it elapses, a new sell
/// request is refused rather than racing the outstanding reply
/// (kuluu-next-uiy); the same bound as delivery Take.
pub const SELL_REPLY_TIMEOUT: Duration = Duration::from_secs(10);

/// The reference prints a bid line this long after the s2c 0x04C result, and keeps
/// "Placing bid ..." up until then; a zone change first prints no line. Measured in the
/// pinned reference on a local LSB (kuluu-next-56mk.11): bought 3.19 to 3.26 s, refused
/// 4.44 to 4.48 s.
pub const BID_BOUGHT_HOLD: Duration = Duration::from_millis(3200);
pub const BID_REFUSED_HOLD: Duration = Duration::from_millis(4400);

/// GP_AUC_PARAM ItemStacks wire form for a single-vs-stack flag.
pub fn stacks_wire(stack: bool) -> u32 {
    if stack {
        AUCTION_STACKS_STACK
    } else {
        AUCTION_STACKS_SINGLE
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingSell {
    pub inventory_slot: u8,
    pub item_no: u16,
    pub stack: bool,
    pub price: u32,
}

impl PendingSell {
    /// LSB's AskCommit reply echoes ItemWorkIndex, ItemNo, and ItemStacks
    /// (0x04c_auc.cpp); the price is not echoed.
    fn matches_quote(&self, slot: u16, item_no: u16, stacks: u32) -> bool {
        u16::from(self.inventory_slot) == slot
            && self.item_no == item_no
            && stacks_wire(self.stack) == stacks
    }
}

/// Where the one sell intent stands. Each stage accepts only its own reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SellStage {
    /// AskCommit sent; awaiting the fee quote.
    Quoting { requested_at: Instant },
    /// Quote accepted; one confirmation may send LotIn.
    Quoted,
    /// LotIn sent; awaiting its result.
    Listing { requested_at: Instant },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SellIntent {
    sell: PendingSell,
    stage: SellStage,
}

/// Why a sell request or confirmation sent nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SellRefusal {
    /// An AskCommit or LotIn reply is outstanding and younger than
    /// [`SELL_REPLY_TIMEOUT`].
    InFlight,
    /// No accepted quote awaits confirmation.
    NoQuote,
    /// The quoted inventory slot no longer holds the quoted item.
    InventoryChanged,
}

#[derive(Debug, Default)]
pub struct AuctionFlow {
    /// The bid result waiting out its hold. The flow dies with the zone's map
    /// connection, which drops the line.
    held_bid: Option<(Instant, AgentEvent)>,
    /// The player closed the Auction House since the last Open push. No bid
    /// line is held then (docs/charts/chat-client-side-lines.md).
    window_closed: bool,
    /// A bid went out and its result has not arrived.
    bid_unanswered: bool,
    intent: Option<SellIntent>,
    sales_filled: [bool; AUCTION_SLOTS],
}

/// What an s2c push asks of the session: events to fan out, plus the open
/// handshake (the client answers Open with WorkCheck). Unverified lead,
/// untracked note auction-house.md: does the reference send WorkCheck on Open?
#[derive(Debug, Default)]
pub struct AucOutcome {
    pub events: Vec<AgentEvent>,
    pub send_work_check: bool,
}

impl AuctionFlow {
    /// Record the sell intent whose AskCommit is about to go out. A quoted but
    /// unconfirmed intent is superseded. An intent still awaiting a reply
    /// refuses the request until [`SELL_REPLY_TIMEOUT`] elapses, so a late
    /// reply cannot apply to the newer intent.
    pub fn request_sell(
        &mut self,
        inventory_slot: u8,
        item_no: u16,
        stack: bool,
        price: u32,
        now: Instant,
    ) -> Result<PendingSell, SellRefusal> {
        if let Some(SellIntent {
            stage: SellStage::Quoting { requested_at } | SellStage::Listing { requested_at },
            ..
        }) = self.intent
        {
            if now.saturating_duration_since(requested_at) < SELL_REPLY_TIMEOUT {
                return Err(SellRefusal::InFlight);
            }
        }
        let sell = PendingSell {
            inventory_slot,
            item_no,
            stack,
            price,
        };
        self.intent = Some(SellIntent {
            sell,
            stage: SellStage::Quoting { requested_at: now },
        });
        Ok(sell)
    }

    /// The LotIn parameters — the quoted sell plus the target sale slot. Each
    /// accepted quote yields one confirmation; the intent then waits for the
    /// LotIn result. `item_in_slot` reports the item an inventory slot holds
    /// now; a mismatch with the quote drops the stale quote.
    pub fn confirm_sell(
        &mut self,
        item_in_slot: impl FnOnce(u8) -> Option<u16>,
        now: Instant,
    ) -> Result<(PendingSell, i8), SellRefusal> {
        let Some(intent) = self.intent.as_mut() else {
            return Err(SellRefusal::NoQuote);
        };
        match intent.stage {
            SellStage::Quoted => {}
            SellStage::Quoting { .. } | SellStage::Listing { .. } => {
                return Err(SellRefusal::NoQuote);
            }
        }
        if item_in_slot(intent.sell.inventory_slot) != Some(intent.sell.item_no) {
            self.intent = None;
            return Err(SellRefusal::InventoryChanged);
        }
        intent.stage = SellStage::Listing { requested_at: now };
        let sell = intent.sell;
        Ok((sell, self.first_free_slot()))
    }

    /// The errors entry that answers a bid confirm in place of the send, while the result of
    /// an earlier bid is still to come. The hold before the line does not count
    /// (docs/charts/chat-client-side-lines.md#auction-house-result-lines).
    pub fn second_bid_refusal(&self) -> Option<usize> {
        self.bid_unanswered.then_some(BID_UNANSWERED_ERROR)
    }

    /// A bid went out.
    pub fn bid_sent(&mut self) {
        self.bid_unanswered = true;
    }

    /// Holds a bid result until its line is due; gives every other event back.
    pub fn hold_bid_result(&mut self, event: AgentEvent, now: Instant) -> Option<AgentEvent> {
        let AgentEvent::AuctionBidResult { ok, .. } = event else {
            return Some(event);
        };
        let hold = if self.window_closed {
            Duration::ZERO
        } else if ok {
            BID_BOUGHT_HOLD
        } else {
            BID_REFUSED_HOLD
        };
        self.held_bid = Some((now + hold, event));
        None
    }

    /// The player closed the Auction House: a held bid line is due now, and so
    /// is one whose answer comes later.
    pub fn close_window(&mut self, now: Instant) {
        self.window_closed = true;
        if let Some((due, _)) = self.held_bid.as_mut() {
            *due = now;
        }
    }

    /// The held bid result, once its hold is over.
    pub fn release_bid_result(&mut self, now: Instant) -> Option<AgentEvent> {
        let (due, _) = self.held_bid.as_ref()?;
        if now < *due {
            return None;
        }
        self.held_bid.take().map(|(_, event)| event)
    }

    // ProofOfPurchase ignores the c2s AucWorkIndex (validate only ranges it
    // 0..=6), so the first slot not known to hold a sale stands in for
    // retail's exact choice.
    // Retail's exact choice is unverified.
    fn first_free_slot(&self) -> i8 {
        self.sales_filled.iter().position(|f| !f).unwrap_or(0) as i8
    }

    pub fn on_packet(&mut self, a: &Auction) -> AucOutcome {
        let mut out = AucOutcome::default();
        match a.command {
            AuctionCommand::Open => {
                // The client opens its menu on this result only.
                if a.result != AUCTION_RESULT_OPEN {
                    return out;
                }
                // A new AH session starts with no sell in progress.
                self.intent = None;
                self.window_closed = false;
                self.bid_unanswered = false;
                out.events.push(AgentEvent::AuctionMenuOpened);
                out.send_work_check = true;
            }
            AuctionCommand::AskCommit => self.on_quote(a, &mut out),
            AuctionCommand::LotIn => {
                let Some(SellIntent {
                    stage: SellStage::Listing { .. },
                    ..
                }) = self.intent
                else {
                    tracing::debug!(result = a.result, "stray LotIn reply ignored");
                    return out;
                };
                // Success or failure, the confirmation is spent; a retry
                // needs a fresh AskCommit quote.
                self.intent = None;
                out.events.push(AgentEvent::AuctionSellResult {
                    ok: a.result == AUCTION_RESULT_OPEN,
                    result: a.result,
                });
            }
            AuctionCommand::Info => {
                if a.result == AUCTION_RESULT_OPEN {
                    self.sales_filled = Default::default();
                }
                out.events
                    .push(AgentEvent::AuctionSalesStatusReset { result: a.result });
            }
            // The 0x0C command byte carries both plain sales-status rows
            // (Result 1, from WorkCheck/Info/LotIn pushes) and the LotCancel
            // verdict (Result 0 success / error code with the row retained) —
            // see AuctionCommand::LotCancel's doc in ffxi-proto.
            AuctionCommand::LotCancel => match a.result {
                AUCTION_RESULT_OPEN => self.sales_row(a, &mut out),
                AUCTION_CANCEL_OK => {
                    if let Some(slot) = slot_of(a) {
                        self.sales_filled[slot as usize] = false;
                        out.events.push(AgentEvent::AuctionCancelResult {
                            slot,
                            ok: true,
                            result: a.result,
                        });
                        out.events
                            .push(AgentEvent::AuctionSalesSlot { slot, sale: None });
                    }
                }
                _ => {
                    if let Some(slot) = slot_of(a) {
                        out.events.push(AgentEvent::AuctionCancelResult {
                            slot,
                            ok: false,
                            result: a.result,
                        });
                        if a.sale.is_some() {
                            self.sales_row(a, &mut out);
                        }
                    }
                }
            },
            AuctionCommand::LotCheck => self.sales_row(a, &mut out),
            AuctionCommand::Bid => {
                self.bid_unanswered = false;
                out.events.push(AgentEvent::AuctionBidAnswered);
                let (price, item_no, quantity) = match a.param {
                    AuctionParam::Bid(b) => (b.bid_price, b.item_no, b.item_stacks),
                    _ => (0, 0, 0),
                };
                out.events.push(AgentEvent::AuctionBidResult {
                    ok: a.result == AUCTION_RESULT_OPEN,
                    item_no,
                    price,
                    quantity,
                    result: a.result,
                });
            }
            AuctionCommand::WorkCheck => {}
        }
        out
    }

    /// Applies an AskCommit reply only to an intent awaiting its quote. A
    /// success must echo the intent's slot, item, and stack mode; anything
    /// else is a stale or stray reply and changes nothing.
    fn on_quote(&mut self, a: &Auction, out: &mut AucOutcome) {
        let Some(intent) = self.intent.as_mut() else {
            tracing::debug!(result = a.result, "stray AskCommit reply ignored");
            return;
        };
        if !matches!(intent.stage, SellStage::Quoting { .. }) {
            tracing::debug!(result = a.result, "AskCommit reply outside quoting ignored");
            return;
        }
        if a.result != AUCTION_RESULT_OPEN {
            self.intent = None;
            out.events.push(AgentEvent::AuctionSellQuote {
                quote: None,
                result: a.result,
            });
            return;
        }
        let AuctionParam::AskCommit(q) = &a.param else {
            tracing::debug!("AskCommit success without quote parameters ignored");
            return;
        };
        if !intent
            .sell
            .matches_quote(q.item_work_index, q.item_no, q.item_stacks)
        {
            tracing::debug!(
                slot = q.item_work_index,
                item_no = q.item_no,
                "AskCommit quote for another sell intent ignored"
            );
            return;
        }
        intent.stage = SellStage::Quoted;
        out.events.push(AgentEvent::AuctionSellQuote {
            quote: Some(AhFeeQuote {
                fee: q.commission,
                inventory_slot: intent.sell.inventory_slot,
                item_no: q.item_no,
                stack: intent.sell.stack,
                asking_price: intent.sell.price,
            }),
            result: a.result,
        });
    }

    fn sales_row(&mut self, a: &Auction, out: &mut AucOutcome) {
        let Some(slot) = slot_of(a) else {
            return;
        };
        let sale = a.sale.as_ref().map(AhSaleStatus::from);
        self.sales_filled[slot as usize] = sale.is_some();
        out.events.push(AgentEvent::AuctionSalesSlot { slot, sale });
    }
}

fn slot_of(a: &Auction) -> Option<u8> {
    u8::try_from(a.work_index)
        .ok()
        .filter(|&s| s < AUCTION_SLOT_COUNT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ffxi_proto::decode::{
        AuctionAskCommit, AuctionBid, AuctionSaleSlot, AUCTION_RESULT_STATUS_FEE,
        AUCTION_SALE_STAT_LISTED, AUCTION_WORK_INDEX_NONE,
    };

    #[test]
    fn a_bid_with_no_room_takes_an_error_line_in_place_of_the_bid_line() {
        for result in AUCTION_RESULT_BID_NO_ROOM {
            assert_eq!(bid_refusal_entry(result), Some(112));
            assert!(!prints_bid_line(result));
        }
        assert!(!prints_bid_line(AUCTION_RESULT_BID_SILENT));
        for result in [AUCTION_RESULT_OPEN, BID_FAILED] {
            assert_eq!(bid_refusal_entry(result), None);
            assert!(prints_bid_line(result));
        }
    }

    #[test]
    fn a_bid_result_waits_out_its_hold() {
        let mut flow = AuctionFlow::default();
        let now = Instant::now();
        for (ok, hold) in [(true, BID_BOUGHT_HOLD), (false, BID_REFUSED_HOLD)] {
            let event = AgentEvent::AuctionBidResult {
                ok,
                item_no: 2952,
                price: 100,
                quantity: 1,
                result: u8::from(ok),
            };
            assert!(flow.hold_bid_result(event.clone(), now).is_none());
            assert!(flow
                .release_bid_result(now + hold - Duration::from_millis(1))
                .is_none());
            assert!(matches!(
                flow.release_bid_result(now + hold),
                Some(AgentEvent::AuctionBidResult { .. })
            ));
            assert!(flow.release_bid_result(now + hold).is_none());
        }
        let other = AgentEvent::AuctionMenuOpened;
        assert!(flow.hold_bid_result(other, now).is_some());
    }

    #[test]
    fn a_second_bid_is_refused_until_the_result_of_the_first_arrives() {
        let mut flow = AuctionFlow::default();
        assert_eq!(flow.second_bid_refusal(), None);
        flow.bid_sent();
        assert_eq!(flow.second_bid_refusal(), Some(BID_UNANSWERED_ERROR));
        let answer = flow.on_packet(&push(
            AuctionCommand::Bid,
            AUCTION_WORK_INDEX_NONE,
            AUCTION_RESULT_OPEN,
        ));
        assert!(matches!(
            answer.events[..],
            [
                AgentEvent::AuctionBidAnswered,
                AgentEvent::AuctionBidResult { .. }
            ]
        ));
        assert_eq!(flow.second_bid_refusal(), None);
        flow.bid_sent();
        flow.on_packet(&push(
            AuctionCommand::Open,
            AUCTION_WORK_INDEX_NONE,
            AUCTION_RESULT_OPEN,
        ));
        assert_eq!(flow.second_bid_refusal(), None, "a new window");
    }

    #[test]
    fn closing_the_window_makes_a_bid_line_due() {
        let mut flow = AuctionFlow::default();
        let now = Instant::now();
        let event = AgentEvent::AuctionBidResult {
            ok: true,
            item_no: 2952,
            price: 100,
            quantity: 1,
            result: AUCTION_RESULT_OPEN,
        };
        assert!(flow.hold_bid_result(event.clone(), now).is_none());
        flow.close_window(now);
        assert!(flow.release_bid_result(now).is_some(), "the held line");
        assert!(flow.hold_bid_result(event.clone(), now).is_none());
        assert!(flow.release_bid_result(now).is_some(), "a later answer");

        flow.on_packet(&push(
            AuctionCommand::Open,
            AUCTION_WORK_INDEX_NONE,
            AUCTION_RESULT_OPEN,
        ));
        assert!(flow.hold_bid_result(event, now).is_none());
        assert!(flow.release_bid_result(now).is_none(), "held again");
    }

    fn push(command: AuctionCommand, work_index: i8, result: u8) -> Auction {
        Auction {
            command,
            work_index,
            result,
            result_status: 0,
            param: AuctionParam::None,
            sale: None,
        }
    }

    fn sale_slot(item_no: u16, quantity: u8, price: u32) -> AuctionSaleSlot {
        AuctionSaleSlot {
            stat: AUCTION_SALE_STAT_LISTED,
            item_index: 1,
            name: "Atti".into(),
            item_no,
            quantity,
            category: 2,
            price,
            market_no: 4,
            lot_no: 0,
            timestamp: 0,
        }
    }

    fn holds(item_no: u16) -> impl FnOnce(u8) -> Option<u16> {
        move |_| Some(item_no)
    }

    fn quote(slot: u16, item_no: u16, stacks: u32) -> Auction {
        let mut a = push(
            AuctionCommand::AskCommit,
            AUCTION_WORK_INDEX_NONE,
            AUCTION_RESULT_OPEN,
        );
        a.result_status = AUCTION_RESULT_STATUS_FEE;
        a.param = AuctionParam::AskCommit(AuctionAskCommit {
            commission: 9,
            item_work_index: slot,
            item_no,
            item_stacks: stacks,
        });
        a
    }

    fn lot_in(result: u8) -> Auction {
        push(AuctionCommand::LotIn, AUCTION_WORK_INDEX_NONE, result)
    }

    /// auctionutils SellingItems rejection code (partially used / bad item).
    const SELL_REJECTED: u8 = 197;
    /// auctionutils PurchasingItems failed-bid code.
    const BID_FAILED: u8 = 0xC5;
    /// auctionutils CancelSale inventory-full code.
    const CANCEL_FAILED: u8 = 0xE5;

    #[test]
    fn a_result_byte_names_the_lines_of_the_client() {
        use AuctionCommand as C;
        use RefusalTable::{Errors, Notices};
        for (command, result, expected) in [
            (C::Open, AUCTION_RESULT_OPEN, [None, None]),
            (C::Open, 0xF6, [None, Some((Notices, 45))]),
            (C::Open, 0, [None, Some((Notices, 62))]),
            (C::Open, 0xFF, [Some((Notices, 62)), Some((Notices, 62))]),
            (C::Info, 0xF6, [None, Some((Notices, 45))]),
            (C::Bid, 0xF5, [Some((Errors, 186)), None]),
            (C::LotIn, 0xFF, [Some((Notices, 62)), None]),
            (C::AskCommit, 0xF3, [None, Some((Errors, 109))]),
            (C::LotCancel, 0xE4, [None, Some((Errors, 111))]),
            (C::LotCancel, 0xE5, [None, Some((Errors, 111))]),
            (C::Bid, 0xC5, [None, None]),
        ] {
            assert_eq!(result_lines(command, result), expected, "{result:#x}");
        }
    }

    #[test]
    fn a_refused_open_opens_no_menu() {
        let mut f = AuctionFlow::default();
        let out = f.on_packet(&push(AuctionCommand::Open, AUCTION_WORK_INDEX_NONE, 0));
        assert!(out.events.is_empty());
        assert!(!out.send_work_check);
    }

    #[test]
    fn open_emits_menu_event_and_work_check_handshake() {
        let mut f = AuctionFlow::default();
        let out = f.on_packet(&push(
            AuctionCommand::Open,
            AUCTION_WORK_INDEX_NONE,
            AUCTION_RESULT_OPEN,
        ));
        assert!(out.send_work_check);
        assert!(matches!(out.events[..], [AgentEvent::AuctionMenuOpened]));
    }

    /// The full retail sell: AskCommit quote → confirm → LotIn ok → the 0x0C
    /// sales row the server pushes for the new listing.
    /// That this matches the retail sell flow is unverified.
    #[test]
    fn sell_two_phase_quote_confirm_lot_in_then_sales_row() {
        let mut f = AuctionFlow::default();
        let now = Instant::now();
        assert_eq!(f.confirm_sell(holds(4570), now), Err(SellRefusal::NoQuote));

        let sell = f.request_sell(5, 4570, true, 1180, now).unwrap();
        assert_eq!(
            f.confirm_sell(holds(4570), now),
            Err(SellRefusal::NoQuote),
            "no quote yet"
        );

        let mut quote = push(
            AuctionCommand::AskCommit,
            AUCTION_WORK_INDEX_NONE,
            AUCTION_RESULT_OPEN,
        );
        quote.result_status = AUCTION_RESULT_STATUS_FEE;
        quote.param = AuctionParam::AskCommit(AuctionAskCommit {
            commission: 9,
            item_work_index: 5,
            item_no: 4570,
            item_stacks: AUCTION_STACKS_STACK,
        });
        let out = f.on_packet(&quote);
        match &out.events[..] {
            [AgentEvent::AuctionSellQuote {
                quote: Some(q),
                result,
            }] => {
                assert_eq!(q.fee, 9);
                assert_eq!(q.inventory_slot, 5);
                assert_eq!(q.item_no, 4570);
                assert!(q.stack);
                assert_eq!(q.asking_price, sell.price);
                assert_eq!(*result, AUCTION_RESULT_OPEN);
            }
            other => panic!("unexpected events {other:?}"),
        }

        let (confirmed, work_index) = f.confirm_sell(holds(4570), now).expect("quoted");
        assert_eq!(confirmed, sell);
        assert_eq!(work_index, 0, "no known sales yet");

        let out = f.on_packet(&push(
            AuctionCommand::LotIn,
            AUCTION_WORK_INDEX_NONE,
            AUCTION_RESULT_OPEN,
        ));
        assert!(matches!(
            out.events[..],
            [AgentEvent::AuctionSellResult { ok: true, .. }]
        ));
        assert_eq!(
            f.confirm_sell(holds(4570), now),
            Err(SellRefusal::NoQuote),
            "LotIn ok consumes the intent"
        );

        let mut row = push(AuctionCommand::LotCancel, 0, AUCTION_RESULT_OPEN);
        row.sale = Some(sale_slot(4570, 12, 1180));
        let out = f.on_packet(&row);
        match &out.events[..] {
            [AgentEvent::AuctionSalesSlot {
                slot: 0,
                sale: Some(s),
            }] => {
                assert_eq!(s.item_no, 4570);
                assert_eq!(s.price, 1180);
            }
            other => panic!("unexpected events {other:?}"),
        }
        assert_eq!(f.first_free_slot(), 1, "slot 0 now filled");
    }

    #[test]
    fn ask_commit_rejection_clears_pending_sell() {
        let mut f = AuctionFlow::default();
        let now = Instant::now();
        f.request_sell(3, 4509, false, 100, now).unwrap();
        let out = f.on_packet(&push(
            AuctionCommand::AskCommit,
            AUCTION_WORK_INDEX_NONE,
            SELL_REJECTED,
        ));
        assert!(matches!(
            out.events[..],
            [AgentEvent::AuctionSellQuote {
                quote: None,
                result: SELL_REJECTED,
            }]
        ));
        assert_eq!(f.confirm_sell(holds(4509), now), Err(SellRefusal::NoQuote));
        assert!(
            f.request_sell(3, 4509, false, 100, now).is_ok(),
            "a rejection ends the in-flight wait"
        );
    }

    #[test]
    fn failed_bid_reports_echoed_item_and_price() {
        let mut f = AuctionFlow::default();
        let mut bid = push(AuctionCommand::Bid, AUCTION_WORK_INDEX_NONE, BID_FAILED);
        bid.param = AuctionParam::Bid(AuctionBid {
            bid_price: 490,
            item_no: 17440,
            item_stacks: 1,
        });
        let out = f.on_packet(&bid);
        assert!(matches!(
            out.events[..],
            [
                AgentEvent::AuctionBidAnswered,
                AgentEvent::AuctionBidResult {
                    ok: false,
                    item_no: 17440,
                    price: 490,
                    quantity: 1,
                    result: BID_FAILED,
                }
            ]
        ));
    }

    #[test]
    fn cancel_success_empties_slot_and_failure_keeps_row() {
        let mut f = AuctionFlow::default();
        let mut row = push(AuctionCommand::LotCheck, 2, AUCTION_RESULT_OPEN);
        row.sale = Some(sale_slot(4570, 1, 500));
        f.on_packet(&row);
        assert_eq!(f.first_free_slot(), 0);

        let out = f.on_packet(&push(AuctionCommand::LotCancel, 2, AUCTION_CANCEL_OK));
        assert!(matches!(
            out.events[..],
            [
                AgentEvent::AuctionCancelResult {
                    slot: 2,
                    ok: true,
                    ..
                },
                AgentEvent::AuctionSalesSlot {
                    slot: 2,
                    sale: None,
                },
            ]
        ));

        let mut failed = push(AuctionCommand::LotCancel, 2, CANCEL_FAILED);
        failed.sale = Some(sale_slot(4570, 1, 500));
        let out = f.on_packet(&failed);
        assert!(matches!(
            out.events[..],
            [
                AgentEvent::AuctionCancelResult {
                    slot: 2,
                    ok: false,
                    result: CANCEL_FAILED,
                },
                AgentEvent::AuctionSalesSlot {
                    slot: 2,
                    sale: Some(_),
                },
            ]
        ));
    }

    /// Sales Status decides Stop Sale from the listing's market number, so
    /// the slot event keeps it.
    #[test]
    fn a_sales_row_keeps_its_market_number() {
        let mut f = AuctionFlow::default();
        let mut row = push(AuctionCommand::LotCheck, 1, AUCTION_RESULT_OPEN);
        row.sale = Some(AuctionSaleSlot {
            market_no: 7,
            ..sale_slot(4148, 1, 5)
        });
        let out = f.on_packet(&row);
        assert!(matches!(
            &out.events[..],
            [AgentEvent::AuctionSalesSlot {
                slot: 1,
                sale: Some(AhSaleStatus {
                    market_no: 7,
                    item_no: 4148,
                    ..
                }),
            }]
        ));
    }

    #[test]
    fn info_ok_resets_tracked_slots_and_throttle_does_not() {
        let mut f = AuctionFlow::default();
        let mut row = push(AuctionCommand::LotCheck, 0, AUCTION_RESULT_OPEN);
        row.sale = Some(sale_slot(4570, 1, 500));
        f.on_packet(&row);
        assert_eq!(f.first_free_slot(), 1);

        /// auctionutils OpenListOfSales throttle code ("try again in a little
        /// while").
        const INFO_THROTTLED: u8 = 246;
        let out = f.on_packet(&push(
            AuctionCommand::Info,
            AUCTION_WORK_INDEX_NONE,
            INFO_THROTTLED,
        ));
        assert!(matches!(
            out.events[..],
            [AgentEvent::AuctionSalesStatusReset {
                result: INFO_THROTTLED
            }]
        ));
        assert_eq!(f.first_free_slot(), 1, "throttled Info keeps slots");

        f.on_packet(&push(
            AuctionCommand::Info,
            AUCTION_WORK_INDEX_NONE,
            AUCTION_RESULT_OPEN,
        ));
        assert_eq!(f.first_free_slot(), 0, "ok Info restarts the stream");
    }

    /// kuluu-next-uiy audit: listing A at slot 1, then listing B at slot 2;
    /// A's quote authorized B at B's price. B is now refused while A awaits
    /// its quote, and once B supersedes a quoted A, a late A quote cannot
    /// authorize B.
    #[test]
    fn overlapping_sell_is_refused_and_old_quote_cannot_authorize_new_listing() {
        let mut f = AuctionFlow::default();
        let now = Instant::now();
        f.request_sell(1, 4570, false, 100, now).unwrap();
        assert_eq!(
            f.request_sell(2, 4869, false, 900, now),
            Err(SellRefusal::InFlight)
        );

        f.on_packet(&quote(1, 4570, AUCTION_STACKS_SINGLE));
        let b = f.request_sell(2, 4869, false, 900, now).unwrap();
        let out = f.on_packet(&quote(1, 4570, AUCTION_STACKS_SINGLE));
        assert!(
            out.events.is_empty(),
            "late A quote ignored: {:?}",
            out.events
        );
        assert_eq!(f.confirm_sell(holds(4869), now), Err(SellRefusal::NoQuote));

        let out = f.on_packet(&quote(2, 4869, AUCTION_STACKS_SINGLE));
        assert!(matches!(
            out.events[..],
            [AgentEvent::AuctionSellQuote {
                quote: Some(AhFeeQuote {
                    inventory_slot: 2,
                    item_no: 4869,
                    asking_price: 900,
                    ..
                }),
                ..
            }]
        ));
        assert_eq!(f.confirm_sell(holds(4869), now).map(|(s, _)| s), Ok(b));
    }

    #[test]
    fn quote_must_match_slot_item_and_stack_mode() {
        let mut f = AuctionFlow::default();
        let now = Instant::now();
        f.request_sell(4, 4570, true, 1180, now).unwrap();
        for wrong in [
            quote(5, 4570, AUCTION_STACKS_STACK),
            quote(4, 4571, AUCTION_STACKS_STACK),
            quote(4, 4570, AUCTION_STACKS_SINGLE),
        ] {
            assert!(f.on_packet(&wrong).events.is_empty());
        }
        assert_eq!(f.confirm_sell(holds(4570), now), Err(SellRefusal::NoQuote));
        assert_eq!(
            f.on_packet(&quote(4, 4570, AUCTION_STACKS_STACK))
                .events
                .len(),
            1
        );
        assert!(f.confirm_sell(holds(4570), now).is_ok());
    }

    #[test]
    fn confirmation_is_consumed_before_the_lot_in_reply() {
        let mut f = AuctionFlow::default();
        let now = Instant::now();
        f.request_sell(1, 4570, false, 100, now).unwrap();
        f.on_packet(&quote(1, 4570, AUCTION_STACKS_SINGLE));
        assert!(f.confirm_sell(holds(4570), now).is_ok());
        assert_eq!(
            f.confirm_sell(holds(4570), now),
            Err(SellRefusal::NoQuote),
            "one LotIn per accepted quote"
        );
        let out = f.on_packet(&quote(1, 4570, AUCTION_STACKS_SINGLE));
        assert!(
            out.events.is_empty(),
            "duplicate quote while listing ignored"
        );
        assert_eq!(
            f.request_sell(1, 4570, false, 100, now),
            Err(SellRefusal::InFlight),
            "LotIn reply outstanding"
        );

        assert_eq!(f.on_packet(&lot_in(AUCTION_RESULT_OPEN)).events.len(), 1);
        let out = f.on_packet(&lot_in(AUCTION_RESULT_OPEN));
        assert!(out.events.is_empty(), "duplicate LotIn reply ignored");
    }

    #[test]
    fn lot_in_failure_spends_the_quote() {
        let mut f = AuctionFlow::default();
        let now = Instant::now();
        f.request_sell(1, 4570, false, 100, now).unwrap();
        f.on_packet(&quote(1, 4570, AUCTION_STACKS_SINGLE));
        f.confirm_sell(holds(4570), now).unwrap();
        let out = f.on_packet(&lot_in(SELL_REJECTED));
        assert!(matches!(
            out.events[..],
            [AgentEvent::AuctionSellResult {
                ok: false,
                result: SELL_REJECTED,
            }]
        ));
        assert_eq!(f.confirm_sell(holds(4570), now), Err(SellRefusal::NoQuote));
        assert!(f.request_sell(1, 4570, false, 100, now).is_ok());
    }

    #[test]
    fn lost_replies_block_new_sells_only_until_the_timeout() {
        let mut f = AuctionFlow::default();
        let now = Instant::now();
        let almost = now + SELL_REPLY_TIMEOUT - Duration::from_millis(1);
        let expired = now + SELL_REPLY_TIMEOUT;

        f.request_sell(1, 4570, false, 100, now).unwrap();
        assert_eq!(
            f.request_sell(2, 4869, false, 900, almost),
            Err(SellRefusal::InFlight)
        );
        f.request_sell(2, 4869, false, 900, expired).unwrap();

        f.on_packet(&quote(2, 4869, AUCTION_STACKS_SINGLE));
        f.confirm_sell(holds(4869), expired).unwrap();
        assert_eq!(
            f.request_sell(3, 4509, false, 50, expired + SELL_REPLY_TIMEOUT / 2),
            Err(SellRefusal::InFlight)
        );
        assert!(f
            .request_sell(3, 4509, false, 50, expired + SELL_REPLY_TIMEOUT)
            .is_ok());
    }

    #[test]
    fn inventory_change_after_quote_drops_the_quote() {
        let mut f = AuctionFlow::default();
        let now = Instant::now();
        f.request_sell(1, 4570, false, 100, now).unwrap();
        f.on_packet(&quote(1, 4570, AUCTION_STACKS_SINGLE));
        assert_eq!(
            f.confirm_sell(|_| None, now),
            Err(SellRefusal::InventoryChanged)
        );
        assert_eq!(f.confirm_sell(holds(4570), now), Err(SellRefusal::NoQuote));

        f.request_sell(1, 4570, false, 100, now).unwrap();
        f.on_packet(&quote(1, 4570, AUCTION_STACKS_SINGLE));
        assert_eq!(
            f.confirm_sell(holds(4869), now),
            Err(SellRefusal::InventoryChanged)
        );
    }

    #[test]
    fn stray_replies_without_an_intent_change_nothing() {
        let mut f = AuctionFlow::default();
        assert!(f
            .on_packet(&quote(1, 4570, AUCTION_STACKS_SINGLE))
            .events
            .is_empty());
        assert!(f.on_packet(&lot_in(AUCTION_RESULT_OPEN)).events.is_empty());
    }

    #[test]
    fn menu_open_abandons_the_sell_intent() {
        let mut f = AuctionFlow::default();
        let now = Instant::now();
        f.request_sell(1, 4570, false, 100, now).unwrap();
        f.on_packet(&push(
            AuctionCommand::Open,
            AUCTION_WORK_INDEX_NONE,
            AUCTION_RESULT_OPEN,
        ));
        assert!(f
            .on_packet(&quote(1, 4570, AUCTION_STACKS_SINGLE))
            .events
            .is_empty());
        assert!(f.request_sell(2, 4869, false, 900, now).is_ok());
    }

    #[test]
    fn stacks_wire_matches_lsb_item_stacks_encoding() {
        assert_eq!(stacks_wire(false), AUCTION_STACKS_SINGLE);
        assert_eq!(stacks_wire(true), AUCTION_STACKS_STACK);
    }
}
