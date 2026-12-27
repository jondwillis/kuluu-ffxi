-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.18, extended by kuluu-next-f6s0.27.18.3). Not LSB-produced behaviour.
-- Area: Escha - Zi'tah (288)
--  NPC: Grimslight, actor 17957420 (published by data/zones/escha_zitah/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor. No eligibility, reward, inventory or persistence is implemented.
--
-- Selectors are per-player local variables set with GM chat, for example !exec player:setLocalVar('synP2', 1).
--   synEv      0 = event 900 (Grimslight procurement). 9250, 9251 or 9252 = an Escha chest event of the zone's
--              player block (temporary item chest, item chest, locked chest), started on this actor.
--   synP0..7   the eight start parameters; all zero by default.
--     900:        p0 item id, p1 key item id (nonzero = it breaks), p2 nonzero = inventory full.
--     9250-9252:  p1 and p2 hold two 16-bit item ids each (low half first), p5 lock state (1 = locked),
--                 p6 tries left, p7 previous number.
--   synNext    number shown after a dial twist (0 = 50)
--   synUnlock  1 = the next dial twist opens the lock
-- The chest replies keep p1, p2, p5, p6 and p7 current: a taken item's half is cleared and a failed twist costs one try.
-----------------------------------
---@type TNpcEntity
local entity = {}

local MSG_GUESS = 7627 -- "The randomly generated number was N" line of this zone
local MSG_GONE = 7630 -- "The treasure chest has disappeared." line of this zone

local function lv(player, name)
    return player:getLocalVar(name)
end

local function params(player)
    local p = {}
    for i = 0, 7 do
        p[i + 1] = lv(player, 'synP' .. i)
    end
    return p
end

local function reply(player)
    local p = params(player)
    player:updateEvent(0, p[2], p[3], 0, 0, p[6], p[7], p[8])
end

entity.onTrigger = function(player, npc)
    local ev = lv(player, 'synEv')
    if ev == 0 then
        ev = 900
    end
    local p = params(player)
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
    if csid < 9250 or csid > 9252 then
        return
    end
    local op = option % 65536
    local arg = math.floor(option / 65536)
    if op == 1 then
        local name = arg < 2 and 'synP1' or 'synP2'
        local word = lv(player, name)
        if arg % 2 == 0 then
            word = word - word % 65536
        else
            word = word % 65536
        end
        player:setLocalVar(name, word)
    elseif op == 2 then
        local number = lv(player, 'synNext')
        if number == 0 then
            number = 50
        end
        local open = lv(player, 'synUnlock') == 1
        player:messageSpecial(MSG_GUESS, number, open and 0 or 1)
        if open then
            player:setLocalVar('synP5', 0)
        else
            player:setLocalVar('synP6', math.max(lv(player, 'synP6') - 1, 0))
            player:setLocalVar('synP7', number)
        end
    elseif op == 3 then
        player:messageSpecial(MSG_GONE)
    end
    reply(player)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
