//! Treasure-pool handling: s2c 0x0D2 TROPHY_LIST / 0x0D3 TROPHY_SOLUTION into
//! pool state plus the chat lines the client composes locally (unverified lead: composition not
//! yet observed on the pinned executable).
//!
//! The wording is not written here — it comes out of the client's
//! system-message table (`ffxi_dat::sysmes`), which is also what makes the item
//! name its own coloured span.

use crate::event_bus::EventSender;
use ffxi_proto::decode::{TrophyEntryKind, TrophyJudge, TrophyList, TrophySolution};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::state::{
    AgentEvent, ChatChannel, ChatLine, ChatSpan, ChatSpanKind, TreasureDecision, TreasureEntry,
    TreasurePoolSlot,
};

use ffxi_dat::sysmes::{self, SpanKind, SysMesDat, SysMesLine, SysMesParams};

/// Lazily opens the system-message table, once, and remembers a miss so a
/// missing install costs one attempt rather than one per drop.
pub(super) struct SysMesResolver {
    root: Option<std::sync::Arc<ffxi_dat::DatRoot>>,
    table: Option<Option<SysMesDat>>,
    items: Option<Option<ffxi_dat::item_dat::ItemTable>>,
    titles: Option<Option<TitleText>>,
    ballista: Option<Option<super::ballista::BallistaText>>,
    area_short_names: Option<Vec<String>>,
    area_names: Option<Arc<[String]>>,
    /// Lines held until the end of the datagram that carried them.
    pub(super) held: Vec<ChatLine>,
    /// Items a composed line named since the last take.
    pub(super) item_lookups: ffxi_dat::autotranslate_names::ItemLookups,
}

/// The install's title line format and its title names.
struct TitleText {
    format: String,
    names: ffxi_dat::menu_text::MenuTextTable,
}

impl TitleText {
    /// `None` unless the format entry has a field for the name and one for
    /// the title, so an install with other entry numbers prints no line.
    fn open(root: &ffxi_dat::DatRoot) -> Option<Self> {
        use ffxi_dat::xistring::{format_text, XiStringTable, FORMAT_TEXT_FILE_ID};
        let format =
            XiStringTable::open(root, FORMAT_TEXT_FILE_ID)?.text(format_text::TITLE_LINE)?;
        let names = ffxi_dat::menu_text::MenuTextTable::open_from_root(
            root,
            ffxi_dat::menu_text::TITLE_NAME_FILE_ID,
        );
        (format.matches("%s").count() == 2 && !names.is_empty()).then_some(Self { format, names })
    }

    fn line(&self, name: &str, title: u32) -> Option<ChatLine> {
        let title = self.names.get(u16::try_from(title).ok()?)?;
        (!title.is_empty()).then(|| {
            ChatLine::plain(
                ChatChannel::GameMessage { log_mode: None },
                "",
                ffxi_dat::xistring::fill_text_fields(&self.format, &[name, title]),
            )
        })
    }
}

/// What a guild's trade receipt reports besides the items that changed hands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GuildNotice {
    /// Nothing was bought: no room, or no stock.
    NothingBought,
    /// The guild's stock of the item is full, so nothing was sold.
    StockFull,
    /// The purchase stopped before the whole order was filled.
    OrderCutShort,
    /// The stock filled before the whole offer was taken.
    StockFilled,
    /// The next purchase comes too soon.
    WaitLonger,
    /// The trade did not take place.
    Refused,
    /// The player already holds the one copy allowed.
    HoldsOne,
}

impl GuildNotice {
    fn table_entry(self) -> usize {
        match self {
            Self::NothingBought => 128,
            Self::StockFull => 129,
            Self::OrderCutShort => 130,
            Self::StockFilled => 131,
            Self::WaitLonger => 153,
            Self::Refused => 154,
            Self::HoldsOne => 162,
        }
    }

    fn fallback_text(self) -> &'static str {
        match self {
            Self::NothingBought => {
                "You cannot make that purchase.\nEither your inventory is full or the guild is out of stock."
            }
            Self::StockFull => {
                "The guild would not buy that from you.\nIts stock of that item is full."
            }
            Self::OrderCutShort => {
                "Your order could not be filled completely.\nEither your inventory became full or the guild ran out of stock."
            }
            Self::WaitLonger => "Please wait longer before making another purchase.",
            Self::HoldsOne => {
                "Transaction cancelled. You can only hold one item of that type."
            }
            Self::StockFilled => {
                "The guild could not purchase the full amount.\nIts stock of that item became full."
            }
            Self::Refused => "You were unable to carry out that transaction.",
        }
    }
}

impl SysMesResolver {
    pub(super) fn new(root: Option<std::sync::Arc<ffxi_dat::DatRoot>>) -> Self {
        Self {
            root,
            table: None,
            items: None,
            titles: None,
            ballista: None,
            area_short_names: None,
            area_names: None,
            held: Vec::new(),
            item_lookups: Default::default(),
        }
    }

    /// A line with an item name looked `item_id` up.
    pub(super) fn note_item_macro(&self, item_id: u16, lines: &[ChatLine]) {
        if lines
            .iter()
            .flat_map(|line| &line.spans)
            .any(|span| span.kind == ChatSpanKind::Item)
        {
            self.item_lookups.note(item_id);
        }
    }

    /// The line an examiner's log gains for a checked player, such as
    /// "Daisy's title: New Adventurer". The reference printed it for every
    /// answered check, anonymous target or not
    /// (docs/social-status-observations.json). `None` without the install's
    /// tables or a name for the title.
    pub(super) fn title_line(&mut self, name: &str, title: u32) -> Option<ChatLine> {
        let root = self.root.as_ref();
        self.titles
            .get_or_insert_with(|| root.and_then(|r| TitleText::open(r)))
            .as_ref()?
            .line(name, title)
    }

