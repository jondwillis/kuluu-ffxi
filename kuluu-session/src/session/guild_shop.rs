//! Guild merchant shops: s2c 0x086 opens the window or explains why it stays
//! shut, 0x083 and 0x085 pages carry the buy and sell lists, and 0x082 and
//! 0x084 answer a purchase and a sale. The wire layouts are the server's
//! interoperability contract (vendor/server/src/map/packets/s2c/0x082_guild_buy.h
//! through 0x086_guild_open.h); the window itself is the shared shop window.

use super::{treasure, ShopSession};
use crate::event_bus::EventSender;
use crate::state::{AgentEvent, ChatChannel, ChatLine, GuildShop, GuildWare, ShopState};
use ffxi_dat::sysmes;

/// GP_SERV_COMMAND_GUILD_OPEN_STAT values. Open raises the window; the other
/// two leave the merchant without one and print why.
const OPEN_STAT_OPEN: u8 = 0;
const OPEN_STAT_CLOSED: u8 = 1;
const OPEN_STAT_HOLIDAY: u8 = 2;
/// `Trade` of a purchase refused because it came too soon after the last one.
const TRADE_WAIT_LONGER: i8 = -3;
/// `Trade` of a purchase refused because the player may hold only one.
const TRADE_HOLDS_ONE: i8 = -5;

/// Rows one s2c 0x083 or 0x085 packet can carry.
const ROWS_PER_PAGE: usize = 30;
const ROW_LEN: usize = 8;
/// `Count` and `Stat` follow the 30 rows.
const LIST_BODY_LEN: usize = ROWS_PER_PAGE * ROW_LEN + 2;

/// Stat bit 7 marks the final page. The first page of a longer list is 0x40
/// and a middle page carries its own page number
/// (vendor/server/src/map/packets/s2c/0x083_guild_buylist.cpp). The reference
/// received a 68-row sell list as Stat 0x40, 0x01 and 0x82.
const STAT_LAST: u8 = 0x80;
const STAT_FIRST_OF_MANY: u8 = 0x40;

/// The chat mode both closed notices printed in on the reference.
const NOTICE_LOG_MODE: u8 = 121;

/// Hours in a Vana'diel day, one bit each in a closed guild's `Time`.
const VANA_HOURS: u32 = 24;

/// The two directions of a guild's trade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    /// The guild sells to the player: s2c 0x083 and 0x082.
    Buy,
    /// The guild buys from the player: s2c 0x085 and 0x084.
    Sell,
}

impl Side {
    fn list(self, guild: &mut GuildShop) -> (&mut Vec<GuildWare>, &mut bool) {
        match self {
            Side::Buy => (&mut guild.stock, &mut guild.complete),
            Side::Sell => (&mut guild.sell, &mut guild.sell_complete),
        }
    }
}

impl From<&GuildWare> for kuluu_snapshot::GuildWare {
    fn from(ware: &GuildWare) -> Self {
        Self {
            item_no: ware.item_no,
            count: ware.count,
            max: ware.max,
            price: ware.price,
        }
    }
}

/// One decoded s2c 0x083 or 0x085 packet.
#[derive(Debug, PartialEq)]
pub(super) struct GuildListPage {
    /// Position in the whole list of this page's first row.
    pub first_row: usize,
    pub last: bool,
    pub rows: Vec<GuildWare>,
}

/// GP_SERV_COMMAND_GUILD_OPEN: Stat u8, three padding bytes, Time u32.
/// `None` when the packet is too short.
pub(super) fn decode_guild_open(data: &[u8]) -> Option<(u8, u32)> {
    (data.len() >= 8).then(|| {
        (
            data[0],
            u32::from_le_bytes([data[4], data[5], data[6], data[7]]),
        )
    })
}

