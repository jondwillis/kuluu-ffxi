-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.28.14). Not LSB-produced behaviour.
-- Area: Western Adoulin (256)
--  NPC: Shabi, actor 17826177 (published by data/zones/western_adoulin/npcs.yaml)
-- The image has no working handler for this actor.
-- This overlay starts original client event ids on the published actor with parameters chosen by
-- the trial driver. No dialogue, eligibility, reward or persistence is implemented here. Event ids
-- come from ROM9/5/53.DAT. Parameters are named in the registry entry.
-- Selectors are per-player local variables set with GM chat, for example
-- !exec player:setLocalVar('synS', 1). Talk uses preset synS and an update reply uses synU.
-- With synS at 0, synE and synP0..synP7 give a free probe. With every selector at 0 each Talk starts the next default step (cycle table).
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17826177

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.
local talk = {
    { e = 5300, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 5300 zero params
    { e = 5300, p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- 5300 p0 = 1
    { e = 5300, p = { 2, 0, 0, 0, 0, 0, 0, 0 } }, -- 5300 p0 = 2
    { e = 5300, p = { 3, 0, 0, 0, 0, 0, 0, 0 } }, -- 5300 p0 = 3
    { e = 5300, p = { 0, 1, 0, 0, 0, 0, 0, 0 } }, -- 5300 p1 = 1
    { e = 5300, p = { 0, 0, 1, 0, 0, 0, 0, 0 } }, -- 5300 p2 = 1
    { e = 5300, p = { 1, 3600, 0, 0, 0, 0, 0, 0 } }, -- 5300 p0 = 1, p1 = 3600 (hour limit probe)
}

local upd = {
    { p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- all zero
    { p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 = 1
    { p = { 1, 1, 0, 0, 0, 0, 0, 0 } }, -- p0 = 1, p1 = 1
}

-- Default steps when synS and synE are 0: each Talk starts the next step of this list, cycling per player.
local cycle = {
    { e = 5300, p = { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { e = 5300, p = { 1, 0, 0, 0, 0, 0, 0, 0 } },
    { e = 5300, p = { 2, 0, 0, 0, 0, 0, 0, 0 } },
}

-- Purchase state (kuluu-next-hr5j). synH selects it per player; the stamp synBuy is os.time() of the last purchase.
--   synH 0: off, the reply is the synU preset.
--   synH 1: the first Purchase reply is a success (num[3] 0, num[4] 1065) and stamps synBuy; a Purchase reply
--           within an hour of the stamp is the refusal (num[3] 1, no item).
--   synH 2: as 1, and a Talk within the hour starts event 5300 with p0 = 0 (line 12789) instead of the offer.
--   synH 3: the first Talk stamps synBuy at once (a staged recent purchase), then as 1.
-- Reset with synBuy 0. The hour is Earth time. The refusal values come from the event script's branches in
-- docs/orvail-odyssey-segment-research-20261202.md Q1; the retail refusal value is not known.
local HOUR = 3600
local ITEM = 1065

local function recentPurchase(player)
    local t = player:getLocalVar('synBuy')
    return t > 0 and os.time() - t < HOUR
end

local function pick(player, npc, list, selector, eventVar)
    local s = player:getLocalVar(selector)
    local offset = npc:getID() - first
    local ev = nil
    local p = {}
    if s > 0 and list[s] then
        ev = list[s].e + offset
        for i = 1, 8 do p[i] = list[s].p[i] end
    else
        ev = player:getLocalVar(eventVar)
        for i = 0, 7 do p[i + 1] = player:getLocalVar('synP' .. i) end
        if ev == 0 then
            return nil, p
        end
    end
    return ev, p
end

entity.onTrigger = function(player, npc)
    local h = player:getLocalVar('synH')
    if h == 3 and player:getLocalVar('synBuy') == 0 then
        player:setLocalVar('synBuy', os.time())
    end
    if h == 2 and recentPurchase(player) then
        player:startEvent(5300 + npc:getID() - first, 0, 0, 0, 0, 0, 0, 0, 0)
        return
    end
    local ev, p = pick(player, npc, talk, 'synS', 'synE')
    if ev == nil then
        local steps = cycle
        local key = 'syntheticEvent' .. npc:getID()
        local n = player:getLocalVar(key)
        player:setLocalVar(key, (n + 1) % #steps)
        local step = steps[n + 1]
        local q = step.p
        player:startEvent(step.e + npc:getID() - first, q[1], q[2], q[3], q[4], q[5], q[6], q[7], q[8])
        return
    end
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

-- Reply to a client event update with eight parameters: preset synU, or synU0..synU7 when synU is 99.
-- With synU at 0 no reply is sent.
entity.onEventUpdate = function(player, csid, option, npc)
    local s = player:getLocalVar('synU')
    local h = player:getLocalVar('synH')
    local p = nil
    if h > 0 then
        if recentPurchase(player) then
            p = { 0, 0, 0, 1, 0, 0, 0, 0 }
        else
            player:setLocalVar('synBuy', os.time())
            p = { 0, 0, 0, 0, ITEM, 0, 0, 0 }
        end
    elseif s == 99 then
        p = {}
        for i = 0, 7 do p[i + 1] = player:getLocalVar('synU' .. i) end
    elseif s > 0 and upd[s] then
        p = upd[s].p
    end
    if p then
        player:updateEvent(p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])

    end
end

entity.onEventFinish = function(player, csid, option, npc)

end

return entity