    /// The short area name of `zone_id`, such as "SSandOria". A yell names
    /// the area it came from. `None` without the install's table.
    pub(super) fn area_short_name(&mut self, zone_id: u16) -> Option<&str> {
        let root = self.root.as_ref();
        self.area_short_names
            .get_or_insert_with(|| {
                root.map(|r| ffxi_dat::zone_short_names::read_area_short_names(r))
                    .unwrap_or_default()
            })
            .get(usize::from(zone_id))
            .map(String::as_str)
            .filter(|name| !name.is_empty())
    }

    /// The Ballista Scout strings, opened once; a miss is remembered.
    pub(super) fn ballista_text(&mut self) -> Option<&super::ballista::BallistaText> {
        let root = self.root.as_ref();
        self.ballista
            .get_or_insert_with(|| root.and_then(|r| super::ballista::BallistaText::open(r)))
            .as_ref()
    }

    pub(super) fn table(&mut self) -> Option<&SysMesDat> {
        let root = self.root.as_ref();
        self.table
            .get_or_insert_with(|| {
                let loaded = root.and_then(|r| SysMesDat::open(r));
                if loaded.is_none() {
                    tracing::info!(
                        "system-message DAT (ROM/27/76) unavailable — treasure chat lines degrade to plain text"
                    );
                }
                loaded
            })
            .as_ref()
    }

    /// The forms a treasure-pool line prints for `item_id`: the item DAT's
    /// log names and article ("an x-potion"). Without the install, the
    /// display name stands in and the article follows its spelling.
    fn pool_item(&mut self, item_id: u16) -> ItemForms {
        let mut forms = self.item_forms(item_id).unwrap_or(ItemForms {
            singular: String::new(),
            plural: String::new(),
            article: None,
        });
        if forms.singular.is_empty() {
            forms.singular = item_name(item_id);
        }
        forms
    }

    /// A server system message composed from the game's own table, one chat
    /// line per log line. `None` without the table or the entry.
    ///
    /// The first parameter also names the item slot. The entry's tag picks
    /// the form: the reference prints message 39 as "You don't have any
    /// bunches of gysahl greens." and message 232 as "You sell 2 antidotes to
    /// the shop." Text parameter 0 takes the local player's name, as the
    /// reference prints for message 19; no other text parameter source is
    /// observed.
    pub(super) fn system_message(
        &mut self,
        message: &ffxi_proto::decode::SystemMessage,
        player_name: &str,
    ) -> Option<Vec<ChatLine>> {
        self.system_message_with_strings(message, player_name, &Default::default(), [0; 2])
    }

    /// [`Self::system_message`] with the text parameters the message carried.
    /// A carried string fills its slot; slot 0 otherwise takes the local
    /// player's name. The reference prints message 88 as "Dice roll!
    /// Surveyref rolls 364!" from strings 2 and 3.
    pub(super) fn system_message_with_strings(
        &mut self,
        message: &ffxi_proto::decode::SystemMessage,
        player_name: &str,
        strings: &[Option<String>; ffxi_dat::sysmes::PARAM_SLOTS],
        tail: [u32; 2],
    ) -> Option<Vec<ChatLine>> {
        let item_id = u16::try_from(message.para).ok();
        let item = item_id.and_then(|id| self.item_forms(id));
        let mut params = SysMesParams::default();
        // s2c 0x053 copies the two parameters into both the battle array B
        // and the event array E. The reference prints them signed: the
        // `!where` compass line of s2c 0x009 shows negative coordinates.
        let numbers = [message.para, message.para2, tail[0], tail[1]];
        for (slot, value) in numbers.into_iter().enumerate() {
            params.b_numbers[slot] = i64::from(value.cast_signed());
            params.e_numbers[slot] = i64::from(value.cast_signed());
        }
        if let Some(item) = &item {
            item.fill(&mut params, 0);
        }
        let area_names = self.area_names();
        params.area_names = &area_names;
        params.strings[0] = Some(player_name);
        for (slot, carried) in params.strings.iter_mut().zip(strings) {
            if let Some(carried) = carried {
                *slot = Some(carried);
            }
        }
        let line = self
            .table()?
            .message(usize::from(message.message_id), &params)?;
        // The reference logs a message with several rows as one entry
        // (docs/system-message-rows-and-zone-line-retrial-implement-1462-w75-20261222.json).
        let mut lines = chat_lines(&line);
        super::battle_log_mode::join_rows(&mut lines);
        if let Some(item_id) = item_id {
            self.note_item_macro(item_id, &lines);
        }
        (!lines.is_empty()).then_some(lines)
    }

    fn area_names(&mut self) -> Arc<[String]> {
        let root = self.root.as_ref();
        self.area_names
            .get_or_insert_with(|| {
                root.map(|r| ffxi_dat::zone_short_names::read_area_names(r))
                    .unwrap_or_default()
                    .into()
            })
            .clone()
    }

    /// The install the resolver reads, for callers that compose from other
    /// tables of it.
    pub(super) fn dat_root(&self) -> Option<&ffxi_dat::DatRoot> {
        self.root.as_deref()
    }

