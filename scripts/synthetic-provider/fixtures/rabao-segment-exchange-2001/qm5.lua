-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.28.14.1). Not LSB-produced behaviour.
-- Area: Rabao (247)
--  NPC: ???, actor 17789079 (published by data/zones/rabao/npcs.yaml as script qm5)
-- This overlay starts original client event ids on the published actor. No dialogue, purchase,
-- eligibility or persistence is implemented. Event ids come from ROM2/13/46.DAT block 124
-- (events 2000-2010); dialog is ROM2/18/52.DAT.
-- Talk starts event 2001 (menu 12176) with zero parameters. The Mog Segment exchange row sends
-- end_para 11. The reply puts the segment balance in num[0] and the row visibility flags in
-- num[1..5] (1 = visible; the row-to-slot order is a probe). The overlay answers only option 11,
-- unless synUA is 1, which answers every update option with the same reply.
-- Selectors are per-player local variables set with GM chat, for example
-- !exec player:setLocalVar('synS', 1). Talk uses preset synS; an update reply uses synU.
-- With synU at 99 the reply is synU0..synU7. With synU at 0 no reply is sent.
-- With synS and synE at 0 the Talk starts event 2001 with zero parameters.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17789079

-- A preset is { e = event id of the first actor, p = { eight parameters } }.
local talk = {
    { e = 2001, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 2001 zero params (segment menu)
    { e = 2006, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 2006 zero params (explanation, 12209/12210 probe)
}

-- Update replies: { p = { balance, flag1..flag5, 0, 0 } }.
local upd = {
    { p = { 0, 1, 1, 1, 1, 1, 0, 0 } }, -- balance 0, all rows visible
    { p = { 1500, 1, 1, 1, 1, 1, 0, 0 } }, -- balance 1500 (one amplifier), all rows visible
    { p = { 3000, 1, 1, 1, 1, 1, 0, 0 } }, -- balance 3000, all rows visible
    { p = { 150000, 1, 1, 1, 1, 1, 0, 0 } }, -- balance 150000 (amplifier cap 99), all rows visible
    { p = { 0, 0, 1, 1, 1, 1, 0, 0 } }, -- balance 0, flag 1 clear (key item row hidden probe)
    { p = { 1500, 0, 1, 1, 1, 1, 0, 0 } }, -- balance 1500, flag 1 clear
    { p = { 3000, 0, 1, 1, 1, 1, 0, 0 } }, -- balance 3000, flag 1 clear
    { p = { 150000, 0, 1, 1, 1, 1, 0, 0 } }, -- balance 150000, flag 1 clear
}

local OPT_EXCHANGE = 11 -- end_para of the Mog Segment exchange row

local function pick(player, npc)
    local s = player:getLocalVar('synS')
    local offset = npc:getID() - first
    local ev = nil
    local p = {}
    if s > 0 and talk[s] then
        ev = talk[s].e + offset
        for i = 1, 8 do p[i] = talk[s].p[i] end
    else
        ev = player:getLocalVar('synE')
        for i = 0, 7 do p[i + 1] = player:getLocalVar('synP' .. i) end
        if ev == 0 then
            ev = talk[1].e + offset
        end
    end
    return ev, p
end

entity.onTrigger = function(player, npc)
    local ev, p = pick(player, npc)
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
    if (option % 256) ~= OPT_EXCHANGE and player:getLocalVar('synUA') ~= 1 then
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
