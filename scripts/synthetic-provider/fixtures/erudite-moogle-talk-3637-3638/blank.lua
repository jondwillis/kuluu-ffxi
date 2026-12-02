-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-w7m7, kuluu-next-f6s0.28.17). Not LSB-produced behaviour.
-- Area: Southern San d'Oria (230)
--  NPC: unnamed Moogle event actor 17719720 (data/zones/southern_san_doria/npcs.yaml: script `blank`,
--       model 52, entity_flags 2051 = untargetable, no position, default status DISAPPEAR)
-- In ROM/21/39.DAT only block 352 (this actor) holds code for events 3637 and 3638. The blocks of
-- 17719721 and 17719722 (the Erudite Moogle) list the same event ids, but each id points at a
-- single 0x00 opcode byte. This overlay starts the events on 17719720, whose block has the code.
-- The actor must be placed, made targetable and shown after each map start:
--   !exec GetNPCByID(17719720):setPos(24.0, 2.1, -4.0, 216)
--   !exec GetNPCByID(17719720):setUntargetable(false)
--   !exec GetNPCByID(17719720):setStatus(0)
-- Other NPCs that share the script name `blank` are left alone: the overlay acts only on 17719720.
-- Event ids come from ROM/21/39.DAT. The parameter layout comes from a static VM run of block 352 recorded in
-- docs/erudite-moogle-research-20261202.md. No dialogue, item grant, real point balance or persistence is
-- implemented here: points and owned flags live in per-player local variables for one session.
-- Selectors are per-player local variables set with GM chat, for example
-- !exec player:setLocalVar('synS', 7). Talk uses preset synS and an update reply uses synU.
-- With synS at 0, synE and synP0..synP7 give a free probe. With every selector at 0 each Talk starts the next default step (cycle table).
-- With synU at 0 the overlay answers tag 1 and purchase tags itself (exchangeReply); synUOff 1 disables that.
-- synEEnd 1 sets num[7] in the scripted reply, which ends the event instead of returning to the list.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17719720

