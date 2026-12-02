-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.13). Not LSB-produced behaviour.
-- Area: Lower Jeuno (245)
--  NPC: Game Table, actor 17780925 (published by data/zones/lower_jeuno/npcs.yaml)
-- The image has no working handler for this actor.
-- This overlay starts original client event ids on the published actor with parameters chosen by
-- the trial driver. No dialogue, eligibility, reward or persistence is implemented here. Event ids
-- come from ROM/21/54.DAT. Parameters are named in the registry entry.
-- Selectors are per-player local variables set with GM chat, for example
-- !exec player:setLocalVar('synS', 1). Talk uses preset synS and an update reply uses synU.
-- With synS at 0, synE and synP0..synP7 give a free probe. With every selector at 0 each Talk starts the next default step (cycle table).
--
-- Scripted game (kuluu-next-f6s0.27.13.5): set vrScen to 1 or more and the table answers every client poll and turn
-- (option word of c2s 0x05B) with the decoded 0x05C layout of docs/venture-roll-research-20261202.md. Each Talk restarts the script.
-- vrScen is read before the probe selectors above, so set it back to 0 to return to them.
--   1 table full (error 4: line 9623)            2 not enough gil (error 5: line 6400)
--   3 die lost at the join (error 1: line 9622)  4 wait at 2/4 players until the player presses Esc (line 9608)
--   5 full game, own win        6 full game, another seat wins        7 full game, draw
--   8 full game, then abort at the first turn (phase 7: line 9625)
-- Game script for 5 to 8: join (1/4 waiting), poll (2/4), poll (4/4, start line 9610, primary rolls with seat names),
-- turn: Double up (option 0) replies face 3 total 8 and queries again, Hold fast (option 1) finishes the own turn;
-- a second Double up busts (face 4). Two polls then show the seats finished; then the results.
-- Start parameters of the Talk: vrWaiting (default 1), vrSize (4), vrFee (300), vrTime in seconds (180); a nonzero value is
-- used as is, so set vrFee to 1 for the smallest fee. vrNoNames 1 skips the seat-name packet (0x05D) before the start reply.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17780925

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.
local talk = {
    { e = 10073, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 10073 zero params (table 1; tables 2 and 3 add their actor offset)
    { e = 10073, p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- 10073 p0 = 1
    { e = 10073, p = { 2, 0, 0, 0, 0, 0, 0, 0 } }, -- 10073 p0 = 2
    { e = 10073, p = { 100, 0, 0, 0, 0, 0, 0, 0 } }, -- 10073 p0 = 100 (entry fee probe)
    { e = 10073, p = { 0, 100, 0, 0, 0, 0, 0, 0 } }, -- 10073 p1 = 100
    { e = 10073, p = { 1, 1, 0, 0, 0, 0, 0, 0 } }, -- 10073 p0 = 1, p1 = 1
    { e = 10073, p = { 1, 100, 1, 0, 0, 0, 0, 0 } }, -- 10073 p0 = 1, p1 = 100, p2 = 1
}

local upd = {
    { p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- all zero
    { p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 = 1
    { p = { 1, 1, 1, 0, 0, 0, 0, 0 } }, -- p0 = 1, p1 = 1, p2 = 1
}

-- Default steps when synS and synE are 0: each Talk starts the next step of this list, cycling per player.
local cycle = {
    { e = 10073, p = { 0, 0, 0, 0, 0, 0, 0, 0 } },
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

local MINUTES = 3 -- time limit shown by lines 9608 and 9610 (p0 bits 20-23)
local CAPACITY = 4 -- table size in p0 bits 4-7 of the wait reply

local function r(p0, p1, p2, p7)
    return { p0 or 0, p1 or 0, p2 or 0, 0, 0, 0, 0, p7 or 0 }
end

-- Final totals per seat (4 bits each, 0 = bust), winner seat (10 = draw) and own-win bit as one p0 word.
local function results(finals, winner, ownWin)
    return finals[1] + finals[2] * 16 + finals[3] * 256 + finals[4] * 4096 + winner * 65536 + ownWin * 1048576
end

local function sendResults(scen)
    local p0
    if scen == 5 then
        p0 = results({ 8, 7, 0, 6 }, 0, 1)
    elseif scen == 6 then
        p0 = results({ 6, 9, 0, 5 }, 1, 0)
    else
        p0 = results({ 8, 8, 0, 5 }, 10, 0)
    end
    local reply = r(p0, 4, 15 * 16777216)
    reply[7] = 1200 -- pot in p6
    return reply
end

local function scriptedTalk(player, npc)
    local function v(name, default)
        local x = player:getLocalVar(name)
        if x == 0 then
            return default
        end
        return x
    end
    player:setLocalVar('vrState', 0)
    local ev = 10073 + (npc:getID() - first)
    player:startEvent(ev, v('vrWaiting', 1), v('vrSize', 4), v('vrFee', 300), v('vrTime', 180), 0, 0, 0, 0)
end

local function scriptedUpdate(player, scen, option)
    local state = player:getLocalVar('vrState')
    local choice = option % 16
    local reply = nil
    if scen == 1 then
        reply = r(0, 0, 0, 4)
    elseif scen == 2 then
        reply = r(0, 0, 0, 5)
    elseif scen == 3 then
        reply = r(0, 0, 0, 1)
    elseif scen == 4 then
        reply = r(2 + CAPACITY * 16 + MINUTES * 1048576, 1)
    elseif state == 0 then
        reply = r(1 + CAPACITY * 16 + MINUTES * 1048576, 1)
        player:setLocalVar('vrState', 1)
    elseif state == 1 then
        reply = r(2 + CAPACITY * 16 + MINUTES * 1048576, 1)
        player:setLocalVar('vrState', 2)
    elseif state == 2 then
        -- start: primary rolls 5 (own), 4, 6, 3 and the own total in bits 16-19
        if player:getLocalVar('vrNoNames') == 0 then
            player:injectPacket('synthetic/venture-roll-seat-names-0x05d.bin')
        end
        reply = r(5 + 4 * 16 + 6 * 256 + 3 * 4096 + 5 * 65536 + MINUTES * 1048576, 2)
        player:setLocalVar('vrState', 3)
    elseif state == 3 then
        if scen == 8 then
            reply = r(0, 7)
        elseif choice == 1 then
            reply = r(0, 3, 1 * 16777216)
            player:setLocalVar('vrState', 5)
        else
            reply = r(3 + 8 * 16, 2)
            player:setLocalVar('vrState', 4)
        end
    elseif state == 4 then
        if choice == 1 then
            reply = r(0, 3, 1 * 16777216)
        else
            reply = r(4, 3, 1 * 16777216)
        end
        player:setLocalVar('vrState', 5)
    elseif state == 5 then
        reply = r(0, 3, 3 * 16777216)
        player:setLocalVar('vrState', 6)
    elseif state == 6 then
        reply = r(0, 3, 7 * 16777216)
        player:setLocalVar('vrState', 7)
    else
        reply = sendResults(scen)
        player:setLocalVar('vrState', 8)
    end
    player:updateEvent(reply[1], reply[2], reply[3], reply[4], reply[5], reply[6], reply[7], reply[8])
end

entity.onTrigger = function(player, npc)
    if player:getLocalVar('vrScen') ~= 0 then
        scriptedTalk(player, npc)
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
    local scen = player:getLocalVar('vrScen')
    if scen ~= 0 then
        scriptedUpdate(player, scen, option)
        return
    end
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
