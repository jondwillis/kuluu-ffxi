-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.32). Not LSB-produced behaviour.
-- Area: Mhaura (249)
--  NPC: Coordinator Moogle, actor 17797321 (published by data/zones/mhaura/npcs.yaml; the image ships no script)
-- Starts the original Vana'Bout event 404 (zone 249 event file ROM/21/58.DAT, actor block 171; 405 is a debug menu and is not used).
-- No reward, plaudit or claim state is implemented. Reward amounts that the client reads through the parameter
-- extension are not provided, so the overall-reward lines may show zero amounts.
--
-- The NPC is cutscene_only. After the map starts, reveal it with:
--   !exec GetNPCByID(17797321):setStatus(0)
-- Each Talk starts the next step of `steps`. A step is { event id, { eight parameters } }.
-- p0 bits 0-7 are the round number and bits 8-10 phase flags (static reading, wording map unverified);
-- p1 = 499 selects the Records of Eminence objective line. Every nonzero value is an arbitrary probe.
-- Optional override: !exec player:setLocalVar('synE', <event>) and synP0..synP7.
-----------------------------------
---@type TNpcEntity
local entity = {}

local steps = {
    { 404, { 1029, 0, 0, 0, 0, 0, 0, 0 } }, -- round 5, phase flags 4
    { 404, { 5, 0, 0, 0, 0, 0, 0, 0 } },    -- round 5, phase flags 0
    { 404, { 5, 499, 0, 0, 0, 0, 0, 0 } },
    { 404, { 0, 0, 0, 0, 0, 0, 0, 0 } },
}

entity.onTrigger = function(player, npc)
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
