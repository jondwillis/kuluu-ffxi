-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.28.33). Not LSB-produced behaviour.
-- Area: Metalworks (237)
--  NPC: Curator Moogle, actor 17748199 (published by data/zones/metalworks/npcs.yaml)
-- The image has no handler for this actor. Event 1061 comes from the pinned event file ROM/21/46.DAT.
-- A static read of its data tables gives the 14 offers below: reward, and the items to trade all at once.
-- The event reads no start parameter and sends no update, so the exchange itself is server work.
-- Invented here: the server trade handling, the choice of dialog text 11537 after a grant, the reply to
-- a trade that matches no offer (event 1061 again, bag unchanged), and the free-slot refusal.
-- The refusal and obtain messages follow LSB npcUtil.giveItem for a trade reward.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Text 11537 of the zone's dialog file ROM/25/46.DAT: 'Pleasure doing business, kupo!'
local THANKS_TEXT = 11537

-- { reward, { item traded, quantity }, ... } in the order of the event's offer list.
local offers =
{
    { 5900, { 1449, 1 }, { 897, 1 } },
    { 5902, { 1449, 1 }, { 930, 1 } },
    { 5901, { 1449, 1 }, { 924, 1 } },
    { 5899, { 1449, 1 }, { 1111, 1 } },
    { 5898, { 1449, 1 }, { 880, 1 } },
    { 5896, { 1452, 1 }, { 622, 1 } },
    { 5895, { 1452, 1 }, { 4166, 1 } },
    { 5897, { 1452, 1 }, { 923, 1 } },
    { 5903, { 1455, 1 }, { 943, 1 } },
    { 5904, { 1455, 1 }, { 922, 1 } },
    { 5905, { 1455, 1 }, { 110, 1 } },
    { 20655, { 20665, 1 }, { 188, 1 }, { 4706, 1 }, { 4707, 1 }, { 4298, 1 } },
    { 26417, { 26412, 1 }, { 189, 1 }, { 4850, 1 }, { 4302, 1 } },
    { 5769, { 10036, 1 } },
}

entity.onTrade = function(player, npc, trade)
    for _, offer in ipairs(offers) do
        if npcUtil.tradeHasExactly(trade, { unpack(offer, 2) }) then
            if npcUtil.giveItem(player, offer[1], { fromTrade = true }) then
                player:tradeComplete()
                player:showText(npc, THANKS_TEXT)
            end

            return
        end
    end

    player:startEvent(1061)
end

entity.onTrigger = function(player, npc)
    player:startEvent(1061)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
