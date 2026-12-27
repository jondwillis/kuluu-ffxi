-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.15). Not LSB-produced behaviour.
-- Area: Northern San d'Oria (231)
--  NPC: Rendezvous Point, actor 17723650 (published by data/zones/northern_san_doria/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event ids
-- on the published actor with parameters chosen by the trial driver. No dialogue, eligibility,
-- trade validation, reward or persistence is implemented. Event ids come from ROM/21/40.DAT block 225.
-- Parameters are named in the registry entry. Selectors are per-player local variables set with
-- GM chat, for example !exec player:setLocalVar('synS', 1). Talk uses preset synS, Trade uses synT,
-- and an update reply uses synU. With a selector at 0, synE/synTE and synP0..synP7 give a free probe.
-- Scenario mode (kuluu-next-f6s0.27.15.1): with rpScen at 0 (default) the behaviour above is unchanged.
-- With rpScen 1..8 the Talk starts the fellow menu event with the scenario parameters and every
-- event update is answered by its option & 0xFF, so one hold reaches the level report, style,
-- headwear and fashion branches. Only the replies the traced script needs are sent. rpEcho 1 also
-- answers every other option with the Talk parameters. synU0..synU7, when not 0, replace the
-- reply parameters of the scenario.
-- Chat and quests (kuluu-next-f6s0.27.15.3), used only with rpScen set: rpZone 1 sends the actor's
-- zone id as Talk p0, which the Let's chat branch needs. rpQuest 1..14 answers the quests row
-- (option 6) with p2 = rpQuest, a quest topic. rpEmpty 1 answers it with p3 = 1, the Emptiness
-- entry lines. The battle submenus read no reply parameter, so they need no selector.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Actor id of the first actor this script serves. A later actor adds its offset to every event id.
local first = 17723650

-- A preset is { e = event id of the first actor, p = { eight parameters } }. A -1 in a trade preset
-- is replaced by the item id of the first traded item.

local talk = {
    { e = 779, p = { 0, 0, 0, 0, 0, 0, 0, 3089 } }, -- 779 race 1 name 1 personality 3
    { e = 779, p = { 0, 0, 0, 0, 0, 0, 0, 1024 } }, -- 779 personality 1 race 0 name 0
    { e = 779, p = { 0, 0, 0, 0, 0, 0, 0, 12305 } }, -- 779 personality 12 race 1 name 1
    { e = 780, p = { 0, 0, 0, 0, 0, 0, 0, 3089 } }, -- 780 race 1 name 1 personality 3
    { e = 781, p = { 0, 0, 0, 0, 0, 0, 0, 3089 } }, -- 781 race 1 name 1 personality 3
    { e = 779, p = { 231, 0, 0, 0, 0, 0, 0, 3089 } }, -- 779 p0 231 (zone id) probe, race 1 name 1 personality 3
}

-- Update replies: { p = { eight parameters } }.
local upd = {
    { p = { 0, 0, 0, 0, 0, 0, 542, 0 } }, -- level 30, style 2 attacker
    { p = { 0, 0, 0, 0, 0, 0, 75, 0 } }, -- level 75, style 0 non-specific
    { p = { 0, 0, 0, 0, 0, 0, 1635, 0 } }, -- level 99, style 6 soothing healer
}

-- Scenario presets (rpScen). p is the Talk parameters; p6 is not sent at Talk and is the level word
-- (level | style << 8) of the level report reply. p1 is the top-menu hide mask, p4 bit 0 the item row
-- probe, p7 the race, name and personality word.
local scen = {
    { p = { 0, 0, 0, 0, 0, 0, 542, 3089 } }, -- 1 personality 3, level 30 style 2 attacker, all rows
    { p = { 0, 0, 0, 0, 0, 0, 542, 12305 } }, -- 2 personality 12, level 30 style 2 attacker
    { p = { 0, 0, 0, 0, 0, 0, 75, 3089 } }, -- 3 personality 3, level 75 style 0 non-specific
    { p = { 0, 0, 0, 0, 0, 0, 1635, 3089 } }, -- 4 personality 3, level 99 style 6 soothing healer
    { p = { 0, 62, 0, 0, 0, 0, 542, 3089 } }, -- 5 top-menu hide mask 0x3E, personality 3
    { p = { 0, 0, 0, 1, 0, 0, 542, 3089 } }, -- 6 p3 bit 0 probe (item row), personality 3
    { p = { 0, 0, 0, 0, 1, 0, 542, 3089 } }, -- 7 p4 bit 0 set (item row), personality 3
    { p = { 0, 0, 0, 0, 0, 0, 542, 1024 } }, -- 8 personality 1, race 0 name 0, level 30 style 2
}

-- Event update option & 0xFF values traced in the fellow menu script.
local OPT_QUESTS = 6 -- quests row; the reply picks the line that follows
local OPT_BATTLE = 7 -- Battle menu; 0x01000007 and 0x05000007 are the level report
local OPT_APPEAR = 8 -- Appearances menu
local OPT_STYLES = 10 -- combat style list, hide mask 0x38 in p2
local OPT_HEAD = 11 -- headwear list, hide mask 0xFC00 in p2
local OPT_FASHION = 12 -- fashion slot list
local OPT_PICK_STYLE = 2 -- (style << 8) | 2
local OPT_PICK_HEAD = 3 -- (id << 8) | 3
local OPT_PICK_SLOT = 13 -- (slot << 8) | 13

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

-- With no selector set, each Talk starts the next id in the list (the original fixture behaviour).
-- The counter is a per-player local variable, so each client cycles on its own.
local ids = { 779, 780, 781 }

entity.onTrigger = function(player, npc)
    local r = player:getLocalVar('rpScen')
    if r > 0 and scen[r] and player:getLocalVar('synS') == 0 and player:getLocalVar('synE') == 0 then
        local ev = 779
        if special[npc:getID()] then ev = special[npc:getID()] end
        local p = scen[r].p
        local zone = p[1]
        if player:getLocalVar('rpZone') == 1 then zone = npc:getZoneID() end
        player:startEvent(ev, zone, p[2], p[3], p[4], p[5], p[6], 0, p[8])
        return
    end
    if player:getLocalVar('synS') == 0 and player:getLocalVar('synE') == 0 then
        local n = player:getLocalVar('syntheticEvent')
        player:setLocalVar('syntheticEvent', (n + 1) % #ids)
        player:startEvent(ids[n + 1])
        return
    end
    local ev, p = pick(player, npc, talk, 'synS', 'synE', true)
    player:startEvent(ev, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

-- Scenario reply for one update: the Talk parameters with the hide mask of the opened list.
local function scenarioReply(player, r, option)
    local key = option % 256
    local sub = math.floor(option / 256)
    local echo = player:getLocalVar('rpEcho') == 1
    local p = {}
    for i = 1, 8 do p[i] = scen[r].p[i] end
    local level = p[7]
    p[7] = 0
    local send = false
    local quest = player:getLocalVar('rpQuest')
    local emptiness = player:getLocalVar('rpEmpty') == 1
    if key == OPT_QUESTS then
        if quest ~= 0 then p[3] = quest end
        if emptiness then p[4] = 1 end
        send = echo or quest ~= 0 or emptiness
    elseif key == OPT_BATTLE then
        -- Plain 7 opens the Battle menu. A nonzero high word is the level report.
        if sub ~= 0 or echo then
            p[7] = level
            send = true
        end
    elseif key == OPT_STYLES then
        p[3] = 0x38
        send = true
    elseif key == OPT_HEAD then
        p[3] = 0xFC00
        send = true
    elseif echo and (key == OPT_APPEAR or key == OPT_FASHION or key == OPT_PICK_STYLE
        or key == OPT_PICK_HEAD or key == OPT_PICK_SLOT) then
        send = true
    end
    if not send then
        return nil
    end
    if (key == OPT_STYLES or key == OPT_HEAD) and player:getLocalVar('synU2') ~= 0 then
        p[3] = player:getLocalVar('synU2')
    end
    for i = 0, 7 do
        local v = player:getLocalVar('synU' .. i)
        if v ~= 0 and not (i == 2 and (key == OPT_STYLES or key == OPT_HEAD)) then p[i + 1] = v end
    end
    return p
end

-- Reply to a client event update. Preset synU (default 1) gives the eight parameters.
-- Only update menu 7 is answered, unless synUA is 1 (answer every update). With rpScen set the
-- reply is chosen by option & 0xFF instead (see scenarioReply).
entity.onEventUpdate = function(player, csid, option, npc)
    local r = player:getLocalVar('rpScen')
    if r > 0 and scen[r] then
        local q = scenarioReply(player, r, option)
        if q then
            player:updateEvent(q[1], q[2], q[3], q[4], q[5], q[6], q[7], q[8])
        end
        return
    end
    local s = player:getLocalVar('synU')
    if s == 0 then s = 1 end
    if (option % 256) ~= 7 and player:getLocalVar('synUA') ~= 1 then
        return
    end
    local p = nil
    if s == 99 then
        p = {}
        for i = 0, 7 do p[i + 1] = player:getLocalVar('synU' .. i) end
    elseif upd[s] then
        p = upd[s].p
    end
    if p then
        player:updateEvent(p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
    end
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
