-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.59). Not LSB-produced behaviour.
-- Area: Western Adoulin (256)
--  NPC: Task Delegator, actor 17825848 (published by data/zones/western_adoulin/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from ROM9/5/53.DAT.
-- Parameters are named in the registry entry.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each actor id has its own list of steps. Each Talk starts the next step of that actor's list.
-- The counter is a per-player, per-actor local variable. A step is { event id, { eight parameters } }.
local byId = {
    [17825848] = { { 2007, { 0, 0, 0, 0, 0, 0, 0, 0 } } },
    [17825849] = { { 2009, { 0, 0, 0, 0, 0, 0, 0, 0 } } },
    [17825850] = { { 2011, { 0, 0, 0, 0, 0, 0, 0, 0 } } },
    [17825851] = { { 2012, { 0, 0, 0, 0, 0, 0, 0, 0 } } },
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
