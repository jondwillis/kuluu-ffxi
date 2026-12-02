-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.69.2). Not LSB-produced behaviour.
-- Area: Hazhalm Testing Grounds (78)
--  NPC: ??? (qm2), actor 17097389 (published by data/zones/hazhalm_testing_grounds/npcs.yaml)
-- This overlay starts original client events 18, 5 and 19 from one reachable actor near the Entry Gate.
-- Event 18 is in the qm2 block. Event 5 is in the zone block. Event 19 is the cutscene of director 17097390.
-- Presets 8 and 9 start event 19 with qm2 as target, whose block has no event 19; they test that failure path.
-- blank.lua in this fixture starts event 19 from the director itself.
-- Event ids, parameter layouts and text ids come from event DAT ROM4/0/83.DAT and dialog DAT ROM4/1/23.DAT.
-- See docs/einherjar-events-overlay-research-20261202.md for the decode and the trial recipe.
-- No quiz rules, item grants, key items, mission progress or persistence are implemented here.
-- The finish lines (8053, 7999, 8000, 8137) are server-sent in retail; their timing and values are probes.
-- Selectors are per-player local variables set with GM chat, for example
-- !exec player:setLocalVar('synS', 2). Talk starts preset synS. With synS at 0 each Talk starts the next cycle step.
-- With synS at 99, synE and synP0..synP7 give a free probe.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Packs a temporary item row for event 5: item id in bits 0-15, remaining count in bits 16-31.
local function row(item, count)
    return item + count * 65536
end

-- Hide mask for the event 18 name menu 8052: bit n hides row n (row 0 is "I do not know.").
local ONLY_SIEGRUNE = 0x3F6

-- A step is { e = event id, p = { eight parameters } } or { msg = { text ids } } for a line-only step.
local presets =
{
    { msg = { 8048, 8049 } }, -- 1: otherworldly voice, no item held (no event)
    { e = 18, p = { 0, 3856, 0, 0, 0, 0, 0, 0 } }, -- 2: quiz, every name row, Valkyrie's Tear as {Item:0}
    { e = 18, p = { ONLY_SIEGRUNE, 3867, 0, 0, 0, 0, 0, 0 } }, -- 3: quiz, "I do not know." and Siegrune only
    { e = 5, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 4: picker, "Nothing." only
    { e = 5, p = { row(5431, 3), row(5432, 1), 0, row(5440, 2), 0, 0, 0, 0 } }, -- 5: picker, rows 0, 1, 2 and 4
    { e = 5, p = { row(5431, 1), row(5432, 2), row(5433, 3), row(5434, 4),
                   row(5435, 5), row(5436, 6), row(5437, 7), row(5440, 8) } }, -- 6: picker, all nine rows
    { e = 5, p = { row(5431, 0), row(5432, 1), 0, 0, 0, 0, 0, 0 } }, -- 7: picker, item with count 0 is hidden
    { e = 19, p = { 0, 0, 0, 0, 0, 0, 0, 0 } }, -- 8: cutscene, row 2 hidden, default camera branch
    { e = 19, p = { 0, 1, 0, 0, 0, 0, 0, -1 } }, -- 9: cutscene, row 2 shown, p7 = player race (-1 is replaced)
}

local function stepFor(player)
    local s = player:getLocalVar('synS')
    if s == 99 then
        local p = {}
        for i = 0, 7 do
            p[i + 1] = player:getLocalVar('synP' .. i)
        end

        return { e = player:getLocalVar('synE'), p = p }
    end

    if s > 0 and presets[s] then
        return presets[s]
    end

    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #presets)
    return presets[n + 1]
end

entity.onTrigger = function(player, npc)
    local step = stepFor(player)
    if step.msg then
        for _, id in ipairs(step.msg) do
            player:messageSpecial(id)
        end

        return
    end

    local p = {}
    for i = 1, 8 do
        p[i] = step.p[i]
    end

    if step.e == 19 and p[8] == -1 then
        p[8] = player:getRace()
    end

    -- Remember the parameters so that the finish lines can name the chosen row.
    for i = 1, 8 do
        player:setLocalVar('synLast' .. (i - 1), p[i])
    end

    player:startEvent(step.e, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
    if csid == 18 and option >= 1 and option <= 9 then
        -- Probe only: key items 882-890 are the nine ids that event 3 lists with line 8059.
        player:messageSpecial(8053, player:getLocalVar('synLast1'), 881 + option)
    elseif csid == 5 and option >= 1 and option <= 8 then
        -- Row n of menu 7998 shows parameter n - 1. A second pick of the same row sends 8000.
        local item = bit.band(player:getLocalVar('synLast' .. (option - 1)), 0xFFFF)
        local taken = player:getLocalVar('synTaken')
        local mask = bit.lshift(1, option)
        if bit.band(taken, mask) ~= 0 then
            player:messageSpecial(8000)
        else
            player:setLocalVar('synTaken', bit.bor(taken, mask))
            player:messageSpecial(7999, item)
        end
    elseif csid == 19 and player:getLocalVar('synObjective') == 1 then
        player:messageSpecial(8137)
    end
end

return entity
