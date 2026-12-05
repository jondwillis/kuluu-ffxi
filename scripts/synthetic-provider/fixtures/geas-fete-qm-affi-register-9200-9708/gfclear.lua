-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-f6s0.27.89). Not LSB-produced behaviour.
-- func: gfclear [go]
-- desc: Clears every spawned mob of Escha - Zi'Tah (288) and holds the zone clear for HOLD_S seconds, so the Eschan Shadow
-- Dragons cannot kill a character at the Geas Fete ??? before the Talk. Mobs get no respawn, are hidden and despawned,
-- repeated every STEP_MS. The fixture monster gfMob (default 17957298) is kept. With "go" the character is then moved to the
-- first ??? (-238, 0, 612) with no zone argument, so the hold timer survives. Stage the character at Affi first (registry staging).
-- Selector: player:setLocalVar('gfMob', id) keeps another monster. Run it only on the lock server.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 's',
}

local ZONE = 288
local ZONE_MOB_BASE = 16777216 + ZONE * 4096 -- first mob actor id of the zone; the ??? NPCs follow the mobs
local LAST_MOB = 17957436
local KEEP = 17957298
local STEP_MS = 3000
local HOLD_S = 150

local function clearZone(keep)
    local cleared = 0
    for id = ZONE_MOB_BASE, LAST_MOB do
        if id ~= keep then
            local mob = GetMobByID(id)
            if mob ~= nil and mob:isSpawned() then
                pcall(function() mob:setRespawnTime(0) end)
                pcall(function() mob:setStatus(xi.status.DISAPPEAR) end)
                DespawnMob(id)
                cleared = cleared + 1
            end
        end
    end
    return cleared
end

local function hold(player, keep, left)
    clearZone(keep)
    if left > 0 then
        player:timer(STEP_MS, function(p)
            hold(p, keep, left - 1)
        end)
    end
end

commandObj.onTrigger = function(player, arg)
    if player:getZoneID() ~= ZONE then
        player:printToPlayer("Go to Escha - Zi'Tah (288) first.")
        return
    end
    local keep = player:getLocalVar('gfMob')
    if keep == 0 then
        keep = KEEP
    end
    player:setLocalVar('gfClear', 1)
    local cleared = clearZone(keep)
    player:printToPlayer(string.format('gfclear: %d mobs cleared, holding %d s.', cleared, HOLD_S))
    player:timer(STEP_MS, function(p)
        hold(p, keep, HOLD_S * 1000 / STEP_MS)
    end)
    if arg == 'go' then
        player:setPos(-238, 0, 609.5, 64)
    end
end

return commandObj
