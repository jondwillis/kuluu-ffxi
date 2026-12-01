-----------------------------------
-- Area: Escha_RuAun
-- Synthetic provider overlay: the image file plus two text ids missing from it.
-- Ids are indexes into the pinned client dialog table ROM/337/63.DAT (entries 7570 and 7577).
-----------------------------------
zones = zones or {}

zones[xi.zone.ESCHA_RUAUN] =
{
    text =
    {
        ITEM_CANNOT_BE_OBTAINED       = 6387, -- You cannot obtain the <item>. Come back after sorting your inventory.
        ITEM_OBTAINED                 = 6395, -- Obtained: <item>.
        GIL_OBTAINED                  = 6396, -- Obtained <number> gil.
        KEYITEM_OBTAINED              = 6398, -- Obtained key item: <keyitem>.
        ITEMS_OBTAINED                = 6404, -- You obtain <number> <item>!
        NOTHING_OUT_OF_ORDINARY       = 6409, -- There is nothing out of the ordinary here.
        BLINDING_LIGHT_OBSCURES_YOUR_VISION = 7570, -- The blinding light obscures your vision of the world beyond.
        YOU_HAVE_USED                 = 7577, -- You have used <item>.
        CARRIED_OVER_POINTS           = 7006, -- You have carried over <number> login point[/s].
        LOGIN_CAMPAIGN_UNDERWAY       = 7007, -- The [/January/February/March/April/May/June/July/August/September/October/November/December] <number> Login Campaign is currently underway!
        LOGIN_NUMBER                  = 7008, -- In celebration of your most recent login (login no. <number>), we have provided you with <number> points! You currently have a total of <number> points.
        MEMBERS_LEVELS_ARE_RESTRICTED = 7028, -- Your party is unable to participate because certain members' levels are restricted.
    },
    mob =
    {
    },
    npc =
    {
    },
}

return zones[xi.zone.ESCHA_RUAUN]
