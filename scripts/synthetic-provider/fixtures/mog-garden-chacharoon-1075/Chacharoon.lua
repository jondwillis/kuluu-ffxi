-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.9). Not LSB-produced behaviour.
-- Area: Mog Garden (280)
--  NPC: Chacharoon, actors 17924231 and 17924232 (Talk event 1088) (published by data/zones/mog_garden/npcs.yaml)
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
local first = 17924231

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.

local talk = {
    { e = 1075, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- zero params
    { e = 1075, p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 bit0 set (farewell line flag)
    { e = 1075, p = { 0, 1, 0, 0, 0, 0, 0, 0 } }, -- p1 cheer key item set
    { e = 1075, p = { 0, 0, 1, 0, 0, 0, 0, 0 } }, -- p2 stored state 1
    { e = 1075, p = { 1048576, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 bit20 set (menu hide probe)
    { e = 2047, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2047 (zero params, first actor)
    { e = 2048, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2048 (zero params, first actor)
    { e = 2050, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2050 (zero params, first actor)
    { e = 2051, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2051 (zero params, first actor)
    { e = 2052, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2052 (zero params, first actor)
    { e = 2055, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2055 (zero params, first actor)
    { e = 2056, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2056 (zero params, first actor)
    { e = 2057, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2057 (zero params, first actor)
    { e = 2058, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2058 (zero params, first actor)
    { e = 2059, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2059 (zero params, first actor)
    { e = 2061, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2061 (zero params, first actor)
    { e = 2066, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2066 (zero params, first actor)
    { e = 2074, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- result scene 2074 (zero params, first actor)
}

-- Update replies: { p = { eight parameters } }.
local upd = {
    { p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- reply all zero
    { p = { 0, 1, 0, 0, 0, 0, 0, 0 } }, -- reply p1 cheer key item set
    { p = { 0, 0, 1, 0, 0, 0, 0, 0 } }, -- reply p2 state 1
}

-- Actors whose Talk event is not first-actor event plus offset.
local special = { [17924232] = 1088 }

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
end

return entity
