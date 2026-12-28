-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-w7r7.17). Not LSB-produced behaviour. Lock server only.
-- func: synmob [off|<model>|hold [model]|skill <id>|r<race>[,<gear word>...]]
-- desc: Spawns a chaseable, killable level 1 dynamic mob beside the player in a zone without mob_spawn_points rows.
-- `synthetic_provider.py local N synmob --zone Z --model M` seeds mob_groups group 990000+Z and a mob_pools copy
-- with model M, then restarts the map. This command uses that group in the zone the player stands in.
--   no argument inserts the mob 4 yalms east of the player and makes it aggressive toward the player.
--   a number does the same with that model id set before the spawn, so one seeded group serves many
--   models without a map restart (scripts/synmob_death_batch.py relies on it).
--   r<race> spawns the static race mob that `synmob --race` adds to the zone data, with up to eight hex slot
--   words head..ranged: `!synmob r1,1036,2005,3066,4066,5066,610c`. A new line replaces that race's gear.
--   hold [model] inserts the mob without enmity, not aggressive and fixed in place, so it stays idle.
--     Use it for idle rows. The other forms chase at once, so the client never sees the idle state.
--   skill <id> makes every live mob of this command use mob skill <id> on the player. A held mob has no battle
--     target, so `!mobskill` alone does nothing for a skill aimed at an enemy. The player must be in the
--     skill's range. For a self-target skill, target the mob and use `!mobskill <id>`.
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
local RACE_ACT_INDEX = 1015

-- Look words arrive in packet order: head, body, hands, legs, feet, main, sub, ranged.
local GEAR_SLOTS = { 4, 5, 6, 7, 8, 0, 1, 2 }

local mobs = {}

local function engage(player, mob, hold)
    mob:setSpawn(player:getXPos() + 4, player:getYPos(), player:getZPos(), player:getRotPos())
    mob:setDropID(0)
    if hold then
        mob:setAggressive(false)
    end
    mob:spawn()
    if hold then
        -- LSB's spawn restores the saved mob mods and starts a roam path, so the pin goes on after it.
        mob:setMobMod(xi.mobMod.NO_MOVE, 1)
        mob:setMobMod(xi.mobMod.ROAM_DISTANCE, 0)
        mob:clearPath()
        mob:setPos(player:getXPos() + 4, player:getYPos(), player:getZPos(), player:getRotPos())
    else
        mob:addEnmity(player, 1, 1)
    end
    table.insert(mobs, mob)
end

local function insert(player, model, hold)
    local zoneId = player:getZoneID()
    local mob = player:getZone():insertDynamicEntity({
        objtype = xi.objType.MOB,
        name = 'Synmob',
        x = player:getXPos() + 4,
        y = player:getYPos(),
        z = player:getZPos(),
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
    engage(player, mob, hold)
    return mob
end

-- The explicit target makes LSB start the skill without enmity, so a held mob stays idle and in place.
local function useSkill(player, skillId)
    local count = 0
    for _, mob in ipairs(mobs) do
        if mob:isSpawned() then
            mob:setTP(1000)
            mob:useMobAbility(skillId, player)
            count = count + 1
        end
    end
    player:printToPlayer(string.format('Asked %d mobs to use skill %d.', count, skillId))
end

local function spawnRace(player, race, words)
    local mob = GetMobByID(0x1000000 + player:getZoneID() * 4096 + RACE_ACT_INDEX + race)
    if not mob then
        player:printToPlayer('No race mob here: run synthetic_provider.py local N synmob --race first.')
        return
    end
    if mob:isSpawned() then
        player:printToPlayer('This race mob is up: run !synmob off first.')
        return
    end
    local index = 0
    for word in (words .. ',0,0,0,0,0,0,0,0'):gmatch('%x+') do
        index = index + 1
        if index <= #GEAR_SLOTS then
            mob:setModelId(tonumber(word, 16), GEAR_SLOTS[index])
        end
    end
    engage(player, mob)
    player:printToPlayer(string.format('Spawned race %d as %d.', race, mob:getID()))
end

commandObj.onTrigger = function(player, mode, value)
    local hold = mode == 'hold'
    if hold then
        mode = value
    end
    if mode == 'skill' and not hold then
        local skillId = math.floor(tonumber(value) or 0)
        if skillId < 1 or skillId > 0xFFFF then
            player:printToPlayer('!synmob skill <id>: id is 1..65535')
        else
            useSkill(player, skillId)
        end
    elseif mode == 'off' then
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
    elseif mode:match('^r[1-8]$') or mode:match('^r[1-8],[%x,]+$') then
        spawnRace(player, tonumber(mode:sub(2, 2)), mode:sub(4))
    elseif tonumber(mode) then
        local model = math.floor(tonumber(mode))
        if model < 0 or model > 0xFFFF then
            player:printToPlayer('!synmob <model>: model is 0..65535')
        elseif insert(player, model, hold) then
            player:printToPlayer(string.format('Spawned model %d; mobs: %d.', model, #mobs))
        end
    else
        player:printToPlayer('!synmob [off|<model>|hold [model]|skill <id>|r<race>[,<gear word>...]]')
    end
end

return commandObj
