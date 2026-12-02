-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.8). Not LSB-produced behaviour.
-- Area: Chocobo Circuit (70)
--  NPC: Alangriche, actor 17063941 (published by data/zones/chocobo_circuit/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from the zone 70 event DAT.
-- Parameters are named in the registry entry.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
local steps = { { 420, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 421, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 422, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 423, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 424, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 425, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 426, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 427, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 428, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 429, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 450, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

entity.onTrigger = function(player, npc)
    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #steps)
    local step = steps[n + 1]
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
