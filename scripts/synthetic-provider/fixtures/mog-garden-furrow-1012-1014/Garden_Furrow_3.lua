-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.24.15). Not LSB-produced behaviour.
-- Area: Mog Garden (280)
--  NPC: Garden Furrow, actor 17924130 (published by data/zones/mog_garden/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event ids
-- on the published actor with parameters chosen by the trial driver. No dialogue, eligibility,
-- trade validation or persistence is implemented. Event ids come from ROM/303/28.DAT (zone 280 events).
-- Harvest (kuluu-next-f6s0.24.15.2): the furrow actors have no result event. 'Harvest crops' then 'Yes'
-- sends update option 18 inside the Talk event; the reply's zero p0 and p1 empty the furrow, and the
-- finish gives synReward (default 4366). The award and its item are synthetic.
-- Parameters are named in the registry entry. Selectors are per-player local variables set with
-- GM chat, for example !exec player:setLocalVar('synS', 1). Talk uses preset synS, Trade uses synT,
-- and an update reply uses synU. With a selector at 0, synE/synTE and synP0..synP7 give a free probe.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17924130

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.

local talk = {
    { e = 1014, p = { 3, 4466, 0, 5400, 0, 0, 0, 2 } }, -- stage 2 growing, seed, 5400 s to next stage
    { e = 1014, p = { 3, 4466, 0, 1800, 0, 0, 0, 2 } }, -- stage 2 growing, 1800 s (minutes-only line)
    { e = 1014, p = { 3, 4466, 0, 30, 0, 0, 0, 2 } }, -- stage 2 growing, 30 s (imminent probe)
    { e = 1014, p = { 3, 4466, 4467, 3600, 0, 0, 0, 3 } }, -- stage 3 fertilized
    { e = 1014, p = { 3, 4466, 0, 0, 3, 0, 0, 4 } }, -- stage 4 matured, 3 sprouts
    { e = 1014, p = { 3, 4466, 0, 0, 1, 0, 0, 4 } }, -- stage 4 matured, 1 sprout
    { e = 1014, p = { 3, 4466, 0, 7200, 0, 0, 0, 1 } }, -- stage 1 just planted
    { e = 1014, p = { 3, 0, 0, 0, 0, 0, 0, 0 } }, -- empty furrow, stage 0
}

local tradeList = {
    { e = 1008, p = { -1, 0, 0, 0, 0, 0, 0, 0 } }, -- seed trade, traded item as p0
    { e = 1008, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- seed trade refusal, p0 0
    { e = 1011, p = { -1, 0, 0, 0, 0, 0, 0, 0 } }, -- fertilizer trade, traded item as p0
    { e = 1011, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- fertilizer trade refusal, p0 0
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
-- With synU at 0 only the harvest update is answered.
entity.onEventUpdate = function(player, csid, option, npc)
    local s = player:getLocalVar('synU')
    if s == 0 and csid == talk[1].e and option == 18 then
        player:updateEvent(0, 0, 0, 0, 0, 0, 0, 0)
        return
    end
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
    if csid ~= talk[1].e or option ~= 18 then
        return
    end
    local reward = player:getLocalVar('synReward')
    if reward == 0 then
        reward = 4366
    end
    npcUtil.giveItem(player, reward)
end

return entity
