-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.17.7). Not LSB-produced behaviour.
-- Zone: Escha_RuAun (289)
-- The LSB engine binds zone callbacks when it loads this file, so a runtime replacement of Zone.onZoneIn (from Dremi.lua)
-- is never called. This file replaces the zone script. Everything outside the marked block copies LSB 73e01519
-- scripts/zones/Escha_RuAun/Zone.lua unchanged (the image digest in compose.yaml ships that tree).
-- Added: five seconds after a zone-in, a player with char variable vsBought 1 or vsReact 1 gets status 602 (3600 s) and the
-- 7835 line when 602 is not active. vsReact 2 disables it. Both variables are set by Dremi.lua or with !exec player:setCharVar.
-----------------------------------
---@type TZone
local zoneObject = {}

local domainInvasionFence = { pos = { x = 0.0, z = -210.0 }, radius = 25.0 }

-- SYNTHETIC BLOCK START
local ZONE_IN_DELAY = 5000 -- ms after the zone-in call, so the client has finished zoning
local STATUS_VORSEAL = 602
local MSG_GLOW = 7835 -- "Vorseal glows" zone line of this zone

local function vorsealReactivates(player)
    local react = player:getCharVar('vsReact')
    if react == 2 then
        return false
    end
    return react == 1 or player:getCharVar('vsBought') == 1
end

local function reactivate(player)
    if not vorsealReactivates(player) or player:hasStatusEffect(STATUS_VORSEAL) then
        return
    end
    player:addStatusEffect(STATUS_VORSEAL, { power = 1, duration = 3600, origin = player, tick = 0, icon = STATUS_VORSEAL })
    player:messageSpecial(MSG_GLOW)
end

zoneObject.vorsealWrapped = true -- tells Dremi.lua that this file already owns the zone-in hook
-- SYNTHETIC BLOCK END

zoneObject.onInitialize = function(zone)
    zone:registerCylindricalTriggerArea(1, domainInvasionFence.pos.x, domainInvasionFence.pos.z, domainInvasionFence.radius)
end

zoneObject.onZoneIn = function(player, prevZone)
    local cs = -1

    if
        player:getXPos() == 0 and
        player:getYPos() == 0 and
        player:getZPos() == 0
    then
        player:setPos(-0.371, -34.277, -466.98, 187)
    end

    -- SYNTHETIC BLOCK START
    player:timer(ZONE_IN_DELAY, function(p)
        reactivate(p)
    end)
    -- SYNTHETIC BLOCK END

    return cs
end

zoneObject.onConquestUpdate = function(zone, updatetype, influence, owner, ranking, isConquestAlliance)
end

zoneObject.onTriggerAreaEnter = function(player, triggerArea)
    if triggerArea:getTriggerAreaID() == 1 then -- Send updates as player moves in the Domain Invasion fence
        xi.domainInvasion.updateFence(player, domainInvasionFence, true)
    end
end

zoneObject.onTriggerAreaLeave = function(player, triggerArea)
    if triggerArea:getTriggerAreaID() == 1 then -- Send updates as player moves out of the Domain Invasion fence
        xi.domainInvasion.updateFence(player, domainInvasionFence, false)
    end
end

zoneObject.onEventUpdate = function(player, csid, option, npc)
end

zoneObject.onEventFinish = function(player, csid, option, npc)
end

return zoneObject
