-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.24.8). Not LSB-produced behaviour.
-- Area: Mog Garden (280)
--  NPC: Coastal Fishing Net, actor 17924149 (published by data/zones/mog_garden/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event ids
-- on the published actor with parameters chosen by the trial driver. No dialogue, eligibility,
-- trade validation, reward or persistence is implemented. Event ids come from ROM/303/28.DAT (zone 280 events).
-- Parameters are named in the registry entry. Selectors are per-player local variables set with
-- GM chat, for example !exec player:setLocalVar('synS', 1). Talk uses preset synS, Trade uses synT,
-- and an update reply uses synU. With a selector at 0, synE/synTE and synP0..synP7 give a free probe.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17924149

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.

local talk = {
    { e = 1005, p = { 2, 0, 0, 0, 0, 0, 0, 0 } }, -- rank 2, no bait
    { e = 1005, p = { 2, 4466, 0, 0, 0, 0, 0, 0 } }, -- rank 2, bait item
}

local tradeList = {
    { e = 1004, p = { -1, 0, 0, 0, 0, 0, 0, 0 } }, -- bait trade, nothing baited
    { e = 1004, p = { -1, 4466, 0, 0, 0, 0, 0, 0 } }, -- bait trade, already baited
    { e = 1004, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- bait trade refusal, p0 0
}

-- Update replies: { p = { eight parameters } }.
local upd = {
}

-- Actors whose Talk event is not first-actor event plus offset.
local special = {  }

local function pick(player, npc, list, selector, eventVar, useSpecial)
    local s = player:getLocalVar(selector)
    local offset = npc:getID() - first
    local ev = nil
    local p = {}
    if s > 0 and list[s] then
        ev = list[s].e + offset
        for i = 1, 8 do p[i] = list[s].p[i] end
    else
        ev = player:getLocalVar(eventVar)
        if ev == 0 then ev = list[1].e + offset end
        for i = 0, 7 do p[i + 1] = player:getLocalVar('synP' .. i) end
    end
    if useSpecial and special[npc:getID()] and player:getLocalVar(eventVar) == 0 then
        ev = special[npc:getID()]
    end
    return ev, p
end

entity.onTrigger = function(player, npc)
    local ev, p = pick(player, npc, talk, 'synS', 'synE', true)
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onTrade = function(player, npc, trade)
    local ev, p = pick(player, npc, tradeList, 'synT', 'synTE', false)
    if p[1] == -1 then
        p[1] = trade:getItemId(0)
    end
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

-- Reply to a client event update with eight parameters: preset synU, or synU0..synU7 when synU is 99.
-- With synU at 0 no reply is sent.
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
    end
end

entity.onEventFinish = function(player, csid, option, npc)
    -- Synthetic award, not LSB-produced: LSB has no net script. Event 1005 end parameter 0 is Yes to
    -- "Raise the net?". Award follows the server rule of npcUtil.giveItem (Obtained line, refuses on full bag).
    if csid ~= 1005 or option ~= 0 then
        return
    end
    local reward = player:getLocalVar('synReward')
    if reward == 0 then
        reward = 4306
    end
    npcUtil.giveItem(player, reward)
end

return entity
