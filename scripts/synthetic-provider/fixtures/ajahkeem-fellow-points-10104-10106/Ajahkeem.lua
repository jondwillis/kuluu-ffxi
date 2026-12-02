-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2). Not LSB-produced behaviour.
-- Area: Ru'Lude Gardens (243)
--  NPC: Ajahkeem, actor 17772771 (published by data/zones/rulude_gardens/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event ids
-- on the published actor with parameters chosen by the trial driver. No dialogue, eligibility,
-- trade validation, reward or persistence is implemented. Event ids come from ROM/21/52.DAT block 195.
-- Parameters are named in the registry entry. Selectors are per-player local variables set with
-- GM chat, for example !exec player:setLocalVar('synS', 1). Talk uses preset synS, Trade uses synT,
-- and an update reply uses synU. With a selector at 0, synE/synTE and synP0..synP7 give a free probe.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17772771

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.

local talk = {
    { e = 10105, p = { 500, 0, 0, 0, 0, 0, 0, 0 } }, -- 10105 balance 500
    { e = 10105, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 10105 balance 0 (refusal path)
    { e = 10105, p = { 500, 0, 0, 0, 0, 0, 0, 16 } }, -- 10105 balance 500, fellow race 1 in p7 bits 4..6
    { e = 10104, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 10104 unlock scene
    { e = 10106, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 10106 zero params (purpose undecoded)
}

-- Update replies: { p = { eight parameters } }.
local upd = {
    { p = { 100, 200, 300, 400, 500, 600, 700, 800 } }, -- prices 100..800 in slots 1..8
    { p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- all zero
    { p = { 99999, 99999, 99999, 99999, 99999, 99999, 99999, 99999 } }, -- prices 99999 (insufficient balance probe)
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
