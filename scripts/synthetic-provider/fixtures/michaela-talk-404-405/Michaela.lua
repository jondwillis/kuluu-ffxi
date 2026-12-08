-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1). Not LSB-produced behaviour.
-- Area: Chocobo Circuit (70)
--  NPC: Michaela, actor 17064140 (published by data/zones/chocobo_circuit/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from the pinned event file ROM4/0/75.DAT (kuluu-next-f6s0.27.19).
-- Parameters stay zero, except in the trophy Trade route below.
--
-- Trophy Trade route (kuluu-next-f6s0.27.78, survey-5ef9-w13). A Trade whose first item is a race trophy, cup or stand
-- starts event 404 on the first such Trade of a player and 405 on the next, then repeats. Parameter 0 is the first item
-- id, parameter 1 the item count, parameter 2 is 1 when the slots hold more than one item id (a mixed Trade). The
-- parameter meaning is not decoded; the values are arbitrary probes. Nothing is consumed or given. Item ids come from
-- vendor/server/sql/item_basic.sql: cups 303-305, trophies 307-308, stands 375-377 (gold trophy 306 is absent there).
-- Any other Trade keeps the stand-slot probe below.
--
-- Settlement route (kuluu-next-f6s0.27.19.4). A Trade of exactly one trophy or cup plus one stand, one of each, is
-- settled before the probe route runs. The rule set is synthetic, not retail; the pinned text rows 9841-9857 only
-- describe handing in a trophy with its matching stand and an engraving confirmation.
--   * Same type (gold 303/375, mythril 304 or 307/376, bronze 305 or 308/377): starts event 405 with parameters 0
--     and 1 set to the trophy and stand ids. The Trade closes without consuming; the pair waits in local variables.
--   * Mixed type: refused with one chat line, no event, no item change.
--   * Event 405 finish with option SETTLE_CONFIRM_OPTION removes both items and raises the character variable
--     syntheticDisplay_<gold|mythril|bronze> by one. Any other option cancels with no change.
--   * The Yes row sends option 0 and the No row sends 1 (kuluu-next-f6s0.27.19.5). The Esc value is uncaptured. The retail display item and storage are unknown.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next id in the list. The counter is a per-player local variable, so each client cycles on its own.
local ids = { 404, 405 }

entity.onTrigger = function(player, npc)
    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #ids)
    player:startEvent(ids[n + 1], 0, 0, 0, 0, 0, 0, 0, 0)
end

-- Observed on the c2s 0x05B EndPara of event 405 in both clients: the Yes row sends 0, the No row sends 1.
local SETTLE_CONFIRM_OPTION = 0
local TAG = '[synthetic provider] '
local trophyType = { [303] = 'gold', [304] = 'mythril', [305] = 'bronze', [307] = 'mythril', [308] = 'bronze' }
local standType = { [375] = 'gold', [376] = 'mythril', [377] = 'bronze' }

-- Returns the trophy id and stand id of a one-trophy, one-stand Trade with one of each, or nil.
local function offeredPair(trade)
    local slots = trade.getSlotCount and trade:getSlotCount() or 1
    local trophy, stand
    for i = 0, slots - 1 do
        local id = trade:getItemId(i)
        if id and id > 0 then
            if trade:getItemQty(id) ~= 1 then
                return nil
            end
            if trophyType[id] and not trophy then
                trophy = id
            elseif standType[id] and not stand then
                stand = id
            else
                return nil
            end
        end
    end
    if trophy and stand then
        return trophy, stand
    end
    return nil
end

local function settleTrade(player, trade)
    local trophy, stand = offeredPair(trade)
    if not trophy then
        return false
    end
    player:confirmTrade()
    if trophyType[trophy] ~= standType[stand] then
        player:printToPlayer(TAG .. 'Refused: trophy ' .. trophy .. ' (' .. trophyType[trophy] .. ') does not match stand ' .. stand .. ' (' .. standType[stand] .. '). Nothing changed.')
        return true
    end
    player:setLocalVar('syntheticPairTrophy', trophy)
    player:setLocalVar('syntheticPairStand', stand)
    player:startEvent(405, trophy, stand, 0, 0, 0, 0, 0, 0)
    return true
end

local trophyIds = { [303] = true, [304] = true, [305] = true, [307] = true, [308] = true, [375] = true, [376] = true, [377] = true }

local function trophyTrade(player, trade)
    local first = trade:getItemId(0)
    if not trophyIds[first] then
        return false
    end
    local mixed = 0
    local slots = trade.getSlotCount and trade:getSlotCount() or 1
    for i = 1, slots - 1 do
        if trade:getItemId(i) ~= first then
            mixed = 1
        end
    end
    local n = player:getLocalVar('syntheticTrophy')
    player:setLocalVar('syntheticTrophy', (n + 1) % 2)
    player:startEvent(404 + n, first, trade:getItemCount(), mixed, 0, 0, 0, 0, 0)
    -- Close the trade container without consuming items. Otherwise the server warns "left a trade open" at event end.
    player:confirmTrade()
    return true
end

-- Trade starts 404 with a stand parameter probe: the n-th Trade sets parameter slot n (1-8, then wraps) to 1.
-- The slot that carries the stand choice is undecoded (kuluu-next-f6s0.27.19).
entity.onTrade = function(player, npc, trade)
    if settleTrade(player, trade) then
        return
    end
    if trophyTrade(player, trade) then
        return
    end
    local n = player:getLocalVar('syntheticTrade')
    player:setLocalVar('syntheticTrade', (n + 1) % 8)
    local p = { 0, 0, 0, 0, 0, 0, 0, 0 }
    p[n + 1] = 1
    player:startEvent(404, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
    local trophy = player:getLocalVar('syntheticPairTrophy')
    local stand = player:getLocalVar('syntheticPairStand')
    if csid ~= 405 or trophy == 0 or stand == 0 then
        return
    end
    player:setLocalVar('syntheticPairTrophy', 0)
    player:setLocalVar('syntheticPairStand', 0)
    if option ~= SETTLE_CONFIRM_OPTION then
        player:printToPlayer(TAG .. 'Engraving cancelled. Nothing changed.')
        return
    end
    -- Settle only while both items are still held, so the delta is all or nothing.
    if not (player:hasItem(trophy) and player:hasItem(stand)) then
        player:printToPlayer(TAG .. 'Refused: the offered items are no longer held. Nothing changed.')
        return
    end
    player:delItem(trophy, 1)
    player:delItem(stand, 1)
    local key = 'syntheticDisplay_' .. trophyType[trophy]
    local count = player:getCharVar(key) + 1
    player:setCharVar(key, count)
    player:printToPlayer(TAG .. 'Delta: -' .. trophy .. ' -' .. stand .. '; ' .. trophyType[trophy] .. ' display count ' .. count .. '.')
end

return entity
