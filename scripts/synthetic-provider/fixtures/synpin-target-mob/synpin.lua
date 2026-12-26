-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-dwfc.5.25). Not LSB-produced behaviour.
-- func: synpin <mobId> [distance] | synpin free <mobId>
-- desc: Spawns one mob in front of the commanding player, pinned and unkillable, so /targetnpc, Tab and /ma "<spell>" <t> can target it.
-- The pin is applied BEFORE the spawn and in the same server tick as the placement. With !mobhere followed by separate
-- NO_MOVE and setUnkillable lines the reference mob left view within 2 s and Tab never targeted it (survey-131d-w117).
-- The mob gets NO_MOVE, NO_DESPAWN, setUnkillable, no pathing, auto attacks off and no drops. Distance defaults to 4 yalms.
-- free releases it again (movement and kill rules restored, then despawn). State lives in the running map server only.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 'ss',
}

local DEFAULT_DISTANCE = 4

local function usage(player)
    player:printToPlayer('!synpin <mobId> [distance] | !synpin free <mobId>')
end

local function holdStill(mob)
    mob:setMobMod(xi.mobMod.NO_MOVE, 1)
    mob:setMobMod(xi.mobMod.ROAM_DISTANCE, 0)
    mob:setMobMod(xi.mobMod.NO_DESPAWN, 1)
    mob:setMobMod(xi.mobMod.NO_AGGRO, 1)
end

local function pin(player, mobId, distance)
    local mob = GetMobByID(mobId)
    if not mob then
        player:printToPlayer('Invalid mobID.')
        return
    end
    if player:getZoneID() ~= mob:getZoneID() then
        player:printToPlayer('The mob is in another zone.')
        return
    end

    -- Rotation is 0..255 for a full turn; 0 faces +x and 64 faces -z.
    local angle = player:getRotPos() * 2 * math.pi / 256
    local x = player:getXPos() + distance * math.cos(angle)
    local y = player:getYPos()
    local z = player:getZPos() - distance * math.sin(angle)

    holdStill(mob)
    mob:setUnkillable(true)
    mob:setDropID(0)
    mob:setSpawn(x, y, z, player:getRotPos() + 128)
    if not mob:isSpawned() then
        SpawnMob(mobId)
        -- LSB's spawn restores the saved mob mods, so the pin goes on again.
        holdStill(mob)
    end
    mob:clearPath()
    mob:setAutoAttackEnabled(false)
    mob:setPos(x, y, z, player:getRotPos() + 128, player:getZoneID())
    mob:setHP(mob:getMaxHP())
    mob:lookAt(player:getPos())
    player:printToPlayer(string.format('Pinned %s %d at %.1f yalms.', mob:getName(), mobId, distance))
end

local function free(player, mobId)
    local mob = GetMobByID(mobId)
    if not mob then
        player:printToPlayer('Invalid mobID.')
        return
    end
    mob:setUnkillable(false)
    mob:setMobMod(xi.mobMod.NO_MOVE, 0)
    mob:setMobMod(xi.mobMod.NO_DESPAWN, 0)
    mob:setMobMod(xi.mobMod.NO_AGGRO, 0)
    mob:setAutoAttackEnabled(true)
    DespawnMob(mobId)
    player:printToPlayer(string.format('Freed and despawned %d.', mobId))
end

commandObj.onTrigger = function(player, first, second)
    if first == 'free' and tonumber(second) then
        free(player, tonumber(second))
    elseif tonumber(first) then
        pin(player, tonumber(first), tonumber(second) or DEFAULT_DISTANCE)
    else
        usage(player)
    end
end

return commandObj
