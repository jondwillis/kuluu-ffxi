-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1). Not LSB-produced behaviour.
-- Area: Ru'Lude Gardens (243)
--  NPC: Explorer Moogle, actor 17772773 (published by data/zones/rulude_gardens/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from the pinned event file ROM/21/52.DAT (kuluu-next-f6s0.27.38).
-- Parameters 1, 1, 1 follow the earlier synthetic !cs trial (kuluu-next-f6s0.27.38). The overlay replaces the image script that delegates to xi.mogTablet.
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrigger = function(player, npc)
    player:startEvent(10111, 1, 1, 1)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
