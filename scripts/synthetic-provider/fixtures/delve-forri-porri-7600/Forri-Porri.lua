-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.59). Not LSB-produced behaviour.
-- Area: Western Adoulin (256)
--  NPC: Forri-Porri, actor 17826147 (published by data/zones/western_adoulin/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from ROM9/5/53.DAT.
-- Parameters are named in the registry entry. Set per player with !exec player:setLocalVar(name, n);
-- every variable at 0 keeps the cycling all-zero start.
--   synForriEvent n starts event n on every Talk; 0 alternates 7600 and 7548. Event 7600 is the
--                 no-key-item refusal. Event 7548 is the exchange.
--   synForriP1    bits 8-31 unlock the equipment and material rows of 7548
--   synForriP2    bit 2 gives the listed price; clear gives three times that price
--   synForriP3    mweya plasm balance that 7548 shows and checks
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
local steps = { { 7600, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 7548, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

entity.onTrigger = function(player, npc)
    local held = player:getLocalVar('synForriEvent')
    local step
    if held > 0 then
        step = { held, { 0, 0, 0, 0, 0, 0, 0, 0 } }
    else
        local n = player:getLocalVar('syntheticEvent')
        player:setLocalVar('syntheticEvent', (n + 1) % #steps)
        step = steps[n + 1]
    end
    local p = { unpack(step[2]) }
    p[2] = player:getLocalVar('synForriP1')
    p[3] = player:getLocalVar('synForriP2')
    p[4] = player:getLocalVar('synForriP3')
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
