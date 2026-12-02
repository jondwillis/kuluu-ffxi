-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.63). Not LSB-produced behaviour.
-- Area: Qufim Island (126)
--  NPC: Planar Rift, actor 17293808 (published by data/zones/qufim_island/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from ROM/20/63.DAT.
-- Parameters are named in the registry entry.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each actor id has its own list of steps. Each Talk starts the next step of that actor's list.
-- The counter is a per-player, per-actor local variable. A step is { event id, { eight parameters } }.
local byId = {
    [17293808] = { { 6000, { 0, 0, 0, 0, 0, 0, 0, 0 } } },
    [17293809] = { { 6001, { 0, 0, 0, 0, 0, 0, 0, 0 } } },
    [17293810] = { { 6002, { 0, 0, 0, 0, 0, 0, 0, 0 } } },
}

entity.onTrigger = function(player, npc)
    local steps = byId[npc:getID()]
    if steps == nil then
        return
    end
    local key = 'syntheticEvent' .. npc:getID()
    local n = player:getLocalVar(key)
    player:setLocalVar(key, (n + 1) % #steps)
    local step = steps[n + 1]
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
