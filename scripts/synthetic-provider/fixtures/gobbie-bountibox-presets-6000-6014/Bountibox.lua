-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.14). Not LSB-produced behaviour.
-- Area: Bastok Mines (234)
--  NPC: Bountibox, actor 17735872 (published by data/zones/bastok_mines/npcs.yaml)
-- The image script is kept as the default. Presets add the Gobbie events it never starts.
-- This overlay starts original client event ids on the published actor with parameters chosen by
-- the trial driver. No dialogue, eligibility, reward or persistence is implemented here. Event ids
-- come from ROM/21/43.DAT. Parameters are named in the registry entry.
-- Selectors are per-player local variables set with GM chat, for example
-- !exec player:setLocalVar('synS', 1). Talk uses preset synS, Trade uses synT and an update reply uses synU.
-- With synS at 0, synE and synP0..synP7 give a free probe. With every selector at 0 the image handlers run unchanged.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17735872

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.
local talk = {
    { e = 6000, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- INTRO (first visit)
    { e = 6001, p = { 0, 0, 0, 0, 0, 0, 4480, 100 } }, -- DEFAULT, tally 100, no dial used, campaign dials hidden
    { e = 6001, p = { 1, 0, 0, 0, 0, 0, 4480, 100 } }, -- DEFAULT, special dial used (p0 = 1)
    { e = 6001, p = { 1, 1, 1, 1, 0, 0, 4480, 100 } }, -- DEFAULT, all four used bits set, tally 100
    { e = 6001, p = { 0, 0, 0, 0, 0, 0, 0, 100 } }, -- DEFAULT, campaign dials shown (hide flags 0), tally 100
    { e = 6001, p = { 0, 0, 0, 0, 0, 0, 4480, 5 } }, -- DEFAULT, tally 5 (below every dial cost)
    { e = 6002, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- HOLDING_ITEM zero params
    { e = 6005, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- DAILY_COOLDOWN zero params (undecoded)
    { e = 6006, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- HIT_MAX zero params (undecoded)
    { e = 6009, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- RESULT zero params (undecoded)
}

local tradeList = {
    { e = 6003, p = { -1, 0, 0, 0, 0, 0, 0, 0 } }, -- TRADE, item id in p0 (tally trade probe)
    { e = 6003, p = { -1, 1, 0, 0, 0, 0, 0, 0 } }, -- TRADE, item id in p0 and quantity 1 in p1 (probe)
    { e = 6004, p = { -1, 0, 0, 0, 0, 0, 0, 0 } }, -- BAD_TRADE, item id in p0
    { e = 6010, p = { -1, 6, 0, 0, 0, 0, 0, 0 } }, -- KEY_TRADE, item id and dial 6 (LSB layout)
    { e = 6012, p = { -1, 6, 0, 0, 0, 0, 0, 0 } }, -- FULL_INV, item id and dial 6 (LSB layout)
    { e = 6013, p = { -1, 0, 0, 0, 0, 0, 0, 0 } }, -- OTHER_BAD_TRADE, item id in p0
}

local upd = {
    { p = { 4096, 1, 0, 0, 0, 0, 0, 0 } }, -- spin result: item 4096, dial 1, status 0 (LSB layout)
    { p = { 1, 1, 1, 0, 0, 0, 0, 0 } }, -- not enough points: 1, dial 1, status 1 (LSB layout)
    { p = { 1, 6, 2, 0, 0, 0, 0, 0 } }, -- dial already used: 1, dial 6, status 2 (LSB layout)
    { p = { 100, 0, 0, 0, 0, 0, 0, 0 } }, -- tally trade result probe: tally 100 in p0
    { p = { 4096, 0, 0, 1, 0, 0, 0, 0 } }, -- inventory full exit: item 4096, 0, 0, 1 (LSB layout)
}

local events =
{
    INTRO           = 6000,
    DEFAULT         = 6001,
    HOLDING_ITEM    = 6002,
    TRADE           = 6003,
    BAD_TRADE       = 6004,
    DAILY_COOLDOWN  = 6005,
    HIT_MAX         = 6006,
    RESULT          = 6009,
    KEY_TRADE       = 6010,
    NO_THANKS       = 6011,
    FULL_INV        = 6012,
    OTHER_BAD_TRADE = 6013
}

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

entity.onTrade = function(player, npc, trade)
    local ev, p = pick(player, npc, tradeList, 'synT', 'synTE')
    if ev == nil then
        xi.gobbieMysteryBox.onTrade(player, npc, trade, events)
        return
    end
    local item = trade:getItemId(0)
    for i = 1, 8 do
        if p[i] == -1 then
            p[i] = item
        end
    end
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onTrigger = function(player, npc)
    local ev, p = pick(player, npc, talk, 'synS', 'synE')
    if ev == nil then
        xi.gobbieMysteryBox.onTrigger(player, npc, events)
        return
    end
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

-- Reply to a client event update with eight parameters: preset synU, or synU0..synU7 when synU is 99.
-- With synU at 0 the native update handler runs.
entity.onEventUpdate = function(player, csid, option, npc)
    local s = player:getLocalVar('synU')
    local p = nil
    if s == 99 then
        p = {}
        for i = 0, 7 do p[i + 1] = player:getLocalVar('synU' .. i) end
    elseif s > 0 and upd[s] then
        p = upd[s].p
    end
    if p then
        player:updateEvent(p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
    else
        xi.gobbieMysteryBox.onEventUpdate(player, csid, option, events)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
    xi.gobbieMysteryBox.onEventFinish(player, csid, option, events)
end

return entity