-- A preset is { e = event id of the first actor, p = { eight parameters } }.
-- Event 3638 start layout (docs/erudite-moogle-research-20261202.md): p0 = state (bits 0-1) + 16 * points
-- (bits 4-17), p1 bit 0 = Moogle Rod worn, p2 = owned-reward flags (bit 0 row 0, bit 4 row 1, bits 1-3 rows 8-10).
-- State 3 = registered (16764 then menu 16765), 2 = first visit (explanation, tag 1), 0 or 1 = 16746/16747 only.
-- Event 3637 (Moogle Rod moogle): p0 = 0 intro, 1 short line, 2 rod given; p1 = rod held.
local talk = {
    { e = 3637, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 3637 intro 16732-16742
    { e = 3637, p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- 3637 repeat line 16742
    { e = 3637, p = { 2, 1, 0, 0, 0, 0, 0, 0 } }, -- 3637 rod held, 16743
    { e = 3637, p = { 2, 0, 0, 0, 0, 0, 0, 0 } }, -- 3637 rod lost, 16745
    { e = 3638, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 3638 state 0, 16746/16747
    { e = 3638, p = { 1602, 1, 0, 0, 0, 0, 0, 0 } }, -- 3638 first visit, 100 pt, rod worn
    { e = 3638, p = { 1603, 1, 0, 0, 0, 0, 0, 0 } }, -- 3638 menu, 100 pt, rod worn, no flags
    { e = 3638, p = { 67, 1, 0, 0, 0, 0, 0, 0 } }, -- 3638 menu, 4 pt (16769 on every row)
    { e = 3638, p = { 1603, 1, 31, 0, 0, 0, 0, 0 } }, -- 3638 menu, 100 pt, all owned flags (16770/16772/16771)
    { e = 3638, p = { 1603, 0, 0, 0, 0, 0, 0, 0 } }, -- 3638 menu, 100 pt, rod not worn (16767)
    { e = 3638, p = { 262131, 1, 0, 0, 0, 0, 0, 0 } }, -- 3638 menu, 16383 pt (field maximum)
}

-- Fixed update replies (synU 1..4). num[0] = new p0, num[1] = p1, num[2] = flags, num[7] = 0 returns to the list.
local upd = {
    { p = { 1603, 1, 0, 0, 0, 0, 0, 0 } }, -- 100 pt, no flags, list returns
    { p = { 1523, 1, 16, 0, 0, 0, 0, 0 } }, -- 95 pt, row 1 (Trust Tome) owned
    { p = { 803, 1, 1, 0, 0, 0, 0, 0 } }, -- 50 pt, row 0 (Sh. Moogle Rod +1) owned
    { p = { 1603, 1, 0, 0, 0, 0, 0, 1 } }, -- num[7] = 1, event ends with end_para row * 8
}

-- Default steps when synS and synE are 0: each Talk starts the next step of this list, cycling per player.
local cycle = {
    { e = 3638, p = { 1603, 1, 0, 0, 0, 0, 0, 0 } },
    { e = 3637, p = { 0, 0, 0, 0, 0, 0, 0, 0 } },
}

-- Reward rows 0-10 in script order (Lua index = row + 1): cost in points and owned-flag bit (0 = no limit).
local cost = { 50, 5, 10, 10, 10, 30, 30, 30, 50, 50, 50 }
local star = { 1, 16, 0, 0, 0, 0, 0, 0, 2, 4, 8 }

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

-- Keep the 3638 start state for the scripted exchange reply.
local function remember(player, ev, p)
    if ev == 3638 then
        player:setLocalVar('synEState', p[1] % 4)
        player:setLocalVar('synEPts', math.floor(p[1] / 16) % 16384)
        player:setLocalVar('synERod', p[2])
        player:setLocalVar('synEFlags', p[3])
    end
end

local function start(player, npc, ev, p)
    remember(player, ev - (npc:getID() - first), p)
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onTrigger = function(player, npc)
    if npc:getID() ~= first then
        return
    end
    local ev, p = pick(player, npc, talk, 'synS', 'synE')
    if ev == nil then
        local steps = cycle
        local key = 'syntheticEvent' .. npc:getID()
        local n = player:getLocalVar(key)
        player:setLocalVar(key, (n + 1) % #steps)
        local step = steps[n + 1]
        local q = {}
        for i = 1, 8 do q[i] = step.p[i] end
        start(player, npc, step.e + npc:getID() - first, q)
        return
    end
    start(player, npc, ev, p)
end

-- Scripted exchange reply (synU 0, synUOff 0). Tag 1 (first-visit explanation) gets the start state back.
-- Tag row * 8 + 3 (purchase confirm) deducts the row cost and sets its owned flag; num[7] = synEEnd.
local function exchangeReply(player, option)
    local pts = player:getLocalVar('synEPts')
    local rod = player:getLocalVar('synERod')
    local flags = player:getLocalVar('synEFlags')
    if option == 1 then
        return { player:getLocalVar('synEState') + pts * 16, rod, flags, 0, 0, 0, 0, 0 }
    end
    local row = math.floor(option / 8) + 1
    if option % 8 ~= 3 or cost[row] == nil then
        return nil
    end
    if pts >= cost[row] then
        pts = pts - cost[row]
        local bit = star[row]
        if bit > 0 and math.floor(flags / bit) % 2 == 0 then
            flags = flags + bit
        end
        player:setLocalVar('synEPts', pts)
        player:setLocalVar('synEFlags', flags)
    end
    player:setLocalVar('synEState', 3)
    return { 3 + pts * 16, rod, flags, 0, 0, 0, 0, player:getLocalVar('synEEnd') }
end

-- Reply to a client event update with eight parameters: preset synU, synU0..synU7 when synU is 99,
-- or the scripted exchange reply when synU is 0. With synUOff at 1 and synU at 0 no reply is sent.
entity.onEventUpdate = function(player, csid, option, npc)
    local s = player:getLocalVar('synU')
    local p = nil
    if s == 99 then
        p = {}
        for i = 0, 7 do p[i + 1] = player:getLocalVar('synU' .. i) end
    elseif s > 0 and upd[s] then
        p = upd[s].p
    elseif s == 0 and player:getLocalVar('synUOff') == 0 then
        p = exchangeReply(player, option)
    end
    if p then
        player:updateEvent(p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
    end
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
