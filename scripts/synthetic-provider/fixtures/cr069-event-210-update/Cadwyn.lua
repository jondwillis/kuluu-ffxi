-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.8.1). Not LSB-produced behaviour while the probe is on.
-- Area: Chocobo Circuit (70)
--  NPC: Cadwyn, actor 17064071 (published by data/zones/chocobo_circuit/npcs.yaml)
-- The image ships a working counter script for this actor (xi.chocoboRacing counter functions).
-- By default every handler calls those functions, so the counter behaves as stock LSB.
-- Probe: !exec player:setLocalVar('synRace', 1) before Talk. Talk then starts original client event 210
-- (racecard to race scene) with all-zero parameters and answers its update with parameter 7 = -5
-- (race starts) or the value of local var synR7 (for example -6: busy, dialog 9053).
-- The race data comes from injected packets (cr069-race, cr069-choco, cr069-sec0, cr069-sec1,
-- cr069-result, cr069-end). Inject them before Talk.
-- Limit: this Talk starts event 210 with the NPC as the event actor. Block 0 of event 210 runs only for the
-- zone/player actor (docs/chocobo-racing-0x069-research-20261201.md). The stock race broadcast starts it
-- for the player in the grandstand at 359 s into each 900 s slot and sends its own 0x069.
-- Event id and parameter roles come from the pinned event file ROM4/0/75.DAT.
-----------------------------------
---@type TNpcEntity
local entity = {}

local function probe(player)
    return player:getLocalVar('synRace') ~= 0
end

entity.onTrade = function(player, npc, trade)
    xi.chocoboRacing.onCounterTrade(player, npc, trade)
end

entity.onTrigger = function(player, npc)
    if probe(player) then
        player:startEvent(210, 0, 0, 0, 0, 0, 0, 0, 0)
    else
        xi.chocoboRacing.onCounterTrigger(player, npc)
    end
end

-- The event polls with an update and waits. Parameter 7 = -5 starts the race, -6 refuses it.
entity.onEventUpdate = function(player, csid, option, npc)
    if csid == 210 and probe(player) then
        local reply = player:getLocalVar('synR7')
        if reply == 0 then
            reply = -5
        end
        player:updateEvent(0, 0, 0, 0, 0, 0, 0, reply)
    elseif not probe(player) then
        xi.chocoboRacing.onCounterEventUpdate(player, csid, option, npc)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
    if not probe(player) then
        xi.chocoboRacing.onCounterEventFinish(player, csid, option, npc)
    end
end

return entity