    /// The seller's sale notice: system message 92, such as "Surveynat
    /// bought an onion sword." for one unit or "Surveynat bought 2 onion
    /// swords." for several, with the item name green (s2c 0x10A; reference
    /// observation f_100e0500 on pinned reference 4cb22de). `None` without the
    /// table or the item's names.
    pub(super) fn bazaar_sale_line(
        &mut self,
        item_id: u16,
        quantity: u32,
        buyer: &str,
    ) -> Option<Vec<ChatLine>> {
        let item = self.item_forms(item_id)?;
        let mut params = SysMesParams::default();
        item.fill(&mut params, 0);
        params.strings[2] = Some(buyer);
        params.b_numbers[0] = i64::from(item_id);
        params.b_numbers[1] = i64::from(quantity);
        params.e_numbers[0] = i64::from(item_id);
        params.e_numbers[1] = i64::from(quantity);
        let line = self.table()?.message(sysmes::bazaar::SALE, &params)?;
        let lines = chat_lines(&line);
        self.note_item_macro(item_id, &lines);
        (!lines.is_empty()).then_some(lines)
    }

    /// The line for a completed trade of `count` of one item, composed from
    /// the system-message entry `message`, such as [`sysmes::shop::BUY`] or
    /// [`sysmes::guild::SELL`].
    pub(super) fn trade_line(
        &mut self,
        message: usize,
        item_id: u16,
        count: u32,
    ) -> Option<Vec<ChatLine>> {
        let item = self.item_forms(item_id);
        let mut params = SysMesParams::default();
        params.b_numbers[0] = i64::from(item_id);
        params.b_numbers[1] = i64::from(count);
        params.e_numbers = params.b_numbers;
        if let Some(item) = &item {
            item.fill(&mut params, 0);
        }
        let line = self.table()?.message(message, &params)?;
        let lines = chat_lines(&line);
        self.note_item_macro(item_id, &lines);
        (!lines.is_empty()).then_some(lines)
    }

    /// The line a Delivery Box refusal prints, from the install's client
    /// strings.
    pub(super) fn delivery_refusal(
        &mut self,
        refusal: crate::delivery_box::DeliveryRefusal,
    ) -> ChatLine {
        use crate::delivery_box::RefusalTable;
        use ffxi_dat::menu_text::{MenuTextTable, ERROR_MESSAGE_FILE_ID, NOTICE_MESSAGE_FILE_ID};
        use ffxi_dat::xistring::{XiStringTable, FORMAT_TEXT_CLIENTS, REFUSAL_TEXT_FILE_ID};
        let root = self.root.as_deref();
        let (table, entry) = refusal.table_entry();
        let menu_entry = |file_id| -> Option<String> {
            let text = MenuTextTable::open_from_root(root?, file_id);
            let text = text.get(u16::try_from(entry).ok()?)?.trim_end_matches('\n');
            (!text.is_empty()).then(|| text.to_string())
        };
        let text = match table {
            RefusalTable::Refusals => root
                .filter(|root| FORMAT_TEXT_CLIENTS.contains(&root.profile().name()))
                .and_then(|root| XiStringTable::open(root, REFUSAL_TEXT_FILE_ID))
                .and_then(|table| table.text(entry)),
            RefusalTable::Errors => menu_entry(ERROR_MESSAGE_FILE_ID),
            RefusalTable::Notices => menu_entry(NOTICE_MESSAGE_FILE_ID),
        }
        .unwrap_or_else(|| refusal.fallback_text().to_string());
        ChatLine::plain(
            ChatChannel::GameMessage {
                log_mode: Some(refusal.log_mode()),
            },
            "",
            text,
        )
    }

    /// The line of an error or notice table entry that the client prints for a
    /// server result, or `None` without the install's text.
    pub(super) fn table_line(
        &mut self,
        table: crate::delivery_box::RefusalTable,
        entry: usize,
    ) -> Option<ChatLine> {
        use crate::delivery_box::RefusalTable;
        use ffxi_dat::menu_text::{MenuTextTable, ERROR_MESSAGE_FILE_ID, NOTICE_MESSAGE_FILE_ID};
        let (file_id, log_mode) = match table {
            RefusalTable::Errors => (ERROR_MESSAGE_FILE_ID, crate::delivery_box::REFUSAL_LOG_MODE),
            RefusalTable::Notices => (NOTICE_MESSAGE_FILE_ID, crate::delivery_box::NOTICE_LOG_MODE),
            RefusalTable::Refusals => return None,
        };
        let text = MenuTextTable::open_from_root(self.root.as_deref()?, file_id);
        let text = text.get(u16::try_from(entry).ok()?)?.trim_end_matches('\n');
        (!text.is_empty()).then(|| {
            ChatLine::plain(
                ChatChannel::GameMessage {
                    log_mode: Some(log_mode),
                },
                "",
                text.to_string(),
            )
        })
    }

    /// The lines a guild trade that did not take the whole count prints, from
    /// the install's client strings, one chat line per text line. The
    /// reference drew them in the refusal colour
    /// (docs/npc-exchange-paired-observations-20261201.json, case guild-sale).
    pub(super) fn guild_notice(&mut self, notice: GuildNotice) -> Vec<ChatLine> {
        use ffxi_dat::xistring::{XiStringTable, FORMAT_TEXT_CLIENTS, REFUSAL_TEXT_FILE_ID};
        let text = self
            .root
            .as_deref()
            .filter(|root| FORMAT_TEXT_CLIENTS.contains(&root.profile().name()))
            .and_then(|root| XiStringTable::open(root, REFUSAL_TEXT_FILE_ID))
            .and_then(|table| table.text(notice.table_entry()))
            .unwrap_or_else(|| notice.fallback_text().to_string());
        text.lines()
            .map(|line| {
                ChatLine::plain(
                    ChatChannel::GameMessage {
                        log_mode: Some(crate::delivery_box::REFUSAL_LOG_MODE),
                    },
                    "",
                    line.to_string(),
                )
            })
            .collect()
    }

