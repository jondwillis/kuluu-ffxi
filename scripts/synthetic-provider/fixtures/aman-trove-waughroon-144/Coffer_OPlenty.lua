-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.22.2). Not LSB-produced behaviour.
-- A.M.A.N. Trove, Waughroon Shrine (144). Logic lives in scripts/globals/aman_trove.lua (fixture aman-trove-horlais-139).
-----------------------------------
---@type TMobEntity
local entity = {}

entity.onMobSpawn = function(mob)
    xi.amanTrove.onChestSpawn(mob)
end

entity.onTrigger = function(player, mob)
    xi.amanTrove.onChestTrigger(player, mob)
end

entity.onMobEngage = function(mob, target)
    xi.amanTrove.onChestEngage(mob, target)
end

entity.onMobFight = function(mob, target)
    xi.amanTrove.onMimicFight(mob, target)
end

entity.onMobDisengage = function(mob)
    xi.amanTrove.onMimicDisengage(mob)
end

entity.onMobDeath = function(mob, player, optParams)
    xi.amanTrove.onMimicDeath(mob, player, optParams)
end

return entity
