-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.24.8). Not LSB-produced behaviour.
-- Area: Mog Garden (280)
--  NPC: Flotsam, actor 17924150 (published by data/zones/mog_garden/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event ids
-- on the published actor with parameters chosen by the trial driver. No dialogue, eligibility,
-- trade validation, reward or persistence is implemented. Event ids come from ROM/303/28.DAT (zone 280 events).
-- Parameters are named in the registry entry. Selectors are per-player local variables set with
-- GM chat, for example !exec player:setLocalVar('synS', 1). Talk uses preset synS, Trade uses synT,
-- and an update reply uses synU (flotsam: 1 item every time, 2 zero, 3 item once then zero). With a selector at 0, synE/synTE and synP0..synP7 give a free probe.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17924150

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.

local talk = {
    { e = 1065, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- nothing to dispose, p0 0
    { e = 1065, p = { 4466, 0, 0, 0, 0, 0, 0, 0 } }, -- item to dispose, p0 item
}

-- Update replies: { p = { eight parameters } }.
-- Mapping (kuluu-next-f6s0.24.21): event 1065 never reads the start p0. After Pick it up. the client
-- sends an event update and reads p0 from the reply. p0 nonzero opens query 7413 (Posthaste/Wait), p0 zero
-- ends the event. Posthaste sends a second update, so a reply that keeps p0 nonzero asks again.
local upd = {
    { p = { 4466, 0, 0, 0, 0, 0, 0, 0 } }, -- reply p0 item 4466: query 7413 on every update
    { p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- reply p0 zero: nothing to dispose, event ends
    { p = { 4466, 0, 0, 0, 0, 0, 0, 0 } }, -- first reply p0 item 4466, later replies p0 zero (7413 once, then Posthaste ends)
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
    player:setLocalVar('synUc', 0)
    local ev, p = pick(player, npc, talk, 'synS', 'synE', true)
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
        if s == 3 then
            local count = player:getLocalVar('synUc')
            player:setLocalVar('synUc', count + 1)
            if count > 0 then p = { 0, 0, 0, 0, 0, 0, 0, 0 } end
        end
    end
    if p then
        player:updateEvent(p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
    end
end

entity.onEventFinish = function(player, csid, option, npc)
    -- Synthetic shore state, not LSB-produced: LSB has no flotsam script. Event 1065 end parameter 1
    -- awards synReward (default 4306) with npcUtil.giveItem, parameter 2 (Posthaste) discards, and either hides
    -- the actor. synHide 0 keeps the actor visible for a repeat. Wait ends with 0x40000000 and changes nothing.
    if csid ~= 1065 or (option ~= 1 and option ~= 2) then
        return
    end
    if option == 1 then
        local reward = player:getLocalVar('synReward')
        if reward == 0 then
            reward = 4306
        end
        npcUtil.giveItem(player, reward)
    end
    if player:getLocalVar('synHide') ~= 1 then
        npc:setStatus(xi.status.DISAPPEAR)
    end
end

return entity
