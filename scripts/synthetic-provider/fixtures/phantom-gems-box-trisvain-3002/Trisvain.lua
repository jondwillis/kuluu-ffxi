-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1). Not LSB-produced behaviour.
-- Area: Northern San d'Oria (231)
--  NPC: server actor 17723820 (script Trisvain). Both clients list this actor id as "Phantom gems Box".
-- Event id 3002 comes from block 274 of the pinned event file ROM/21/40.DAT, the block for this actor id.
-- p0 = local variable synP0 (bit N set offers gem row N, clear hides it) and p1 = synP1 (the count shown
-- as "N left"). Both are zero by default. Dialogue, menus and prompts come from the client's event data.
-- No eligibility, gem selection, reward or persistence is implemented.
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrigger = function(player, npc)
    player:startEvent(3002, player:getLocalVar('synP0'), player:getLocalVar('synP1'), 0, 0, 0, 0, 0, 0)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
