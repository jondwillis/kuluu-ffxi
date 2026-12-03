-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.63). Not LSB-produced behaviour.
-- Area: Qufim Island (126)
--  NPC: Riftworn Pyxis, actor 17293811 (published by data/zones/qufim_island/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from ROM/20/63.DAT.
-- Parameters are named in the registry entry and in docs/voidwatch-6003-params-20261203.md.
-- Event 6003 reads exactly eight parameters, p0..p7: the item ids of the pyxis reward list (0 = empty slot).
-- All eight zero ends the event at once with no text. Cruor and alignment lines are not event parameters.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
-- Step 1: one plain item. Step 2: p0 is in the pulse-cell item set of the event, so the pulse-cell notice and option appear.
-- Step 3: all zero, the silent baseline.
local steps =
{
    { 6003, { 4112, 0, 0, 0, 0, 0, 0, 0 } },
    { 6003, { 11856, 4112, 0, 0, 0, 0, 0, 0 } },
    { 6003, { 0, 0, 0, 0, 0, 0, 0, 0 } },
}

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
