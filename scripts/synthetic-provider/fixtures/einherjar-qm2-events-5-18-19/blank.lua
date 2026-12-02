-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.69.2). Not LSB-produced behaviour.
-- Area: Hazhalm Testing Grounds (78)
--  NPC: unnamed director 17097390 (npcs.yaml script blank, model 52, no position)
-- Event 19 lives in this actor's block of ROM4/0/83.DAT, so the event must start with this actor as target.
-- Every blank actor in the zone loads this file; only 17097390 reacts.
-- p1 = 1 shows menu 8124 row 2 ("Odin hasn't told me anything."). p7 is the player race, which
-- selects the camera scheduler variant. Set synObjective to 1 for line 8137 after the event (a probe).
-----------------------------------
---@type TNpcEntity
local entity = {}

local director = 17097390

entity.onTrigger = function(player, npc)
    if npc:getID() ~= director then
        return
    end

    player:startEvent(19, 0, player:getLocalVar('synRow2'), 0, 0, 0, 0, 0, player:getRace())
end

entity.onEventFinish = function(player, csid, option, npc)
    if csid == 19 and player:getLocalVar('synObjective') == 1 then
        player:messageSpecial(8137)
    end
end

return entity
