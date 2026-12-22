-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.18.1). Not LSB-produced behaviour.
-- Area: Reisenjima (291)
--  NPCs: the twelve "???" Geas Fete points, actors 17969965 to 17969976 (published by data/zones/reisenjima/npcs.yaml)
--  NPC: the droplet "???" 17969989 at 220, -66.4, 181 binds the same script name `qm`, so its touch is answered here
--  (kuluu-next-f6s0.20.16). touchDroplet is copied from LandSandBoat server
--  scripts/zones/Reisenjima/npcs/qm_ethereal_droplet.lua at 73e015192696 (GPL-3.0), which the other droplet actors bind.
-- The image has no handler for these actors. This overlay starts original client event 9200 + (actor - 17969965) with the
-- proffer bitmask in p0 and answers the client's option words with fixture data only. No eligibility, party, key-item
-- or reward rules are implemented. Event layout: docs/geas-fete-research-20261202.md (pinned event DAT ROM/342/79.DAT block 54).
--
-- Selectors are per-player local variables set with GM chat, for example !exec player:setLocalVar('gfRefuse', 2).
--   gfMask    proffer bitmask for p0 (0 = default 0x0FFFFFFF: every row of this zone). Use 5 for a sparse mask.
--   gfP7      start p7 probe (stored by the client in L46; purpose undecoded)
--   gfNone    1 = no event: show "need a key item" line 7854 with key item 2895 (the inference that no row qualifies)
--   gfRefuse  answer of the confirm step (option 1 | key item << 16):
--               0 success, reply p0 = gfToken (default 1), then the after-event lines
--               1 refusal p0 = -1 only
--               2-9 refusal p0 = -1 plus not-party-leader lines 7835 + (n - 2)
--               10 refusal p0 = -1 plus "a member lacks the key item" line 7864 with the key item
--   gfToken   success reply p0 (0 = 1)
--   gfSwap    1 = pass (1, key item) instead of (key item, 1) as parameters of the disappear line
--   gfPost    0 = after a success send disappear line, time limit 30, monster appears, spawn mob gfMob (default 0)
--             1 = no after-event lines
--   gfReward  1 = also send the reward lines (silt 100 total 1100, beads 5 total 25) after the success lines
--             2 = pay out: addCurrency escha_silt gfSilt (default 100) and escha_beads gfBeads (default 5), lines carry the real totals
--   gfMob     actor id of the monster to spawn (0 = 0; ignored when no such mob exists)
--   gfOutcome encounter outcome (kuluu-next-f6s0.27.18.5), needs a successful start (gfPost 0):
--             1 = win: when the spawned monster dies (DEATH listener) pay out as gfReward 2 (lines 7713 and 7715 with real totals)
--             2 = loss: time up 7705 then monster fades 7706 and the monster despawns; no payout
--   gfAfter   seconds after the start at which the outcome fires without a kill (0 = win waits for the monster death; loss default 10).
--             Use it in zones whose monster ids are not recorded (Ru'Aun, Reisenjima: MOB 0) and for a timer-driven loss.
--   gfClear   1 = at the Yes, before the monster spawns, clear every spawned mob of this zone within 50 yalms of the ???
--             (the Eschan Shadow Dragons that kill the characters): no respawn, hidden and despawned; repeated every 5 s for 120 s from the Talk and from the Yes.
--             The fixture monster gfMob is kept. Kuluu-next-f6s0.27.84.
-- With gfReward 1 the 0x118 Currencies 2 totals are not changed: set them with `!addcurrency escha_silt N` or
-- `synthetic_provider.py sql` and reopen Status > Currencies 2. gfReward 2 changes the stored totals itself.
-----------------------------------
---@type TNpcEntity
local entity = {}

local DROPLET = 17969989 -- the droplet "???"
local FIRST = 17969965 -- actor id of the first "???"; event id is 9200 plus the actor offset
local OFF = 146 -- zone message id offset against the Zi'Tah ids (0 Zi'Tah, 119 Ru'Aun, 146 Reisenjima)
local MASK = 0x0FFFFFFF
local MOB = 0 -- first monster of this zone, 0 when the monster ids of the zone are not recorded

local ZONE_MOB_BASE = 16777216 + 291 * 4096 -- first mob actor id of the zone; the ??? NPCs follow the mobs
local CLEAR_RANGE = 50

local function clearNear(npc, keep)
    for id = ZONE_MOB_BASE, FIRST - 1 do
        if id ~= keep then
            local mob = GetMobByID(id)
            if mob ~= nil and mob:isSpawned() and mob:checkDistance(npc) <= CLEAR_RANGE then
                pcall(function() mob:setRespawnTime(0) end)
                pcall(function() mob:setStatus(xi.status.DISAPPEAR) end)
                DespawnMob(id)
            end
        end
    end
end

local function holdClear(player, npc, keep, left)
    clearNear(npc, keep)
    if left > 0 then
        player:timer(5000, function(p)
            holdClear(p, npc, keep, left - 1)
        end)
    end
end

local function lv(player, name)
    return player:getLocalVar(name)
end

local function touchDroplet(player)
    local text = zones[xi.zone.REISENJIMA].text
    if player:hasItem(xi.item.ETHEREAL_DROPLET, xi.inv.TEMPITEMS) then
        player:messageSpecial(text.NOTHING_OUT_OF_ORDINARY)
    else
        player:addTempItem(xi.item.ETHEREAL_DROPLET, 1)
        player:messageSpecial(text.ITEM_OBTAINED, xi.item.ETHEREAL_DROPLET)
    end
end

entity.onTrigger = function(player, npc)
    if npc:getID() == DROPLET then
        touchDroplet(player)
        return
    end
    if lv(player, 'gfClear') == 1 then
        holdClear(player, npc, lv(player, 'gfMob') == 0 and MOB or lv(player, 'gfMob'), 24)
    end
    if lv(player, 'gfNone') == 1 then
        player:messageSpecial(7708 + OFF, 2895)
        return
    end
    local mask = lv(player, 'gfMask')
    if mask == 0 then
        mask = MASK
    end
    player:setLocalVar('gfPending', 0)
    player:startEvent(9200 + (npc:getID() - FIRST), mask, 0, 0, 0, 0, 0, 0, lv(player, 'gfP7'))
end

entity.onEventUpdate = function(player, csid, option, npc)
    local op = option % 256
    local arg = math.floor(option / 65536) % 65536
    if op == 2 then
        -- admission level: the client ignores the reply, so only release the wait
        player:setLocalVar('gfLevel', arg)
        player:updateEvent(0, 0, 0, 0, 0, 0, 0, 0)
    elseif op == 1 then
        local refuse = lv(player, 'gfRefuse')
        if refuse == 0 then
            local token = lv(player, 'gfToken')
            if token == 0 then
                token = 1
            end
            player:setLocalVar('gfPending', arg)
            player:updateEvent(token, 0, 0, 0, 0, 0, 0, 0)
            return
        end
        if refuse >= 2 and refuse <= 9 then
            player:messageSpecial(7689 + OFF + (refuse - 2))
        elseif refuse == 10 then
            player:messageSpecial(7718 + OFF, arg)
        end
        player:updateEvent(0xFFFFFFFF, 0, 0, 0, 0, 0, 0, 0)
    else
        player:updateEvent(0, 0, 0, 0, 0, 0, 0, 0)
    end
end

entity.onEventFinish = function(player, csid, option, npc)
    local ki = lv(player, 'gfPending')
    if ki == 0 or lv(player, 'gfPost') == 1 then
        return
    end
    player:setLocalVar('gfPending', 0)
    if lv(player, 'gfSwap') == 1 then
        player:messageSpecial(7709 + OFF, 1, ki)
    else
        player:messageSpecial(7709 + OFF, ki, 1)
    end
    if player:hasKeyItem(ki) then
        player:delKeyItem(ki)
    end
    player:messageSpecial(7702 + OFF, 30)
    npc:showText(npc, 7711 + OFF)
    local mobId = lv(player, 'gfMob')
    if mobId == 0 then
        mobId = MOB
    end
    if lv(player, 'gfClear') == 1 then
        holdClear(player, npc, mobId, 24)
    end
    if mobId ~= 0 then
        local mob = GetMobByID(mobId)
        if mob ~= nil and not mob:isSpawned() then
            mob:spawn()
        end
    end
    local reward = lv(player, 'gfReward')
    if reward == 1 then
        player:messageSpecial(7713 + OFF, 100, 1100)
        player:messageSpecial(7715 + OFF, 5, 25)
    elseif reward == 2 then
        -- Real payout through the server currency path (addCurrency, the call of the image's bead_pouch item).
        -- The amounts are probes (gfSilt default 100, gfBeads default 5), not retail values.
        local silt = lv(player, 'gfSilt')
        if silt == 0 then
            silt = 100
        end
        local beads = lv(player, 'gfBeads')
        if beads == 0 then
            beads = 5
        end
        player:addCurrency('escha_silt', silt)
        player:addCurrency('escha_beads', beads)
        player:messageSpecial(7713 + OFF, silt, player:getCurrency('escha_silt'))
        player:messageSpecial(7715 + OFF, beads, player:getCurrency('escha_beads'))
    end

    local outcome = lv(player, 'gfOutcome')
    if outcome == 1 or outcome == 2 then
        local after = lv(player, 'gfAfter')
        local mob = nil
        if mobId ~= 0 then
            mob = GetMobByID(mobId)
        end
        local function win(p)
            local silt = lv(p, 'gfSilt')
            if silt == 0 then
                silt = 100
            end
            local beads = lv(p, 'gfBeads')
            if beads == 0 then
                beads = 5
            end
            p:addCurrency('escha_silt', silt)
            p:addCurrency('escha_beads', beads)
            p:messageSpecial(7713 + OFF, silt, p:getCurrency('escha_silt'))
            p:messageSpecial(7715 + OFF, beads, p:getCurrency('escha_beads'))
        end
        local function lose(p)
            p:messageSpecial(7705 + OFF)
            p:messageSpecial(7706 + OFF)
            if mob ~= nil and mob:isSpawned() then
                pcall(function() mob:removeListener('GF_OUTCOME_WIN_' .. p:getID()) end)
                mob:setHP(0)
                DespawnMob(mobId)
            end
        end
        if outcome == 1 and after == 0 and mob ~= nil then
            mob:addListener('DEATH', 'GF_OUTCOME_WIN_' .. player:getID(), function(mobArg, killer)
                win(player)
            end)
        else
            if after == 0 then
                after = 10
            end
            player:timer(after * 1000, function(p)
                if outcome == 1 then
                    win(p)
                else
                    lose(p)
                end
            end)
        end
    end
end

return entity
