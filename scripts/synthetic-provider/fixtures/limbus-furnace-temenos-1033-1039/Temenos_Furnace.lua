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
-- and !additem 16138. The reinforcement events 1034-1039 stay at zero parameters because their parameter use is undecoded.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
local steps = { { 1033, { 16138, 42, 16139, 0, 0, 0, 0, 0 } }, { 1034, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1035, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1036, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1037, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1038, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 1039, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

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

entity.onTrigger = function(player, npc)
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
end

entity.onEventFinish = function(player, csid, option, npc)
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
