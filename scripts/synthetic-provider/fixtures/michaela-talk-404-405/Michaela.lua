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
end

return entity