pub(super) fn decode_guild_list(data: &[u8]) -> Option<GuildListPage> {
    if data.len() < LIST_BODY_LEN {
        return None;
    }
    let count = usize::from(data[ROWS_PER_PAGE * ROW_LEN]).min(ROWS_PER_PAGE);
    let stat = data[ROWS_PER_PAGE * ROW_LEN + 1];
    let page = if stat == STAT_FIRST_OF_MANY {
        0
    } else {
        usize::from(stat & !STAT_LAST)
    };
    let rows = (0..count)
        .map(|i| {
            let row = &data[i * ROW_LEN..(i + 1) * ROW_LEN];
            GuildWare {
                item_no: u16::from_le_bytes([row[0], row[1]]),
                count: row[2],
                max: row[3],
                price: u32::from_le_bytes([row[4], row[5], row[6], row[7]]) & 0x7FFF_FFFF,
            }
        })
        .collect();
    Some(GuildListPage {
        first_row: page * ROWS_PER_PAGE,
        last: stat & STAT_LAST != 0,
        rows,
    })
}

/// GP_SERV_COMMAND_GUILD_BUY and GUILD_SELL: ItemNo u16, Count u8 (stock now),
/// Trade i8 (units moved; negative refuses).
pub(super) fn decode_guild_trade(data: &[u8]) -> Option<(u16, u8, i8)> {
    (data.len() >= 4).then(|| {
        (
            u16::from_le_bytes([data[0], data[1]]),
            data[2],
            data[3] as i8,
        )
    })
}

/// The merchant said it is open: the Buy/Sell window comes up, and a list is
/// asked for when the player picks its side. A closed or holiday status
/// leaves no window and prints the reason.
pub(super) fn open(
    shop: &mut ShopSession,
    data: &[u8],
    sysmes: &treasure::SysMesResolver,
    event_tx: &EventSender,
) {
    let Some((stat, time)) = decode_guild_open(data) else {
        return;
    };
    if stat == OPEN_STAT_OPEN {
        shop.pending_sell = None;
        shop.open = Some(ShopState {
            opened: true,
            vendor_id: shop.last_talk_target,
            guild: Some(GuildShop::default()),
            ..Default::default()
        });
        shop.publish(event_tx);
        return;
    }
    shop.close(event_tx);
    let lines = sysmes
        .dat_root()
        .and_then(|root| closed_notice(root, stat, time));
    for line in lines.into_iter().flatten() {
        let _ = event_tx.send(AgentEvent::ChatLine { line });
    }
}

/// The lines a closed guild prints, from the install's format strings.
/// `None` for an unknown status or an install whose entries are not described.
fn closed_notice(root: &ffxi_dat::DatRoot, stat: u8, time: u32) -> Option<Vec<ChatLine>> {
    use ffxi_dat::xistring::{
        format_text, XiStringTable, FORMAT_TEXT_CLIENTS, FORMAT_TEXT_FILE_ID, WEEKDAY_NAME_FILE_ID,
    };
    if !FORMAT_TEXT_CLIENTS.contains(&root.profile().name()) {
        return None;
    }
    let formats = XiStringTable::open(root, FORMAT_TEXT_FILE_ID)?;
    let text = match stat {
        OPEN_STAT_CLOSED => {
            let format = formats.text(format_text::GUILD_CLOSED_HOURS)?;
            (format.matches("%d").count() == 2).then_some(())?;
            match opening_hours(time) {
                Some((from, to)) => {
                    format
                        .replacen("%d", &from.to_string(), 1)
                        .replacen("%d", &to.to_string(), 1)
                }
                // Hours that are not one run have no observed wording; the
                // first line still says the shop is closed.
                None => format.lines().next()?.to_string(),
            }
        }
        OPEN_STAT_HOLIDAY => {
            let format = formats.text(format_text::GUILD_HOLIDAY)?;
            (format.matches("%s").count() == 1).then_some(())?;
            let day = XiStringTable::open(root, WEEKDAY_NAME_FILE_ID)?.text(time as usize)?;
            ffxi_dat::xistring::fill_text_fields(&format, &[&day])
        }
        _ => return None,
    };
    Some(
        text.lines()
            .map(|line| {
                ChatLine::plain(
                    ChatChannel::GameMessage {
                        log_mode: Some(NOTICE_LOG_MODE),
                    },
                    "",
                    line,
                )
            })
            .collect(),
    )
}

