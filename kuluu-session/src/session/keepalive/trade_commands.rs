//! Agent commands for shops, bazaars, the auction house and trades.

use super::*;

impl Keepalive<'_> {
    /// NPC and guild shop purchases and sales.
    pub(super) async fn shop_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::GuildShopList { sell } => {
                let side = if sell {
                    guild_shop::Side::Sell
                } else {
                    guild_shop::Side::Buy
                };
                if guild_shop::begin_listing(&mut self.ctx.shop_session, side, &self.event_tx) {
                    let payload = build_subpacket_guild_list_req(self.sub_seq, sell);
                    self.sub_seq = self.sub_seq.wrapping_add(1);
                    if let Err(e) = self
                        .map
                        .send_encrypted(
                            &payload,
                            datagram_header_id(self.sub_seq),
                            self.server_last_seq,
                        )
                        .await
                    {
                        tracing::warn!(error = %e, "guild_shop_list send failed");
                    }
                }
            }
            AgentCommand::GuildSell {
                vendor_id,
                item_no,
                item_index,
                qty,
            } => {
                if guild_shop::sale_allowed(&self.ctx.shop_session, vendor_id, item_no, qty) {
                    let payload =
                        build_subpacket_guild_sell(self.sub_seq, item_no, item_index, qty);
                    self.sub_seq = self.sub_seq.wrapping_add(1);
                    if let Err(e) = self
                        .map
                        .send_encrypted(
                            &payload,
                            datagram_header_id(self.sub_seq),
                            self.server_last_seq,
                        )
                        .await
                    {
                        tracing::warn!(error = %e, "guild_sell send failed");
                    }
                } else {
                    tracing::warn!(item_no, item_index, qty, "guild sale dropped: stale");
                }
            }
            AgentCommand::ShopBuy {
                shop_no,
                shop_index,
                qty,
            } => {
                // A guild window buys by item number through its own
                // request; the row index names a ware of its listing.
                let payload = match self
                    .ctx
                    .shop_session
                    .open
                    .as_ref()
                    .and_then(|open| open.guild.as_ref())
                {
                    Some(guild) => {
                        // A row the listing no longer holds sends item 0, which
                        // the server rejects as an invalid item.
                        let item_no = guild
                            .stock
                            .get(usize::from(shop_index))
                            .map_or(0, |ware| ware.item_no);
                        build_subpacket_guild_buy(self.sub_seq, item_no, qty.clamp(1, 99) as u8)
                    }
                    None => build_subpacket_shop_buy(self.sub_seq, qty, shop_no, shop_index),
                };
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "shop_buy send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("buy send: {e}"),
                    });
                }
            }
            AgentCommand::ShopSellCancel => {
                self.ctx.shop_session.retire_appraisals();
                self.ctx.shop_session.publish(&self.event_tx);
            }
            AgentCommand::CloseShop => {
                self.ctx.shop_session.close(&self.event_tx);
            }
            AgentCommand::ShopSellReq {
                qty,
                item_no,
                item_index,
            } => {
                self.ctx.shop_session.retire_appraisals();
                self.ctx.shop_session.pending_sell = Some(PendingShopAppraisal {
                    item_no,
                    quantity: qty,
                    item_index,
                });
                self.ctx.shop_session.publish(&self.event_tx);
                let payload = build_subpacket_shop_sell_req(self.sub_seq, qty, item_no, item_index);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "shop_sell_req send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("sell appraise send: {e}"),
                    });
                }
            }
            AgentCommand::ShopSellConfirm {
                qty,
                item_no,
                item_index,
            } => {
                // SHOP_SELL_SET is validated against the *immediately*
                // preceding c2s packet — `m_LastPacketType`, stamped per
                // accepted packet in vendor/server/src/map/packet_system.cpp
                // ValidatedPacketHandler — so a position update between
                // the request and the confirm gets the sale refused. The
                // reference sent both packets together for a sale of two
                // (docs/shop-transaction-observations.json), so both ride
                // one datagram, whose header carries the last subpacket's
                // sync.
                let mut payload =
                    build_subpacket_shop_sell_req(self.sub_seq, qty, item_no, item_index);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                payload.extend_from_slice(&build_subpacket_shop_sell_set(self.sub_seq));
                self.sub_seq = self.sub_seq.wrapping_add(1);
                // The sale ends the quote. The 0x03D that answers this
                // request then finds no pending request and is dropped.
                self.ctx.shop_session.retire_appraisals();
                self.ctx.shop_session.publish(&self.event_tx);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "shop_sell_set send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("sell confirm send: {e}"),
                    });
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Bazaar browsing, purchase and pricing.
    pub(super) async fn bazaar_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::OpenBazaar {
                target_id,
                target_index,
            } => {
                // LSB rejects a BAZAAR_LIST while we still hold a
                // BazaarID, and its BAZAAR_EXIT handler clears that id
                // unconditionally (0x104_bazaar_exit.cpp GP_CLI_COMMAND_BAZAAR_EXIT::process), so leaving
                // first makes re-browsing safe even from a stale view.
                let exit = build_subpacket_bazaar_exit(self.sub_seq);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                let mut sent = self
                    .map
                    .send_encrypted(
                        &exit,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await;
                if sent.is_ok() {
                    let payload =
                        build_subpacket_bazaar_list(self.sub_seq, target_id, target_index);
                    self.sub_seq = self.sub_seq.wrapping_add(1);
                    sent = self
                        .map
                        .send_encrypted(
                            &payload,
                            datagram_header_id(self.sub_seq),
                            self.server_last_seq,
                        )
                        .await;
                }
                match sent {
                    Ok(()) => {
                        let _ = self.event_tx.send(AgentEvent::BazaarOpened {
                            seller_id: target_id,
                            seller_index: target_index,
                            seller_name: self
                                .ctx
                                .name_cache
                                .get(&target_id)
                                .cloned()
                                .unwrap_or_default(),
                        });
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "bazaar_list send failed");
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("bazaar open send: {e}"),
                        });
                    }
                }
            }
            AgentCommand::BuyBazaarItem { index, quantity } => {
                let payload = build_subpacket_bazaar_buy(self.sub_seq, index, quantity);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "bazaar_buy send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("bazaar buy send: {e}"),
                    });
                }
            }
            AgentCommand::CloseBazaar => {
                let payload = build_subpacket_bazaar_exit(self.sub_seq);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "bazaar_exit send failed");
                }
                let _ = self
                    .event_tx
                    .send(AgentEvent::BazaarClosed { server: false });
            }
            own @ (AgentCommand::BeginBazaarPricing
            | AgentCommand::SetBazaarPrice { .. }
            | AgentCommand::OpenOwnBazaar
            | AgentCommand::SetBazaarMessage { .. }) => {
                let payload = match &own {
                    AgentCommand::BeginBazaarPricing => build_subpacket_bazaar_close(self.sub_seq),
                    AgentCommand::SetBazaarPrice { index, price } => {
                        build_subpacket_bazaar_itemset(self.sub_seq, *index, *price)
                    }
                    AgentCommand::SetBazaarMessage { message } => build_subpacket_bazaar_message(
                        self.sub_seq,
                        &ffxi_proto::text::encode_within(
                            message,
                            super::super::codec::BAZAAR_MESSAGE_FIELD_LEN,
                        )
                        .0,
                    ),
                    _ => build_subpacket_bazaar_open(self.sub_seq),
                };
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, ?own, "own bazaar send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("own bazaar send: {e}"),
                    });
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// Auction house browsing, bids and sales.
    pub(super) async fn auction_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::AhBrowse { category, sorts } => {
                spawn_ah_search(
                    &self.ah_search_inflight,
                    &self.event_tx,
                    self.search_endpoint.clone(),
                    AhSearchQuery::Browse { category, sorts },
                );
            }
            AgentCommand::AhHistory { item_id, stack } => {
                spawn_ah_search(
                    &self.ah_search_inflight,
                    &self.event_tx,
                    self.search_endpoint.clone(),
                    AhSearchQuery::History { item_id, stack },
                );
            }
            AgentCommand::AhBid {
                item_id,
                stack,
                price,
            } => {
                // LSB's PacketValidator drops the whole 0x04E when
                // BidPrice is outside 1..=999_999_999 — no reply ever
                // comes back, so reject it here instead.
                if !auc_price_valid(price, &self.event_tx) {
                    return Ok(Flow::Continue);
                }
                if let Some(entry) = self.auction.second_bid_refusal() {
                    let table = crate::delivery_box::RefusalTable::Errors;
                    if let Some(line) = self.ctx.sysmes_resolver.table_line(table, entry) {
                        let _ = self.event_tx.send(AgentEvent::ChatLine { line });
                    }
                    return Ok(Flow::Continue);
                }
                let payload = build_subpacket_auc_bid(
                    self.sub_seq,
                    price,
                    item_id,
                    crate::auction::stacks_wire(stack),
                    crate::auction::AUCTION_BID_WORK_INDEX,
                );
                self.sub_seq = self.sub_seq.wrapping_add(1);
                match self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    Ok(()) => {
                        self.auction.bid_sent();
                        let _ = self.event_tx.send(AgentEvent::AuctionOpStarted {
                            op: crate::state::AuctionBusy::PlacingBid,
                        });
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "auc bid send failed");
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("auction bid send: {e}"),
                        });
                    }
                }
            }
            AgentCommand::AhSell {
                inventory_slot,
                stack,
                price,
            } => match self.inv_mirror.get(&inventory_slot) {
                // Commission shares BidPrice's validator range; see AhBid.
                Some(_) if !auc_price_valid(price, &self.event_tx) => {}
                Some(&(item_no, _, _)) => match self.auction.request_sell(
                    inventory_slot,
                    item_no,
                    stack,
                    price,
                    std::time::Instant::now(),
                ) {
                    Ok(sell) => {
                        let _ = self.event_tx.send(AgentEvent::AuctionSellRequested);
                        let payload = build_subpacket_auc_ask_commit(
                            self.sub_seq,
                            sell.price,
                            sell.inventory_slot as u16,
                            sell.item_no,
                            crate::auction::stacks_wire(sell.stack),
                        );
                        self.sub_seq = self.sub_seq.wrapping_add(1);
                        if let Err(e) = self
                            .map
                            .send_encrypted(
                                &payload,
                                datagram_header_id(self.sub_seq),
                                self.server_last_seq,
                            )
                            .await
                        {
                            tracing::warn!(error = %e, "auc ask_commit send failed");
                            let _ = self.event_tx.send(AgentEvent::Error {
                                message: format!("auction sell send: {e}"),
                            });
                        }
                    }
                    Err(refusal) => {
                        tracing::debug!(?refusal, inventory_slot, "auction sell refused");
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: "auction sell: another sale is awaiting the server".into(),
                        });
                    }
                },
                None => {
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!(
                            "auction sell: no item in inventory slot {inventory_slot}"
                        ),
                    });
                }
            },
            AgentCommand::AhSellConfirm => match self.auction.confirm_sell(
                |slot| self.inv_mirror.get(&slot).map(|&(item_no, _, _)| item_no),
                std::time::Instant::now(),
            ) {
                Ok((sell, work_index)) => {
                    let payload = build_subpacket_auc_lot_in(
                        self.sub_seq,
                        sell.price,
                        sell.inventory_slot as u16,
                        crate::auction::stacks_wire(sell.stack),
                        work_index,
                    );
                    self.sub_seq = self.sub_seq.wrapping_add(1);
                    if let Err(e) = self
                        .map
                        .send_encrypted(
                            &payload,
                            datagram_header_id(self.sub_seq),
                            self.server_last_seq,
                        )
                        .await
                    {
                        tracing::warn!(error = %e, "auc lot_in send failed");
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("auction sell confirm send: {e}"),
                        });
                    }
                }
                Err(refusal) => {
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: match refusal {
                            crate::auction::SellRefusal::InventoryChanged => {
                                "auction sell confirm: the quoted item moved; request a new quote"
                            }
                            _ => "auction sell confirm: no fee quote pending",
                        }
                        .into(),
                    });
                }
            },
            AgentCommand::AhWindowClosed => {
                self.auction.close_window(std::time::Instant::now());
            }
            AgentCommand::AhSalesStatus => {
                let payload = build_subpacket_auc_info(self.sub_seq);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "auc info send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("auction sales status send: {e}"),
                    });
                }
            }
            AgentCommand::AhCancelSale { slot } => {
                if (slot as usize) >= crate::state::AUCTION_SLOTS {
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("auction cancel: slot {slot} out of range"),
                    });
                } else {
                    let payload = build_subpacket_auc_lot_cancel(self.sub_seq, slot as i8);
                    self.sub_seq = self.sub_seq.wrapping_add(1);
                    if let Err(e) = self
                        .map
                        .send_encrypted(
                            &payload,
                            datagram_header_id(self.sub_seq),
                            self.server_last_seq,
                        )
                        .await
                    {
                        tracing::warn!(error = %e, "auc lot_cancel send failed");
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("auction cancel send: {e}"),
                        });
                    }
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }

    /// NPC and player trades and synthesis.
    pub(super) async fn trade_command(&mut self, cmd: AgentCommand) -> Result<Flow> {
        match cmd {
            AgentCommand::NpcTrade {
                target_id,
                target_index,
                offer,
            } => {
                let payload = match build_subpacket_item_transfer(
                    self.sub_seq,
                    target_id,
                    target_index,
                    &offer,
                ) {
                    Ok(payload) => payload,
                    Err(reason) => {
                        let _ = self.event_tx.send(AgentEvent::Error {
                            message: format!("npc trade: {reason}"),
                        });
                        return Ok(Flow::Continue);
                    }
                };
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, target_id, "npc trade send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("npc trade send: {e}"),
                    });
                }
            }
            command @ (AgentCommand::TradeRequest { .. }
            | AgentCommand::TradeRespond { .. }
            | AgentCommand::TradeSetSlot { .. }) => {
                let left = matches!(
                    command,
                    AgentCommand::TradeRespond {
                        response: crate::state::TradeResponse::Cancel
                    }
                );
                let payload = match command {
                    AgentCommand::TradeRequest {
                        target_id,
                        target_index,
                    } => build_subpacket_trade_req(self.sub_seq, target_id, target_index),
                    AgentCommand::TradeRespond { response } => {
                        build_subpacket_trade_res(self.sub_seq, response.kind())
                    }
                    AgentCommand::TradeSetSlot {
                        trade_index,
                        inv_index,
                        item_no,
                        count,
                    } => build_subpacket_trade_list(
                        self.sub_seq,
                        trade_index,
                        inv_index,
                        item_no,
                        count,
                    ),
                    _ => unreachable!("matched trade commands only"),
                };
                self.sub_seq = self.sub_seq.wrapping_add(1);
                if let Err(e) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(error = %e, "player trade send failed");
                    let _ = self.event_tx.send(AgentEvent::Error {
                        message: format!("player trade send: {e}"),
                    });
                } else if left {
                    let _ = self.event_tx.send(AgentEvent::TradeLeft);
                }
            }
            AgentCommand::Synthesize {
                crystal,
                crystal_index,
                materials,
            } => {
                let payload =
                    build_subpacket_combine_ask(self.sub_seq, crystal, crystal_index, &materials);
                self.sub_seq = self.sub_seq.wrapping_add(1);
                tracing::info!(
                    crystal,
                    crystal_index,
                    ?materials,
                    "c2s 0x096 synthesis request"
                );
                if let Err(error) = self
                    .map
                    .send_encrypted(
                        &payload,
                        datagram_header_id(self.sub_seq),
                        self.server_last_seq,
                    )
                    .await
                {
                    tracing::warn!(%error, "synthesis request send failed");
                }
            }
            _ => unreachable!("on_command routes no other command here"),
        }
        Ok(Flow::Next)
    }
}
