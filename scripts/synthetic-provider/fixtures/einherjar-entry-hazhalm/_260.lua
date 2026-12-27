-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.69.5). Not LSB-produced behaviour.
-- Area: Hazhalm Testing Grounds (78)
--  NPC: Entry Gate (_260), actor 17097343. Stock LSB script plus one added branch.
-- Stock LSB never answers the event 3 update, so the reply that picks key item line 8059 is unreachable.
-- Added branch, onEventUpdate csid 3: with the per-player local var synEin3 set, reply updateEvent with p0 39 and p7 1.
-- Set it with GM chat after !zone 78: !exec player:setLocalVar('synEin3', 1). Clear it with 0. Local vars reset on zoning.
-- synEin3 2 replies p7 2 (line 8069) and 3 replies p7 3 (line 8081); the p7 map comes from the event 3 decode.
-- With synEin3 at 0 or unset the script behaves exactly like stock LSB.
-- Chamber list branch (kuluu-next-f6s0.27.69.2), per-player local vars, both 0 = stock:
--   synMask  event 2 and 3 chamber hide mask p5 (bit n hides row n). 0x1000 shows all eleven chambers.
--   synReg   registration result for any chamber pick: 4 accepted, 3 refused.
-- With either var set, the Smoldering Lamp trade skips the stock enable and requirement checks. With synReg set,
-- no chamber, Glowing Lamp or re-entry lockout is created, and the traded lamp is released at the event end.
-- Warning probe 8075 needs no overlay: !exec player:messageSpecial(zones[78].text.TIMEOUT_WARNING_SECONDS, 30)
-----------------------------------
local ID = zones[xi.zone.HAZHALM_TESTING_GROUNDS]
-----------------------------------
---@type TNpcEntity
local entity = {}

local function synthetic(player)
    return player:getLocalVar('synMask') ~= 0 or player:getLocalVar('synReg') ~= 0
end

local function chamberMask(player)
    local mask = player:getLocalVar('synMask')
    if mask ~= 0 then
        return mask
    end
    return xi.einherjar.getChambersMenu(player)
end

local function releaseLamp(player)
    local tradeContainer = player:getTrade()
    if not tradeContainer then
        return
    end

    tradeContainer:clean()
end

entity.onTrade = function(player, npc, trade)
    if not xi.einherjar.settings.EINHERJAR_ENABLED and not synthetic(player) then
        return
    end

    if npcUtil.tradeHasExactly(trade, { xi.item.SMOLDERING_LAMP }) then
        if not synthetic(player) and not xi.einherjar.meetsRequirementsForReservation(player) then
            releaseLamp(player)
            return
        end

        player:startEvent(2,
                0,
                xi.besieged.getMercenaryRank(player),
                xi.einherjar.settings.EINHERJAR_KO_EXPEL_TIME,
                xi.einherjar.settings.EINHERJAR_REENTRY_TIME,
                0, -- Unknown
                chamberMask(player),
                xi.item.SMOLDERING_LAMP,
                xi.item.GLOWING_LAMP
        )
        -- Continued in onEventUpdate 2
    end

    if npcUtil.tradeHasExactly(trade, { xi.item.GLOWING_LAMP }) then
        local lampObj = trade:getItem()
        local lampData = xi.einherjar.decypherLamp(lampObj)

        releaseLamp(player)
        local chamberData = xi.einherjar.getChamber(lampData.chamberId)

        if not chamberData then
            xi.einherjar.voidLamp(player, lampObj)
            player:messageSpecial(ID.text.REQUIREMENTS_UNMET)
            return
        end

        if not xi.einherjar.meetsRequirementsForEntry(player, lampData.chamberId) then
            return
        end

        player:setLocalVar('[ein]requestedChamber', lampData.chamberId)
        player:setLocalVar('[ein]requestedStart', lampData.startTime)

        player:startEvent(3,
                0x1D + lampData.chamberId,
                xi.besieged.getMercenaryRank(player),
                xi.einherjar.settings.EINHERJAR_KO_EXPEL_TIME,
                xi.einherjar.settings.EINHERJAR_REENTRY_TIME,
                0, -- Unknown
                chamberMask(player),
                xi.item.SMOLDERING_LAMP,
                xi.item.GLOWING_LAMP
        )
        -- Continued in onEventFinish 3,1
    end
end

entity.onTrigger = function(player, npc)
    -- TODO: Entry point for The Rider Cometh
    -- If The Rider Cometh is flagged, no lockout message will show
    -- but the battlefield selection menu will show up
    local lockout = xi.einherjar.isLockedOut(player)
    if lockout ~= 0 then
        player:messageSpecial(ID.text.ENTRY_PROHIBITED, lockout)
        return
    end

    player:messageSpecial(ID.text.GATE_FIRMLY_CLOSED)
