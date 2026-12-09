-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.28.22). Not LSB-produced behaviour.
-- Area: Port Bastok (236)
--  NPC: Ancestry Moogle, actor 17744239 (published by data/zones/port_bastok/npcs.yaml)
-- The image has no working handler for this actor.
-- This overlay starts original client event ids on the published actor with parameters chosen by
-- the trial driver. No dialogue, eligibility, reward or persistence is implemented here. Event ids
-- come from ROM/21/45.DAT. Parameters are named in the registry entry.
-- Selectors are per-player local variables set with GM chat, for example
-- !exec player:setLocalVar('synS', 1). Talk uses preset synS and an update reply uses synU.
-- Inspection list (kuluu-next-f6s0.28.22): the client's option-3 update (the Yes answer at the 'Have the moogle check?' query) is
-- answered with server message packets and a count when synI is set: 1 one item, 2 four items, 3 none (count 0, the
-- client then prints its own 'Wait...I can't take anything you have.'), 99 the item ids in synI0..synI3 (0 skips a slot).
-- Message ids are the Port Bastok dialog strings 14212 'I can take the following:' and 14213 'Your <item>.' (ROM/25/45.DAT,
-- San d'Oria 12258/12259 + 1954). Item ids are LSB item.lua Dancer's pieces. With synI at 0 the earlier synU reply applies.
-- Real gear (kuluu-next-f6s0.28.22.1): synI 100 lists the gender-locked Dancer's pieces the player really carries. The
-- player first gets the pieces with GM !additem. synG 0 lists the male-model pieces (item_equipment model 210, the lower
-- id of each pair), synG 1 the female-model pieces (model 211, the higher id), so a character that has changed gender sees its old pieces.
-- With synS at 0, synE and synP0..synP7 give a free probe. With every selector at 0 each Talk starts the next default step (cycle table).
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17744239

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.
local talk = {
    { e = 479, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 479 zero params
    { e = 480, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 480 zero params
    { e = 479, p = { 1, 0, 1, 0, 86400, 0, 0, 0 } }, -- 479 race 1 face 0 size 1 hair 0, 86400 s left (LSB race-change layout)
    { e = 479, p = { 5, 3, 2, 1, 3600, 0, 0, 0 } }, -- 479 race 5 face 3 size 2 hair 1, 3600 s left (LSB race-change layout)
    { e = 480, p = { 236, 0, 0, 0, 0, 0, 0, 0 } }, -- 480 not purchased: p0 = 236 only (LSB layout)
    { e = 480, p = { 236, 0, 0, 0, 0, 5, 1, 0 } }, -- 480 on cooldown: p0 = 236, p5 = 5, p6 = 1 (LSB layout)
    { e = 480, p = { 236, 0, 0, 0, 3600, 5, 1, 0 } }, -- 480 on cooldown with 3600 s remaining in p4 (probe)
}

local upd = {
    { p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- all zero
    { p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 = 1
}

-- Inspection lists by synI preset. The message ids are Port Bastok (zone 236) dialog strings.
local inspectHead = 14212 -- I can take the following:
local inspectItem = 14213 -- Your <item>.
local inspect = {
    { 16138 }, -- Dancer's Tiara +0 (male)
    { 16138, 14578, 15002, 15659 }, -- Dancer's Tiara, Casaque, Bangles, Tights (male)
    {}, -- no item: count 0
}

-- Gender-locked pairs { male id, female id } from vendor/server sql/item_equipment.sql (Dancer's, model 210 and 211).
local pairsByGender = {
    { 16138, 16139 }, -- Tiara
    { 14578, 14579 }, -- Casaque
    { 15002, 15003 }, -- Bangles
    { 15659, 15660 }, -- Tights
    { 15746, 15747 }, -- Toe Shoes
}

-- Default steps when synS and synE are 0: each Talk starts the next step of this list, cycling per player.
local cycle = {
    { e = 479, p = { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { e = 480, p = { 0, 0, 0, 0, 0, 0, 0, 0 } },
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

-- Real handler (synApply 1): Talk, Trade and event end run the image's own xi.ancestryMoogle functions, so the race change
-- is applied by the server. The player needs !racechange <name> first. Not synthetic behaviour.
entity.onTrade = function(player, npc, trade)
    if player:getLocalVar('synApply') > 0 then
        return xi.ancestryMoogle.onTrade(player, npc, trade)
    end
end

entity.onTrigger = function(player, npc)
    if player:getLocalVar('synApply') > 0 then
        return xi.ancestryMoogle.onTrigger(player, npc)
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
    local si = player:getLocalVar('synI')
    if si > 0 and option == 3 then
        local items = inspect[si]
        if si == 100 then
            items = {}
            local col = player:getLocalVar('synG') == 1 and 2 or 1
            for _, pr in ipairs(pairsByGender) do
                if player:hasItem(pr[col]) then
                    items[#items + 1] = pr[col]
                end
            end
        elseif si == 99 then
            items = {}
            for i = 0, 3 do
                local id = player:getLocalVar('synI' .. i)
                if id > 0 then
                    items[#items + 1] = id
                end
            end
        end
        if items and #items > 0 then
            player:messageSpecial(inspectHead)
            for _, id in ipairs(items) do
                player:messageSpecial(inspectItem, id)
            end
        end
        player:updateEvent(items and #items or 0, 0, 0, 0, 0, 0, 0, 0)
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
    if player:getLocalVar('synApply') > 0 then
        return xi.ancestryMoogle.onEventFinish(player, csid, option, npc)
    end

end

return entity
