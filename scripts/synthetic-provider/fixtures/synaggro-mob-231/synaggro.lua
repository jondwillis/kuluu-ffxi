-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-1xu0). Not LSB-produced behaviour. Lock server only.
-- func: synaggro [hold|release|off]
-- desc: Spawns an aggressive Goblin Digger beside the player in a San d'Oria city zone, held until released.
-- mob_spawn_points has no rows in zones 230 and 231, so the mob uses the group seeded by
-- `synthetic_provider.py sql` (see the registry entry synaggro-mob-231). The seed rows are reset by a lock release.
--   hold (default) inserts the dynamic mob 6 yalms east of the player and sets it passive, so a shop window can open.
--   release makes the mob aggressive and gives it enmity for the player, so it attacks.
--   off despawns every mob this command inserted.
-- A GM chat line is limited to about 130 bytes, so a command replaces a long !exec line.
-- The command loads at map start. Run `off` before the lock release.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 's',
}

-- Group seeded for zone 231; the same rows serve zone 230 through groupZoneId.
local GROUP_ID = 9231
local GROUP_ZONE = 231

local mobs = {}

local function usage(player)
    player:printToPlayer('!synaggro [hold|release|off]')
end

local function insert(player)
    local zone = player:getZone()
    local mob = zone:insertDynamicEntity({
        objtype = xi.objType.MOB,
        name = 'Goblin_Digger',
        x = player:getXPos() + 6,
        y = player:getYPos(),
        z = player:getZPos(),
        rotation = player:getRotPos(),
        groupId = GROUP_ID,
        groupZoneId = GROUP_ZONE,
        minLevel = 1,
        maxLevel = 1,
        releaseIdOnDisappear = true,
        onMobDeath = function() end,
    })
    if not mob then
        player:printToPlayer('insertDynamicEntity returned nil: seed the group first (synthetic_provider.py sql).')
        return nil
    end
    mob:setSpawn(player:getXPos() + 6, player:getYPos(), player:getZPos(), player:getRotPos())
    mob:setDropID(0)
    mob:setAggressive(false)
    mob:spawn()
    table.insert(mobs, mob)
    return mob
end

commandObj.onTrigger = function(player, mode)
    mode = mode or 'hold'
    local zoneId = player:getZoneID()
    if zoneId ~= 230 and zoneId ~= 231 then
        player:printToPlayer('Go to Southern or Northern San d\'Oria (230, 231) first.')
        return
    end

    if mode == 'hold' then
        if insert(player) then
            player:printToPlayer(string.format('Held mobs: %d.', #mobs))
        end
    elseif mode == 'release' then
        for _, mob in ipairs(mobs) do
            mob:setAggressive(true)
            mob:addEnmity(player, 1, 1)
        end
        player:printToPlayer(string.format('Released %d mobs.', #mobs))
    elseif mode == 'off' then
        local count = #mobs
        for _, mob in ipairs(mobs) do
            DespawnMob(mob:getID())
        end
        mobs = {}
        player:printToPlayer(string.format('Despawned %d mobs.', count))
    else
        usage(player)
    end
end

return commandObj
