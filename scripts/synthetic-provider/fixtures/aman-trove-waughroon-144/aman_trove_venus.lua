-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.22.2). Not LSB-produced behaviour.
-- A.M.A.N. Trove, Waughroon Shrine (144). Logic lives in scripts/globals/aman_trove.lua (fixture aman-trove-horlais-139).
-----------------------------------
-- Battlefield id 90, menu index 26. Stage with: !additem 9276
require('scripts/globals/aman_trove')
local zoneIds = zones[xi.zone.WAUGHROON_SHRINE]
-----------------------------------

local content = xi.amanTrove.newContent(xi.zone.WAUGHROON_SHRINE, 90, 26, xi.item.VENUS_ORB, zoneIds.text.ORB_IS_CRACKED, zoneIds.text.A_CRACK_HAS_FORMED)

return content:register()
