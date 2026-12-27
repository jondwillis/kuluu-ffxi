-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.12.2). Not LSB-produced behaviour while the probe is on.
-- Area: Upper Jeuno (244)
--  NPC: Afdeen, actor 17776805 (published by data/zones/upper_jeuno/npcs.yaml)
-- The stock script starts travel event 179, which holds no instruction menu. The subject menu
-- (dialog 8607) is inside event 178 of the same actor block in the zone 244 event DAT, under the
-- row 'FAQ: What is Brenner?'. It needs no update reply.
-- Probe: !exec player:setLocalVar('synBrenner', 1) before Talk. Talk then starts event 178 with
-- eight zero parameters. Without it Talk and the option 1 travel behave as stock.
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrigger = function(player, npc)
    if player:getLocalVar('synBrenner') ~= 0 then
        player:startEvent(178, 0, 0, 0, 0, 0, 0, 0, 0)
    else
        player:startEvent(179)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
    if csid == 179 and option == 1 then
        player:setPos(0, 0, 0, 0, 44)
    end
end

return entity
