-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-f6s0.27.64). Not LSB-produced behaviour.
-- func: syndomain [step|run|clean]
-- desc: Plays a Domain Invasion encounter sequence in Escha - Ru'Aun (289) with fixed timing: Unity notice, elvorseal
-- admission, participation line, fence, phase strip, critical mass, evaluation, Domain Points award, Unity end, cleanup.
-- Line ids are the Ru'Aun zone message ids of docs/domain-invasion-research-20261202.md. Retail order, timing and carrier
-- of these lines are unobserved: the order below is a probe, not a record. Amounts are probes, not retail values.
--   unity      zone line 7041 (Unity tabulation begun)
--   admit      status 603 (Elvorseal) on the player, line 7607, move to the fence centre (0, -43.775, -238)
--   join       line 7772 (now participating)
--   fence      inject di-fence-blue-naga (0x075 blue fence, GateId 13)
--   phase      inject objective-phase-help-rows (generic 0x075 phase strip; no DI text exists in the pin)
--   critical   line 7786 with 5 minutes
--   evaluate   line 7767 with a count of 5
--   award      addCurrency domain_points (default 10, local var synDP) then line 7789 with acquired and held totals
--   unityend   zone line 7042 (Unity tabulation ended)
--   clean      inject di-fence-clear, objective-help-close, objective-clear-empty; remove status 603
--   run        every step above except clean, one per STEP_MS, then clean after the last
--   fight      kill-driven battle (kuluu-next-f6s0.27.85): phase 1 strip and 3 small mobs; their deaths inject the phase 2
--              strip (di-phase-2-gauge-35) and spawn the Naga Raja; its death injects the phase 3 strip
--              (di-phase-3-gauge-100), then evaluate, award, unityend and clean follow at STEP_MS. The award is the
--              real Domain Points grant of the boss kill. Mobs need the groups of the registry sql (9289, 9290).
--   fightoff   despawn the fight mobs and run clean
-- Run it only on the lock server. Selector: player:setLocalVar('synDP', n) sets the award amount.
-- Selector: player:setLocalVar('syFight', 1) makes `run` stop after fence and start the fight instead of the timed
-- phase, critical, evaluate and award steps. The players use setUnkillable and !raise as needed.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 's',
}

local ZONE = 289
local STEP_MS = 4000
local ELVORSEAL = 603

local GROUP_ZONE = 289
local SMALL_GROUP = 9289
local BOSS_GROUP = 9290
local CENTRE = { x = 0, y = -43.775, z = -238 }

local function inject(player, id)
    player:injectPacket('synthetic/' .. id .. '.bin')
end

local steps = {}

steps.unity = function(player)
    player:messageSpecial(7041)
end

steps.admit = function(player)
    player:addStatusEffect(ELVORSEAL, { power = 1, duration = 3600, origin = player, tick = 0, icon = ELVORSEAL })
    player:messageSpecial(7607, 0)
    -- No zone argument: a zone argument reloads the zone and drops the player timer that carries the run chain.
    player:setPos(0, -43.775, -238, 0)
end

steps.join = function(player)
    player:messageSpecial(7772)
end

steps.fence = function(player)
    inject(player, 'di-fence-blue-naga')
end

steps.phase = function(player)
    inject(player, 'objective-phase-help-rows')
end

steps.critical = function(player)
    player:messageSpecial(7786, 5)
end

steps.evaluate = function(player)
    player:messageSpecial(7767, 0, 5)
end

steps.award = function(player)
    local amount = player:getLocalVar('synDP')
    if amount == 0 then
        amount = 10
    end
    player:addCurrency('domain_points', amount)
    player:messageSpecial(7789, amount, player:getCurrency('domain_points'))
end

steps.unityend = function(player)
    player:messageSpecial(7042)
end

steps.clean = function(player)
    inject(player, 'di-fence-clear')
    inject(player, 'objective-help-close')
    inject(player, 'objective-clear-empty')
    player:delStatusEffect(ELVORSEAL)
end

local order = { 'unity', 'admit', 'join', 'fence', 'phase', 'critical', 'evaluate', 'award', 'unityend', 'clean' }
local fightOpening = { 'unity', 'admit', 'join', 'fence', 'fight' }
local fightClosing = { 'evaluate', 'award', 'unityend', 'clean' }

local function play(player, index, list)
    list = list or order
    local name = list[index]
    if name == nil then
        return
    end
    steps[name](player)
    player:timer(STEP_MS, function(p)
        play(p, index + 1, list)
    end)
end

local fightMobs = {}
local fightAlive = 0
local fightWave = 0

local function spawnMob(player, name, group, dx, dz)
    local mob = player:getZone():insertDynamicEntity({
        objtype = xi.objType.MOB,
        name = name,
        x = CENTRE.x + dx,
        y = CENTRE.y,
        z = CENTRE.z + dz,
        rotation = 0,
        groupId = group,
        groupZoneId = GROUP_ZONE,
        minLevel = 1,
        maxLevel = 1,
        releaseIdOnDisappear = true,
        onMobDeath = function(_, killer)
            fightAlive = fightAlive - 1
            if fightAlive <= 0 then
                steps.wavedone(killer or player)
            end
        end,
    })
    if not mob then
        player:printToPlayer('insertDynamicEntity nil: run the registry sql for groups 9289 and 9290.')
        return nil
    end
    mob:setSpawn(CENTRE.x + dx, CENTRE.y, CENTRE.z + dz, 0)
    mob:setDropID(0)
    mob:setAggressive(true)
    mob:spawn()
    mob:addEnmity(player, 1, 1)
    table.insert(fightMobs, mob)
    fightAlive = fightAlive + 1
    return mob
end

local function startWave(player, wave)
    fightWave = wave
    fightAlive = 0
    if wave == 1 then
        for _, dx in ipairs({ -8, 0, 8 }) do
            spawnMob(player, 'Goblin_Digger', SMALL_GROUP, dx, 8)
        end
    else
        spawnMob(player, 'Naga_Raja', BOSS_GROUP, 0, 8)
    end
    if fightAlive == 0 then
        player:printToPlayer(string.format('Wave %d did not spawn; stopping.', wave))
        fightWave = 0
    end
end

steps.fight = function(player)
    steps.phase(player)
    startWave(player, 1)
end

steps.wavedone = function(player)
    if fightWave == 1 then
        inject(player, 'di-phase-2-gauge-35')
        startWave(player, 2)
    elseif fightWave == 2 then
        fightWave = 0
        inject(player, 'di-phase-3-gauge-100')
        play(player, 1, fightClosing)
    end
end

steps.fightoff = function(player)
    for _, mob in ipairs(fightMobs) do
        DespawnMob(mob:getID())
    end
    fightMobs = {}
    fightAlive = 0
    fightWave = 0
    steps.clean(player)
end

commandObj.onTrigger = function(player, step)
    step = step or 'run'
    if player:getZoneID() ~= ZONE then
        player:printToPlayer("Go to Escha - Ru'Aun (289) first.")
        return
    end
    if step == 'run' then
        if player:getLocalVar('syFight') ~= 0 then
            play(player, 1, fightOpening)
        else
            play(player, 1)
        end
    elseif steps[step] then
        steps[step](player)
    else
        player:printToPlayer('!syndomain [unity|admit|join|fence|phase|critical|evaluate|award|unityend|clean|fight|fightoff|run]')
    end
end

return commandObj
