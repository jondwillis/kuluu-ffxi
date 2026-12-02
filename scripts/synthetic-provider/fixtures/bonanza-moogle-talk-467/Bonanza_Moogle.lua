-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.1). Not LSB-produced behaviour.
-- Area: Port Bastok (236)
--  NPC: Bonanza Moogle, actors 17744044 and 17744045 (published by data/zones/port_bastok/npcs.yaml)
-- The image script is gated by events/mog_bonanza.lua, whose date window is fixed in the script (2023-05-17 to 2023-07-31),
-- so the stock NPC never starts an event. This overlay replaces the NPC script and starts the original event id 467
-- (zone 236 event file ROM/21/45.DAT, actor block 131) with the parameters named below.
-- No gil is charged and no item is given. The overlay answers the number-choice update with a status code only.
--
-- The NPC is hidden by the stock event script. After the map starts, reveal it with:
--   !exec GetNPCByID(17744045):setStatus(0)
-- Each Talk starts the next step of `steps`, so one client sees every branch in order.
-- A step is { event id, { eight parameters }, status code for the number-choice update reply (parameter 7) }.
-- Parameter meanings other than "p1 = 0 starts the one-time quiz" are not decoded; nonzero values are arbitrary probes.
-- Optional override: !exec player:setLocalVar('synE', <event>), synP0..synP7, synR7 (reply code).
-----------------------------------
---@type TNpcEntity
local entity = {}

local steps = {
    { 467, { 0, 1, 0, 0, 0, 0, 0, 0 }, 0 },
    { 467, { 0, 1, 0, 0, 0, 0, 0, 0 }, 1 },
    { 467, { 0, 1, 0, 0, 0, 0, 0, 0 }, 3 },
    { 467, { 0, 0, 0, 0, 0, 0, 0, 0 }, 0 },
}

entity.onTrigger = function(player, npc)
    local e = player:getLocalVar('synE')
    local p = {}
    local reply = 0
    if e ~= 0 then
        for i = 0, 7 do
            p[i + 1] = player:getLocalVar('synP' .. i)
        end
        reply = player:getLocalVar('synR7')
    else
        local n = player:getLocalVar('syntheticEvent')
        player:setLocalVar('syntheticEvent', (n + 1) % #steps)
        local step = steps[n + 1]
        e = step[1]
        p = step[2]
        reply = step[3]
    end
    player:setLocalVar('syntheticReply', reply)
    player:startEvent(e, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

-- The client sends the chosen number with option low byte 2. The reply carries only the status code in parameter 7.
entity.onEventUpdate = function(player, csid, option, npc)
    if bit.band(option, 0xFF) == 2 then
        player:updateEvent(0, 0, 0, 0, 0, 0, 0, player:getLocalVar('syntheticReply'))
    end
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
