-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.40). Not LSB-produced behaviour.
-- Area: Temenos (37)
--  NPC: Temenos Furnace, actor 16929280 (published by data/zones/temenos/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from ROM3/0/103.DAT (SHA256 6f7476fe29755783399fb74ac30b9b62685e37e8f11b6b543117276c7325fddf, game 30261102_0).
-- Parameters are named in the registry entry.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
local steps = { { 1033, { 16138, 42, 16139, 0, 0, 0, 0, 0 } }, { 1034, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1035, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1036, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1037, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1038, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1039, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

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
