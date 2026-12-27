-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.8). Not LSB-produced behaviour.
-- Area: Chocobo Circuit (70)
--  NPC: Alangriche, actor 17063941 (published by data/zones/chocobo_circuit/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with zero parameters and answers the race desk's updates with scripted
-- replies. No eligibility, trade validation, reward or persistence is implemented. Event ids come
-- from the zone 70 event DAT.
--
-- Each Talk starts the next event of the list; the first Talk after zoning starts 420.
-- !exec player:setLocalVar('synE', <event id>) makes every Talk start that event instead.
-- Selectors (per-player local variables, value + 1, 0 = default): synBal (500), synNation
-- (1 San d'Oria, 2 Bastok, 3 Windurst), synStage (3), synReg (1), synItems, synErr (0), synPoll
-- (0 done, 1 refused, 2 timeout), synPlace (2), synResult (0 win, 1 Classic, 2 no prize).
-----------------------------------
---@type TNpcEntity
local entity = {}

-- A step is { event id, { eight parameters } }.
local steps = { { 420, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 421, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 422, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 423, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 424, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 425, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 426, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 427, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 428, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 429, { 0, 0, 0, 0, 0, 0, 0, 0 } }, { 450, { 0, 0, 0, 0, 0, 0, 0, 0 } } }

-- Scripted update replies for the race desk. The option word of each c2s update and the fields the
-- event reads from each reply were decoded from the zone 70 event DAT ROM4/0/75.DAT (event 427;
-- event 479 uses the same subroutines). docs/chocobo-races-research-20261202.md holds the trace.
-- Every value below is an arbitrary probe, not a retail value.

-- updateEvent takes unsigned words, so the client's negative codes are written as two's complement.
local function word(n)
    if n < 0 then
        return 4294967296 + n
    end
    return n
end

-- A selector local var holds 0 for the default, else value + 1, so that 0 stays selectable.
local function selected(player, name, default)
    local v = player:getLocalVar(name)
    if v == 0 then
        return default
    end
    return v - 1
end

-- Option 246 reply. p0: bits 0-15 chocobucks, 16-18 nation, 19-23 stages cleared, 25 registered.
-- p1: held items, bits 1-30. p2: bits 0-3 jockey orders, bits 4-9 equipped item.
local function status(player)
    local p0 = selected(player, 'synBal', 500)
        + selected(player, 'synNation', 1) * 65536
        + selected(player, 'synStage', 3) * 524288
        + selected(player, 'synReg', 1) * 33554432
    local items = selected(player, 'synItems', 402653190)
    local prefs = player:getLocalVar('synOrders') + player:getLocalVar('synItem') * 16
    return { p0, items, prefs, 0, 0, 0, 0, 0 }
end

-- Stat word: one byte each for strength, endurance, discernment and receptivity; the card shows
-- byte / 32. Packed word: bit 24 gender, bits 20-23 liked weather, 9-12 disliked weather,
-- 13-16 ability. The two names fill the client's work strings for the card (s2c 0x05D).
local STATS = 160 + 128 * 256 + 96 * 65536 + 64 * 16777216
local TRAITS = 2 * 1048576 + 1 * 512 + 1 * 8192 + 1 * 16777216

local function card(player, p)
    player:updateEventString('Synstar', 'Synrival', '', '', p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
    player:updateEvent(p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

local function deskReply(player, option)
    local cmd = option % 256
    local arg = math.floor(option / 65536)
    local p = { 0, 0, 0, 0, 0, 0, 0, 0 }
    if cmd == 246 then
        p = status(player)
    elseif cmd == 6 then
        card(player, { STATS, TRAITS, 0, 0, 0, 0, 0, 0 })
        return
    elseif cmd == 7 or cmd == 8 then
        -- Paddock: entry index in bits 16-23, race in bits 24-31. p4 is the affiliation on 9015.
        local entry = arg % 256
        card(player, { STATS - entry * 32, TRAITS, 0, 0, 1 + entry % 3, 0, 0, 0 })
        return
    elseif cmd == 3 then
        player:setLocalVar('synItem', arg)
    elseif cmd == 4 then
        player:setLocalVar('synOrders', arg)
    elseif cmd == 16 then
        -- Free run fee: a nonzero p0 is the not-enough-gil branch (line 9039).
        if selected(player, 'synErr', 0) == 2 then
            p[1] = 1
        end
    elseif cmd == 2 then
        -- Start (258 free run, 514 official): p7 0 accepts; synErr 1, 2, 3 or 7 sends -synErr.
        p[8] = word(-selected(player, 'synErr', 0))
    elseif cmd == 5 then
        -- Entry poll: p7 -5 done, -6 refused, -4 keeps polling. p4 bits 0-3 are the place (0 = first).
        local mode = selected(player, 'synPoll', 0)
        if mode == 1 then
            p[8] = word(-6)
        elseif mode == 2 then
            p[8] = word(-4)
        else
            p[5] = selected(player, 'synPlace', 2)
            p[8] = word(-5)
        end
    elseif cmd == 11 then
        -- Result: p1 + p2 above 0 is a paid race; p3 nonzero is the plain congratulation;
        -- p3 0 with p4 8 and stage 7 is the CRA Classic victory.
        local result = selected(player, 'synResult', 0)
        if result == 0 then
            p[2] = 100
            p[4] = 1
        elseif result == 1 then
            p[2] = 100
            p[5] = 8
        end
    end
    player:updateEvent(p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onTrigger = function(player, npc)
    local ev = player:getLocalVar('synE')
    if ev ~= 0 then
        player:startEvent(ev, 0, 0, 0, 0, 0, 0, 0, 0)
        return
    end
    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #steps)
    local step = steps[n + 1]
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
    if csid == 427 then
        deskReply(player, option)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
