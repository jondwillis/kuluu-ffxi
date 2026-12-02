-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.8.1). Not LSB-produced behaviour.
-- Area: Chocobo Circuit (70)
--  NPC: Cadwyn, actor 17064071 (published by data/zones/chocobo_circuit/npcs.yaml)
-- This overlay starts original client event 210 (racecard to race scene) with all-zero parameters and
-- answers the event's update with parameter 7 = -5 (race starts) or -6 (busy, dialog 9053).
-- Selector: !exec player:setLocalVar('synR7', -6) before Talk gives the negative control. Unset or 0 means -5.
-- The race data comes from injected packets (fixtures cr069-race, cr069-choco, cr069-sec0, cr069-sec1,
-- cr069-result, cr069-end). Inject them before Talk. No betting, entry or race state is implemented.
-- Limit: this Talk starts event 210 with the NPC as the event actor. Block 0 of event 210 runs only for the
-- zone/player actor (docs/chocobo-racing-0x069-research-20261201.md), so a player-actor start is
-- `!exec player:startEvent(210,0,0,0,0,0,0,0,0)`. Its update then reaches the zone script, not this NPC script.
-- Event id and parameter roles come from the pinned event file ROM4/0/75.DAT.
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrigger = function(player, npc)
    player:startEvent(210, 0, 0, 0, 0, 0, 0, 0, 0)
end

-- The event polls with an update and waits. Parameter 7 = -5 starts the race, -6 refuses it.
entity.onEventUpdate = function(player, csid, option, npc)
    if csid == 210 then
        local reply = player:getLocalVar('synR7')
        if reply == 0 then
            reply = -5
        end
        player:updateEvent(0, 0, 0, 0, 0, 0, 0, reply)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
