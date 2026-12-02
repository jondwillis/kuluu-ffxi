-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.69.2). Not LSB-produced behaviour.
-- Area: Hazhalm Testing Grounds (78)
--  NPC: unnamed actor 17097331 (script NPC[273], model 2348, no position in npcs.yaml)
-- The registry mounts this file as npcs/NPC[273].lua; the repository name avoids brackets.
-- Event 17 in this actor's block of ROM4/0/83.DAT is a trial review tome, not an Einherjar event:
-- intro 6355 ({KeyItem:0}), menu 6356 (ten trial rows, Moogle's Almanack, Return) and forecast lines 6361-6373.
-- Parameters p0..p4 each pack two trial numbers (bits 0-15 and 16-31); a zero number hides its row.
-- Trial row r sends update option 1 + 256 * r, then 2 + 256 * r. The Almanack row sends option 3.
-- First trial reply: p1 < 0 ends the event; otherwise the client keeps text ids 211 + p0 and 4307 + p2.
-- After the second reply it shows both lines, which read {Num:0}, {Num:2} and {Choice:4} from that reply.
-- After option 3 the event reads reply p6 as a forecast region and p7 / 3456 as a day index (3456 s is one
-- Vana'diel day), then opcode 0x72 reads the forecast from the client's own DATs.
-- Talk uses preset synS (0 cycles the presets). The option 3 reply sends synR as p6 and synT as p7.
-----------------------------------
---@type TNpcEntity
local entity = {}

local function pair(lo, hi)
    return lo + hi * 65536
end

local presets =
{
    { 0, 0, 0, 0, 0, 0, 0, 0 }, -- Moogle's Almanack and Return only
    { pair(2, 5), pair(0, 9), 0, 0, 0, 0, 0, 0 }, -- trial rows 0, 1 and 3 (numbers 2, 5 and 9)
}

entity.onTrigger = function(player, npc)
    local s = player:getLocalVar('synS')
    local p = presets[s]
    if not p then
        local n = player:getLocalVar('syntheticEvent')
        player:setLocalVar('syntheticEvent', (n + 1) % #presets)
        p = presets[n + 1]
    end

    player:startEvent(17, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
    local step = option % 256
    if option == 3 then
        -- Region and time are probes. The retail region id for zone 78 is not known.
        player:updateEvent(0, 0, 0, 0, 0, 0, player:getLocalVar('synR'), player:getLocalVar('synT'))
    elseif step == 1 then
        -- Lines 212 ("Trial: Defeat a set number of ...") and 4309 (Black Triple Stars, Rolanberry Fields).
        player:updateEvent(1, 0, 2, 0, 0, 0, 0, 0)
    elseif step == 2 then
        -- 3 of 10 kills; {Choice:4} = 1 selects "monsters".
        player:updateEvent(10, 0, 3, 0, 1, 0, 0, 0)
    else
        player:updateEvent(0, 0, 0, 0, 0, 0, 0, 0)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
