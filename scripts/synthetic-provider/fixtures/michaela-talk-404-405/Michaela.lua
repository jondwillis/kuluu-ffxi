-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1). Not LSB-produced behaviour.
-- Area: Chocobo Circuit (70)
--  NPC: Michaela, actor 17064140 (published by data/zones/chocobo_circuit/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from the pinned event file ROM4/0/75.DAT (kuluu-next-f6s0.27.19).
-- Parameters stay zero.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next id in the list. The counter is a per-player local variable, so each client cycles on its own.
local ids = { 404, 405 }

entity.onTrigger = function(player, npc)
    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #ids)
    player:startEvent(ids[n + 1], 0, 0, 0, 0, 0, 0, 0, 0)
end

-- Trade starts 404 with a stand parameter probe: the n-th Trade sets parameter slot n (1-8, then wraps) to 1.
-- The slot that carries the stand choice is undecoded (kuluu-next-f6s0.27.19).
entity.onTrade = function(player, npc, trade)
    local n = player:getLocalVar('syntheticTrade')
    player:setLocalVar('syntheticTrade', (n + 1) % 8)
    local p = { 0, 0, 0, 0, 0, 0, 0, 0 }
    p[n + 1] = 1
    player:startEvent(404, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
end

return entity
