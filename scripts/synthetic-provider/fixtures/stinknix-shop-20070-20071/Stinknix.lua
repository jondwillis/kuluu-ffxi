-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.28.15). Not LSB-produced behaviour.
-- Area: Lower Jeuno (245)
--  NPC: Stinknix, actor 17780841 (published by data/zones/lower_jeuno/npcs.yaml)
-- The image shop is kept as the default. Presets add the two client events beside it.
-- This overlay starts original client event ids on the published actor with parameters chosen by
-- the trial driver. No dialogue, eligibility, reward or persistence is implemented here. Event ids
-- come from ROM/21/54.DAT. Parameters are named in the registry entry.
-- Selectors are per-player local variables set with GM chat, for example
-- !exec player:setLocalVar('synS', 1). Talk uses preset synS and an update reply uses synU.
-- With synS at 0, synE and synP0..synP7 give a free probe. With every selector at 0 the image shop runs with the probe row (synC, synPrice) when set.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17780841

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.
local talk = {
    { e = 20070, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 20070 zero params (purpose undecoded)
    { e = 20071, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 20071 zero params (purpose undecoded)
    { e = 20070, p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- 20070 p0 = 1
    { e = 20071, p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- 20071 p0 = 1
}

local upd = {
    { p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- all zero
    { p = { 1, 0, 0, 0, 0, 0, 0, 0 } }, -- p0 = 1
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
    local ev, p = pick(player, npc, talk, 'synS', 'synE')
    if ev == nil then
        local stock =
        {
            { xi.item.PINCH_OF_POISON_DUST,      320 },
            { xi.item.PINCH_OF_VENOM_DUST,      1035 },
            { xi.item.PINCH_OF_PARALYSIS_DUST,  2000 },
            { xi.item.IRON_ARROW,                  8 },
            { xi.item.CROSSBOW_BOLT,               6 },
            { xi.item.GRENADE,                  1204 },
            { xi.item.DUCHY_WAYSTONE,          10000 },
        }
        -- Probe row: synC is a trial-chosen item id and synPrice its price. Nothing is added when synC is 0.
        local probeItem = player:getLocalVar('synC')
        if probeItem > 0 then
            table.insert(stock, { probeItem, player:getLocalVar('synPrice') })
        end

        player:showText(npc, zones[xi.zone.LOWER_JEUNO].text.JUNK_SHOP_DIALOG)
        xi.shop.general(player, stock)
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
