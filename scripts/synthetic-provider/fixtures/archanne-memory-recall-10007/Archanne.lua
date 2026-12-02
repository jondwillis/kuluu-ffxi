-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.51.1). Not LSB-produced behaviour.
-- Area: Ru'Lude Gardens (243)
--  NPC: Archanne, actor 17772665 (published by data/zones/rulude_gardens/npcs.yaml)
-- The image starts event 10007 with no parameters from DefaultActions.lua. This overlay starts the
-- same original event with category masks chosen by the trial driver. No recall cutscene, gil
-- charge or persistence is implemented. Event 10007 comes from ROM/21/52.DAT block 110.
-- Parameters are named in the registry entry. Selectors are per-player local variables set with
-- GM chat, for example !exec player:setLocalVar('synS', 1). Talk uses preset synS and an update
-- reply uses synU. With a selector at 0, synE and synP0..synP7 give a free probe.
-- The image default action and this overlay alternate on successive Talk actions.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17772665

-- A preset is { e = event id of the first actor, p = { eight parameters } }.
-- p0..p5 hide rows of menus 12939..12944 (bit n hides row n; 0xFFFFFFFE = 4294967294 hides every row
-- except Nothing, which also hides the category). p6 is the gil price and p7 the gil the player holds.

local talk = {
    { e = 10007, p = { 4294967294, 4294967294, 4294967262, 4294967294, 4294967294, 4294967294, 10, 100000 } }, -- Other Quests only, rows Nothing and Fellow Points.
    { e = 10007, p = { 0, 0, 0, 0, 0, 0, 10, 100000 } }, -- every category and row
    { e = 10007, p = { 4294967294, 4294967294, 32, 4294967294, 4294967294, 4294967294, 10, 100000 } }, -- Other Quests without Fellow Points.
    { e = 10007, p = { 0, 0, 0, 0, 0, 0, 10, 0 } }, -- price above held gil (10921 refusal)
}

-- Update replies: { p = { eight parameters } }.
local upd = {
    { p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 zero: fade-out path
    { p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 nonzero: 6540 not enough gil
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
