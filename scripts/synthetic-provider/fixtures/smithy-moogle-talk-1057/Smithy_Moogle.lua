-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1, kuluu-next-f6s0.27.31). Not LSB-produced behaviour.
-- Area: Metalworks (237)
--  NPC: Smithy Moogle, actor 17748198 (published by data/zones/metalworks/npcs.yaml)
-- The image has no script for this actor, so Talk dispatched nothing.
-- This overlay starts the original client event ids on the published actor.
-- Event ids 1057-1060 come from the pinned event file ROM/21/46.DAT (kuluu-next-f6s0.27.31).
-- Dialogue, menus and prompts come from the client's event data.
-- By default no eligibility, trade validation, or reward is implemented.
--
-- Settlement route (kuluu-next-f6s0.27.31, survey-f8a8-w83). Set synSettle to 1 with GM chat, for example
-- !exec player:setLocalVar('synSettle', 1), to replace the cycle with a synthetic settlement. Every printed line
-- starts with "[synthetic provider]". None of the rules below is a retail rule; they stage the client-visible steps.
--   Trade of a weapon in the valid set (synValid: 20663 or 21540 by default; set with synValidA and synValidB) while
--     the character holds a Moogle Iris (item 9949) starts 1058 (when synPreview is 1) or 1059 with p0 = the weapon.
--   Any other Trade starts 1058 with p0 = 0 (the "you aren't a moogle" line seen with Hume M Boots).
--   When 1059 ends with option synYes (default 1; the retail value is unobserved) the Trade is consumed, one Moogle Iris
--     is removed and item synReward (default: the traded weapon) is given with the zone's obtained line.
--   Every event end prints the option the client returned. Use it on the first hold to learn the yes and no values.
-- Stage with: !additem 9949 2 and !additem 20663 on the leased character.
--
-- A nonzero synE overrides both Talk and Trade without advancing the per-player trade cycle.
-- The first Trade step is the original fixture behaviour: event 1058 with all parameters zero.
-- Parameter 0 of 1058 and 1059 is a weapon item id from the preview list; the values below are arbitrary probes.
-----------------------------------
---@type TNpcEntity
local entity = {}

-- A step is { event id, { eight parameters } }.
local steps = {
    { 1058, { 0, 0, 0, 0, 0, 0, 0, 0 } },
    { 1058, { 20663, 0, 0, 0, 0, 0, 0, 0 } },
    { 1059, { 20663, 0, 0, 0, 0, 0, 0, 0 } },
    { 1059, { 21540, 0, 0, 0, 0, 0, 0, 0 } },
}

local function override(player)
    local e = player:getLocalVar('synE')
    if e == 0 then
        return nil
    end
    local p = {}
    for i = 0, 7 do
        p[i + 1] = player:getLocalVar('synP' .. i)
    end
    return { e, p }
end

local IRIS = 9949

local function say(player, text)
    player:printToPlayer('[synthetic provider] ' .. text, xi.msg.channel.SYSTEM_3)
end

local function validWeapon(player, id)
    local a = player:getLocalVar('synValidA')
    local b = player:getLocalVar('synValidB')
    if a == 0 then
        a = 20663
    end
    if b == 0 then
        b = 21540
    end
    return id == a or id == b
end

local function settleTrade(player, trade)
    local id = trade:getItemId(0)
    local p = { 0, 0, 0, 0, 0, 0, 0, 0 }
    local event = 1058
    if trade:getItemCount() == 1 and validWeapon(player, id) and player:hasItem(IRIS) then
        p[1] = id
        player:setLocalVar('synWeapon', id)
        if player:getLocalVar('synPreview') ~= 1 then
            event = 1059
        end
    else
        player:setLocalVar('synWeapon', 0)
    end
    player:startEvent(event, p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onTrade = function(player, npc, trade)
    if player:getLocalVar('synSettle') == 1 then
        settleTrade(player, trade)
        return
    end
    local step = override(player)
    if step == nil then
        local n = player:getLocalVar('syntheticTrade')
        player:setLocalVar('syntheticTrade', (n + 1) % #steps)
        step = steps[n + 1]
    end
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onTrigger = function(player, npc)
    local step = override(player)
    if step == nil then
        player:startEvent(1057)
        return
    end
    local p = step[2]
    player:startEvent(step[1], p[1], p[2], p[3], p[4], p[5], p[6], p[7], p[8])
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
    if player:getLocalVar('synSettle') ~= 1 then
        return
    end
    say(player, 'Event ' .. csid .. ' ended with option ' .. option .. '.')
    local weapon = player:getLocalVar('synWeapon')
    local yes = player:getLocalVar('synYes')
    if yes == 0 then
        yes = 1
    end
    if csid ~= 1059 or weapon == 0 or option ~= yes then
        return
    end
    player:setLocalVar('synWeapon', 0)
    local reward = player:getLocalVar('synReward')
    if reward == 0 then
        reward = weapon
    end
    if player:tradeComplete() and player:delItem(IRIS, 1) then
        npcUtil.giveItem(player, reward)
        say(player, 'Settled: weapon ' .. weapon .. ' and one Moogle Iris consumed, item ' .. reward .. ' given.')
    end
end

return entity
