-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.58.6). Not LSB-produced behaviour.
-- Area: Lower Jeuno (245)
--  NPC: Maze Mongers Shopfront, actor 17780944 (published by data/zones/lower_jeuno/npcs.yaml)
-- The image names script Maze_Mongers_Shopfront but ships no file for it. This overlay starts
-- original client event 20001 (ROM/21/54.DAT) with the parameters named in the registry entry.
-- No maze order, gil charge, eligibility or persistence is implemented.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Event parameter 0: tabula item id (bits 0-15), order cost in tens of gil (bits 16-23),
-- C.C. points (bits 24-31). Parameters 1-6: the six tabula exdata dwords. Parameter 7: gil held.
-- Per-player local variables override the defaults: synTabula, synGil10, synCC, synFunds, synX1..synX6.
local defaults = { tabula = 28672, gil10 = 10, cc = 5, funds = 100000 }
local exdata = { 524289, 1, 0, 0, 0, 0 }

local function var(player, name, fallback)
    local v = player:getLocalVar(name)
    if v == 0 then
        return fallback
    end

    return v
end

entity.onTrigger = function(player, npc)
    local p0 = var(player, 'synTabula', defaults.tabula) +
        var(player, 'synGil10', defaults.gil10) * 65536 +
        var(player, 'synCC', defaults.cc) * 16777216
    local x = {}
    for i = 1, 6 do
        x[i] = var(player, 'synX' .. i, exdata[i])
    end

    player:startEvent(20001, p0, x[1], x[2], x[3], x[4], x[5], x[6], var(player, 'synFunds', defaults.funds))
end

-- The event waits for the server after line 9776. The reply word decides whether the
-- maze-entry branch (line 9770) runs; 0 (default) ends the event without entry.
entity.onEventUpdate = function(player, csid, option, npc)
    if csid == 20001 then
        player:updateEvent(player:getLocalVar('synReply'), 0, 0, 0, 0, 0, 0, 0)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
