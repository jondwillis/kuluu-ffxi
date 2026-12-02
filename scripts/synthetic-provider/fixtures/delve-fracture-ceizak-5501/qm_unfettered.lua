-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.59.1). Not LSB-produced behaviour.
-- Area: Ceizak Battlegrounds (261)
--  NPC: ??? actor 17846830, script `qm_unfettered` (data/zones/ceizak_battlegrounds/npcs.yaml, at 278, 0, -129)
-- Talk starts the Delve fracture entry event 5501 from event DAT ROM9/5/58.DAT block 85 (game 30261102_0).
-- Event parameter 1 is the key item named in dialog 8032-8034; the default 2296 is the celadon yantric planchette.
-- The update after "Delve into the depths." is answered with p7 = 2 (busy) so no transport is attempted.
-- Optional overrides: !exec player:setLocalVar('synKI', <key item>) and player:setLocalVar('synR7', <reply>).
-- onTrade keeps the stock behaviour of this script (Celadon Yggrete Shard I pops Unfettered Twitherym).
-----------------------------------
local ID = zones[xi.zone.CEIZAK_BATTLEGROUNDS]
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrade = function(player, npc, trade)
    if
        npcUtil.tradeHasExactly(trade, xi.item.CELADON_YGGRETE_SHARD_I) and
        npcUtil.popFromQM(player, npc, ID.mob.UNFETTERED_TWITHERYM, { radius = 1 })
    then
        player:confirmTrade()
        player:messageSpecial(ID.text.MONSTER_APPEAR)
    end
end

entity.onTrigger = function(player, npc)
    local keyItem = player:getLocalVar('synKI')
    if keyItem == 0 then
        keyItem = 2296
    end
    player:startEvent(5501, 0, keyItem, 0, 0, 0, 0, 0, 0)
end

entity.onEventUpdate = function(player, csid, option, npc)
    if csid ~= 5501 then
        return
    end
    local reply = player:getLocalVar('synR7')
    if reply == 0 then
        reply = 2
    end
    player:updateEvent(0, 0, 0, 0, 0, 0, 0, reply)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
