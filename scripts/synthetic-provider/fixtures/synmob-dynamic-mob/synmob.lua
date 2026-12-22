-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-w7r7.17). Not LSB-produced behaviour. Lock server only.
-- func: synmob [off|<model>|hold [model]]
-- desc: Spawns a chaseable, killable level 1 dynamic mob beside the player in a zone without mob_spawn_points rows.
-- `synthetic_provider.py local N synmob --zone Z --model M` seeds mob_groups group 990000+Z and a mob_pools copy
-- with model M, then restarts the map. This command uses that group in the zone the player stands in.
--   no argument inserts the mob 4 yalms east of the player and makes it aggressive toward the player.
--   a number does the same with that model id set before the spawn, so one seeded group serves many
--   models without a map restart (scripts/synmob_death_batch.py relies on it).
--   hold [model] inserts the mob without enmity, not aggressive and fixed in place, so it stays idle.
--     Use it for idle rows. The other forms chase at once, so the client never sees the idle state.
--   off despawns every mob this command inserted.
-- A GM chat line is limited to about 130 bytes, so a command replaces a long !exec line.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 'ss',
}

local GROUP_BASE = 990000

local mobs = {}

local function insert(player, model, hold)
    local zoneId = player:getZoneID()
    local x = player:getXPos() + 4
    local y = player:getYPos()
    local z = player:getZPos()
    local mob = player:getZone():insertDynamicEntity({
        objtype = xi.objType.MOB,
        name = 'Synmob',
        x = x,
        y = y,
        z = z,
        rotation = player:getRotPos(),
        groupId = GROUP_BASE + zoneId,
        groupZoneId = zoneId,
        minLevel = 1,
        maxLevel = 1,
        releaseIdOnDisappear = true,
        onMobDeath = function() end,
    })
    if not mob then
        player:printToPlayer('insertDynamicEntity returned nil: run synthetic_provider.py local N synmob first.')
        return nil
    end
    if model then
        mob:setModelId(model)
    end
    mob:setSpawn(x, y, z, player:getRotPos())
    mob:setDropID(0)
    if hold then
        mob:setAggressive(false)
        mob:setMobMod(xi.mobMod.NO_MOVE, 1)
    end
    mob:spawn()
    if not hold then
        mob:addEnmity(player, 1, 1)
    end
    table.insert(mobs, mob)
    return mob
end

commandObj.onTrigger = function(player, mode, heldModel)
    local hold = mode == 'hold'
    if hold then
        mode = heldModel
    end
    if mode == 'off' then
        local count = #mobs
        for _, mob in ipairs(mobs) do
            DespawnMob(mob:getID())
        end
        mobs = {}
        player:printToPlayer(string.format('Despawned %d mobs.', count))
    elseif mode == nil or mode == '' then
        if insert(player, nil, hold) then
            player:printToPlayer(string.format('Spawned mobs: %d.', #mobs))
        end
    elseif tonumber(mode) then
        local model = math.floor(tonumber(mode))
        if model < 0 or model > 0xFFFF then
            player:printToPlayer('!synmob <model>: model is 0..65535')
        elseif insert(player, model, hold) then
            player:printToPlayer(string.format('Spawned model %d; mobs: %d.', model, #mobs))
        end
    else
        player:printToPlayer('!synmob [off|<model>|hold [model]]')
    end
end

return commandObj
