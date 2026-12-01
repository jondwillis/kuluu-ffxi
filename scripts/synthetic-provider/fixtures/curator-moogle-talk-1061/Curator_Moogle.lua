-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1). Not LSB-produced behaviour.
-- Area: Metalworks (237)
--  NPC: Curator Moogle, actor 17748199 (published by data/zones/metalworks/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event ids
-- on the published actor. Event id 1061 comes from the pinned event file ROM/21/46.DAT (kuluu-next-f6s0.28.19).
-- Parameters stay zero. Dialogue, menus and prompts come from the client's event data.
-- No eligibility, trade validation, reward or persistence is implemented.
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrade = function(player, npc, trade)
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
