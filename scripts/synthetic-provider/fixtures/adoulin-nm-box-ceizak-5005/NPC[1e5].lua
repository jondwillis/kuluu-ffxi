-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.27). Not LSB-produced behaviour.
-- Area: Ceizak Battlegrounds (261)
--  NPC: "Treasure Box" actor 17846757, script `NPC[1e5]` (data/zones/ceizak_battlegrounds/npcs.yaml: model 50, position 0,-9.999,0)
-- The image has no handler for this actor. This overlay starts the original box open event 5005 on Talk with zero
-- parameters (event DAT ROM9/5/58.DAT, game 30261102_0). A player without item 1065 gets zone text 7072 (override synM) instead.
-- No reward or expiry is implemented.
-- The box sits at the origin, hidden by its position. Place and show it after the map starts:
--   !exec GetNPCByID(17846757):setPos(<x>, <y>, <z>, 0)
--   !exec GetNPCByID(17846757):setStatus(0)
-- Other actors that share the script name `NPC[1e5]` are left alone: the overlay acts only on actor 17846757.
-- Optional override: !exec player:setLocalVar('synE', <event>) and synP0..synP7.
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrigger = function(player, npc)
    if npc:getID() ~= 17846757 then
        return
    end
    -- Not eligible (no Orvail Box Key 1065): zone text 7072 (or synM) instead of the open event. kuluu-next-f6s0.27.27, survey-131d-w136.
    if player:getLocalVar('synE') == 0 and not player:hasItem(1065) then
        local m = player:getLocalVar('synM')
        if m == 0 then
            m = 7072
        end
        player:messageSpecial(m)
        return
    end
    local e = player:getLocalVar('synE')
    if e == 0 then
        e = 5005
    end
    local p = {}
    for i = 0, 7 do
        p[i + 1] = player:getLocalVar('synP' .. i)
    end
    player:startEvent(e, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
