-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1). Not LSB-produced behaviour.
-- Area: Northern San d'Oria (231)
--  NPC: Rendezvous Point, actor 17723650 (published by data/zones/northern_san_doria/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event ids
-- on the published actor. Event ids 779, 780 and 781 come from block 225 of the pinned event file ROM/21/40.DAT (kuluu-next-f6s0.27.15).
-- Parameters stay zero. Dialogue, menus and prompts come from the client's event data.
-- No eligibility, trade validation, reward or persistence is implemented.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next id in the list. The counter is a per-player local variable.
local ids = { 779, 780, 781 }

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