    /// The line a taken or returned Receive-box parcel prints, such as "You
    /// take the apple pie out of delivery slot 2." with the item name green.
    /// `None` without the table, its entry, or the item's names.
    pub(super) fn parcel_line(
        &mut self,
        line: &crate::delivery_box::ParcelLine,
    ) -> Option<Vec<ChatLine>> {
        use crate::delivery_box::ParcelAction;
        use sysmes::delivery::{DeliveryLine, ItemNames};
        let slot = line.slot.checked_add(1)?;
        let amount = line.item.quantity;
        let forms = if line.item.item_no == ffxi_proto::map::GIL_ITEM_NO {
            None
        } else {
            Some(self.item_forms(line.item.item_no)?)
        };
        let item = forms.as_ref().map(|forms| ItemNames {
            singular: &forms.singular,
            plural: &forms.plural,
        });
        let delivery = match (line.action, item) {
            (ParcelAction::Take, None) => DeliveryLine::TakeGil { slot, gil: amount },
            (ParcelAction::Return, None) => DeliveryLine::ReturnGil { slot, gil: amount },
            (ParcelAction::Drop, None) => DeliveryLine::DisposeGil { slot, gil: amount },
            (ParcelAction::Take, Some(item)) => DeliveryLine::TakeItem {
                slot,
                item,
                count: amount,
            },
            (ParcelAction::Return, Some(item)) => DeliveryLine::ReturnItem { slot, item },
            (ParcelAction::Drop, Some(item)) => DeliveryLine::DisposeItem {
                slot,
                item,
                count: amount,
            },
        };
        let lines = chat_lines(&delivery.compose(self.table()?)?);
        self.note_item_macro(line.item.item_no, &lines);
        (!lines.is_empty()).then_some(lines)
    }

    /// A line of the house Moogle and the routine it plays, from the
    /// system-message table. The table holds the sentence alone and the
    /// reference puts the speaker before it. `Either` picks one of its two
    /// entries at random. `None` without the table or its entry.
    pub(super) fn moogle_line(
        &mut self,
        line: crate::local_menu::MoogleLine,
    ) -> Option<(ChatLine, Option<[u8; 4]>)> {
        use crate::local_menu::MoogleLine;
        let entry = match line {
            MoogleLine::Entry(entry) => entry,
            MoogleLine::Either(first) => first + u16::from(coin_flip()),
        };
        let composed = self
            .table()?
            .message(usize::from(entry), &SysMesParams::default())?;
        let mut line = chat_lines(&composed).into_iter().next()?;
        line.text.insert_str(0, MOOGLE_PREFIX);
        line.spans.insert(
            0,
            ChatSpan {
                text: MOOGLE_PREFIX.to_string(),
                kind: ChatSpanKind::Text,
            },
        );
        Some((line, composed.moogle_motion))
    }

    fn item_table(&mut self) -> Option<&ffxi_dat::item_dat::ItemTable> {
        let root = self.root.as_ref();
        self.items
            .get_or_insert_with(|| root.map(|r| ffxi_dat::item_dat::ItemTable::open(r.root())))
            .as_ref()
    }

    /// The furnishing table, or `None` without an install that has one.
    pub(super) fn furnishing_table(&self) -> Option<ffxi_dat::furnishing::FurnishingTable> {
        use ffxi_dat::furnishing::{FurnishingTable, FURNISHING_DATA_FILE_ID};
        let root = self.root.as_ref()?;
        let location = root.resolve(FURNISHING_DATA_FILE_ID).ok()?;
        FurnishingTable::parse(&std::fs::read(location.path_under(root)).ok()?)
    }

    /// The DAT item type of `item_id`, which tells flowerpots and seeds apart.
    pub(super) fn item_type(&mut self, item_id: u16) -> Option<u8> {
        Some(self.item_table()?.lookup(item_id)?.item_type)
    }

    /// Where the item can be worn, which lists the mannequin's gear.
    pub(super) fn gear_fit(&mut self, item_id: u16) -> Option<crate::furnishing::GearFit> {
        let item = self.item_table()?.lookup(item_id)?;
        Some(crate::furnishing::GearFit {
            slot_mask: item.slot_mask,
            races_mask: item.races_mask,
        })
    }

    pub(super) fn item_forms(&mut self, item_id: u16) -> Option<ItemForms> {
        let table = self.item_table()?;
        let item = table.lookup(item_id)?;
        Some(ItemForms {
            singular: item.log_name,
            plural: item.log_name_plural,
            article: table.log_article(item_id).map(|a| a.word()),
        })
    }
}

const MOOGLE_PREFIX: &str = "Moogle : ";

fn coin_flip() -> bool {
    use rand::TryRng as _;
    rand::rngs::SysRng
        .try_next_u32()
        .is_ok_and(|bits| bits & 1 == 1)
}

/// The log forms of one item name.
pub(super) struct ItemForms {
    singular: String,
    plural: String,
    article: Option<&'static str>,
}

impl ItemForms {
    pub(super) fn fill<'a>(&'a self, params: &mut SysMesParams<'a>, slot: usize) {
        let filled = |name: &'a String| (!name.is_empty()).then_some(name.as_str());
        params.items[slot] = filled(&self.singular);
        params.item_plurals[slot] = filled(&self.plural);
        params.item_articles[slot] = self.article;
    }
}

/// The session task's own view of the pool. s2c 0x0D3 names only a slot index,
/// so the item it refers to has to be remembered from the 0x0D2 that filled it.
#[derive(Debug, Default)]
pub(super) struct TreasurePool {
    slots: [Option<TreasurePoolSlot>; ffxi_proto::decode::TREASURE_POOL_SIZE],
    /// Find and obtain lines waiting out [`CHAT_HOLD`], in arrival order.
    held_chat: Vec<(Instant, ChatLine)>,
}

/// How long the reference holds a pool find or obtain line after its packet arrives. A paired
/// trial measured 10.3 s from the 0x0D2 packet to the chat line, with and without an event
/// running (docs/treasure-pool-chat-hold-paired-observations-w16-20261215.json).
pub(super) const CHAT_HOLD: Duration = Duration::from_secs(10);

