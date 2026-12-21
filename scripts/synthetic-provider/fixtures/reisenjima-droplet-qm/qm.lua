-----------------------------------
-- Area: Reisenjima (291)
-- NPC: ??? (17969989, script `qm`, the droplet ??? at 220, -66.4, 181)
-- Synthetic provider overlay: the image has no Reisenjima/npcs/qm.lua, so the touch fires no trigger.
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.20.16). Not Kuluu-authored server behaviour.
-- The body below is copied from LandSandBoat server
-- scripts/zones/Reisenjima/npcs/qm_ethereal_droplet.lua at 73e015192696 (GPL-3.0),
-- which the other ??? droplet actors bind.
-----------------------------------
local ID = zones[xi.zone.REISENJIMA]
-----------------------------------
---@type TNpcEntity
local entity = {}

entity.onTrigger = function(player, npc)
    if player:hasItem(xi.item.ETHEREAL_DROPLET, xi.inv.TEMPITEMS) then
        player:messageSpecial(ID.text.NOTHING_OUT_OF_ORDINARY)
    else
        player:addTempItem(xi.item.ETHEREAL_DROPLET, 1)
        player:messageSpecial(ID.text.ITEM_OBTAINED, xi.item.ETHEREAL_DROPLET)
    end
end

return entity
