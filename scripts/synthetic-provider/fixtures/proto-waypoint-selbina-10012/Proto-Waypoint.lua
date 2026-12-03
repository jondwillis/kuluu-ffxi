-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.20.12). Not LSB-produced behaviour.
-- Area: Selbina (248)
--  NPC: Proto-Waypoint, actor 17793139 (published by data/zones/selbina/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented by default. Event ids come from ROM/21/57.DAT.
-- Parameters are named in the registry entry.
--
-- Warp route (kuluu-next-0616; opt in with !exec player:setLocalVar('synWarp',1); !exec player:setLocalVar('synWarp',0) clears it).
-- Provenance of the menu parameters: static event-DAT pass survey-aabd-r1 (kuluu-next-f6s0.20.12 comment 2026-12-02, game 30261102_0),
-- not yet confirmed live: p0 unlock mask (bits 0-4 towns, 5-15 fields, 16-25 dungeons), p2 current zone, p3 Kinetic Units,
-- p4 = 30 for the simple mode (anything else plays the device animation and offers Decline). Town cost 30 units.
-- With synWarp 1, Talk starts 10012 with p0 synMask (default 0x3FFFFFF), p2 248, p3 the real balance char_points.kinetic_unit
-- (synKU overrides only the shown number; checks and the charge use the real balance), p4 synMode (default 0). Stage a balance with !exec player:setCurrency('kinetic_unit',500).
-- PROBE values, not retail rules: the option-to-destination map, the town landing points (the five Proto-Waypoint actor
-- positions of the same static pass), the 30-unit town charge, and the update reply. The first hold learns the real option
-- numbers: every update and finish prints its option. Destination index d = option - synOptBase (default 2, from the
-- static note "row k gives result k+2"); the town order is the menu order of text 7848. If the prints show another base, set
-- synOptBase (the static note predicts option 6 for Mhaura) or force a zone with synDest (zone id).
-- Flow: a 0x05B update with a town option replies updateEvent() with no parameters (p0 = 0 starts the warp schedule) when the
-- balance covers the cost, otherwise p0 = 1 (result 99, the insufficient path). The charge and the setPos happen once, in
-- onEventFinish, from the destination remembered by the update. synFinishWarp 1 also accepts a destination option that
-- arrives only at event end (the toggle results 2 and 3 then act as Ru'Lude and Selbina, so leave it off by default).
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
local steps = { { 10012, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 10013, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

-- Town destinations in menu order (text 7848). Landing points are the actor positions of the static pass: probes.
local towns = {
    { zone = 243, x = -37.82, y = 0.0, z = -39.91 }, -- Ru'Lude Gardens
    { zone = 248, x = -31.38, y = -0.78, z = -29.60 }, -- Selbina
    { zone = 249, x = 42.23, y = -16.05, z = 84.70 }, -- Mhaura
    { zone = 247, x = 15.93, y = 8.0, z = 11.15 }, -- Rabao
    { zone = 252, x = -79.65, y = -1.31, z = 40.29 }, -- Norg
}
local TOWN_COST = 30

local function say(player, text)
    player:printToPlayer('[synthetic provider] ' .. text)
end

local function orDefault(player, key, default)
    local v = player:getLocalVar(key)
    if v == 0 then
        return default
    end
    return v
end

local function destination(player, option)
    local forced = player:getLocalVar('synDest')
    for _, t in ipairs(towns) do
        if t.zone == forced then
            return t
        end
    end
    return towns[option - orDefault(player, 'synOptBase', 2) + 1]
end

local function units(player)
    return player:getCurrency('kinetic_unit')
end

entity.onTrigger = function(player, npc)
    if player:getLocalVar('synWarp') == 1 then
        player:setLocalVar('synPend', 0)
        player:startEvent(10012, orDefault(player, 'synMask', 0x3FFFFFF), 0, 248, orDefault(player, 'synKU', units(player)), player:getLocalVar('synMode'), 0, 0, 0)
        return
    end
    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #steps)
    local step = steps[n + 1]
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
    if player:getLocalVar('synWarp') ~= 1 or csid ~= 10012 then
        return
    end
    say(player, 'Update option ' .. option .. ', balance ' .. units(player) .. '.')
    local dest = destination(player, option)
    if dest == nil then
        say(player, 'Option ' .. option .. ' is not a town in the probe map; no reply.')
        return
    end
    if units(player) < TOWN_COST then
        say(player, 'Balance below ' .. TOWN_COST .. ': reply p0 = 1, no charge.')
        player:updateEvent(1)
        return
    end
    player:setLocalVar('synPend', dest.zone)
    player:updateEvent()
end

entity.onEventFinish = function(player, csid, option, npc)
    if player:getLocalVar('synWarp') ~= 1 or csid ~= 10012 then
        return
    end
    say(player, 'Event ' .. csid .. ' ended with option ' .. option .. '.')
    local pend = player:getLocalVar('synPend')
    player:setLocalVar('synPend', 0)
    local dest = nil
    if pend ~= 0 then
        for _, t in ipairs(towns) do
            if t.zone == pend then
                dest = t
            end
        end
    elseif player:getLocalVar('synFinishWarp') == 1 then
        dest = destination(player, option)
    end
    if dest == nil or units(player) < TOWN_COST then
        return
    end
    local before = player:getCurrency('kinetic_unit')
    player:delCurrency('kinetic_unit', TOWN_COST)
    say(player, 'Charged ' .. TOWN_COST .. ' (' .. before .. ' to ' .. player:getCurrency('kinetic_unit') .. '), warping to zone ' .. dest.zone .. '.')
    player:setPos(dest.x, dest.y, dest.z, 0, dest.zone)
end

return entity
