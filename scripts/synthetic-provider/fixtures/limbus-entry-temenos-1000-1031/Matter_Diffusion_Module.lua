-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-4bg1, census gap kuluu-next-f6s0.27.74). Not LSB-produced behaviour.
-- Area: Temenos (37)
--  NPC: Matter Diffusion Module, actor 16929278 (published by data/zones/temenos/npcs.yaml; the script name is shared
--       by about 30 other module actors with their own event ids, so the overlay acts only on this id)
-- The image has no handler for this actor. This overlay starts original client event 1000 with zero parameters.
-- The event id comes from ROM3/0/103.DAT (SHA256 6f7476fe29755783399fb74ac30b9b62685e37e8f11b6b543117276c7325fddf,
-- game 30261102_0, block 1). The client text near it is 7232 "Use the device?" and 7236 "Enter which tower?" in the
-- Temenos zone text (ROM3/2/47.DAT); which of them event 1000 shows is undecoded.
-- Floor change: with !exec player:setLocalVar('synLimbus',1) the event end prints its option so the first hold learns the
-- values. The floor itself changes with a GM !pos (a PROBE destination typed per client); no tower rule exists.
-----------------------------------
---@type TNpcEntity
local entity = {}

local MODULE = 16929278

entity.onTrigger = function(player, npc)
    if npc:getID() ~= MODULE then
        return
    end
    player:startEvent(1000, 0, 0, 0, 0, 0, 0, 0, 0)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
    if csid ~= 1000 or player:getLocalVar('synLimbus') ~= 1 then
        return
    end
    player:printToPlayer('[synthetic provider] Event ' .. csid .. ' ended with option ' .. option .. '.')
end

return entity
