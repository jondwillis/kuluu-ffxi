-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.8.1). Not LSB-produced behaviour while the probe is on.
-- Area: Chocobo Circuit (70)
--  NPC: Laujaquetemps, actor 17064070 (published by data/zones/chocobo_circuit/npcs.yaml)
-- The image ships a working counter script for this actor (xi.chocoboRacing counter functions).
-- By default every handler calls those functions, so the counter behaves as stock LSB.
-- Probe: !exec player:setLocalVar('synBoard', 1) before Talk. Talk then starts original client event 212
-- with parameter 5 = 600 and every other parameter 0, and the updates get no answer.
-- Parameter roles come from the static survey of the pinned event file ROM4/0/75.DAT (kuluu-next-f6s0.27.8.1).
-- The odds and racecard data come from injected packets (chocobet-odds-0x073, cr074-*).
-- Clear the probe with !exec player:setLocalVar('synBoard', 0).
-- Cash-in probe: !exec player:setLocalVar('synCash', 1) before Talk. Talk then starts event 232, which
-- takes no parameters and prints message 9482 (zone 70 event DAT; LSB never starts it).
-- Undecided probe: !exec player:setLocalVar('synUndecided', 1) before a trade. The trade then starts
-- ticket event 221 with status 4 (message 9488), which LSB never sends, and keeps the ticket.
-----------------------------------
---@type TNpcEntity
local entity = {}

local function probe(player)
    return player:getLocalVar('synBoard') ~= 0
end

local function undecided(player)
    return player:getLocalVar('synUndecided') ~= 0
end

entity.onTrade = function(player, npc, trade)
    if undecided(player) then
        player:startEvent(221, 0, 1000, 0, 0, 4)
    else
        xi.chocoboRacing.onCounterTrade(player, npc, trade)
    end
end

local function cash(player)
    return player:getLocalVar('synCash') ~= 0
end

entity.onTrigger = function(player, npc)
    if cash(player) then
        player:startEvent(232)
    elseif probe(player) then
        player:startEvent(212, 0, 0, 0, 0, 600, 0, 0, 0)
    else
        xi.chocoboRacing.onCounterTrigger(player, npc)
    end
end

entity.onEventUpdate = function(player, csid, option, npc)
    if csid == 221 and undecided(player) then
        player:updateEvent(0, 1, 1, 0, 4, 0, 0, 0)
    elseif not probe(player) then
        xi.chocoboRacing.onCounterEventUpdate(player, csid, option, npc)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
    if csid ~= 232 and not probe(player) and not (csid == 221 and undecided(player)) then
        xi.chocoboRacing.onCounterEventFinish(player, csid, option, npc)
    end
end

return entity
