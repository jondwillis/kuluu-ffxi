-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.61.5). Not LSB-produced behaviour.
-- Area: Bastok Markets [S] (87)
--  NPC: Cordell, C.A., actor 17133993 (published by data/zones/bastok_markets_s/npcs.yaml)
-- The image has no script for this actor. This overlay starts event 457 of this actor block (block 6 of
-- the pinned event file ROM/20/24.DAT). Parameters, set per player with local variables:
--   p0 = synP0 (union submenu: bit 0 union member, bit 6 spoils claim held)
--   p1 = synP1, default 29 (top-menu row mask; bit 4 selects the two row sets)
--   p2 = synP2, default 0 (nonzero ends the event at the Union registration row)
--   p5 = synP5, default 65536 (a zero high half hides the Temporary items row)
-- No assessment, tags, items, union record or teleport is implemented.
-----------------------------------
---@type TNpcEntity
local entity = {}

local function param(player, name, default)
    local v = player:getLocalVar(name)
    if v == 0 then return default end
    return v
end

entity.onTrigger = function(player, npc)
    player:startEvent(457,
        player:getLocalVar('synP0'),
        param(player, 'synP1', 29),
        player:getLocalVar('synP2'),
        0, 0,
        param(player, 'synP5', 65536),
        0, 0)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
