-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.61.1). Not LSB-produced behaviour.
-- Area: Mamook (65)
--  Mob: Mamool Ja Savant, actor 17043472 (published by data/zones/mamook/mobs.yaml)
-- The image script is empty (weapon_break mixin only). It stands in for a Besieged beastmen attacker; no level 12 stat or Besieged rule is applied.
-- The overlay keeps the mob still and passive. Every 8 s it acts once on the nearest player in the zone,
-- cycling through the steps below. It stops after 12 actions or when the mob dies or despawns.
-- A step is { kind, id }: 'spell' calls castSpell and 'skill' calls useMobAbility, as the GM commands do.
-- No campaign, besieged or limbus rules, damage balance, healing logic or reward exist here.
-----------------------------------
---@type TMobEntity
local entity = {}

local steps =
{
    { 'skill', 1923 }, -- firespit, mob_skills row 1923
    { 'skill', 1925 }, -- stave_toss, mob_skills row 1925
    { 'skill', 1921 }, -- forceful_blow, mob_skills row 1921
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
