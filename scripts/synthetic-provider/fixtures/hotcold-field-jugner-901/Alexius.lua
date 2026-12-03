-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.4.1). Not LSB-produced behaviour.
-- Area: Jugner Forest (104)
--  NPC: Alexius, actor 17203813 (data/zones/jugner_forest/npcs.yaml), used as a trigger only.
-- The image ships no script for this actor. The overlay drives the Chocobo Hot and Cold
-- field flow: the marker event 901 and the server-sent dig lines 8647-8657.
-- No hunt state, distance logic, digging, chest or reward is implemented.
-- Event 901 lives in the zone block (actor 0x7FFFFFF0), not in Alexius's block. A timer
-- starts it after the Talk is released, so the event names the player.
-- Params and offsets: docs/chocobo-hot-and-cold-research-20261203.md.
-- Selector: the per-player local variable synS, set with GM chat, for example
-- !exec player:setLocalVar('synS', 1). With synS at 0 each Talk runs the next step.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Event 901: p0 east and p1 north in thousandths of a yalm, p2 map zone, p3 marker slot
-- (0 also clears slot 1 first), p4 = 1 adds line 8658, p5 = 99 adds line 8659.
local MARKER = 901
local NEAR = { 120000, 400000, 104 } -- about 25 yalms north-east of Alexius

-- A step is { ev = { p0..p5 } } for event 901 or { msg = id } for a zone 104 line.
local steps = {
    { ev = { NEAR[1], NEAR[2], NEAR[3], 0, 0, 0 } }, -- 8646 and the marker
    { msg = 8651 }, -- '...'
    { msg = 8650 }, -- 'Kweh.'
    { msg = 8649 }, -- 'Kweh!?'
    { msg = 8648 }, -- 'The treasure is close!'
    { msg = 8647 }, -- 'You're right on top of it!'
    { msg = 8652 }, -- 'You've found a treasure chest!'
    { msg = 8654 }, -- 'Your chocobo seems a little fatigued.'
    { msg = 8655 }, -- 'refuses to dig any more' (hunt end)
}

-- Presets by synS. Each Talk runs every entry of the preset. Values are probes, not retail data.
local presets = {
    { { ev = { NEAR[1], NEAR[2], NEAR[3], 0, 1, 99 } } }, -- 1: marker plus 8658 and 8659
    { { ev = { 99912, 385975, 104, 1, 0, 0 } } }, -- 2: slot 1 on Alexius, no slot 1 reset
    { { msg = 8651 }, { msg = 8649 }, { msg = 8648 }, { msg = 8647 } }, -- 3: far to near burst
    { { msg = 8654 }, { msg = 8655 } }, -- 4: fatigue, then the ending
    { { msg = 8657 } }, -- 5: jackpot
    { { msg = 8653 }, { msg = 8656 } }, -- 6: cannot open, cannot retrieve yet
}

local function run(player, list)
    for _, s in ipairs(list) do
        if s.ev then
            local p = s.ev
            player:timer(500, function(pc)
                pc:startEvent(MARKER, p[1], p[2], p[3], p[4], p[5], p[6])
            end)
        else
            player:messageSpecial(s.msg)
        end
    end
end

entity.onTrigger = function(player, npc)
    local list = presets[player:getLocalVar('synS')]
    if list == nil then
        local n = player:getLocalVar('syntheticEvent')
        player:setLocalVar('syntheticEvent', (n + 1) % #steps)
        list = { steps[n + 1] }
    end
    run(player, list)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
