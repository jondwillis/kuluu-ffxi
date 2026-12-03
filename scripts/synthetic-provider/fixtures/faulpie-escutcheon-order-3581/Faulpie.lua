-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.29.17). Not LSB-produced behaviour.
-- Area: Southern San d'Oria (230)
--  NPC: Faulpie, actor 17719379, Leathercraft Guild Master (!pos -178.882 -2 9.891 230)
-- LSB has no Escutcheon customer-order handler. This overlay keeps the guild master handlers and, when
-- the leased character has synEscIdx set, starts original event 3581 with the order parameters and
-- holds the order in character variables. It also wraps xi.roe.onRecordTrigger once, so a successful
-- synthesis of the ordered item marks the order done inside or outside a fixed radius of Diadonour
-- (West Ronfaure, zone 100, actor 17187500). Every printed line starts with "[synthetic provider]".
-- Hook route (xi-trial image, LSB 73e01519, read-only): the map server calls xi.roe.onRecordTrigger for
-- a synthesis only for a record the player has active with trigger xi.roeTrigger.SUCCESSFUL_SYNTHESIS
-- (records 57 and 108-115). The ordered item is in no 108-115 record, so record 57 (Total Successful
-- Synthesis Attempts) must be active. Lua cannot add a record: setEminenceProgress changes only an active
-- one, and only c2s 0x10C adds one. `synthetic_provider.py place` writes record 57 into chars.eminence
-- while the character is offline, and the next login makes it active. Params carry the item as
-- params.itemid. Talk prints a warning line when record 57 is not active.
-- Request indices 1-9 are customer orders. Indices 10-12 are the proximity-exempt control.
-- No retail rule is claimed: the radius, the slot of the request index and the printed lines are probes.
--
-- Character variables, set with GM chat, for example !exec player:setCharVar('synEscIdx', 1):
--   synEscIdx    0 = ordinary guild master (default). 1..12 = request index for the next Talk.
--   synEscItem   ordered item id, default 851 (the item of the forced replay).
--   synEscSlot   event parameter slot (1..8) that carries the request index, default 2.
--   synEscRadius radius in yalms around Diadonour, default 50.
--   synEscState  0 none, 1 ordered, 2 done at the customer or exempt, 3 done away from the customer.
-- Talk with state 0 and an index starts the order. Talk with state 1 repeats event 3581. Talk with
-- state 2 or 3 prints the delivery line and clears the order. Synthesis result lines come from the
-- server, not from the client DAT text.
-----------------------------------
---@type TNpcEntity
local entity = {}

local EVENT = 3581
local DIADONOUR = 17187500
local DIADONOUR_ZONE = 100
local TAG = '[synthetic provider] '

local function say(player, text)
    player:printToPlayer(TAG .. text, xi.msg.channel.SYSTEM_3)
end

-- Wrap the synthesis record trigger once. The wrapper is global, so a script reload does not stack it.
if not xi.synEscutcheonWrapped then
    xi.synEscutcheonWrapped = true
    local base = xi.roe.onRecordTrigger

    xi.roe.onRecordTrigger = function(player, recordID, params)
        local crafted = params and (params.itemid or params.itemID)
        if crafted and player:getCharVar('synEscState') == 1 then
            say(player, 'Synthesis record seen for item ' .. tostring(crafted) .. '.')
        end

        if
            crafted and
            player:getCharVar('synEscState') == 1 and
            crafted == player:getCharVar('synEscItem')
        then
            local idx = player:getCharVar('synEscIdx')
            local radius = player:getCharVar('synEscRadius')
            if radius == 0 then
                radius = 50
            end

            local near = false
            if player:getZoneID() == DIADONOUR_ZONE then
                local customer = GetNPCByID(DIADONOUR)
                near = customer ~= nil and player:checkDistance(customer) <= radius
            end

            if idx >= 10 or near then
                player:setCharVar('synEscState', 2)
                say(player, 'Order done. Synthesis at the customer or exempt from proximity.')
            else
                player:setCharVar('synEscState', 3)
                say(player, 'Order done. Reminder: craft this request near the customer in West Ronfaure.')
            end
        end

        return base(player, recordID, params)
    end
end

entity.onTrade = function(player, npc, trade)
    xi.crafting.guildMasterOnTrade(player, npc, trade)
end

entity.onTrigger = function(player, npc)
    local idx = player:getCharVar('synEscIdx')
    if idx == 0 then
        xi.crafting.guildMasterOnTrigger(player, npc)
        return
    end

    local state = player:getCharVar('synEscState')
    if state >= 2 then
        say(player, state == 2 and 'Delivery: order accepted.' or 'Delivery: order accepted away from the customer.')
        player:setCharVar('synEscState', 0)
        player:setCharVar('synEscIdx', 0)
        return
    end

    local item = player:getCharVar('synEscItem')
    if item == 0 then
        item = 851
        player:setCharVar('synEscItem', item)
    end

    local slot = player:getCharVar('synEscSlot')
    if slot < 1 or slot > 8 then
        slot = 2
    end

    local p = { item, 0, 1, 0, 0, 0, 0, 1 }
    p[slot] = idx
    player:setCharVar('synEscState', 1)
    if not player:hasEminenceRecord(57) then
        say(player, 'Record 57 is not active, so a synthesis cannot complete the order. Log out and run place.')
    end

    player:startEvent(EVENT, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
    if csid ~= EVENT then
        xi.crafting.guildMasterOnEventFinish(player, csid, option, npc)
    end
end

return entity
