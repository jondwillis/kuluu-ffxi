-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.8.1). Not LSB-produced behaviour.
-- Area: Chocobo Circuit (70)
--  NPC: Laujaquetemps, actor 17064070 (published by data/zones/chocobo_circuit/npcs.yaml)
-- This overlay starts original client event 212 on the published actor. The event offers the odds
-- board (choice 2) and the racecard (choice 1). Parameters come from the
-- static survey: parameter 5 = seconds until betting closes, parameter 7 = board and race selector.
-- No betting, ticket, odds or race state is implemented. The odds and racecard data come from injected
-- packets (fixtures chocobet-odds-0x073, cr074-race, cr074-ent, cr074-name, cr074-end).
-- Event id and parameter roles come from the pinned event file ROM4/0/75.DAT (kuluu-next-f6s0.27.8.1).
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrigger = function(player, npc)
    player:startEvent(212, 0, 0, 0, 0, 600, 0, 0, 0)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
