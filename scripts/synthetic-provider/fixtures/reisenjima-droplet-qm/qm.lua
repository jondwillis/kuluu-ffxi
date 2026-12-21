-----------------------------------
-- Area: Reisenjima (291)
-- NPC: ??? (17969989, script `qm`, the droplet ??? at 220, -66.4, 181)
-- Synthetic provider overlay: the image has no Reisenjima/npcs/qm.lua, so the touch fires no trigger.
-- Same body as the image qm_ethereal_droplet.lua, which the other ??? droplet actors bind.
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
