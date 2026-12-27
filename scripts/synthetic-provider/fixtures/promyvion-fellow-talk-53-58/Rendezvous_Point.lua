-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.15.3). Not LSB-produced behaviour.
-- Areas: Promyvion-Holla (16), Promyvion-Dem (18), Promyvion-Mea (20)
--  NPC: Rendezvous Point, actors 16843081, 16851305 and 16859510
-- The image has no script for these actors. Each Talk starts event 53 of the actor's own block,
-- which is a bare END in the pinned event file. With rpReveal 1 the Talk also shows the zone's
-- unnamed event actor beside the player; its blank.lua overlay starts the investigation events.
-- The moved actor is zone state, so use a local server.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Rendezvous Point actor id to the unnamed actor that owns events 53 to 58 in the same zone.
local hidden = { [16843081] = 16843087, [16851305] = 16851311, [16859510] = 16859516 }

entity.onTrigger = function(player, npc)
    local id = hidden[npc:getID()]
    if not id then return end
    if player:getLocalVar('rpReveal') == 1 then
        local other = GetNPCByID(id)
        other:setPos(player:getXPos() + 2, player:getYPos(), player:getZPos(), 0)
        other:setStatus(xi.status.NORMAL)
    end
    player:startEvent(53)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
