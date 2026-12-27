-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.59). Not LSB-produced behaviour.
-- Area: Western Adoulin (256)
--  NPC: Task Delegator, actor 17825848 (published by data/zones/western_adoulin/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from ROM9/5/53.DAT.
-- Parameters are named in the registry entry. Set per player with !exec player:setLocalVar(name, n);
-- every variable at 0 keeps the all-zero start, which event 2007 answers with the refusal.
--   synTdP0   start parameter p0: bits 0-2 state (1 registered), bit 3 seen before, bits 4-8
--             imprimaturs, bits 9-12 coalition rank, bits 25-26 maximum, bits 27-28 interval
--   synTdP1   start parameter p1: bits 0-19 assignments already held
--   synTdTime n answers the "Check distribution time" update with n and unit synTdUnit
--             (0 seconds, 1 minutes, 2 already at the maximum); at 0 the update gets no reply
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
    local p = { unpack(step[2]) }
    p[1] = player:getLocalVar('synTdP0')
    p[2] = player:getLocalVar('synTdP1')
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
    local seconds = player:getLocalVar('synTdTime')
    if seconds > 0 and option % 8 == 3 then
        player:updateEvent(seconds, player:getLocalVar('synTdUnit'), 0, 0, 0, 0, 0, 0)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