end

entity.onEventUpdate = function(player, csid, option, npc)
    if csid == 3 then
        local variant = player:getLocalVar('synEin3')
        if variant >= 1 and variant <= 3 then
            local p0 = variant == 1 and 39 or 0
            player:updateEvent(p0, 0, 0, 0, 0, 0, 0, variant)
        end
        return
    end

    local result = player:getLocalVar('synReg')
    if csid == 2 and result ~= 0 and option >= 1 and option <= 11 then
        player:updateEvent(0,
            10,
            xi.einherjar.settings.EINHERJAR_KO_EXPEL_TIME,
            xi.einherjar.settings.EINHERJAR_REENTRY_TIME,
            0,
            chamberMask(player),
            xi.item.SMOLDERING_LAMP,
            xi.item.GLOWING_LAMP
        )
        player:instanceEntry(npc, result)
        return
    end

    if csid == 2 and (option >= 1 and option <= 10) then
        local mask = xi.einherjar.getChambersMenu(player)
        local chamberEntry = xi.einherjar.chambers[option]

        if not chamberEntry or bit.band(mask, chamberEntry.menu) ~= 0 then
            releaseLamp(player)
            print(string.format("Einherjar: %s attempted to reserve a chamber they don't have access to.", player:getName()))
            player:messageSpecial(ID.text.COULD_NOT_GATHER_DATA)
            player:instanceEntry(npc, 3)
            return
        end

        player:updateEvent(0,
            10,
            xi.einherjar.settings.EINHERJAR_KO_EXPEL_TIME,
            xi.einherjar.settings.EINHERJAR_REENTRY_TIME,
            0,
            xi.einherjar.getChambersMenu(player),
            xi.item.SMOLDERING_LAMP,
            xi.item.GLOWING_LAMP
        )
        if player:getFreeSlotsCount() ~= 0 then
            local chamberData = xi.einherjar.getChamber(option)
            if chamberData then
                releaseLamp(player)
                player:instanceEntry(npc, 3) -- 3 == chamber reservation failed
                player:messageSpecial(ID.text.CHAMBER_OCCUPIED, option)
                return
            else
                chamberData = xi.einherjar.createNewChamber(option, player)
                if not chamberData then
                    releaseLamp(player)
                    player:messageSpecial(ID.text.COULD_NOT_GATHER_DATA)
                    player:instanceEntry(npc, 3)
                    return
                end
            end

            xi.einherjar.makeLamp(player, chamberData.id, chamberData.startTime, chamberData.endTime)
            xi.einherjar.recordLockout(player)
            player:instanceEntry(npc, 4)
            -- Continued in onEventFinish 2
        else
            releaseLamp(player)
            player:messageSpecial(ID.text.ITEM_CANNOT_BE_OBTAINED, xi.item.GLOWING_LAMP)
            player:instanceEntry(npc, 3)
        end
    end
end

entity.onEventFinish = function(player, csid, option)
    -- Player has registered their lamp
    if csid == 2 and player:getLocalVar('synReg') ~= 0 then
        releaseLamp(player)
    elseif csid == 2 then
        if option >= 65 and option <= 74 then -- > Rossweisse's Chamber < to < Odin's Chamber
            player:messageSpecial(ID.text.GLOWING_LAMP_OBTAINED, xi.item.GLOWING_LAMP)
            player:messageSpecial(ID.text.CLAIM_RELINQUISH, xi.item.GLOWING_LAMP, xi.einherjar.settings.EINHERJAR_RESERVATION_TIMEOUT)
            player:messageSpecial(ID.text.ITEM_OBTAINED, xi.item.GLOWING_LAMP)
            player:confirmTrade()
        else -- event cancelled
            releaseLamp(player)
        end
    elseif csid == 3 then
        releaseLamp(player)

        if option ~= 1 then
            return
        end

        local requestedChamber = player:getLocalVar('[ein]requestedChamber')
        local requestedStart = player:getLocalVar('[ein]requestedStart')
        player:setLocalVar('[ein]requestedChamber', 0)
        player:setLocalVar('[ein]requestedStart', 0)

        if requestedChamber == 0 or requestedStart == 0 then
            player:messageSpecial(ID.text.COULD_NOT_GATHER_DATA)
            return
        end

        local chamberData = xi.einherjar.getChamber(requestedChamber)
        if chamberData and chamberData.startTime == requestedStart then
            xi.einherjar.onChamberEnter(chamberData, player)
        end
    end
end

return entity
