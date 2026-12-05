-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.82). Not LSB-produced behaviour.
-- Area: Southern San d'Oria (230)
--  NPC: Enigmatic Footprints, actor 17720015 (published by data/zones, no script in the image)
-- Starts original client event 3636 (the "Enter D. San d'Oria (Shared)?" menu) on Talk. The parameters are
-- probes: set per-player locals with GM chat, e.g. !exec player:setLocalVar('synP0', 1).
-- On finish, the option is printed. With synGo set to 1 and a nonzero option, the player is moved
-- to zone 294 at the origin (a probe, not a retail entry position).
-----------------------------------
---@type TNpcEntity
local entity = {}

local EVENT = 3636
local TARGET = 294

entity.onTrigger = function(player, npc)
    local p = {}
    for i = 0, 7 do
        p[i + 1] = player:getLocalVar('synP' .. i)
    end
    player:startEvent(EVENT, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
    player:printToPlayer('[synthetic provider] event ' .. csid .. ' finished with option ' .. option, xi.msg.channel.SYSTEM_3)
    if player:getLocalVar('synGo') == 1 and option ~= 0 then
        player:setPos(0, 0, 0, 0, TARGET)
    end
end

return entity
