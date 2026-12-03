-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.41). Not LSB-produced behaviour.
-- Area: Temenos (37)
--  NPC: Temenos Coffer #1, actor 16929362 (published by data/zones/temenos/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from ROM3/0/103.DAT (SHA256 6f7476fe29755783399fb74ac30b9b62685e37e8f11b6b543117276c7325fddf, game 30261102_0).
-- Parameters are named in the registry entry.
--
-- Tally route (kuluu-next-f6s0.27.41.1, survey-5ef9-w7). The actor events are an open-motion skeleton that carries no text
-- (docs/lock-bundle-limbus-trove-runsheet-20261203.md). Set synTally with GM chat to answer Talk with an open event
-- and tally-dependent text. Every printed line starts with "[synthetic provider]". None of the rules below is a retail rule.
--   synTally 0 (default): the original cycle below.
--   synTally 1 (base tally): Talk starts the open event; the event end gives synQty (default 1) 9999 and its Obtained line.
--   synTally 2 (improved tally): same, synQty defaults to 5, then Temenos text 7296 (days or hours until the tally takes effect).
--   synTally 3 (no unique data): Talk starts no event; the server sends Temenos text 7325.
--   A coffer opens once per player: a second Talk sends no event and prints a line. Set synReset 1 to open it again.
-- Quantities and the item are probes, not retail values. Stage with: !exec player:setLocalVar('synTally',1).
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
local steps = { { 1027, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

local MATTER = 9999
local TEXT_NO_DATA = 7325
local TEXT_TIMING = 7296

local function say(player, text)
    player:printToPlayer('[synthetic provider] ' .. text, xi.msg.channel.SYSTEM_3)
end

entity.onTrigger = function(player, npc)
    local tally = player:getLocalVar('synTally')
    if tally > 0 then
        local key = 'synOpened' .. npc:getID()
        if player:getLocalVar('synReset') == 1 then
            player:setLocalVar('synReset', 0)
            player:setLocalVar(key, 0)
        end

        if tally == 3 then
            player:messageSpecial(TEXT_NO_DATA)
        elseif player:getLocalVar(key) == 1 then
            say(player, 'coffer already opened by this character')
        else
            player:setLocalVar(key, 1)
            player:startEvent(steps[1][1], 0, 0, 0, 0, 0, 0, 0, 0)
        end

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
    local tally = player:getLocalVar('synTally')
    if tally ~= 1 and tally ~= 2 then
        return
    end

    local qty = player:getLocalVar('synQty')
    if qty == 0 then
        qty = tally == 2 and 5 or 1
    end

    npcUtil.giveItem(player, { { MATTER, qty } })
    if tally == 2 then
        player:messageSpecial(TEXT_TIMING, 28, 0)
    end
end

return entity
