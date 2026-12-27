-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.15.3). Not LSB-produced behaviour.
-- Areas: Promyvion-Holla (16), Promyvion-Dem (18), Promyvion-Mea (20)
--  NPC: the unnamed actors 16843087, 16851311 and 16859516 (script name blank in npcs.yaml)
-- The image has no blank script for these zones. Talk starts event rpProm (53 to 58, default 54)
-- with p7 = rpWord (race, name and personality word, default 3089). Every other actor with the
-- script name blank stays silent. No quest or fellow record is changed.
-----------------------------------
---@type TNpcEntity
local entity = {}

local actors = { [16843087] = true, [16851311] = true, [16859516] = true }

entity.onTrigger = function(player, npc)
    if not actors[npc:getID()] then return end
    local ev = player:getLocalVar('rpProm')
    if ev < 53 or ev > 58 then ev = 54 end
    local word = player:getLocalVar('rpWord')
    if word == 0 then word = 3089 end
    player:startEvent(ev, 0, 0, 0, 0, 0, 0, 0, word)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
