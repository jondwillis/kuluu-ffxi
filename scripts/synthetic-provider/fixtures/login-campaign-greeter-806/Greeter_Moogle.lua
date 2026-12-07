-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-yxn4.7). Not LSB-produced behaviour.
-- Area: Port San d'Oria (232)
--  NPC: Greeter Moogle, !pos 62.5 -16 -126.713 232
-- The image script only answers while the Login Campaign window (2025 dates, ENABLE_LOGIN_CAMPAIGN 0) is open.
-- This overlay keeps the image handlers and reports the exchange window as open for every player.
-- Stock handlers then start original client event 806 and serve the item lists and the purchase.
-- Stage login points with !exec player:setCurrency('login_points', 500).
-----------------------------------
---@type TNpcEntity
local entity = {}

xi.events.loginCampaign.canExchangePoints = function()
    return true
end

entity.onTrigger = function(player, npc)
    local csid = 806
    xi.events.loginCampaign.onTrigger(player, csid)
end

entity.onEventUpdate = function(player, csid, option, npc)
    xi.events.loginCampaign.onEventUpdate(player, csid, option, npc)
end

return entity