impl TreasurePool {
    fn get(&self, slot: u8) -> Option<&TreasurePoolSlot> {
        self.slots.get(slot as usize)?.as_ref()
    }

    fn item_id(&self, slot: u8) -> Option<u16> {
        self.get(slot).map(|s| s.item_id)
    }

    pub(super) fn clear(&mut self) {
        self.slots = Default::default();
    }

    /// Queues the lines of one composed message for release at `now + CHAT_HOLD`.
    fn hold_chat(&mut self, now: Instant, lines: Vec<ChatLine>) {
        self.held_chat
            .extend(lines.into_iter().map(|line| (now + CHAT_HOLD, line)));
    }

    /// Sends every held line whose wait is over.
    pub(super) fn release_chat(&mut self, now: Instant, tx: &EventSender) {
        if self.held_chat.is_empty() {
            return;
        }
        let (due, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held_chat)
            .into_iter()
            .partition(|(release_at, _)| now >= *release_at);
        self.held_chat = waiting;
        for (_, line) in due {
            let _ = tx.send(AgentEvent::ChatLine { line });
        }
    }
}

pub(super) fn handle_trophy_list(
    data: &[u8],
    event_tx: &EventSender,
    sysmes: &mut SysMesResolver,
    pool: &mut TreasurePool,
    name_cache: &std::collections::HashMap<u32, String>,
    self_char_name: &str,
) {
    let Ok(t) = TrophyList::decode(data)
        .inspect_err(|e| tracing::warn!(error = %e, "0x0D2 TROPHY_LIST decode failed"))
    else {
        return;
    };

    if t.gold != 0 {
        // Unverified lead: the found-gil line names the player receiving the split share.
        // LSB never populates Gold (0x0d2_trophy_list.cpp leaves it 0 with a
        // TODO) and announces gil through battle message 565 instead, so no
        // LSB server reaches this arm today.
        let mut params = SysMesParams::default();
        params.strings[0] = Some(self_char_name);
        params.b_numbers[0] = t.gold as i64;
        params.e_numbers[0] = t.gold as i64;
        emit(event_tx, sysmes, sysmes::treasure::OBTAINS_GIL, &params);
    }

    if t.is_gil_only() {
        return;
    }

    let item_name = item_name(t.item_no);
    let item = sysmes.pool_item(t.item_no);
    let dropper = name_cache
        .get(&t.target_unique_no)
        .cloned()
        .unwrap_or_default();

    // LSB overloads Entry as an "old item" flag (0x0d2_trophy_list.cpp passes
    // isOldItem) where the client reads it as the local player's lot/pass
    // state. Both readings agree that a non-zero Entry is not a fresh drop, so
    // gate the announcement on it and the pool replay a party member gets on
    // zone-in stays silent. An item with no known dropper (a GM-added item)
    // prints nothing in the reference.
    if t.entry == TrophyEntryKind::None && !dropper.is_empty() {
        let mut params = SysMesParams::default();
        item.fill(&mut params, 0);
        let index = if t.is_container {
            params.strings[1] = Some(&dropper);
            sysmes::treasure::FIND_IN
        } else {
            params.target_name = Some(&dropper);
            params.target_article = !t.named;
            sysmes::treasure::FIND_ON
        };
        emit_held(pool, Instant::now(), sysmes, index, &params);
    }

    let mut slot = TreasurePoolSlot {
        slot: t.slot,
        item_id: t.item_no,
        item_name,
        count: t.item_count,
        dropper,
        start_time: t.start_time,
        own_entry: entry_to_state(t.entry),
        own_lot: t.own_lot,
        winner: t.loot_act_name.clone(),
        winner_lot: t.loot_point,
        decisions: Vec::new(),
    };
    if let Some(dest) = pool.slots.get_mut(t.slot as usize) {
        // A repeated 0x0D2 for the same item keeps the decisions seen so far.
        if let Some(old) = dest.take().filter(|old| old.item_id == slot.item_id) {
            slot.decisions = old.decisions;
        }
        *dest = Some(slot.clone());
    }
    let _ = event_tx.send(AgentEvent::TreasurePoolUpdated {
        slot: Box::new(slot),
    });
}

pub(super) fn handle_trophy_solution(
    data: &[u8],
    event_tx: &EventSender,
    sysmes: &mut SysMesResolver,
    pool: &mut TreasurePool,
    self_char_name: &str,
) {
    let Ok(t) = TrophySolution::decode(data)
        .inspect_err(|e| tracing::warn!(error = %e, "0x0D3 TROPHY_SOLUTION decode failed"))
    else {
        return;
    };
    let item = pool.item_id(t.slot).map(|id| sysmes.pool_item(id));

    let mut params = SysMesParams::default();
    if let Some(item) = &item {
        item.fill(&mut params, 0);
    }

    match t.judge {
        TrophyJudge::Pending => {
            announce_lot(&t, event_tx, sysmes, item.as_ref());
            if let Some(Some(s)) = pool.slots.get_mut(t.slot as usize) {
                s.winner = t.loot_name.clone();
                s.winner_lot = t.loot_point.max(0) as u16;
                if let Some(name) = t.entry_name.as_deref() {
                    record_decision(s, name, &t, self_char_name);
                }
                let updated = s.clone();
                let _ = event_tx.send(AgentEvent::TreasurePoolUpdated {
                    slot: Box::new(updated),
                });
            }
            return;
        }
        TrophyJudge::Won => {
            announce_lot(&t, event_tx, sysmes, item.as_ref());
            // Under a Won verdict the client reads LootUniqueNo as a message
            // selector, not an entity id: 0 means the local player won
            // (research/XiPackets/world/server/0x00D3).
            if t.loot_unique_no == 0 {
                emit_held(
                    pool,
                    Instant::now(),
                    sysmes,
                    sysmes::treasure::YOU_OBTAIN,
                    &params,
                );
            } else {
                params.strings[2] = t.loot_name.as_deref();
                emit_held(
                    pool,
                    Instant::now(),
                    sysmes,
                    sysmes::treasure::OBTAINS_ITEM,
                    &params,
                );
            }
        }
        TrophyJudge::WinnerIneligible => {
            if t.loot_unique_no == 0 {
                emit(event_tx, sysmes, sysmes::treasure::YOU_INELIGIBLE, &params);
            } else {
                params.strings[2] = t.loot_name.as_deref();
                emit(
                    event_tx,
                    sysmes,
                    sysmes::treasure::OTHER_INELIGIBLE,
                    &params,
                );
            }
        }
        TrophyJudge::SilentClear => {}
    }

    if let Some(dest) = pool.slots.get_mut(t.slot as usize) {
        *dest = None;
    }
    let _ = event_tx.send(AgentEvent::TreasurePoolCleared { slot: t.slot });
}

