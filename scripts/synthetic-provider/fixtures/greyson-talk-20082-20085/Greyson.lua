-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.22). Not LSB-produced behaviour.
-- Area: Lower Jeuno (245)
--  NPC: Greyson, actor 17781000 (published by data/zones/lower_jeuno/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from the zone 245 event DAT.
-- Parameters are named in the registry entry and in docs/aman-trove-research-20261202.md.
-- Selector: the per-player local variable synS, set with GM chat, for example
-- !exec player:setLocalVar('synS', 1). With synS at 0 each Talk starts the next zero step.
-- Event 20084 params, decoded statically from the bytecode in ROM/21/54.DAT block 231:
-- p0 vouchers held, p1 vouchers bought this month (limit 5), p2 gil on hand. Event 20085: p0 total.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk with synS at 0 starts the next step in the list. The counter is a per-player local
-- variable, so each client cycles on its own. A step is { event id, { eight parameters } }.
local steps = { { 20082, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 20083, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 20084, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 20085, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

-- Non-zero presets by synS. The values are probes chosen to reach each branch, not retail values.
local presets = {
    { 20084, { 12, 0, 1500000, 0, 0, 0, 0, 0 } }, -- 1: both orbs, buy one, buy 5 for 500000 all succeed
    { 20084, { 7, 1, 1000000, 0, 0, 0, 0, 0 } }, -- 2: Mars succeeds, Venus short (11071), buy 4 for 400000
    { 20084, { 3, 5, 50000, 0, 0, 0, 0, 0 } }, -- 3: both orbs short (11071), monthly limit (11075)
    { 20084, { 0, 2, 50000, 0, 0, 0, 0, 0 } }, -- 4: not enough gil (11074), 3 remaining in the row
    { 20084, { 9999, 0, 1500000, 0, 0, 0, 0, 0 } }, -- 5: carry limit (11111)
    { 20085, { 12, 0, 0, 0, 0, 0, 0, 0 } }, -- 6: 11110 received total of 12 vouchers
}

entity.onTrigger = function(player, npc)
    local step = presets[player:getLocalVar('synS')]
    if step == nil then
        local n = player:getLocalVar('syntheticEvent')
        player:setLocalVar('syntheticEvent', (n + 1) % #steps)
        step = steps[n + 1]
    end
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