/// The opening and closing hour of a closed guild. `Time` sets one bit per
/// open Vana'diel hour: the reference read 0x0003FFF8, hours 3 through 17, as
/// "3 to 18". `None` unless the open hours form one run, which may wrap past
/// midnight.
fn opening_hours(mask: u32) -> Option<(u32, u32)> {
    let open = |hour: u32| mask & (1 << (hour % VANA_HOURS)) != 0;
    let starts: Vec<u32> = (0..VANA_HOURS)
        .filter(|&hour| open(hour) && !open(hour + VANA_HOURS - 1))
        .collect();
    let [from] = starts[..] else {
        return None;
    };
    let to = (from..from + VANA_HOURS).find(|&hour| !open(hour))? % VANA_HOURS;
    Some((from, to))
}

/// The player asked for one side's list: forget the last one so its pages
/// cannot mix with the new reply. False while no guild window is open.
pub(super) fn begin_listing(shop: &mut ShopSession, side: Side, event_tx: &EventSender) -> bool {
    let Some(guild) = shop.open.as_mut().and_then(|open| open.guild.as_mut()) else {
        return false;
    };
    let (list, complete) = side.list(guild);
    list.clear();
    *complete = false;
    shop.publish(event_tx);
    true
}

/// Fold one s2c 0x083 or 0x085 page into the open guild shop. A listing
/// starts over at its first page, so a stale list never outlives a refresh.
pub(super) fn list(shop: &mut ShopSession, side: Side, data: &[u8], event_tx: &EventSender) {
    let Some(page) = decode_guild_list(data) else {
        return;
    };
    let Some(guild) = shop.open.as_mut().and_then(|open| open.guild.as_mut()) else {
        return;
    };
    let (list, complete) = side.list(guild);
    list.truncate(page.first_row);
    list.extend(page.rows);
    *complete = page.last;
    shop.publish(event_tx);
}

/// What a receipt says: the count that changed hands, 0 for no trade, and the
/// notice beside it. A receipt without an item is a refusal, and a negative
/// `Trade` is the count of a trade that stopped early
/// (docs/charts/chat-client-side-lines.md).
fn receipt(side: Side, item_no: u16, trade: i8) -> (u32, Option<treasure::GuildNotice>) {
    use treasure::GuildNotice;
    let count = u32::from(trade.unsigned_abs());
    match (side, item_no, trade) {
        (Side::Buy, 0, TRADE_HOLDS_ONE) => (0, Some(GuildNotice::HoldsOne)),
        (Side::Buy, 0, TRADE_WAIT_LONGER) => (0, Some(GuildNotice::WaitLonger)),
        (_, 0, _) => (0, Some(GuildNotice::Refused)),
        (Side::Buy, _, 0) => (0, Some(GuildNotice::NothingBought)),
        (Side::Sell, _, 0) => (0, Some(GuildNotice::StockFull)),
        (_, _, 1..) => (count, None),
        (Side::Buy, _, _) => (count, Some(GuildNotice::OrderCutShort)),
        (Side::Sell, _, _) => (count, Some(GuildNotice::StockFilled)),
    }
}

