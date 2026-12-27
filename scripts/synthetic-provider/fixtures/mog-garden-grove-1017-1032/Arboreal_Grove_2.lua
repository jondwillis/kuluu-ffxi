-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.24.15). Not LSB-produced behaviour.
-- Area: Mog Garden (280)
--  NPC: Arboreal Grove, actors 17924133 and 17924134 (published by data/zones/mog_garden/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event ids
-- on the published actor with parameters chosen by the trial driver. No dialogue, eligibility,
-- trade validation or persistence is implemented. Event ids come from ROM/303/28.DAT (zone 280 events).
-- Harvest (kuluu-next-f6s0.24.15.2): a harvest choice in the Talk event sends an update. With synU at 0
-- the reply p0 = depleted-node mask and p1 = 1 marks the node depleted. The finish then gives synReward
-- (default 688) and starts the actor's result event (1033..1040: Talk event + 16), which prints nothing.
-- Its p0 is the same mask, written to bits 0-3 of the client's depleted-node words; synR overrides it.
-- A weed removal also counts as a harvest.
-- The award and its item are synthetic.
-- Parameters are named in the registry entry. Selectors are per-player local variables set with
-- GM chat, for example !exec player:setLocalVar('synS', 1). Talk uses preset synS, Trade uses synT,
-- and an update reply uses synU. With a selector at 0, synE/synTE and synP0..synP7 give a free probe.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17924133

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.

local talk = {
    { e = 1019, p = { 2, 0, 3, 0, 0, 0, 0, 0 } }, -- rank 2, 3 harvests left, no weeds
    { e = 1019, p = { 2, 0, 3, 0, 0, 0, 0, 1 } }, -- rank 2, 3 harvests left, weeds
    { e = 1019, p = { 2, 0, 1, 0, 0, 0, 0, 0 } }, -- rank 2, 1 harvest left, no weeds
    { e = 1019, p = { 2, 0, 1, 0, 0, 0, 0, 1 } }, -- rank 2, 1 harvest left, weeds
    { e = 1019, p = { 2, 4467, 3, 0, 0, 0, 0, 0 } }, -- rank 2, fertilized, 3 harvests left
}

local tradeList = {
    { e = 1027, p = { -1, 0, 0, 0, 0, 0, 0, 0 } }, -- trade, traded item as p0
    { e = 1027, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- trade refusal, p0 0
}

-- Update replies: { p = { eight parameters } }.
local upd = {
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

-- Two actors share each node name; the node index 0..3 counts pairs from the first actor of the kind.
local function depleted(player, npc)
    local mask = player:getLocalVar('synR')
    if mask == 0 then
        mask = math.floor(2 ^ math.floor((npc:getID() - 17924131) / 2))
    end
    return mask
end

local function talkEvent(npc)
    return talk[1].e + npc:getID() - first
end

entity.onTrigger = function(player, npc)
    if player:getLocalVar('synHarvest') ~= 0 then
        player:setLocalVar('synHarvest', 0)
    end
    local ev, p = pick(player, npc, talk, 'synS', 'synE', true)
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onTrade = function(player, npc, trade)
    local ev, p = pick(player, npc, tradeList, 'synT', 'synTE', false)
    if p[1] == -1 then
        p[1] = trade:getItemId(0)
    end
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

-- Reply to a client event update with eight parameters: preset synU, or synU0..synU7 when synU is 99.
-- With synU at 0 only the harvest update is answered.
entity.onEventUpdate = function(player, csid, option, npc)
    local s = player:getLocalVar('synU')
    if csid == talkEvent(npc) then
        player:setLocalVar('synHarvest', 1)
        if s == 0 then
            player:updateEvent(depleted(player, npc), 1, 0, 0, 0, 0, 0, 0)
            return
        end
    end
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
    if csid ~= talkEvent(npc) or player:getLocalVar('synHarvest') == 0 then
        return
    end
    player:setLocalVar('synHarvest', 0)
    local reward = player:getLocalVar('synReward')
    if reward == 0 then
        reward = 688
    end
    npcUtil.giveItem(player, reward)
    player:startEvent(csid + 16, depleted(player, npc), 0, 0, 0, 0, 0, 0, 0)
end

return entity
