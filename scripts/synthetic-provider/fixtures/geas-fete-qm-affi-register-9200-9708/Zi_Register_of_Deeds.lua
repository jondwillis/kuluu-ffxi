-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.18.1). Not LSB-produced behaviour.
-- Area: Escha - Zi'Tah (288)
--  NPC: Register of Deeds, actor 17957450 (published by data/zones/escha_zitah/npcs.yaml)
-- The image has no handler for this actor. This overlay starts original client event 9708 (pinned event DAT ROM/332/104.DAT)
-- with defeat-star parameters chosen by the trial driver. The parameter slots that select a star per monster are not
-- decoded (docs/geas-fete-research-20261202.md names only a "0x0C n" choice per monster), so every mask is a probe.
-- Selectors are per-player local variables set with GM chat, for example !exec player:setLocalVar('rdS', 3).
--   rdS 0  all-zero parameters (default)
--       1  every bit set in p0 to p7 (all stars if a bit selects a star)
--       2  p0 = 1 only
--       3  alternate bits 0x55555555 in p0 to p7
--       4  p0 = 0xFFFFFFFF only
--   rdP0..rdP7 free probe values, used when rdS is 0 and any is nonzero
-----------------------------------
---@type TNpcEntity
local entity = {}

local presets = {
    [1] = { 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF },
    [2] = { 1, 0, 0, 0, 0, 0, 0, 0 },
    [3] = { 0x55555555, 0x55555555, 0x55555555, 0x55555555, 0x55555555, 0x55555555, 0x55555555, 0x55555555 },
    [4] = { 0xFFFFFFFF, 0, 0, 0, 0, 0, 0, 0 },
}

entity.onTrigger = function(player, npc)
    local p = presets[player:getLocalVar('rdS')]
    if p == nil then
        p = {}
        for i = 0, 7 do
            p[i + 1] = player:getLocalVar('rdP' .. i)
        end
    end
    player:startEvent(9708, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
