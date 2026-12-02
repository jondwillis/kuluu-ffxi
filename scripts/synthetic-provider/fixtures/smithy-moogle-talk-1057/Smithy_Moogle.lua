-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1, kuluu-next-f6s0.27.31). Not LSB-produced behaviour.
-- Area: Metalworks (237)
--  NPC: Smithy Moogle, actor 17748198 (published by data/zones/metalworks/npcs.yaml)
-- The image has no script for this actor, so Talk dispatched nothing.
-- This overlay starts the original client event ids on the published actor.
-- Event ids 1057-1060 come from the pinned event file ROM/21/46.DAT (kuluu-next-f6s0.27.31).
-- Dialogue, menus and prompts come from the client's event data.
-- No eligibility, trade validation, or reward is implemented.
--
-- Talk always starts 1057. Each Trade starts the next step of `steps`, so one client sees every branch in order.
-- The first Trade step is the original fixture behaviour: event 1058 with all parameters zero.
-- Parameter 0 of 1058 and 1059 is a weapon item id from the preview list; the values below are arbitrary probes.
-- Optional override without waiting for the cycle: !exec player:setLocalVar('synE', <event>) and synP0..synP7.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- A step is { event id, { eight parameters } }.
local steps = {
    { 1058, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 1058, { 20663, 0, 0, 0, 0, 0, 0, 0 } },
    { 1059, { 20663, 0, 0, 0, 0, 0, 0, 0 } },
    { 1059, { 21540, 0, 0, 0, 0, 0, 0, 0 } },
}

local function override(player)
    local e = player:getLocalVar('synE')
    if e == 0 then
        return nil
    end
    local p = {}
    for i = 0, 7 do
        p[i + 1] = player:getLocalVar('synP' .. i)
    end
    return { e, p }
end

entity.onTrade = function(player, npc, trade)
    local step = override(player)
    if step == nil then
        local n = player:getLocalVar('syntheticTrade')
        player:setLocalVar('syntheticTrade', (n + 1) % #steps)
        step = steps[n + 1]
    end
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onTrigger = function(player, npc)
    local step = override(player)
    if step == nil then
        player:startEvent(1057)
        return
    end
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
