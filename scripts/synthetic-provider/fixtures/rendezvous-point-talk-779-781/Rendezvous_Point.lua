-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.15). Not LSB-produced behaviour.
-- Area: Northern San d'Oria (231)
--  NPC: Rendezvous Point, actor 17723650 (published by data/zones/northern_san_doria/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event ids
-- on the published actor with parameters chosen by the trial driver. No dialogue, eligibility,
-- trade validation, reward or persistence is implemented. Event ids come from ROM/21/40.DAT block 225.
-- Parameters are named in the registry entry. Selectors are per-player local variables set with
-- GM chat, for example !exec player:setLocalVar('synS', 1). Talk uses preset synS, Trade uses synT,
-- and an update reply uses synU. With a selector at 0, synE/synTE and synP0..synP7 give a free probe.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17723650

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.

local talk = {
    { e = 779, p = { 0, 0, 0, 0, 0, 0, 0, 3089 } }, -- 779 race 1 name 1 personality 3
    { e = 779, p = { 0, 0, 0, 0, 0, 0, 0, 1024 } }, -- 779 personality 1 race 0 name 0
    { e = 779, p = { 0, 0, 0, 0, 0, 0, 0, 12305 } }, -- 779 personality 12 race 1 name 1
    { e = 780, p = { 0, 0, 0, 0, 0, 0, 0, 3089 } }, -- 780 race 1 name 1 personality 3
    { e = 781, p = { 0, 0, 0, 0, 0, 0, 0, 3089 } }, -- 781 race 1 name 1 personality 3
    { e = 779, p = { 231, 0, 0, 0, 0, 0, 0, 3089 } }, -- 779 p0 231 (zone id) probe, race 1 name 1 personality 3
}

-- Update replies: { p = { eight parameters } }.
local upd = {
    { p = { 0, 0, 0, 0, 0, 0, 542, 0 } }, -- level 30, style 2 attacker
    { p = { 0, 0, 0, 0, 0, 0, 75, 0 } }, -- level 75, style 0 non-specific
    { p = { 0, 0, 0, 0, 0, 0, 1635, 0 } }, -- level 99, style 6 soothing healer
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

-- With no selector set, each Talk starts the next id in the list (the original fixture behaviour).
-- The counter is a per-player local variable, so each client cycles on its own.
local ids = { 779, 780, 781 }

entity.onTrigger = function(player, npc)
    if player:getLocalVar('synS') == 0 and player:getLocalVar('synE') == 0 then
        local n = player:getLocalVar('syntheticEvent')
        player:setLocalVar('syntheticEvent', (n + 1) % #ids)
        player:startEvent(ids[n + 1])
        return
    end
    local ev, p = pick(player, npc, talk, 'synS', 'synE', true)
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

-- Reply to a client event update. Preset synU (default 1) gives the eight parameters.
-- Only update menu 7 is answered, unless synUA is 1 (answer every update).
entity.onEventUpdate = function(player, csid, option, npc)
    local s = player:getLocalVar('synU')
    if s == 0 then s = 1 end
    if (option % 256) ~= 7 and player:getLocalVar('synUA') ~= 1 then
        return
    end
    local p = nil
    if s == 99 then
        p = {}
        for i = 0, 7 do p[i + 1] = player:getLocalVar('synU' .. i) end
    elseif upd[s] then
        p = upd[s].p
    end
    if p then
        player:updateEvent(p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
    end
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
