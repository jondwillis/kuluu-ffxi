-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.33). Not LSB-produced behaviour.
-- Area: Bastok Markets (235)
--  NPC: unnamed registration Moogle actor 17739949 (data/zones/bastok_markets/npcs.yaml: script `NPC[ad]`, model 52, no position)
-- Starts the original Elite Adventurer Training Program events 545 and 547 (zone 235 event file ROM/21/44.DAT, actor block 116).
-- The actor has no published position. Place and reveal it next to the player after the map starts:
--   !exec GetNPCByID(17739949):setPos(<x>, <y>, <z>, 0)
--   !exec GetNPCByID(17739949):setStatus(0)
-- Other NPCs that share the script name `NPC[ad]` are left alone: the overlay acts only on actor 17739949.
-- No registration, points or prize state is implemented. p1 is probed as the point total shown in the menu (static reading).
-- Optional override: !exec player:setLocalVar('synE', <event>) and synP0..synP7.
-----------------------------------
---@type TNpcEntity
local entity = {}

local steps = {
    { 545, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 547, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 547, { 0, 100, 0, 0, 0, 0, 0, 0 } },
}

entity.onTrigger = function(player, npc)
    if npc:getID() ~= 17739949 then
        return
    end
    local e = player:getLocalVar('synE')
    local p = {}
    if e ~= 0 then
        for i = 0, 7 do
            p[i + 1] = player:getLocalVar('synP' .. i)
        end
    else
        local n = player:getLocalVar('syntheticEvent')
        player:setLocalVar('syntheticEvent', (n + 1) % #steps)
        local step = steps[n + 1]
        e = step[1]
        p = step[2]
    end
    player:startEvent(e, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
