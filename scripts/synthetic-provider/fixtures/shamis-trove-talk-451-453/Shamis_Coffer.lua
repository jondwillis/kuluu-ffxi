-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1). Not LSB-produced behaviour.
-- Area: Port Jeuno (246)
--  NPC: Shamis Coffer, actor 17784990 (published by data/zones/port_jeuno/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from the pinned event file ROM/21/55.DAT (kuluu-next-f6s0.27.30).
-- Parameters stay zero.
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrigger = function(player, npc)
    player:startEvent(451)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