/// Records the acting player's lot or pass. The entry fields describe that
/// player, so the local entry changes only when the acting name is our own.
///
/// A positive `EntryPoint` is a lot also when `EntryFlg` is clear: the
/// reference shows the roll in the member's cell for such a packet from the
/// trial server.
fn record_decision(s: &mut TreasurePoolSlot, name: &str, t: &TrophySolution, self_name: &str) {
    let lotted = t.entry_lotted || t.entry_point > 0;
    let lot = lotted.then(|| t.entry_point.max(0) as u16);
    match s.decisions.iter_mut().find(|d| d.name == name) {
        Some(d) => d.lot = lot,
        None => s.decisions.push(TreasureDecision {
            name: name.to_string(),
            lot,
        }),
    }
    if name == self_name {
        s.own_entry = if lot.is_some() {
            TreasureEntry::Lotted
        } else {
            TreasureEntry::Passed
        };
        s.own_lot = lot;
    }
}

/// Unverified lead: the client prints the roll a player cast; passes are silent. Under a Won verdict
/// EntryUniqueNo is a message selector too, with 0 meaning the local player.
fn announce_lot(
    t: &TrophySolution,
    event_tx: &EventSender,
    sysmes: &mut SysMesResolver,
    item: Option<&ItemForms>,
) {
    if !t.announces_lot() {
        return;
    }
    let mut params = SysMesParams::default();
    if let Some(item) = item {
        item.fill(&mut params, 0);
    }
    if t.judge == TrophyJudge::Won && t.entry_unique_no == 0 {
        emit(event_tx, sysmes, sysmes::treasure::YOU_CAST_LOTS, &params);
        return;
    }
    let points = t.entry_point.to_string();
    params.strings[3] = t.entry_name.as_deref();
    params.strings[2] = Some(&points);
    emit(event_tx, sysmes, sysmes::treasure::LOT, &params);
}

/// Composes one message and queues its lines behind [`CHAT_HOLD`].
fn emit_held(
    pool: &mut TreasurePool,
    now: Instant,
    sysmes: &mut SysMesResolver,
    index: usize,
    params: &SysMesParams,
) {
    let Some(line) = sysmes.table().and_then(|d| d.message(index, params)) else {
        return;
    };
    pool.hold_chat(now, chat_lines(&line));
}

fn emit(event_tx: &EventSender, sysmes: &mut SysMesResolver, index: usize, params: &SysMesParams) {
    let Some(line) = sysmes.table().and_then(|d| d.message(index, params)) else {
        return;
    };
    for chat in chat_lines(&line) {
        let _ = event_tx.send(AgentEvent::ChatLine { line: chat });
    }
}

/// One log line per composed line, each keeping its span colouring.
pub(super) fn chat_lines(line: &SysMesLine) -> Vec<ChatLine> {
    line.lines
        .iter()
        .map(|spans| {
            ChatLine::spanned(
                ChatChannel::GameMessage {
                    log_mode: line.log_mode,
                },
                spans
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
            )
        })
        .collect()
}

fn item_name(item_id: u16) -> String {
    ffxi_vocab::item_names::lookup(item_id)
        .map(str::to_string)
        .unwrap_or_else(|| format!("item #{item_id}"))
}

