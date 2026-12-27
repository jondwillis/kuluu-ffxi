-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.35.11). Not LSB-produced behaviour.
-- Area: Western Adoulin (256)
--  NPC: Fleuricette, actor 17826164 (published by data/zones/western_adoulin/npcs.yaml)
-- The image has no Fleuricette script. This overlay starts events 1200 and 1201 of that actor block
-- (ROM9/5/53.DAT block 269). Event choice, parameters, debit and grant are trial values, not the
-- server's real eligibility or price rules. Set per player with !exec player:setLocalVar(name, n):
--   synNoBadge 1   start event 1200 (the no-key-item guidance) instead of 1201
--   synBayld n     show n - 1 bayld in event 1201; 0 shows the real bayld balance
--   synP1..synP6   coalition expansion bits (Pioneers', Peacekeepers', Couriers', Scouts',
--                  Inventors', Mummers'): bits 0-3 first tier, bits 4-7 second tier
--   synGrantLine 1 also print zone text 12389 after the grant
-- Only finish option 1 of event 1201 ("Cast away!" with enough shown bayld) debits and grants.
-----------------------------------
---@type TNpcEntity
local entity = {}

local fee = 10 -- the fee event 1201 names and compares with p0

entity.onTrigger = function(player, npc)
    if player:getLocalVar('synNoBadge') == 1 then
        player:startEvent(1200)
        return
    end
    local shown = player:getLocalVar('synBayld')
    local balance = shown > 0 and shown - 1 or player:getCurrency('bayld')
    player:startEvent(1201, balance,
        player:getLocalVar('synP1'), player:getLocalVar('synP2'), player:getLocalVar('synP3'),
        player:getLocalVar('synP4'), player:getLocalVar('synP5'), player:getLocalVar('synP6'), 0)
end

entity.onEventUpdate = function(player, csid, option, npc)
end

entity.onEventFinish = function(player, csid, option, npc)
    if csid ~= 1201 or option ~= 1 then return end
    player:delCurrency('bayld', math.min(fee, player:getCurrency('bayld')))
    player:addStatusEffect(xi.effect.IONIS, { duration = 9000, origin = player })
    if player:getLocalVar('synGrantLine') == 1 then
        player:messageSpecial(12389)
    end
end

return entity
