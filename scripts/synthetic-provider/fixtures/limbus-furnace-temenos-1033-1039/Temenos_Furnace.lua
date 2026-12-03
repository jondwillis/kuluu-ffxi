-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.40). Not LSB-produced behaviour.
-- Area: Temenos (37)
--  NPC: Temenos Furnace, actor 16929280 (published by data/zones/temenos/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented by default. Event ids come from ROM3/0/103.DAT (SHA256 6f7476fe29755783399fb74ac30b9b62685e37e8f11b6b543117276c7325fddf, game 30261102_0).
-- Parameters are named in the registry entry.
--
-- Settlement route (kuluu-next-f6s0.27.40, opt in with !exec player:setLocalVar('synSettle',1); set it to 0 to clear).
-- It replaces the cycle with event 1033, the fuse confirmation of text 7278 "Fusing your <p0> with <p1> Temenos Units to
-- create <p2>." and 7279 "Proceed?" in the Temenos zone text (ROM3/2/47.DAT, SHA256 21dda16c50203694d1da94aab68c0db6e0bb02f3c93f76c3dfeb7121ff132bcc).
-- Every number below is a PROBE, not a retail recipe: source item synSrc (default 16138), unit cost synCost (default 42), result
-- item synDst (default 16139), and the Yes option value synYes (default 1; the retail value is unobserved). Every event end
-- prints the option the client returned, so the first hold learns the real Yes and No values.
-- On Yes with enough units and the source item in the bag, the overlay removes one source item, deducts synCost from
-- char_points.temenos_units, and gives the result item (the zone's obtained line). With too few units it sends zone text 7286
-- "You do not have enough Temenos Units." and changes nothing. Stage with: !exec player:setCurrency('temenos_units',100)
-- and !additem 16138.
--
-- Probe route for events 1033-1039 (kuluu-next-4y3c, docs/limbus-furnace-event-params-20261203.md). Opt in with
-- !exec player:setLocalVar('synProbe',1034) (any id 1033-1039; 0 clears). Every parameter set, item pairing and unit cost in
-- PROBES is a PROBE, not a retail recipe. Talk starts that event. A Yes sends an update; onEventUpdate settles and replies
-- updateEvent(1,...) on success (the client plays the animation, finish option 1) or updateEvent(0,...) on failure (no animation,
-- finish option 0). The server sends text 7286 on a unit shortfall. Retail failure messaging is unobserved.
-- Failure outcome: set synFail to 1 to force a failed reply (7286, nothing changed), or leave stock or units short.
-- 1036 variant: set synAlt to 1 for the "all five types of shards" text (p4 = 1; two items plus one of each shard 10006-10010).
-- Stage: !exec player:setCurrency('temenos_units',100) and !additem for the inputs listed in PROBES.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
local steps = { { 1033, { 16138, 42, 16139, 0, 0, 0, 0, 0 } }, { 1034, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1035, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1036, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1037, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1038, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1039, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

-- Probe sets. start = p0..p7; units = unit cost; take = { { item id, count } }; give = { { item id, count } }.
-- 1034 has two rows chosen by the update option: option 1 gives 26119, option 2 gives 26275. 1039 is computed from the packed option.
local PROBES = {
    [1033] = { start = { 26624, 50, 26625, 0, 0, 0, 0, 0 }, units = 50, take = { { 26624, 1 } }, give = { { 26625, 1 } } },
    [1034] = { start = { 0, 0, 0, 0, 0, 0, 0, 0 }, units = 20, take = { { 9999, 1 } }, give = { { 26119, 1 } }, give2 = { { 26275, 1 } } },
    [1035] = { start = { 23063, 0, 0, 0, 30, 9999, 5, 0 }, units = 30, take = { { 9999, 5 } }, give = {}, need = { { 23063, 1 } } },
    [1036] = { start = { 10018, 10019, 10020, 10022, 0, 0, 0, 0 }, units = 0, take = { { 10018, 1 }, { 10019, 1 }, { 10020, 1 } }, give = { { 10022, 1 } } },
    [1037] = { start = { 10018, 10019, 10022, 0, 0, 0, 0, 0 }, units = 0, take = { { 10018, 1 }, { 10019, 1 } }, give = { { 10022, 1 } } },
    [1038] = { start = { 26625, 0, 0, 0, 23063, 0, 0, 0 }, units = 0, take = { { 26625, 1 } }, give = {}, need = { { 23063, 1 } } },
    [1039] = { start = { 10006, 10, 1, 0, 0, 0, 0, 0 }, units = 0, take = {}, give = {} },
}
local SHARDS = { { 10006, 1 }, { 10007, 1 }, { 10008, 1 }, { 10009, 1 }, { 10010, 1 } }
local SHARD_ALT_START = { 10018, 10019, 0, 10022, 1, 0, 0, 0 }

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

local function probeStart(player, csid)
    local probe = PROBES[csid]
    local p = probe.start
    if csid == 1036 and player:getLocalVar('synAlt') == 1 then
        p = SHARD_ALT_START
    end
    player:startEvent(csid, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

-- Returns the take and give lists and the unit cost for this update, or nil when the update is not a settleable choice.
local function probePlan(player, csid, option)
    local probe = PROBES[csid]
    local take, give, units = probe.take, probe.give, probe.units
    if csid == 1034 then
        if option == 2 then
            give = probe.give2
        elseif option ~= 1 then
            return nil
        end
    elseif csid == 1036 and player:getLocalVar('synAlt') == 1 then
        take = { { 10018, 1 }, { 10019, 1 }, SHARDS[1], SHARDS[2], SHARDS[3], SHARDS[4], SHARDS[5] }
    elseif csid == 1039 then
        local row = option % 65536
        local n = math.floor(option / 65536)
        if row < 1 or row > 5 or n < 1 then
            return nil
        end
        take = { { 10006, 2 * n } }
        give = { { 10005 + row, n } }
    elseif option ~= 1 then
        return nil
    end
    return take, give, units
end

local function probeUpdate(player, csid, option)
    local take, give, units = probePlan(player, csid, option)
    local fail = nil
    if not take then
        fail = 'update option ' .. option .. ' is not a settleable choice'
    elseif player:getLocalVar('synFail') == 1 then
        player:messageSpecial(7286)
        fail = 'forced failure (synFail 1)'
    elseif player:getCurrency('temenos_units') < units then
        player:messageSpecial(7286)
        fail = 'units ' .. player:getCurrency('temenos_units') .. ' below cost ' .. units
    else
        for _, t in ipairs(take) do
            if player:getItemCount(t[1]) < t[2] then
                fail = 'item ' .. t[1] .. ' needs ' .. t[2]
            end
        end
        for _, t in ipairs(PROBES[csid].need or {}) do
            if player:getItemCount(t[1]) < t[2] then
                fail = 'item ' .. t[1] .. ' needs ' .. t[2]
            end
        end
    end
    if fail then
        say(player, 'Event ' .. csid .. ' update option ' .. option .. ': ' .. fail .. '; reply p0 0, nothing changed.')
        player:updateEvent(0, 0, 0, 0, 0, 0, 0, 0)
        return
    end
    for _, t in ipairs(take) do
        player:delItem(t[1], t[2])
    end
    if units > 0 then
        player:delCurrency('temenos_units', units)
    end
    for _, t in ipairs(give) do
        npcUtil.giveItem(player, t[2] == 1 and t[1] or { t[1], t[2] })
    end
    say(player, 'Event ' .. csid .. ' update option ' .. option .. ': settled, ' .. units .. ' units; reply p0 1.')
    player:updateEvent(1, 0, 0, 0, 0, 0, 0, 0)
end

entity.onTrigger = function(player, npc)
    local probe = player:getLocalVar('synProbe')
    if PROBES[probe] then
        probeStart(player, probe)
        return
    end
    if player:getLocalVar('synSettle') == 1 then
        player:startEvent(1033, orDefault(player, 'synSrc', 16138), orDefault(player, 'synCost', 42), orDefault(player, 'synDst', 16139), 0, 0, 0, 0, 0)
        return
    end
    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #steps)
    local step = steps[n + 1]
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
    if PROBES[csid] and player:getLocalVar('synProbe') == csid then
        probeUpdate(player, csid, option)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
    if PROBES[csid] and player:getLocalVar('synProbe') == csid then
        say(player, 'Event ' .. csid .. ' ended with finish option ' .. option .. '.')
        return
    end
    if player:getLocalVar('synSettle') ~= 1 or csid ~= 1033 then
        return
    end
    say(player, 'Event ' .. csid .. ' ended with option ' .. option .. '.')
    if option ~= orDefault(player, 'synYes', 1) then
        return
    end
    local src = orDefault(player, 'synSrc', 16138)
    local cost = orDefault(player, 'synCost', 42)
    local dst = orDefault(player, 'synDst', 16139)
    local units = player:getCurrency('temenos_units')
    if units < cost then
        player:messageSpecial(7286)
        say(player, 'Units ' .. units .. ' below cost ' .. cost .. ': nothing changed.')
        return
    end
    if not player:hasItem(src) then
        say(player, 'Source item ' .. src .. ' is not in the bag: nothing changed.')
        return
    end
    if player:delItem(src, 1) then
        player:delCurrency('temenos_units', cost)
        npcUtil.giveItem(player, dst)
        say(player, 'Settled: item ' .. src .. ' and ' .. cost .. ' units consumed (' .. units .. ' to ' .. player:getCurrency('temenos_units') .. '), item ' .. dst .. ' given.')
    end
end

return entity
