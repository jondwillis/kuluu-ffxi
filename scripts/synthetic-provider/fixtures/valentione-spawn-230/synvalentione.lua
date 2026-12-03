-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-f6s0.27.1.1). Not LSB-produced behaviour.
-- func: synvalentione [on|dyn|off]
-- desc: Spawns the Valentine's Day decorations and Valentione NPCs of Southern San d'Oria (zone 230).
-- A GM chat line is limited to about 130 bytes, so this command replaces a long !exec line.
--   on  (default) shows the published actors 17719826 and 17719827 (model 1293) and the Valentione NPCs
--       17719656..17719659 (data/zones/southern_san_doria/npcs.yaml, LSB 73e01519) with setStatus(NORMAL).
--   dyn also inserts one dynamic model 1293 NPC beside the player, the way the Starlight Celebration trees are
--       inserted (scripts/events/starlight_celebration.lua), as a route that needs no published actor.
--   off hides every actor this command showed (setStatus(DISAPPEAR)) and releases the dynamic ones.
-- Run it only on the lock server. A lock release resets the database but not the running map; use off.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 's',
}

local ZONE_SOUTHERN_SAN_DORIA = 230

-- Published ids: two nameless model 1293 decorations and four Valentione Single NPCs.
local published = { 17719826, 17719827, 17719656, 17719657, 17719658, 17719659 }

-- Ids of the dynamic entities inserted by this command since the map server started.
local dynamic = {}

local function usage(player)
    player:printToPlayer('!synvalentione [on|dyn|off]')
end

local function setPublished(player, status)
    local changed = 0
    for _, id in ipairs(published) do
        local npc = GetNPCByID(id)
        if npc then
            npc:setStatus(status)
            changed = changed + 1
        else
            player:printToPlayer(string.format('Actor %d not found.', id))
        end
    end
    return changed
end

commandObj.onTrigger = function(player, mode)
    mode = mode or 'on'
    if player:getZoneID() ~= ZONE_SOUTHERN_SAN_DORIA then
        player:printToPlayer('Go to Southern San d\'Oria (230) first.')
        return
    end

    if mode == 'on' or mode == 'dyn' then
        local changed = setPublished(player, xi.status.NORMAL)
        local spawned = 0
        if mode == 'dyn' then
            local zone = player:getZone()
            local rot = player:getRotPos()
            local npc = zone:insertDynamicEntity({
                objtype = xi.objType.NPC,
                name = '     ',
                look = 1293,
                x = player:getXPos() + 2,
                y = player:getYPos(),
                z = player:getZPos(),
                rotation = rot,
                widescan = 0,
                entityFlags = 2075,
                namevis = 104,
                releaseIdOnDisappear = true,
            })
            if npc then
                npc:setStatus(xi.status.NORMAL)
                table.insert(dynamic, npc:getID())
                spawned = 1
            else
                player:printToPlayer('insertDynamicEntity returned nil: no dynamic decoration.')
            end
        end
        player:printToPlayer(string.format('Showed %d published actors and %d dynamic.', changed, spawned))
    elseif mode == 'off' then
        local changed = setPublished(player, xi.status.DISAPPEAR)
        local released = 0
        for _, id in ipairs(dynamic) do
            local npc = GetNPCByID(id)
            if npc then
                npc:setStatus(xi.status.DISAPPEAR)
                released = released + 1
            end
        end
        dynamic = {}
        player:printToPlayer(string.format('Hid %d published actors and %d dynamic.', changed, released))
    else
        usage(player)
    end
end

return commandObj
