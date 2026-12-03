-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.22.2). Not LSB-produced behaviour.
-- A.M.A.N. Trove, Balgas Dais (146). Logic lives in scripts/globals/aman_trove.lua (fixture aman-trove-horlais-139).
-----------------------------------
-- Battlefield id 120, menu index 24. Stage with: !additem 9275
require('scripts/globals/aman_trove')
local zoneIds = zones[xi.zone.BALGAS_DAIS]
-----------------------------------

local content = xi.amanTrove.newContent(xi.zone.BALGAS_DAIS, 120, 24, xi.item.MARS_ORB, zoneIds.text.ORB_IS_CRACKED, zoneIds.text.A_CRACK_HAS_FORMED)

return content:register()