/// The server's answer to a purchase or a sale. The ware's stock on that
/// side's list changes and the guild's trade line prints. The other side's
/// list keeps what it showed: the reference's buy list still read 11 after a
/// sale raised the stock to 12, until the player opened it again.
pub(super) fn traded(
    shop: &mut ShopSession,
    side: Side,
    data: &[u8],
    sysmes: &mut treasure::SysMesResolver,
    event_tx: &EventSender,
) {
    let Some((item_no, stock, trade)) = decode_guild_trade(data) else {
        return;
    };
    let Some(guild) = shop.open.as_mut().and_then(|open| open.guild.as_mut()) else {
        return;
    };
    let (quantity, notice) = receipt(side, item_no, trade);
    let mut lines = notice.map_or_else(Vec::new, |notice| sysmes.guild_notice(notice));
    if quantity == 0 {
        for line in lines {
            let _ = event_tx.send(AgentEvent::ChatLine { line });
        }
        return;
    }
    let (list, _) = side.list(guild);
    if let Some(ware) = list.iter_mut().find(|ware| ware.item_no == item_no) {
        ware.count = stock;
    }
    shop.publish(event_tx);
    let message = match side {
        Side::Buy => sysmes::guild::BUY,
        Side::Sell => sysmes::guild::SELL,
    };
    lines.extend(
        sysmes
            .trade_line(message, item_no, quantity)
            .into_iter()
            .flatten(),
    );
    for line in lines {
        let _ = event_tx.send(AgentEvent::ChatLine { line });
    }
}

