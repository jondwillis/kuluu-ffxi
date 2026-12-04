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
-- Staged personal-rewards presets (kuluu-next-f6s0.21.4, layout decoded from the zone 249 event file):
--   !exec player:setLocalVar('synPreset', 1)  30 plaudits; Limit 40+ (unavailable), Gold 30+, Silver 10+; nothing received
--   !exec player:setLocalVar('synPreset', 2)  as 1 with the Silver tier already received (p1 bit 2)
--   !exec player:setLocalVar('synPreset', 3)  50 plaudits, Limit 40+ available, Gold 30+, Silver 10+; nothing received
--   !exec player:setLocalVar('synPreset', 0)  clear; back to the zero steps
-- A preset makes every Talk start event 404 with the same parameters. synE and synP0..synP7 take priority.
-- p0 = round | phase << 8 | plaudits << 16, p1 = received tier bits (0 Limit, 1 Gold, 2 Silver),
-- p2 = Limit | Gold << 16, p3 = Silver, p6 bit 0 event, bit 1 exemplar row, bit 2 job point row, bit 3 rankings off.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- 1966853 = 5 + 3 * 256 + 30 * 65536; 3277573 = 5 + 3 * 256 + 50 * 65536; 1966120 = 40 + 30 * 65536
local presets = {
    [1] = { 404, { 1966853, 0, 1966120, 10, 0, 0, 7, 0 } },
    [2] = { 404, { 1966853, 4, 1966120, 10, 0, 0, 7, 0 } },
    [3] = { 404, { 3277573, 0, 1966120, 10, 0, 0, 7, 0 } },
}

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
    elseif presets[player:getLocalVar('synPreset')] then
        local step = presets[player:getLocalVar('synPreset')]
        e = step[1]
        p = step[2]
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
