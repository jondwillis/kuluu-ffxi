//! Server-to-client `shop` packet handlers.

use super::super::*;
use ffxi_proto::map::s2c;

/// Opcodes this module owns.
pub(super) const OPCODES: &[u16] = &[
    s2c::SHOP_LIST,
    s2c::SHOP_SELL,
    s2c::SHOP_BUY,
    s2c::GUILD_OPEN,
    s2c::GUILD_BUYLIST,
    s2c::GUILD_SELLLIST,
    s2c::GUILD_BUY,
    s2c::GUILD_SELL,
    s2c::SHOP_OPEN,
];

/// Handles one sub-packet. Returns false when the opcode is not one of [`OPCODES`].
pub(super) fn handle(
    sub: &framing::SubPacket<'_>,
    ctx: &mut MapConnectionContext,
    _autotranslate_names: &ffxi_dat::autotranslate_names::InstalledNames,
    _chat_receipts: &mut ChatReceiptScope,
) -> bool {
    let MapConnectionContext {
        event_tx,
        sysmes_resolver: sysmes,
        shop_session: shop,
        ..
    } = ctx;
    match sub.opcode {
        s2c::SHOP_LIST => {
            if let Some(page) = decode_shop_list(sub.data) {
                // A list without a preceding SHOP_OPEN still opens the window:
                // LSB always pairs them (lua_base_entity.cpp sendMenu case 2),
                // but the list alone is what has the stock.
                let open = shop.open.get_or_insert_with(|| ShopState {
                    opened: true,
                    vendor_id: shop.last_talk_target,
                    ..Default::default()
                });
                merge_shop_page(open, page);
                shop.publish(event_tx);
            }
        }
        s2c::SHOP_SELL => {
            if let Some((price, item_index, count)) = decode_shop_sell(sub.data) {
                let Some(request) = shop.appraisal_request(item_index) else {
                    return true;
                };
                let item_no = request.item_no;
                let count = if count == 0 { request.quantity } else { count };
                let _ = event_tx.send(AgentEvent::ShopSellAppraisal {
                    price,
                    item_index,
                    count,
                    item_no,
                });
                if let Some(open) = shop.open.as_mut() {
                    open.pending_sale = Some(crate::state::ShopSale {
                        item_index,
                        item_no,
                        unit_price: price,
                        count,
                    });
                }
                shop.publish(event_tx);
            }
        }
        s2c::SHOP_BUY => {
            // The reference prints the purchase line on this reply; the
            // server sends no message packet for a purchase.
            let lines = decode_shop_buy(sub.data).and_then(|(index, count)| {
                let item_no = shop
                    .open
                    .as_ref()?
                    .items
                    .iter()
                    .find(|item| u16::from(item.shop_index) == index)?
                    .item_no;
                sysmes.trade_line(sysmes::shop::BUY, item_no, count)
            });
            for line in lines.into_iter().flatten() {
                let _ = event_tx.send(AgentEvent::ChatLine { line });
            }
        }
        s2c::GUILD_OPEN => guild_shop::open(shop, sub.data, sysmes, event_tx),
        s2c::GUILD_BUYLIST => guild_shop::list(shop, guild_shop::Side::Buy, sub.data, event_tx),
        s2c::GUILD_SELLLIST => guild_shop::list(shop, guild_shop::Side::Sell, sub.data, event_tx),
        s2c::GUILD_BUY => {
            guild_shop::traded(shop, guild_shop::Side::Buy, sub.data, sysmes, event_tx)
        }
        s2c::GUILD_SELL => {
            guild_shop::traded(shop, guild_shop::Side::Sell, sub.data, sysmes, event_tx)
        }
        s2c::SHOP_OPEN => {
            if let Some(expected_items) = decode_shop_open(sub.data) {
                shop.open = Some(ShopState {
                    opened: true,
                    expected_items,
                    vendor_id: shop.last_talk_target,
                    ..Default::default()
                });
                shop.pending_sell = None;
                shop.publish(event_tx);
            }
        }
        _ => return false,
    }
    true
}
