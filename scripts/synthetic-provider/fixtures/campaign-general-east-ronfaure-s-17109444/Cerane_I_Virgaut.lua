-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.61.1; actor moved to a placed mob by kuluu-next-4y3c.2). Not LSB-produced behaviour.
-- Area: East Ronfaure [S] (81)
--  Mob: Cerane I Virgaut, actor 17109444 (published with an at: position by data/zones/east_ronfaure_s/mobs.yaml)
-- The image has no script for this mob. It stands in for an Allied Forces general: a humanoid actor that uses generic mob abilities.
-- The overlay keeps the mob still and passive. Every 8 s it acts once on the nearest player in the zone,
-- cycling through the steps below. It stops after 12 actions or when the mob dies or despawns.
-- A step is { kind, id }: 'spell' calls castSpell and 'skill' calls useMobAbility, as the GM commands do.
-- No campaign, besieged or limbus rules, damage balance, healing logic or reward exist here.
-----------------------------------
---@type TMobEntity
local entity = {}

local steps =
{
    { 'skill', 1737 }, -- vorpal_blade, mob_skills row 1737
    { 'skill', 1735 }, -- javelin_throw, mob_skills row 1735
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
