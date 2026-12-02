-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.61.1). Not LSB-produced behaviour.
-- Area: Jugner Forest [S] (82)
--  Mob: Goblin Field Doctor, actor 17113422 (published by data/zones/jugner_forest_s/mobs.yaml)
-- The image has no script for this mob. It stands in for a Campaign physician NPC: it heals and enhances the player.
-- The overlay keeps the mob still and passive. Every 8 s it acts once on the nearest player in the zone,
-- cycling through the steps below. It stops after 12 actions or when the mob dies or despawns.
-- A step is { kind, id }: 'spell' calls castSpell and 'skill' calls useMobAbility, as the GM commands do.
-- No campaign, besieged or limbus rules, damage balance, healing logic or reward exist here.
-----------------------------------
---@type TMobEntity
local entity = {}

local steps =
{
    { 'spell', 4 }, -- xi.magic.spell.CURE_IV
    { 'spell', 46 }, -- xi.magic.spell.PROTECT_IV
    { 'spell', 57 }, -- xi.magic.spell.HASTE
}

local periodMs = 8000
local maxActions = 12

local function nearestPlayer(mob)
    local best = nil
    local bestDist = math.huge
    for _, person in pairs(mob:getZone():getPlayers()) do
        local dist = mob:checkDistance(person)
        if dist < bestDist then
            best = person
            bestDist = dist
        end
    end

    return best
end

local function act(mob, count)
    if count >= maxActions or not mob:isAlive() or not mob:isSpawned() then
        return
    end

    local target = nearestPlayer(mob)
    if target then
        local step = steps[(count % #steps) + 1]
        if step[1] == 'spell' then
            mob:castSpell(step[2], target)
        else
            mob:useMobAbility(step[2], target)
        end

        count = count + 1
    end

    mob:timer(periodMs, function(mobArg)
        act(mobArg, count)
    end)
end

entity.onMobSpawn = function(mob)
    mob:setMobMod(xi.mobMod.NO_AGGRO, 1)
    mob:setMobMod(xi.mobMod.NO_MOVE, 1)
    mob:timer(periodMs, function(mobArg)
        act(mobArg, 0)
    end)
end

return entity
