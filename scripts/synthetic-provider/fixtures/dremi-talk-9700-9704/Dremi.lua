-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.2.1, extended by kuluu-next-f6s0.27.17.2). Not LSB-produced behaviour.
-- Area: Escha - Ru'Aun (289)
--  NPC: Dremi, actor 17961711 (published by data/zones/escha_ruaun/npcs.yaml)
-- The image has no working handler for this actor. This overlay is a small stateful provider for the
-- original Vorseal vendor events 9700-9704 (pinned event DAT ROM/337/61.DAT). It answers the client's
-- option words with fixture data only: silt, flags, key-item bits, vorseal counts and temporary-item bits
-- live in per-player local variables. No dialogue text, no real currency, inventory or status changes.
-- The reply layout follows docs/escha-vorseal-research-20261202.md (option codes, start params).
--
-- Scenario selector (per-player local variable, set with GM chat: !exec player:setLocalVar('vsScen', 3)):
--   0  legacy cycle: each Talk starts the next id of 9700-9704 with zero parameters (default for Dremi only)
--   1  A   ineligible, silt 9      (gratuity too small: 7631, 7583, 7638)
--   2  A2  ineligible, silt 100    (gratuity paid: 7632, then the explanations menu)
--   3  B   eligible main menu, silt 200000 (rows 0 and 3-10)   [default for Affi and Shiftrix]
--   4  C   key-item purchase, tribulens count 0
--   5  C3  key-item purchase, tribulens count 3
--   6  C5  key-item purchase, tribulens count 5
--   7  D   vorseal purchase, all counts 0, all unlock bits
--   8  E   vorseal page 2 (same state as 7)
--   9  F   vorseal return, HP+/MP+ count 2 and Acc.+/Eva.+ count 1
--   10 G   vorseal effects, counts staged on 15 categories (Spoils+ nonzero for the 7602 quirk)
--   11 H   temporary items, no ownership bits
--   12 I   status staging (see vsStatus)
--   13 N9  primal nazar count 9 (refusal 7755)
--   14 N10 primal nazar count 10 (Ru'Aun purchase path)
-- A scenario initialises its state at the next Talk. Set vsReset to 1 to initialise the same scenario again.
-- One-shot overrides applied at the next Talk start: vsXSilt (silt, nonzero), vsXFlags (flags + 1),
-- vsXTrib (tribulens count + 1), vsXNazar (nazar count + 1). Flags: 2 eligible, 4 gate skip, 8 returning, 16 nazar intro heard.
-- vsE picks another start event: 9702 (KI pick, hide bits in vsHide), 9703 or 9704 (hide mask vsHide in p1). 0 = 9700 then 9701.
-- vsStatus (acts on the next Talk, no event): 1 apply status 602 for 3600 s plus the "glows" line, 2 apply it with no expiry,
-- 3 remove it plus the "wanes" line. The image takes addStatusEffect(effect, table); verified live 2026-12-05 (survey-67d9-p4).
-- Zone-entry activation (kuluu-next-f6s0.27.17.6): the real route is the mounted Zone.lua next to this file (f6s0.27.17.7), because the engine
-- ignores a runtime replacement of Zone.onZoneIn. This script still wraps xi.zones.Escha_RuAun.Zone.onZoneIn once as a fallback, unless Zone.lua set vorsealWrapped. After
-- ZONE_IN_DELAY ms a player who bought a vorseal (vsBought 1, set by a purchase with the first seal of a category) or who has
-- vsReact 1 gets status 602 (3600 s) and the 7835 line, free of silt, only when 602 is not already active. vsReact 2 disables it.
-- That covers the first activation on entry and the free reactivation after the status expires or vsStatus 3 removes it.
-- vsBought and vsReact are char variables (setCharVar, set with !exec player:setCharVar('vsReact', 1)), so they survive zoning
-- and relogin. Every other vsX local variable, including vsScen, clears on a zone change: set it again after zoning.
-- An explicit vsReset 1 also clears vsBought and vsReact.
-- Domain Invasion probes (kuluu-next-f6s0.27.16.2, survey-67d9-p48): vsDi 1 makes option 9 report an active DI (phase raw 2),
-- vsDi 2 reports raw 1 (announced). vsSeal 1 sets the holds-elvorseal bit. Option 10 toggles the seal and status 603 (grant p6 1, return p6 0).
-- Option 11 (teleport) replies p0 bit 31 and p7 = vsTpP7 (default 0). Event 9701 moves only with bit 31 set and p7 <= 0;
-- vsTpP7 1 repeats the survey-67d9-p48 no-move abort. Option 12 is the client position report (c2s 0x05C): no reply, so the
-- server applies the reported position and acknowledges it. vsTrace 1 also prints the position at onEventFinish.
-- All with vsScen 3 (flags 6, full menu). Expected landing for ZONE 1: (0, -43.6, -238), heading 3072.
-- Free probes: vsNotes (trinket-note row bits, default 0x1FFFFF), vsBless (option 9 reply p0, default blessings 10-20),
-- vsUnlock (unlock word for p1-p6, default 0xFFFFFFFF; set vsUnlockSet to 1 first to lock every vorseal with 0), vsT0/vsT1 (temporary-item ownership words).
-----------------------------------
---@type TNpcEntity
local entity = {}

local ZONE = 1 -- zone index in start p2 bits 16-23: 0 Zi'Tah, 1 Ru'Aun, 2 Reisenjima
local LEGACY = true -- true keeps the earlier cycling default when vsScen is 0
local MSG_GLOW = 7835 -- "Vorseal glows" zone line of this zone
local MSG_WANE = 7829 -- "Vorseal wanes" zone line of this zone
local DEFAULT_SCEN = 3

local ZONE_IN_DELAY = 5000 -- ms after the zone-in call, so the client has finished zoning
local STATUS_VORSEAL = 602

local ensureZoneWrap

local ids = { 9700, 9701, 9702, 9703, 9704 }

-- Price in silt of each key-item row by option 4 sub-value (0 tribulens uses the count formula).
local kiPrice = { [1] = 50, [2] = 50, [3] = 50, [4] = 50, [5] = 2000, [6] = 10000, [7] = 50000, [8] = 0, [9] = 10000, [10] = 500 }
local kiId = { [0] = 2894, 2839, 2307, 2308, 2309, 2920, 2921, 2922, 2986, 3031, 3032 }
-- Silt per seal of the 19 vorseal categories, index 0 to 18.
local sealPrice = { [0] = 1200, 600, 600, 600, 600, 600, 600, 800, 800, 800, 10000, 10000, 10000, 50000, 1000, 1000, 1500, 1500, 1500 }

local function lv(player, name)
    return player:getLocalVar(name)
end

local function sv(player, name, value)
    player:setLocalVar(name, value)
end

local function nibble(word, n)
    return math.floor(word / (16 ^ n)) % 16
end

local function setNibble(word, n, value)
    local old = nibble(word, n)
    return word + (value - old) * (16 ^ n)
end

local function getCount(player, cat)
    return nibble(lv(player, 'vsC' .. math.floor(cat / 8)), cat % 8)
end

local function putCount(player, cat, value)
    local name = 'vsC' .. math.floor(cat / 8)
    sv(player, name, setNibble(lv(player, name), cat % 8, value))
end

local function tribPrice(count)
    if count <= 2 then
        return 1000
    end
    return 1000 + math.floor((1000 * (2 ^ count)) / 20)
end

local function p2(player)
    return (lv(player, 'vsKi') % 65536) + ZONE * 65536 + (lv(player, 'vsFlags') % 256) * 16777216
end

local function scenario(player)
    local s = lv(player, 'vsScen')
    if s == 0 and not LEGACY then
        s = DEFAULT_SCEN
    end
    return s
end

-- Initialise the state of a scenario.
local function initScenario(player, s)
    sv(player, 'vsInit', s)
    if lv(player, 'vsReset') == 1 then
        player:setCharVar('vsBought', 0)
        player:setCharVar('vsReact', 0)
    end
    sv(player, 'vsReset', 0)
    sv(player, 'vsMet', 0)
    sv(player, 'vsKi', 0)
    sv(player, 'vsT0', 0)
    sv(player, 'vsT1', 0)
    for w = 0, 3 do
        sv(player, 'vsC' .. w, 0)
    end
    local silt, flags, trib, nazar = 200000, 6, 0, 10
    if s == 1 then
        silt, flags = 9, 0
    elseif s == 2 then
        silt, flags = 100, 0
    elseif s == 5 then
        trib = 3
    elseif s == 6 then
        trib = 5
    elseif s == 9 then
        putCount(player, 0, 2)
        putCount(player, 1, 1)
    elseif s == 10 then
        for cat = 0, 14 do
            putCount(player, cat, (cat % 3) + 1)
        end
    elseif s == 13 then
        nazar = 9
    end
    sv(player, 'vsSilt', silt)
    sv(player, 'vsFlags', flags)
    sv(player, 'vsTrib', trib)
    sv(player, 'vsNazar', nazar)
end

local function applyOverrides(player)
    local v = lv(player, 'vsXSilt')
    if v ~= 0 then
        sv(player, 'vsSilt', v)
        sv(player, 'vsXSilt', 0)
    end
    v = lv(player, 'vsXFlags')
    if v ~= 0 then
        sv(player, 'vsFlags', v - 1)
        sv(player, 'vsXFlags', 0)
    end
    v = lv(player, 'vsXTrib')
    if v ~= 0 then
        sv(player, 'vsTrib', v - 1)
        sv(player, 'vsXTrib', 0)
    end
    v = lv(player, 'vsXNazar')
    if v ~= 0 then
        sv(player, 'vsNazar', v - 1)
        sv(player, 'vsXNazar', 0)
    end
end

local function reply(player, a, b, c, d, e, f, g, h)
    player:updateEvent(a or 0, b or 0, c or 0, d or 0, e or 0, f or 0, g or 0, h or 0)
end

local function replyCounts(player)
    reply(player, 0, lv(player, 'vsSilt'), 0, 0, lv(player, 'vsC0'), lv(player, 'vsC1'), lv(player, 'vsC2'), lv(player, 'vsC3'))
end

local function startStatus(player, action)
    sv(player, 'vsStatus', 0)
    if action == 1 then
        player:addStatusEffect(602, { power = 1, duration = 3600, origin = player, tick = 0, icon = 602 })
        player:messageSpecial(MSG_GLOW)
    elseif action == 2 then
        player:addStatusEffect(602, { power = 1, duration = 0, origin = player, tick = 0, icon = 602 })
        player:messageSpecial(MSG_GLOW)
    elseif action == 3 then
        -- Wanes line first, then removal: the removal sends the wears-off line (0x029), and the reference prints wanes before it
        -- (survey-67d9-p87). A status effect's onEffectLose runs before that line in LSB, so this order matches a real expiry.
        player:messageSpecial(MSG_WANE)
        player:delStatusEffect(602)
    end
end

entity.onTrigger = function(player, npc)
    ensureZoneWrap()
    local status = lv(player, 'vsStatus')
    if status ~= 0 then
        startStatus(player, status)
        return
    end
    local s = scenario(player)
    if s == 0 then
        -- legacy cycle: successive Talks start 9700 to 9704 with zero parameters
        local n = lv(player, 'syntheticEvent')
        sv(player, 'syntheticEvent', (n + 1) % #ids)
        player:startEvent(ids[n + 1])
        return
    end
    if lv(player, 'vsInit') ~= s or lv(player, 'vsReset') == 1 then
        initScenario(player, s)
    end
    applyOverrides(player)
    local e = lv(player, 'vsE')
    local hide = lv(player, 'vsHide')
    if e == 9702 then
        player:startEvent(9702, 0, 0, hide)
    elseif e == 9703 or e == 9704 then
        player:startEvent(e, 0, hide)
    else
        local id = 9700
        if lv(player, 'vsMet') ~= 0 then
            id = 9701
        end
        player:startEvent(id, 0, lv(player, 'vsSilt'), p2(player), 0, lv(player, 'vsC0'), lv(player, 'vsC1'), lv(player, 'vsC2'), lv(player, 'vsC3'))
    end
end

entity.onEventUpdate = function(player, csid, option, npc)
    local op = option % 256
    local sub = math.floor(option / 256) % 256
    local amt = math.floor(option / 65536) % 65536
    if lv(player, 'vsTrace') == 1 then
        print(string.format('DREMI update csid=%d option=%d', csid, option))
    end
    if op == 14 then
        reply(player, lv(player, 'vsT0'), lv(player, 'vsT1'))
    elseif op == 1 then
        sv(player, 'vsMet', 1)
        reply(player, 0)
    elseif op == 8 then
        local unlock = lv(player, 'vsUnlock')
        if unlock == 0 and lv(player, 'vsUnlockSet') == 0 then
            unlock = 0xFFFFFFFF
        end
        local notes = lv(player, 'vsNotes')
        if notes == 0 then
            notes = 0x1FFFFF
        end
        reply(player, 0, unlock, unlock, unlock, unlock, unlock, unlock, notes)
    elseif op == 9 then
        local bless = lv(player, 'vsBless')
        if bless == 0 then
            bless = 0x7FF * 1024
        end
        local di = lv(player, 'vsDi')
        local phase = (di == 1 and 2) or (di == 2 and 1) or 0
        reply(player, bless + phase + (lv(player, 'vsSeal') == 1 and 0x80000000 or 0))
    elseif op == 10 then
        local phase = (lv(player, 'vsDi') == 2) and 1 or 2
        if lv(player, 'vsSeal') == 0 then
            sv(player, 'vsSeal', 1)
            player:addStatusEffect(603, { power = 1, duration = 0, origin = player, tick = 0, icon = 603 })
            reply(player, phase + 0x80000000, 0, 0, 0, 0, 0, 1, 0)
        else
            sv(player, 'vsSeal', 0)
            player:delStatusEffect(603)
            reply(player, phase, 0, 0, 0, 0, 0, 0, 0)
        end
    elseif op == 11 then
        reply(player, 0x80000000, 0, 0, 0, 0, 0, 0, lv(player, 'vsTpP7'))
    elseif op == 12 then
        -- position report: no reply, so the server applies the reported position
        return
    elseif op == 2 then
        -- gratuity: charge 10, set eligible and gate-skip flags
        sv(player, 'vsSilt', lv(player, 'vsSilt') - 10)
        sv(player, 'vsFlags', 6)
        reply(player, 0, lv(player, 'vsSilt'), p2(player))
    elseif op == 3 then
        if sub == 8 then
            reply(player, lv(player, 'vsNazar'))
        else
            reply(player, lv(player, 'vsTrib'))
        end
    elseif op == 4 then
        local price = kiPrice[sub] or 0
        if sub == 0 then
            price = tribPrice(lv(player, 'vsTrib'))
            sv(player, 'vsTrib', lv(player, 'vsTrib') + 1)
        else
            local bit = 2 ^ sub  -- L10 bit k hides key item row k+1 (docs/dremi-query-menu-mask-research-20261202.md)
            if math.floor(lv(player, 'vsKi') / bit) % 2 == 0 then
                sv(player, 'vsKi', lv(player, 'vsKi') + bit)
            end
        end
        sv(player, 'vsSilt', lv(player, 'vsSilt') - price)
        local ki = kiId[sub]
        if ki and lv(player, 'vsNoGrant') == 0 and not player:hasKeyItem(ki) then
            player:addKeyItem(ki)
        end
        reply(player, 0, lv(player, 'vsSilt'), lv(player, 'vsKi') % 65536)
    elseif op == 5 then
        local cat = sub
        local cur = getCount(player, cat)
        local target = math.min(amt, 15)
        sv(player, 'vsSilt', lv(player, 'vsSilt') - math.max(target - cur, 0) * (sealPrice[cat] or 0))
        putCount(player, cat, target)
        if target > cur then
            player:setCharVar('vsBought', 1)
        end
        replyCounts(player)
    elseif op == 6 then
        putCount(player, sub, 0)
        replyCounts(player)
    elseif op == 7 then
        -- temporary item: set the ownership bit of the item index. Prices are client table data and are not charged here.
        local word = 'vsT' .. math.floor(sub / 32)
        local bit = 2 ^ (sub % 32)
        if math.floor(lv(player, word) / bit) % 2 == 0 then
            sv(player, word, lv(player, word) + bit)
        end
        reply(player, 0, lv(player, 'vsSilt'))
    else
        reply(player, 0)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
    if lv(player, 'vsTrace') == 1 then
        print(string.format('DREMI finish csid=%d option=%d pos=%.3f,%.3f,%.3f,%d', csid, option,
            player:getXPos(), player:getYPos(), player:getZPos(), player:getRotPos()))
    end
end

-- Zone-entry hook: wrap the Escha - Ru'Aun onZoneIn once. The original return value (the cutscene or position) is kept.
local function vorsealReactivates(player)
    local react = player:getCharVar('vsReact')
    if react == 2 then
        return false
    end
    return react == 1 or player:getCharVar('vsBought') == 1
end

local function reactivate(player)
    if not vorsealReactivates(player) or player:hasStatusEffect(STATUS_VORSEAL) then
        return
    end
    player:addStatusEffect(STATUS_VORSEAL, { power = 1, duration = 3600, origin = player, tick = 0, icon = STATUS_VORSEAL })
    player:messageSpecial(MSG_GLOW)
end

-- The wrap is applied lazily: this script can load before xi.zones.Escha_RuAun.Zone exists (kuluu-next-f6s0.27.17.7), so the
-- NPC onSpawn and the first onTrigger try again. zoneTable.vorsealWrapped makes it idempotent.
ensureZoneWrap = function()
    local zoneTable = xi and xi.zones and xi.zones.Escha_RuAun and xi.zones.Escha_RuAun.Zone
    if not zoneTable or zoneTable.vorsealWrapped then
        return
    end
    local original = zoneTable.onZoneIn
    zoneTable.vorsealWrapped = true
    zoneTable.onZoneIn = function(player, prevZone)
        local cs = original and original(player, prevZone)
        player:timer(ZONE_IN_DELAY, function(p)
            reactivate(p)
        end)
        return cs
    end
end

ensureZoneWrap()

entity.onSpawn = function(npc)
    ensureZoneWrap()
end

return entity