/// Whether a sale may go out: the guild that `vendor_id` opened is still the
/// open window, its sell list names the item, and the count is one the
/// request can carry. The server checks the slot and the stock itself.
pub(super) fn sale_allowed(shop: &ShopSession, vendor_id: u32, item_no: u16, qty: u8) -> bool {
    let Some(open) = shop.open.as_ref() else {
        return false;
    };
    let Some(guild) = open.guild.as_ref() else {
        return false;
    };
    open.vendor_id == vendor_id
        && (1..=99).contains(&qty)
        && guild.sell.iter().any(|ware| ware.item_no == item_no)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list_body(rows: &[(u16, u8, u8, u32)], stat: u8) -> Vec<u8> {
        let mut body = vec![0u8; LIST_BODY_LEN];
        for (i, (item_no, count, max, price)) in rows.iter().enumerate() {
            let at = i * ROW_LEN;
            body[at..at + 2].copy_from_slice(&item_no.to_le_bytes());
            body[at + 2] = *count;
            body[at + 3] = *max;
            body[at + 4..at + 8].copy_from_slice(&price.to_le_bytes());
        }
        body[ROWS_PER_PAGE * ROW_LEN] = rows.len() as u8;
        body[ROWS_PER_PAGE * ROW_LEN + 1] = stat;
        body
    }

    #[test]
    fn a_single_page_list_decodes_rows_and_the_last_flag() {
        let page = decode_guild_list(&list_body(&[(848, 2, 12, 2_709), (850, 0, 6, 7_350)], 0x80))
            .expect("decoded");
        assert_eq!(page.first_row, 0);
        assert!(page.last);
        assert_eq!(
            page.rows,
            vec![
                GuildWare {
                    item_no: 848,
                    count: 2,
                    max: 12,
                    price: 2_709
                },
                GuildWare {
                    item_no: 850,
                    count: 0,
                    max: 6,
                    price: 7_350
                },
            ]
        );
    }

    #[test]
    fn page_numbers_place_later_pages_after_the_first() {
        let first = decode_guild_list(&list_body(&[(1, 1, 1, 1)], 0x40)).unwrap();
        let second = decode_guild_list(&list_body(&[(2, 1, 1, 1)], 0x81)).unwrap();
        assert_eq!((first.first_row, first.last), (0, false));
        assert_eq!((second.first_row, second.last), (30, true));
    }

    #[test]
    fn a_short_list_body_is_ignored() {
        assert_eq!(decode_guild_list(&[0u8; 10]), None);
    }

    #[test]
    fn the_open_status_and_time_come_from_the_body() {
        // The reference's closed-hours and holiday bodies.
        assert_eq!(
            decode_guild_open(&[1, 0, 0, 0, 0xF8, 0xFF, 0x03, 0]),
            Some((1, 0x0003_FFF8))
        );
        assert_eq!(decode_guild_open(&[2, 0, 0, 0, 4, 0, 0, 0]), Some((2, 4)));
        assert_eq!(decode_guild_open(&[0, 0]), None);
    }

    #[test]
    fn a_trade_reply_decodes_the_remaining_stock_and_the_refusal_code() {
        assert_eq!(decode_guild_trade(&[0x50, 0x03, 1, 1]), Some((848, 1, 1)));
        assert_eq!(decode_guild_trade(&[0, 0, 0, 0xFF]), Some((0, 0, -1)));
    }

    #[test]
    fn opening_hours_read_one_run_of_set_bits() {
        assert_eq!(opening_hours(0x0003_FFF8), Some((3, 18)));
        // A run that wraps past midnight: 20 through 3.
        assert_eq!(opening_hours(0x00F0_000F), Some((20, 4)));
        assert_eq!(opening_hours(0), None);
        assert_eq!(opening_hours(0b1010), None, "two runs");
        assert_eq!(opening_hours(0x00FF_FFFF), None, "never closes");
    }

    fn session_with_open_guild() -> (
        ShopSession,
        EventSender,
        tokio::sync::broadcast::Receiver<AgentEvent>,
    ) {
        let (tx, rx) = EventSender::channel(64);
        let mut shop = ShopSession {
            last_talk_target: 0x0100_0007,
            ..Default::default()
        };
        let sysmes = treasure::SysMesResolver::new(None);
        open(&mut shop, &[0, 0, 0, 0, 0, 0, 0, 0], &sysmes, &tx);
        (shop, tx, rx)
    }

    fn guild(shop: &ShopSession) -> &GuildShop {
        shop.open.as_ref().and_then(|s| s.guild.as_ref()).unwrap()
    }

    #[test]
    fn an_open_status_raises_the_window_and_other_statuses_take_it_down() {
        let (mut shop, tx, _rx) = session_with_open_guild();
        let window = shop.open.as_ref().expect("open");
        assert!(window.opened && window.guild.is_some());
        assert_eq!(window.vendor_id, 0x0100_0007);
        let sysmes = treasure::SysMesResolver::new(None);
        open(&mut shop, &[1, 0, 0, 0, 0xF8, 0xFF, 0x03, 0], &sysmes, &tx);
        assert!(shop.open.is_none(), "a closed guild has no window");
    }

    #[test]
    fn a_refreshed_list_replaces_the_stock_and_a_purchase_lowers_one_count() {
        let (mut shop, tx, _rx) = session_with_open_guild();
        list(
            &mut shop,
            Side::Buy,
            &list_body(&[(848, 2, 12, 2_709), (849, 3, 6, 5_250)], 0x80),
            &tx,
        );
        list(
            &mut shop,
            Side::Buy,
            &list_body(&[(848, 2, 12, 2_709)], 0x80),
            &tx,
        );
        assert_eq!(guild(&shop).stock.len(), 1, "the refresh starts over");

        let mut sysmes = treasure::SysMesResolver::new(None);
        traded(&mut shop, Side::Buy, &[0x50, 0x03, 1, 1], &mut sysmes, &tx);
        assert_eq!(guild(&shop).stock[0].count, 1);

        traded(&mut shop, Side::Buy, &[0, 0, 0, 0xFF], &mut sysmes, &tx);
        assert_eq!(guild(&shop).stock[0].count, 1, "a refusal changes nothing");
    }

    #[test]
    fn a_receipt_names_the_count_and_the_notice_of_each_side() {
        use treasure::GuildNotice as Notice;
        for (side, item_no, trade, expected) in [
            (Side::Buy, 0, -1, (0, Some(Notice::Refused))),
            (Side::Buy, 0, -3, (0, Some(Notice::WaitLonger))),
            (Side::Buy, 0, -5, (0, Some(Notice::HoldsOne))),
            (Side::Sell, 0, -3, (0, Some(Notice::Refused))),
            (Side::Sell, 0, -4, (0, Some(Notice::Refused))),
            (Side::Buy, 848, 0, (0, Some(Notice::NothingBought))),
            (Side::Sell, 848, 0, (0, Some(Notice::StockFull))),
            (Side::Buy, 848, 3, (3, None)),
            (Side::Buy, 848, -3, (3, Some(Notice::OrderCutShort))),
            (Side::Sell, 848, -1, (1, Some(Notice::StockFilled))),
        ] {
            assert_eq!(receipt(side, item_no, trade), expected, "{item_no} {trade}");
        }
    }

    /// The local server answers a purchase it refuses with no item and `Trade` -1.
    #[test]
    fn a_refused_purchase_prints_the_refusal_in_chat() {
        let (mut shop, tx, mut rx) = session_with_open_guild();
        while rx.try_recv().is_ok() {}
        let mut sysmes = treasure::SysMesResolver::new(None);
        traded(&mut shop, Side::Buy, &[0, 0, 0, 0xFF], &mut sysmes, &tx);
        let mut texts = Vec::new();
        while let Ok(event) = rx.try_recv() {
            if let AgentEvent::ChatLine { line } = event {
                texts.push(line.text);
            }
        }
        assert_eq!(texts, ["You were unable to carry out that transaction."]);
    }

    /// The refusal table holds the same words as the built-in lines.
    #[test]
    fn the_install_holds_every_guild_notice() {
        use treasure::GuildNotice as Notice;
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut install = treasure::SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let mut built_in = treasure::SysMesResolver::new(None);
        for notice in [
            Notice::NothingBought,
            Notice::StockFull,
            Notice::OrderCutShort,
            Notice::StockFilled,
            Notice::WaitLonger,
            Notice::Refused,
            Notice::HoldsOne,
        ] {
            let texts = |lines: Vec<ChatLine>| -> Vec<String> {
                lines.into_iter().map(|line| line.text).collect()
            };
            assert_eq!(
                texts(install.guild_notice(notice)),
                texts(built_in.guild_notice(notice)),
                "{notice:?}"
            );
        }
    }

    /// The reference's 68-row sell list arrived as 30, 30 and 8 rows.
    #[test]
    fn sell_pages_assemble_in_order_and_complete_on_the_last() {
        let (mut shop, tx, _rx) = session_with_open_guild();
        let rows = |base: u16, n: u16| -> Vec<(u16, u8, u8, u32)> {
            (0..n).map(|i| (base + i, 0, 120, 100)).collect()
        };
        assert!(begin_listing(&mut shop, Side::Sell, &tx));
        list(
            &mut shop,
            Side::Sell,
            &list_body(&rows(1_000, 30), 0x40),
            &tx,
        );
        assert!(!guild(&shop).sell_complete);
        list(
            &mut shop,
            Side::Sell,
            &list_body(&rows(2_000, 30), 0x01),
            &tx,
        );
        list(
            &mut shop,
            Side::Sell,
            &list_body(&rows(3_000, 8), 0x82),
            &tx,
        );
        let sell = &guild(&shop).sell;
        assert_eq!(sell.len(), 68);
        assert_eq!(
            (sell[0].item_no, sell[30].item_no, sell[67].item_no),
            (1_000, 2_000, 3_007)
        );
        assert!(guild(&shop).sell_complete);
        assert!(guild(&shop).stock.is_empty(), "the buy list is untouched");

        // A new request forgets the old pages before the reply lands.
        assert!(begin_listing(&mut shop, Side::Sell, &tx));
        assert!(guild(&shop).sell.is_empty() && !guild(&shop).sell_complete);
        list(
            &mut shop,
            Side::Sell,
            &list_body(&rows(4_000, 2), 0x80),
            &tx,
        );
        assert_eq!(guild(&shop).sell.len(), 2, "a replacement starts over");
    }

    #[test]
    fn a_sale_updates_the_sell_list_and_leaves_the_buy_list() {
        let (mut shop, tx, _rx) = session_with_open_guild();
        list(
            &mut shop,
            Side::Buy,
            &list_body(&[(858, 11, 12, 2_709)], 0x80),
            &tx,
        );
        list(
            &mut shop,
            Side::Sell,
            &list_body(&[(858, 11, 120, 187)], 0x80),
            &tx,
        );
        let mut sysmes = treasure::SysMesResolver::new(None);
        // The reference's 0x084 for one wolf hide: stock 12, Trade 1.
        traded(
            &mut shop,
            Side::Sell,
            &[0x5A, 0x03, 12, 1],
            &mut sysmes,
            &tx,
        );
        assert_eq!(guild(&shop).sell[0].count, 12);
        assert_eq!(guild(&shop).stock[0].count, 11);
    }

    #[test]
    fn a_sale_needs_the_same_open_guild_and_a_listed_item() {
        let (mut shop, tx, _rx) = session_with_open_guild();
        list(
            &mut shop,
            Side::Sell,
            &list_body(&[(858, 11, 120, 187)], 0x80),
            &tx,
        );
        let vendor = 0x0100_0007;
        assert!(sale_allowed(&shop, vendor, 858, 1));
        assert!(!sale_allowed(&shop, vendor + 1, 858, 1), "another merchant");
        assert!(!sale_allowed(&shop, vendor, 857, 1), "not on the sell list");
        assert!(!sale_allowed(&shop, vendor, 858, 0), "nothing to sell");
        assert!(
            !sale_allowed(&shop, vendor, 858, 100),
            "past the request's count"
        );
        shop.close(&tx);
        assert!(!sale_allowed(&shop, vendor, 858, 1), "the window closed");
        assert!(!begin_listing(&mut shop, Side::Sell, &tx));
    }

    /// The reference printed these lines for the 0x086 bodies it received.
    #[test]
    fn the_install_prints_the_reference_closed_notices() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        if !ffxi_dat::xistring::FORMAT_TEXT_CLIENTS.contains(&root.profile().name()) {
            eprintln!("SKIP: format text entries are described for retail installs only");
            return;
        }
        let texts = |stat, time| -> Vec<String> {
            closed_notice(&root, stat, time)
                .expect("notice")
                .into_iter()
                .map(|line| line.text)
                .collect()
        };
        assert_eq!(
            texts(1, 0x0003_FFF8),
            ["The shop is closed.", "This shop's hours are 3 to 18."]
        );
        assert_eq!(
            texts(2, 4),
            [
                "The shop is closed.",
                "Iceday is this shop's weekly holiday."
            ]
        );
        let line = closed_notice(&root, 2, 4).unwrap().remove(0);
        assert_eq!(
            line.channel,
            ChatChannel::GameMessage {
                log_mode: Some(121)
            }
        );
    }

    #[test]
    fn the_install_prints_the_reference_guild_trade_lines() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut sysmes = treasure::SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let mut text = |message, count| {
            sysmes
                .trade_line(message, 858, count)
                .expect("line")
                .remove(0)
                .text
        };
        assert_eq!(
            text(sysmes::guild::BUY, 1),
            "You buy a wolf hide from the guild."
        );
        assert_eq!(
            text(sysmes::guild::BUY, 12),
            "You buy 12 wolf hides from the guild."
        );
        assert_eq!(
            text(sysmes::guild::SELL, 1),
            "You sell a wolf hide to the guild."
        );
    }

    #[test]
    fn a_sale_that_filled_the_stock_prints_both_notices_and_one_item() {
        let Some(root) = ffxi_dat::archive::open_test_install() else {
            return;
        };
        let mut sysmes = treasure::SysMesResolver::new(Some(std::sync::Arc::new(root)));
        let lines: Vec<String> = sysmes
            .guild_notice(treasure::GuildNotice::StockFilled)
            .into_iter()
            .chain(sysmes.guild_notice(treasure::GuildNotice::Refused))
            .map(|line| line.text)
            .collect();
        assert_eq!(
            lines,
            [
                "The guild could not purchase the full amount.",
                "Its stock of that item became full.",
                "You were unable to carry out that transaction.",
            ]
        );
    }
}