fn entry_to_state(e: TrophyEntryKind) -> TreasureEntry {
    match e {
        TrophyEntryKind::None => TreasureEntry::None,
        TrophyEntryKind::Passed => TreasureEntry::Passed,
        TrophyEntryKind::Lotted => TreasureEntry::Lotted,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held_line(text: &str) -> ChatLine {
        chat_lines(&line_with(text, "x"))
            .into_iter()
            .next()
            .expect("one line")
    }

    fn drain(rx: &mut tokio::sync::broadcast::Receiver<AgentEvent>) -> Vec<AgentEvent> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn pool_chat_waits_ten_seconds_after_its_packet() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut pool = TreasurePool::default();
        pool.hold_chat(start, vec![held_line("You find ")]);
        pool.release_chat(start + Duration::from_millis(9_999), &tx);
        assert!(drain(&mut rx).is_empty());
        pool.release_chat(start + CHAT_HOLD, &tx);
        assert!(matches!(drain(&mut rx)[..], [AgentEvent::ChatLine { .. }]));
        pool.release_chat(start + CHAT_HOLD * 2, &tx);
        assert!(drain(&mut rx).is_empty());
    }

    #[test]
    fn pool_chat_releases_in_arrival_order_each_on_its_own_clock() {
        let (tx, mut rx) = EventSender::channel(8);
        let start = Instant::now();
        let mut pool = TreasurePool::default();
        pool.hold_chat(start, vec![held_line("first ")]);
        pool.hold_chat(start + Duration::from_secs(4), vec![held_line("second ")]);
        pool.release_chat(start + CHAT_HOLD, &tx);
        assert_eq!(drain(&mut rx).len(), 1);
        pool.release_chat(start + Duration::from_secs(14), &tx);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn a_title_line_fills_the_format_with_the_name_and_title() {
        let text = TitleText {
            format: "%s's title: %s".into(),
            names: ffxi_dat::menu_text::MenuTextTable::from_entries(vec![
                "N/A".into(),
                String::new(),
                "New Adventurer".into(),
            ]),
        };
        let line = text.line("Daisy", 2).unwrap();
        assert_eq!(line.text, "Daisy's title: New Adventurer");
        assert_eq!(line.channel, ChatChannel::GameMessage { log_mode: None });
        assert!(text.line("Daisy", 1).is_none());
        assert!(text.line("Daisy", 3).is_none());
    }

    #[test]
    fn the_install_prints_the_reference_title_line() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        if !ffxi_dat::xistring::FORMAT_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!("SKIP: no measured format text for {}", root.profile());
            return;
        }
        let mut resolver = SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let line = resolver.title_line("Shadenative", 0xCE).unwrap();
        assert_eq!(line.text, "Shadenative's title: New Adventurer");
    }

    /// The reference printed "You find an x-potion in the Terminal Coffer."
    /// and "... obtains an x-potion." (lock bundle wn9a, block B8). The item
    /// DAT gives X-Potion the article "an", which the spelling alone does not.
    #[test]
    fn pool_lines_take_the_article_from_the_item_dat() {
        const X_POTION: u16 = 4120;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut resolver = SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let item = resolver.pool_item(X_POTION);
        let mut line = |index, slot: usize, name| {
            let mut params = SysMesParams::default();
            item.fill(&mut params, 0);
            params.strings[slot] = Some(name);
            let line = resolver.table()?.message(index, &params)?;
            Some(chat_lines(&line).remove(0).text)
        };
        assert_eq!(
            line(sysmes::treasure::FIND_IN, 1, "Terminal Coffer").as_deref(),
            Some("You find an x-potion in the Terminal Coffer.")
        );
        assert_eq!(
            line(sysmes::treasure::OBTAINS_ITEM, 2, "Shadecheck").as_deref(),
            Some("Shadecheck obtains an x-potion.")
        );
    }

    /// The reference printed both lines in mode 121 with the item name green.
    #[test]
    fn the_install_words_the_take_and_return_lines_as_observed() {
        use crate::delivery_box::{ParcelAction, ParcelLine};
        const APPLE_PIE: u16 = 4413;
        const ANTIDOTE: u16 = 4148;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut resolver = SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let parcel = |action, slot, item_no, quantity| ParcelLine {
            action,
            slot,
            item: crate::state::DeliveryItem {
                item_no,
                quantity,
                counterpart: Some("Shadecheck".into()),
                stat: ffxi_proto::map::pbx::stat::INCOMING,
                sale: None,
            },
        };
        let take = resolver
            .parcel_line(&parcel(ParcelAction::Take, 1, APPLE_PIE, 1))
            .expect("take line composes");
        assert_eq!(
            take[0].text,
            "You take the apple pie out of delivery slot 2."
        );
        assert_eq!(
            take[0].channel,
            ChatChannel::GameMessage {
                log_mode: Some(121)
            }
        );
        assert!(take[0]
            .spans
            .iter()
            .any(|s| s.kind == ChatSpanKind::Item && s.text == "apple pie"));
        let returned = resolver
            .parcel_line(&parcel(ParcelAction::Return, 2, ANTIDOTE, 1))
            .expect("return line composes");
        assert_eq!(
            returned[0].text,
            "You return the antidote in delivery slot 3 to its sender."
        );
        let gil = resolver
            .parcel_line(&parcel(
                ParcelAction::Take,
                2,
                ffxi_proto::map::GIL_ITEM_NO,
                300,
            ))
            .expect("gil take composes");
        assert_eq!(gil[0].text, "You take the 300 gil out of delivery slot 3.");
    }

    #[test]
    fn a_system_message_composes_from_the_game_table() {
        const NO_ITEM_MESSAGE: u16 = 39;
        const GYSAHL_GREENS: u32 = 4545;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut resolver = SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let line = resolver
            .system_message(
                &ffxi_proto::decode::SystemMessage {
                    para: GYSAHL_GREENS,
                    para2: 0,
                    message_id: NO_ITEM_MESSAGE,
                },
                "Shadecheck",
            )
            .expect("entry 39 composes")
            .remove(0);
        assert_eq!(line.text, "You don't have any bunches of gysahl greens.");
        assert!(line
            .spans
            .iter()
            .any(|s| s.kind == ChatSpanKind::Item && s.text == "bunches of gysahl greens"));
    }

    /// The assist channel notices as the reference printed them
    /// (docs/two-client-social-paired-observations-survey-5ef9-w55-20261203.json).
    /// Entry 318 names its three zones itself.
    #[test]
    fn the_assist_channel_notices_name_their_unit_and_zones() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut resolver = SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let mut text = |message_id| {
            resolver
                .system_message(
                    &ffxi_proto::decode::SystemMessage {
                        para: 0,
                        para2: 0,
                        message_id,
                    },
                    "Shadecheck",
                )
                .expect("entry composes")
                .iter()
                .map(|line| line.text.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            text(317),
            ["You will no longer be able to chat in this channel in 0 minutes."]
        );
        assert_eq!(text(318).len(), 1, "one entry with a line break");
        assert!(text(318).join("\n").ends_with(
            "following areas: \nNorthern San d'Oria, Bastok Mines, and Windurst Walls."
        ));
    }

    /// Reference texts from reference-v32-sysmodes with parameters 1 and 2.
    #[test]
    fn reference_system_messages_compose_with_their_lines_and_modes() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut resolver = SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let mut compose = |message_id| {
            resolver
                .system_message(
                    &ffxi_proto::decode::SystemMessage {
                        para: 1,
                        para2: 2,
                        message_id,
                    },
                    "Shadecheck",
                )
                .expect("entry composes")
        };
        let texts = |lines: &[ChatLine]| -> Vec<String> {
            lines.iter().map(|line| line.text.clone()).collect()
        };
        let logout = compose(7);
        assert_eq!(
            texts(&logout),
            ["Executing logout in 1 seconds.\nCancel healing to remain logged in."]
        );
        assert_eq!(
            logout[0].channel,
            ChatChannel::GameMessage {
                log_mode: Some(136)
            }
        );
        assert_eq!(texts(&compose(19)), ["Shadecheck obtains 1 gil."]);
        assert_eq!(texts(&compose(30)), ["Trade complete."]);
        assert_eq!(texts(&compose(46)), ["I'll look after your items, kupo!"]);
    }

    fn line_with(text: &str, item: &str) -> SysMesLine {
        SysMesLine {
            log_mode: Some(0x79),
            lines: vec![vec![
                sysmes::Span {
                    text: text.to_string(),
                    kind: SpanKind::Text,
                },
                sysmes::Span {
                    text: item.to_string(),
                    kind: SpanKind::Item,
                },
            ]],
            moogle_motion: None,
        }
    }

    #[test]
    fn composed_spans_survive_into_the_chat_line() {
        let lines = chat_lines(&line_with("You find a ", "Lizard Tail"));
        assert_eq!(lines.len(), 1);
        let l = &lines[0];
        assert_eq!(l.text, "You find a Lizard Tail", "text is the span join");
        assert_eq!(l.spans.len(), 2);
        assert_eq!(l.spans[1].kind, ChatSpanKind::Item);
    }

    #[test]
    fn a_two_line_message_becomes_two_chat_lines() {
        let composed = SysMesLine {
            log_mode: Some(0x7b),
            lines: vec![
                vec![sysmes::Span {
                    text: "first".into(),
                    kind: SpanKind::Text,
                }],
                vec![sysmes::Span {
                    text: "second".into(),
                    kind: SpanKind::Text,
                }],
            ],
            moogle_motion: None,
        };
        let lines = chat_lines(&composed);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "first");
        assert_eq!(lines[1].text, "second");
    }

    fn action(lotted: bool, point: i16) -> TrophySolution {
        TrophySolution {
            loot_unique_no: 0,
            entry_unique_no: 0,
            loot_act_index: 0,
            loot_point: 0,
            entry_act_index: 0,
            entry_lotted: lotted,
            entry_point: point,
            slot: 0,
            judge: TrophyJudge::Pending,
            loot_name: None,
            entry_name: None,
        }
    }

    #[test]
    fn a_roll_without_the_entry_flag_is_still_a_lot() {
        let mut s = TreasurePoolSlot::default();
        record_decision(&mut s, "Self", &action(false, 412), "Self");
        assert_eq!(s.own_entry, TreasureEntry::Lotted);
        assert_eq!(s.own_lot, Some(412));
        record_decision(&mut s, "Ally", &action(false, 0), "Self");
        assert_eq!(s.decisions[1].lot, None, "no points is a pass");
    }

    #[test]
    fn another_members_lot_leaves_the_local_entry_alone() {
        let mut s = TreasurePoolSlot::default();
        record_decision(&mut s, "Ally", &action(true, 546), "Self");
        assert_eq!(s.own_entry, TreasureEntry::None);
        record_decision(&mut s, "Self", &action(false, 0), "Self");
        assert_eq!(s.own_entry, TreasureEntry::Passed);
        assert_eq!(s.own_lot, None);
        // A pass after a lot replaces that member's earlier decision.
        record_decision(&mut s, "Ally", &action(false, 0), "Self");
        let decisions: Vec<_> = s
            .decisions
            .iter()
            .map(|d| (d.name.as_str(), d.lot))
            .collect();
        assert_eq!(decisions, [("Ally", None), ("Self", None)]);
    }

    #[test]
    fn an_unknown_item_id_still_names_something() {
        /// The value coincides with the event-id wildcard const; the point is
        /// the display fallback for an id with no name.
        const UNKNOWN_ITEM_NO_PINNED: u16 = 0xFFFE;
        assert_eq!(
            item_name(UNKNOWN_ITEM_NO_PINNED),
            format!("item #{UNKNOWN_ITEM_NO_PINNED}")
        );
    }
    #[test]
    fn the_seller_sale_notice_composes_from_the_game_table() {
        const FIRE_CRYSTAL: u16 = 4096;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut resolver = SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let one = resolver
            .bazaar_sale_line(FIRE_CRYSTAL, 1, "Surveynat")
            .expect("sale line composes")
            .remove(0);
        assert_eq!(one.text, "Surveynat bought a fire crystal.");
        assert_eq!(
            one.channel,
            ChatChannel::GameMessage {
                log_mode: Some(138)
            }
        );
        assert!(one
            .spans
            .iter()
            .any(|s| s.kind == ChatSpanKind::Item && s.text == "fire crystal"));
        let several = resolver
            .bazaar_sale_line(FIRE_CRYSTAL, 2, "Surveynat")
            .expect("plural sale line composes")
            .remove(0);
        assert_eq!(several.text, "Surveynat bought 2 fire crystals.");
    }
}
