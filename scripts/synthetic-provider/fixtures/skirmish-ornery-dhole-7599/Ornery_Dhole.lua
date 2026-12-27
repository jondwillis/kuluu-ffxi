-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.59). Not LSB-produced behaviour.
-- Area: Western Adoulin (256)
--  NPC: Ornery Dhole, actor 17826146 (published by data/zones/western_adoulin/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from ROM9/5/53.DAT.
-- Parameters are named in the registry entry. Set per player with !exec player:setLocalVar(name, n);
-- every variable at 0 keeps the cycling all-zero start.
--   synDholeEvent n starts event n on every Talk; 0 cycles 7599, 7547 and 7613. Event 7599 is the
--                 no-key-item refusal. Event 7547 is the exchange.
--   synDholeP2    bits 0-7 unlock stone rows at the listed price, bits 8-15 at three times it
--   synDholeP3    obsidian fragment balance that 7547 shows
--   synDholeP4    7547 menu variant: 0 plain, 1 with augmentation rows
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
local steps = { { 7599, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 7547, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 7613, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

entity.onTrigger = function(player, npc)
    local held = player:getLocalVar('synDholeEvent')
    local step
    if held > 0 then
        step = { held, { 0, 0, 0, 0, 0, 0, 0, 0 } }
    else
        local n = player:getLocalVar('syntheticEvent')
        player:setLocalVar('syntheticEvent', (n + 1) % #steps)
        step = steps[n + 1]
    end
    local p = { unpack(step[2]) }
    p[3] = player:getLocalVar('synDholeP2')
    p[4] = player:getLocalVar('synDholeP3')
    p[5] = player:getLocalVar('synDholeP4')
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
