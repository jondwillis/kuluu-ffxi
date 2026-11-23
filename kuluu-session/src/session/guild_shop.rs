//! Guild merchant shops: s2c 0x086 opens the window, 0x083 pages carry the
//! stock and 0x082 answers a purchase. The wire layouts are the server's
//! interoperability contract (vendor/server/src/map/packets/s2c/0x082_guild_buy.h
//! through 0x086_guild_open.h); the window itself is the shared shop window.

use super::{treasure, ShopSession};
use crate::event_bus::EventSender;
use crate::state::{AgentEvent, GuildShop, GuildWare, ShopState};

/// GP_SERV_COMMAND_GUILD_OPEN_STAT::Open; the other values (closed, holiday)
/// leave the merchant without a window.
const OPEN_STAT_OPEN: u8 = 0;

/// Rows one s2c 0x083 packet can carry.
const ROWS_PER_PAGE: usize = 30;
const ROW_LEN: usize = 8;
/// `Count` and `Stat` follow the 30 rows.
const LIST_BODY_LEN: usize = ROWS_PER_PAGE * ROW_LEN + 2;

/// Stat bit 7 marks the final page. The first page of a longer list is 0x40
/// and a middle page carries its own page number
/// (vendor/server/src/map/packets/s2c/0x083_guild_buylist.cpp).
const STAT_LAST: u8 = 0x80;
const STAT_FIRST_OF_MANY: u8 = 0x40;

/// One decoded s2c 0x083 packet.
#[derive(Debug, PartialEq)]
pub(super) struct GuildListPage {
    /// Position in the whole list of this page's first row.
    pub first_row: usize,
    pub last: bool,
    pub rows: Vec<GuildWare>,
}

/// GP_SERV_COMMAND_GUILD_OPEN Stat. `None` when the packet is too short.
pub(super) fn decode_guild_open(data: &[u8]) -> Option<u8> {
    (data.len() >= 8).then(|| data[0])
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

/// GP_SERV_COMMAND_GUILD_BUY: ItemNo u16, Count u8 (stock now), Trade i8
/// (units bought; negative refuses).
pub(super) fn decode_guild_buy(data: &[u8]) -> Option<(u16, u8, i8)> {
    (data.len() >= 4).then(|| {
        (
            u16::from_le_bytes([data[0], data[1]]),
            data[2],
            data[3] as i8,
        )
    })
}

/// The merchant said it is open: the Buy/Sell window comes up, and the stock
/// is asked for when the player picks Buy. Any other status leaves no window.
pub(super) fn open(shop: &mut ShopSession, data: &[u8], event_tx: &EventSender) {
    match decode_guild_open(data) {
        Some(OPEN_STAT_OPEN) => {
            shop.pending_sell = None;
            shop.open = Some(ShopState {
                opened: true,
                vendor_id: shop.last_talk_target,
                guild: Some(GuildShop::default()),
                ..Default::default()
            });
            shop.publish(event_tx);
        }
        Some(_) => shop.close(event_tx),
        None => {}
    }
}

/// Fold one s2c 0x083 page into the open guild shop. A listing starts over at
/// its first page, so a stale stock never outlives a refresh.
pub(super) fn buy_list(shop: &mut ShopSession, data: &[u8], event_tx: &EventSender) {
    let Some(page) = decode_guild_list(data) else {
        return;
    };
    let Some(guild) = shop.open.as_mut().and_then(|open| open.guild.as_mut()) else {
        return;
    };
    guild.stock.truncate(page.first_row);
    guild.stock.extend(page.rows);
    guild.complete = page.last;
    shop.publish(event_tx);
}

/// The server's answer to a purchase: the ware's stock changes and the
/// purchase line prints, as the regular shop does on its own reply.
pub(super) fn bought(
    shop: &mut ShopSession,
    data: &[u8],
    sysmes: &mut treasure::SysMesResolver,
    event_tx: &EventSender,
) {
    let Some((item_no, stock, trade)) = decode_guild_buy(data) else {
        return;
    };
    let Some(guild) = shop.open.as_mut().and_then(|open| open.guild.as_mut()) else {
        return;
    };
    if trade <= 0 {
        return;
    }
    if let Some(ware) = guild.stock.iter_mut().find(|ware| ware.item_no == item_no) {
        ware.count = stock;
    }
    shop.publish(event_tx);
    for line in sysmes
        .shop_buy_line(item_no, u32::from(trade as u8))
        .into_iter()
        .flatten()
    {
        let _ = event_tx.send(AgentEvent::ChatLine { line });
    }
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
    fn the_open_status_comes_from_the_first_byte() {
        assert_eq!(decode_guild_open(&[1, 0, 0, 0, 0, 0, 0, 0]), Some(1));
        assert_eq!(decode_guild_open(&[0, 0]), None);
    }

    #[test]
    fn a_purchase_reply_decodes_the_remaining_stock_and_the_refusal_code() {
        assert_eq!(decode_guild_buy(&[0x50, 0x03, 1, 1]), Some((848, 1, 1)));
        assert_eq!(decode_guild_buy(&[0, 0, 0, 0xFF]), Some((0, 0, -1)));
    }

    fn session_with_open_guild() -> (
        ShopSession,
        EventSender,
        tokio::sync::broadcast::Receiver<AgentEvent>,
    ) {
        let (tx, rx) = EventSender::channel(16);
        let mut shop = ShopSession {
            last_talk_target: 0x0100_0007,
            ..Default::default()
        };
        open(&mut shop, &[0, 0, 0, 0, 0, 0, 0, 0], &tx);
        (shop, tx, rx)
    }

    #[test]
    fn an_open_status_raises_the_window_and_other_statuses_take_it_down() {
        let (mut shop, tx, _rx) = session_with_open_guild();
        let window = shop.open.as_ref().expect("open");
        assert!(window.opened && window.guild.is_some());
        assert_eq!(window.vendor_id, 0x0100_0007);
        open(&mut shop, &[1, 0, 0, 0, 0, 0, 0, 0], &tx);
        assert!(shop.open.is_none(), "a closed guild has no window");
    }

    #[test]
    fn a_refreshed_list_replaces_the_stock_and_a_purchase_lowers_one_count() {
        let (mut shop, tx, _rx) = session_with_open_guild();
        buy_list(
            &mut shop,
            &list_body(&[(848, 2, 12, 2_709), (849, 3, 6, 5_250)], 0x80),
            &tx,
        );
        buy_list(&mut shop, &list_body(&[(848, 2, 12, 2_709)], 0x80), &tx);
        let guild = shop.open.as_ref().and_then(|s| s.guild.as_ref()).unwrap();
        assert_eq!(guild.stock.len(), 1, "the refresh starts over");

        let mut sysmes = treasure::SysMesResolver::new(None);
        bought(&mut shop, &[0x50, 0x03, 1, 1], &mut sysmes, &tx);
        let guild = shop.open.as_ref().and_then(|s| s.guild.as_ref()).unwrap();
        assert_eq!(guild.stock[0].count, 1);

        bought(&mut shop, &[0x50, 0x03, 0, 0xFF], &mut sysmes, &tx);
        let guild = shop.open.as_ref().and_then(|s| s.guild.as_ref()).unwrap();
        assert_eq!(guild.stock[0].count, 1, "a refusal changes nothing");
    }
}
