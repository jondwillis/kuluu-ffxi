-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.22.2). Not LSB-produced behaviour.
-- A.M.A.N. Trove, Horlais Peak (139). Logic lives in scripts/globals/aman_trove.lua (fixture aman-trove-horlais-139).
-----------------------------------
-- Battlefield id 25, menu index 25. Stage with: !additem 9276
require('scripts/globals/aman_trove')
local zoneIds = zones[xi.zone.HORLAIS_PEAK]
-----------------------------------

local content = xi.amanTrove.newContent(xi.zone.HORLAIS_PEAK, 25, 25, xi.item.VENUS_ORB, zoneIds.text.ORB_IS_CRACKED, zoneIds.text.A_CRACK_HAS_FORMED)

return content:register()
