-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.20.12). Not LSB-produced behaviour.
-- Area: Selbina (248)
--  NPC: Proto-Waypoint, actor 17793139 (published by data/zones/selbina/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from ROM/21/57.DAT.
-- Parameters are named in the registry entry.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
local steps = { { 10012, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 10013, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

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
