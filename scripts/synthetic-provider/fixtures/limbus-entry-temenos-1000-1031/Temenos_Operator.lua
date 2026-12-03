-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-4bg1, census gap kuluu-next-f6s0.27.74). Not LSB-produced behaviour.
-- Area: Temenos (37)
--  NPC: Temenos Operator, actor 16929279 (published by data/zones/temenos/npcs.yaml; the script name is shared by
--       other Operator actors, so the overlay acts only on this id)
-- The image has no Limbus battlefield (scripts/battlefields has no Temenos or Apollyon content) and no handler for
-- this actor. This overlay starts original client event ids 1031 and 1032 on the published actor with zero
-- parameters. Event ids come from ROM3/0/103.DAT (SHA256 6f7476fe29755783399fb74ac30b9b62685e37e8f11b6b543117276c7325fddf,
-- game 30261102_0, block 2). The use of 1031 and 1032 is undecoded; the Operator text in ROM3/2/47.DAT (zone text) names
-- "Inquire about what?" at 7266.
--
-- Entry route (opt in with !exec player:setLocalVar('synLimbus',1); set it to 0 to clear). Every number and text choice is a
-- PROBE, not a retail rule. Talk then:
--   1. injects the time-limit countdown packet synthetic/limbus-timelimit.bin when the file exists (stage it with
--      synthetic_provider.py render limbus-timelimit-0x075 --set 8:u32=<now - 1009810800> --name limbus-timelimit);
--   2. prints the floor-progress lines from the Temenos zone text: 7328 "Temenos Operator: Central Tower B1 will open in
--      <n> minute(s)." with n = synMinutes (default 5) and 7304 "Temenos Operator: Central Tower B1 is now open." when
--      synOpen is 1;
--   3. starts event 1031 (and 1032 on the next Talk) with zero parameters.
-- The lines are zone text sent by the server; whether retail sends them at all is unobserved.
-----------------------------------
---@type TNpcEntity
local entity = {}

local OPERATOR = 16929279
local COUNTDOWN = 'synthetic/limbus-timelimit.bin'
local FLOOR_OPENS_IN = 7328
local FLOOR_OPEN = 7304

local events = { 1031, 1032 }

entity.onTrigger = function(player, npc)
    if npc:getID() ~= OPERATOR then
        return
    end
    if player:getLocalVar('synLimbus') == 1 then
        pcall(function()
            player:injectPacket(COUNTDOWN)
        end)
        local minutes = player:getLocalVar('synMinutes')
        if minutes == 0 then
            minutes = 5
        end
        player:messageSpecial(FLOOR_OPENS_IN, minutes)
        if player:getLocalVar('synOpen') == 1 then
            player:messageSpecial(FLOOR_OPEN)
        end
    end
    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #events)
    player:startEvent(events[n + 1], 0, 0, 0, 0, 0, 0, 0, 0)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
    if player:getLocalVar('synLimbus') == 1 then
        player:printToPlayer('[synthetic provider] Event ' .. csid .. ' ended with option ' .. option .. '.')
    end
end

return entity
