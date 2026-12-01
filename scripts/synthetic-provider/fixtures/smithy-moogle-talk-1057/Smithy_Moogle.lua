-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1). Not LSB-produced behaviour.
-- Area: Metalworks (237)
--  NPC: Smithy Moogle, actor 17748198 (published by data/zones/metalworks/npcs.yaml)
-- The image has no script for this actor, so Talk dispatched nothing.
-- This overlay starts the original client event ids on the published actor.
-- Event ids 1057-1060 come from the pinned event file ROM/21/46.DAT (kuluu-next-f6s0.27.31).
-- Parameters stay zero. Dialogue, menus and prompts come from the client's event data.
-- No eligibility, trade validation, or reward is implemented.
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrade = function(player, npc, trade)
    player:startEvent(1058)
end

entity.onTrigger = function(player, npc)
    player:startEvent(1057)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
