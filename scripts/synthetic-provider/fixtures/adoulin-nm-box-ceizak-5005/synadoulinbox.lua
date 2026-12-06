-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-f6s0.27.80). Not LSB-produced behaviour.
-- func: synadoulinbox [on|off]
-- desc: Places and shows the Ceizak Battlegrounds Treasure Box (actor 17846757) beside the player and gives item 1065.
-- A GM chat line is limited to about 130 bytes, so this command replaces two long !exec lines and !additem.
--   on  (default) moves the box 2.5 yalms in front of the player, gives it the coffer model 969, shows it with setStatus(NORMAL) and adds one
--       Orvail Box Key (item 1065) unless the player already has one. Talk to the box: the NPC[1e5] overlay of this
--       fixture starts event 5005.
--   off hides the box again (setStatus(DISAPPEAR)) and puts it back at the origin.
-- Run it only on the lock server. A lock release resets the database but not the running map; use off.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 's',
}

local ZONE_CEIZAK_BATTLEGROUNDS = 261
local BOX = 17846757
local ORVAIL_BOX_KEY = 1065
-- Model 969 is the Shami's Trove coffer, recorded from a drawn chest (kuluu-next-h6oq). Both clients draw it.
local BOX_MODEL = 969

commandObj.onTrigger = function(player, mode)
    mode = mode or 'on'
    if player:getZoneID() ~= ZONE_CEIZAK_BATTLEGROUNDS then
        player:printToPlayer('Go to Ceizak Battlegrounds (261) first.')
        return
    end

    local box = GetNPCByID(BOX)
    if not box then
        player:printToPlayer(string.format('Actor %d not found.', BOX))
        return
    end

    if mode == 'on' then
        local rot = player:getRotPos()
        local angle = rot * math.pi / 128
        box:setPos(player:getXPos() + 2.5 * math.cos(angle), player:getYPos(), player:getZPos() - 2.5 * math.sin(angle), (rot + 128) % 256)
        box:setModelId(BOX_MODEL)
        box:setStatus(xi.status.NORMAL)
        if not player:hasItem(ORVAIL_BOX_KEY) then
            player:addItem(ORVAIL_BOX_KEY, 1)
        end
        player:printToPlayer('Box shown in front of you. Talk to it (event 5005).')
    elseif mode == 'off' then
        box:setStatus(xi.status.DISAPPEAR)
        box:setPos(0, -9.999, 0, 0)
        player:printToPlayer('Box hidden.')
    else
        player:printToPlayer('!synadoulinbox [on|off]')
    end
end

return commandObj
