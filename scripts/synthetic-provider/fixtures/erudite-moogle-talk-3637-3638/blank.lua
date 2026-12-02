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
-- No dialogue, eligibility, reward or persistence is implemented here. Parameters are named in the
-- registry entry. Selectors are per-player local variables set with GM chat, for example
-- !exec player:setLocalVar('synS', 1). Talk uses preset synS and an update reply uses synU.
-- With synS at 0, synE and synP0..synP7 give a free probe. With every selector at 0 each Talk starts the next default step (cycle table).
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17719720

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.
local talk = {
    { e = 3637, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 3637 zero params
    { e = 3638, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 3638 zero params
    { e = 3637, p = { 1234, 0, 0, 0, 0, 0, 0, 0 } }, -- 3637 p0 = 1234
    { e = 3638, p = { 1234, 0, 0, 0, 0, 0, 0, 0 } }, -- 3638 p0 = 1234
    { e = 3637, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 3637 p0 = 0 (zero balance probe)
    { e = 3637, p = { 1, 1, 0, 0, 0, 0, 0, 0 } }, -- 3637 p0 = 1, p1 = 1
    { e = 3638, p = { 0, 1234, 0, 0, 0, 0, 0, 0 } }, -- 3638 p1 = 1234
    { e = 3637, p = { 99999, 0, 0, 0, 0, 0, 0, 0 } }, -- 3637 p0 = 99999
}

local upd = {
    { p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- all zero
    { p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 = 1
    { p = { 1234, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 = 1234
}

-- Default steps when synS and synE are 0: each Talk starts the next step of this list, cycling per player.
local cycle = {
    { e = 3637, p = { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { e = 3638, p = { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { e = 3637, p = { 1234, 0, 0, 0, 0, 0, 0, 0 } },
    { e = 3638, p = { 1234, 0, 0, 0, 0, 0, 0, 0 } },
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
        local q = step.p
        player:startEvent(step.e + npc:getID() - first, q[1], q[2], q[3], q[4], q[5], q[6], q[7], q[8])
        return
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

end

return entity
