-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.28.18). Not LSB-produced behaviour.
-- Area: West Ronfaure (100)
--  NPC: 'Moogle', actor 17187573 (published by data/zones/west_ronfaure/npcs.yaml)
-- The image has no working handler for this actor. This overlay starts original client event ids
-- on the published actor with the parameters named below. No dialogue, eligibility, trade
-- validation, reward or persistence is implemented. Event ids come from the zone 100 event DAT.
-- Parameters are named in the registry entry.
--
-- Award route (kuluu-next-f6s0.28.18, survey-f8a8-w83). Set synAward to 1 with GM chat, for example
-- !exec player:setLocalVar('synAward', 1), to replace the cycle with a synthetic exchange. Every printed line starts
-- with "[synthetic provider]". None of the rules below is a retail rule.
--   Talk starts event 72 with p0 = the number of Bovine Brand Cards (item 2677) in the bag.
--   Every event end prints the option the client returned. The static trace names results 601, 701 and 1001 for
--     prizes (docs/survey-485f-r2-provider-routes-20261201.json); the first hold reads the real values here.
--   When the option is at least 100, synCost cards (default 1) are removed and item synPrize (default 4096) is given
--     with the zone's obtained line. A character with too few cards is refused with a printed line.
-- Stage with: !additem 2677 12.
-- A nonzero synE starts that event with synP0..synP7 and does not advance the cycle.
-- Event 71 reaches query 8297 only with p0 1 or 2; its scent query needs p2 above 0 (kuluu-next-f6s0.27.53).
-----------------------------------
---@type TNpcEntity
local entity = {}

-- Each Talk starts the next step in the list. The counter is a per-player local variable, so each client cycles on its own.
-- A step is { event id, { eight parameters } }.
-- The first six steps are the original all-zero cycle. Steps 7 to 11 are Blazing Buffaloes probes (kuluu-next-f6s0.27.34):
-- 71 with p2 = 3 doses of scent, 71 with p0 = 1, 72 with p0 = 12 bovine brands, 76 with p6 = 1 and p7 = 2, 76 with p6 = p7 = 0.
-- Every nonzero value is an arbitrary probe, not a retail value.
local steps = {
    { 71, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 72, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 75, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 76, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 77, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 78, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 71, { 0, 0, 3, 0, 0, 0, 0, 0 } },
    { 71, { 1, 0, 0, 0, 0, 0, 0, 0 } },
    { 72, { 12, 0, 0, 0, 0, 0, 0, 0 } },
    { 76, { 0, 0, 0, 0, 0, 0, 1, 2 } },
    { 76, { 0, 0, 0, 0, 0, 0, 0, 0 } },
}

local CARD = 2677

local function say(player, text)
    player:printToPlayer('[synthetic provider] ' .. text, xi.msg.channel.SYSTEM_3)
end

entity.onTrigger = function(player, npc)
    if player:getLocalVar('synAward') == 1 then
        player:startEvent(72, player:getItemCount(CARD), 0, 0, 0, 0, 0, 0, 0)
        return
    end
    local e = player:getLocalVar('synE')
    if e ~= 0 then
        local q = {}
        for i = 0, 7 do
            q[i + 1] = player:getLocalVar('synP' .. i)
        end
        player:startEvent(e, q[1], q[2], q[3], q[4], q[5], q[6], q[7], q[8])
        return
    end
    local n = player:getLocalVar('syntheticEvent')
    player:setLocalVar('syntheticEvent', (n + 1) % #steps)
    local step = steps[n + 1]
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
    if player:getLocalVar('synAward') ~= 1 then
        return
    end
    say(player, 'Event ' .. csid .. ' ended with option ' .. option .. '.')
    if csid ~= 72 or option < 100 then
        return
    end
    local cost = player:getLocalVar('synCost')
    if cost == 0 then
        cost = 1
    end
    local prize = player:getLocalVar('synPrize')
    if prize == 0 then
        prize = 4096
    end
    if player:getItemCount(CARD) < cost then
        say(player, 'Refused: ' .. cost .. ' Bovine Brand Cards needed.')
    elseif player:delItem(CARD, cost) then
        npcUtil.giveItem(player, prize)
        say(player, 'Exchanged ' .. cost .. ' Bovine Brand Cards for item ' .. prize .. '.')
    end
end

return entity
