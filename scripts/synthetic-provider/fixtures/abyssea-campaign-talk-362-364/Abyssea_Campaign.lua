-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1). Not LSB-produced behaviour.
-- Area: Port Jeuno (246)
--  NPC: Abyssea Campaign, actor 17784983 (published by data/zones/port_jeuno/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from the pinned event file ROM/21/55.DAT (kuluu-next-f6s0.27.26).
-- Parameters stay zero.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next id in the list. The counter is a per-player local variable, so each client cycles on its own.
local ids = { 362, 363, 364 }

entity.onTrigger = function(player, npc)
    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #ids)
    player:startEvent(ids[n + 1])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
