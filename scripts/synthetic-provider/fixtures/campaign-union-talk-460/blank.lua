-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.61.5). Not LSB-produced behaviour.
-- Area: Jugner Forest [S] (82)
--  NPC: actor 17113845 (script name blank in data/zones/jugner_forest_s/npcs.yaml)
-- The image has no blank script. This overlay starts event 460 of that actor block only; every
-- other actor with the script name blank stays silent. Parameters, set per player:
--   p0 = synP0 (bit 0 union member, bit 6 spoils claim held)
--   p1 = synP1 (six-bit member counts of the five unions, lowest field first)
-- No union record is changed.
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrigger = function(player, npc)
    if npc:getID() ~= 17113845 then return end
    player:startEvent(460, player:getLocalVar('synP0'), player:getLocalVar('synP1'), 0, 0, 0, 0, 0, 0)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
