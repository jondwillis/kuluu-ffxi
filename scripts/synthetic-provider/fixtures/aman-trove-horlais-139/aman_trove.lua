-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.22.2). Not LSB-produced behaviour.
-- A.M.A.N. Trove: Horlais Peak, Waughroon Shrine and Balga's Dais, Mars and Venus Orb arenas.
-- The image (LSB 73e01519) has no Trove content. This module drives the arenas from the observable contract in
-- docs/aman-trove-research-20261202.md: tier lines, chest open and vanish, model swap, mimic reveal, Terminal Coffer,
-- gil bonus and win exit. Upstream LSB scripts were read as staging hints only. No odds, loot or title rule is a
-- retail rule: every weight and item here is a probe chosen so a GM can force each branch.
-- Text ids are literals taken from the pinned zone dialog tables (ROM/24/76.DAT, ROM/24/81.DAT, ROM/24/83.DAT).
--
-- GM controls (set on the commanding character with !exec player:setLocalVar(name, value)):
--   synTier 1..4  the next chest or coffer open announces tier 1 noise, 2 thud, 3 loud thud, 4 impossible-to-gauge thud.
--   synGil 1      the coffer open also pays the gil bonus (amount synGilAmount, default 5000000) with its line.
--   synHint n     after every open, send zone hint line 7994 + n - 1 (1 to 8, Horlais numbering).
-- On the battlefield (player:getBattlefield():setLocalVar(name, value)):
--   MimicId       the chest actor id that is the mimic (default: random chest of the area).
-----------------------------------
require('scripts/globals/battlefield')
-----------------------------------
xi = xi or {}
xi.amanTrove = xi.amanTrove or {}

local tiers = { NOISE = 1, THUD = 2, LOUD_THUD = 3, IMPOSSIBLE = 4 }

-- Text ids in the Horlais table; other zones subtract their offset.
local text = { [4] = 7989, [3] = 7990, [2] = 7991, [1] = 7992, gil = 7993, hint = 7994 }

-- Per arena data, keyed by battlefield id. Coffer ids list the three Mars arenas first, then the three Venus ones.
local arenas =
{
    [24]  = { orb = 'mars',  zone = 139, offset =   0, coffers = { 17347045, 17347056, 17347067 } },
    [25]  = { orb = 'venus', zone = 139, offset =   0, coffers = { 17347078, 17347089, 17347100 } },
    [89]  = { orb = 'mars',  zone = 144, offset = 232, coffers = { 17367708, 17367719, 17367730 } },
    [90]  = { orb = 'venus', zone = 144, offset = 232, coffers = { 17367741, 17367752, 17367763 } },
    [120] = { orb = 'mars',  zone = 146, offset = 278, coffers = { 17375747, 17375758, 17375769 } },
    [121] = { orb = 'venus', zone = 146, offset = 278, coffers = { 17375780, 17375791, 17375802 } },
}

local orbs =
{
    mars  = { chestName = 'Chest_OPlenty',  chestModel = 967, mimicModel = 258, cofferMinTier = tiers.NOISE },
    venus = { chestName = 'Coffer_OPlenty', chestModel = 966, mimicModel = 259, cofferMinTier = tiers.THUD  },
}

local upgradeModels = { [tiers.LOUD_THUD] = 969, [tiers.IMPOSSIBLE] = 2426 }

-- Probe spoils: one cheap item per tier.
local loot = { [tiers.NOISE] = 4148, [tiers.THUD] = 4112, [tiers.LOUD_THUD] = 4116, [tiers.IMPOSSIBLE] = 4120 }

local KA_THWACK = 4167

local function arenaOf(battlefield)
    return arenas[battlefield:getID()]
end

local function say(player, line)
    player:printToPlayer('[synthetic provider] ' .. line, xi.msg.channel.SYSTEM_3)
end

local function messageId(arena, horlaisId)
    return horlaisId - arena.offset
end

-- Chest ids of one area, from the layout in the zone data: ten chests, then that area's Terminal Coffer.
local function chestIdsOf(arena, area)
    local first = arena.coffers[1] - 10 + (area - 1) * 11
    local ids   = {}
    for id = first, first + 9 do
        table.insert(ids, id)
    end

    return ids
end

local function areaChestIds(battlefield)
    return chestIdsOf(arenaOf(battlefield), battlefield:getArea())
end

local function getChests(battlefield)
    local name   = orbs[arenaOf(battlefield).orb].chestName
    local chests = {}
    for _, mob in ipairs(battlefield:getMobs(true, true)) do
        if mob:getName() == name then
            table.insert(chests, mob)
        end
    end

    return chests
end

local function getCoffer(battlefield)
    local arena = arenaOf(battlefield)

    return GetNPCByID(arena.coffers[battlefield:getArea()])
end

local function sameBattlefield(player, entity)
    local a = player:getBattlefield()
    local b = entity:getBattlefield()

    return a ~= nil and b ~= nil and a:getID() == b:getID() and a:getArea() == b:getArea()
end

local function rollTier(minTier)
    local tier = math.randomInt(1, 100)
    if tier <= 70 then
        tier = tiers.NOISE
    elseif tier <= 90 then
        tier = tiers.THUD
    elseif tier <= 98 then
        tier = tiers.LOUD_THUD
    else
        tier = tiers.IMPOSSIBLE
    end

    return math.max(tier, minTier)
end

-- Adds one spoils item of the tier and announces it to every arena member.
local function addSpoils(battlefield, tier, player)
    local arena = arenaOf(battlefield)
    local count = battlefield:getLocalVar('SpoilsCount') + 1

    battlefield:setLocalVar('SpoilsCount', count)
    battlefield:setLocalVar('SpoilsItem' .. count, loot[tier])
    battlefield:setLocalVar('SpoilsTier' .. count, tier)

    for _, member in ipairs(battlefield:getPlayers()) do
        member:messageSpecial(messageId(arena, text[tier]))
    end

    local hint = player:getLocalVar('synHint')
    if hint >= 1 and hint <= 8 then
        for _, member in ipairs(battlefield:getPlayers()) do
            member:messageSpecial(messageId(arena, text.hint + hint - 1))
        end
    end
end

local function forcedTier(player)
    local tier = player:getLocalVar('synTier')
    if tier >= 1 and tier <= 4 then
        player:setLocalVar('synTier', 0)

        return tier
    end

    return nil
end

-- The client keeps a mob's old model unless it gets a full entity update.
local function setLook(battlefield, mob, model)
    mob:setModelId(model)
    for _, member in ipairs(battlefield:getPlayers()) do
        member:sendEntityUpdateToPlayer(mob, xi.entityUpdate.ENTITY_UPDATE, xi.updateType.UPDATE_ALL_MOB)
    end
end

local function vanishUnopened(battlefield, exceptId)
    for _, chest in ipairs(getChests(battlefield)) do
        if chest:getID() ~= exceptId and chest:isSpawned() and chest:getLocalVar('opened') == 0 then
            chest:setLocalVar('opened', 1)
            chest:entityAnimationPacket(xi.animationString.STATUS_DISAPPEAR)
            chest:timer(3000, function(mob)
                DespawnMob(mob:getID())
            end)
        end
    end
end

xi.amanTrove.setupBattlefield = function(battlefield)
    local chests = getChests(battlefield)

    -- kuluu-next-wn9a: the zone data holds the chests, but a w8 run saw none reach the clients. When the
    -- battlefield group did not list them, insert and spawn them by id. The log line records which path ran.
    if #chests == 0 then
        for _, id in ipairs(areaChestIds(battlefield)) do
            local mob = GetMobByID(id)
            if mob then
                SpawnMob(id)
                battlefield:insertEntity(mob:getTargID(), true, true)
                table.insert(chests, mob)
            end
        end
    end

    -- The id range lets a check confirm the area holds only its own chests (kuluu-next-f6s0.27.22.4).
    local low, high = math.huge, 0
    for _, chest in ipairs(chests) do
        low  = math.min(low, chest:getID())
        high = math.max(high, chest:getID())
    end

    print(string.format('[synthetic provider] aman trove battlefield %d area %d: %d chests, ids %d-%d', battlefield:getID(), battlefield:getArea(), #chests, #chests > 0 and low or 0, high))
    battlefield:setLocalVar('ChestCount', #chests)

    if #chests > 0 and battlefield:getLocalVar('MimicId') == 0 then
        battlefield:setLocalVar('MimicId', chests[math.randomInt(1, #chests)]:getID())
    end

    -- The Terminal Coffer is shown and clickable from the start (research doc, chest interaction).
    local coffer = getCoffer(battlefield)
    if coffer then
        battlefield:insertEntity(coffer:getTargID(), false, true)
        npcUtil.showCrate(coffer)
    end
end

xi.amanTrove.onChestSpawn = function(mob)
    local orb = orbs.mars
    if mob:getName() == orbs.venus.chestName then
        orb = orbs.venus
    end

    -- mobs.yaml lists the Venus Coffer_OPlenty spawns without a level, so they spawn at level 0 and the server
    -- logs "level is 0". A level 0 mob has no HP and dies at once, so Talk found no spawned entity
    -- (kuluu-next-f6s0.27.22.7). The Mars chests carry level 99 in the data.
    if mob:getMainLvl() < 99 then
        mob:setMobLevel(99)
    end

    mob:setModelId(orb.chestModel)
    mob:setAnimationSub(4, false)
    mob:setAggressive(false)
    -- Allegiance goes to 0x00E byte 0x29. PLAYER put the chest on the player's team, and Enter in the
    -- reference opened the friendly-target Commands menu. The shipped Cursed_Chest (Ilrusi Atoll) is a
    -- talkable mob chest with these flags, status NORMAL and allegiance MOB. Whether Enter now sends a
    -- Talk is unverified until the live check (kuluu-next-f6s0.27.22.4). NO_LINK keeps idle chests out
    -- of the mimic fight.
    mob:setMobFlags(4227)
    mob:setStatus(xi.status.NORMAL)
    mob:setAllegiance(xi.allegiance.MOB)
    mob:setMobMod(xi.mobMod.NO_LINK, 1)
    mob:setBehavior(bit.bor(mob:getBehavior(), xi.behavior.NO_ASSIST))
    mob:setUnkillable(true)
    mob:hideHP(true)
    mob:setMobMod(xi.mobMod.NO_MOVE, 1)
end

local function revealMimic(battlefield, mob, player)
    mob:setLocalVar('opened', 1)
    vanishUnopened(battlefield, mob:getID())

    local coffer = getCoffer(battlefield)
    if coffer then
        coffer:setStatus(xi.status.DISAPPEAR)
    end

    mob:setModelId(orbs[arenaOf(battlefield).orb].mimicModel)
    mob:setStatus(xi.status.UPDATE)
    mob:setAllegiance(xi.allegiance.MOB)
    mob:setUnkillable(false)
    mob:hideHP(false)
    mob:setAnimationSub(5, false)
    mob:setAggressive(true)
    mob:lookAt(player:getPos())
    for _, member in ipairs(battlefield:getPlayers()) do
        member:sendEntityUpdateToPlayer(mob, xi.entityUpdate.ENTITY_UPDATE, xi.updateType.UPDATE_ALL_MOB)
    end

    mob:updateClaim(player)
    mob:updateEnmity(player)
    mob:setLocalVar('KaThwackStage', 0)
    mob:useMobAbility(KA_THWACK, player)
end

xi.amanTrove.onChestTrigger = function(player, mob)
    if mob:getLocalVar('opened') == 1 or not sameBattlefield(player, mob) then
        return
    end

    local battlefield = player:getBattlefield()
    if mob:getID() == battlefield:getLocalVar('MimicId') then
        revealMimic(battlefield, mob, player)

        return
    end

    mob:setLocalVar('opened', 1)
    mob:entityAnimationPacket(xi.animationString.OPEN_CRATE_GLOW)

    local tier = forcedTier(player) or (mob:getLocalVar('upgradeTier') > 0 and mob:getLocalVar('upgradeTier')) or rollTier(tiers.NOISE)
    addSpoils(battlefield, tier, player)

    -- With two chests left, a chest that is not the mimic can turn gold or rainbow (synUpgrade forces the tier).
    local opened = battlefield:getLocalVar('ChestsOpened') + 1
    battlefield:setLocalVar('ChestsOpened', opened)
    local upgrade = player:getLocalVar('synUpgrade')
    if upgrade == 3 or upgrade == 4 then
        for _, chest in ipairs(getChests(battlefield)) do
            if chest:getLocalVar('opened') == 0 and chest:getID() ~= battlefield:getLocalVar('MimicId') then
                chest:setLocalVar('upgradeTier', upgrade)
                setLook(battlefield, chest, upgradeModels[upgrade])
                player:setLocalVar('synUpgrade', 0)

                break
            end
        end
    end

    -- An opened chest vanishes about 15 seconds later (research doc; unobserved).
    mob:timer(15000, function(chest)
        chest:entityAnimationPacket(xi.animationString.STATUS_DISAPPEAR)
    end)

    mob:timer(18000, function(chest)
        DespawnMob(chest:getID())
    end)
end

xi.amanTrove.onChestEngage = function(mob, target)
    if mob:getLocalVar('opened') == 1 then
        return
    end

    local battlefield = mob:getBattlefield()
    local mimicId     = battlefield:getLocalVar('MimicId')
    if mob:getID() ~= mimicId then
        for _, entry in ipairs(mob:getEnmityList()) do
            mob:clearEnmityForEntity(entry.entity)
        end

        mob:disengage()
    end

    local mimic = GetMobByID(mimicId)
    if mimic then
        revealMimic(battlefield, mimic, target:getMaster() or target)
    end
end

-- Probe of the upstream step rule: Ka-thwack again at 75, 50 and 25 percent HP, one stage per use. Retail steps are
-- unverified (JP wiki 25 percent, BG 69/39/9). The stage resets when the mimic disengages.
xi.amanTrove.onMimicFight = function(mob, target)
    if mob:getLocalVar('opened') ~= 1 then
        return
    end

    local stage = mob:getLocalVar('KaThwackStage')
    if stage < 3 and mob:getHPP() <= 75 - stage * 25 then
        mob:setLocalVar('KaThwackStage', stage + 1)
        mob:useMobAbility(KA_THWACK, target)
        print(string.format('[synthetic provider] mimic %d Ka-thwack step %d at %d percent HP', mob:getID(), stage + 1, mob:getHPP()))
    end
end

xi.amanTrove.onMimicDisengage = function(mob)
    mob:setLocalVar('KaThwackStage', 0)
end

xi.amanTrove.onMimicDeath = function(mob, player, optParams)
    local battlefield = mob:getBattlefield()
    if mob:getID() ~= battlefield:getLocalVar('MimicId') or (not optParams.isKiller and not optParams.noKiller) then
        return
    end

    local coffer = getCoffer(battlefield)
    if coffer then
        coffer:setStatus(xi.status.NORMAL)
    end

    if arenaOf(battlefield).orb == 'venus' then
        for _, member in ipairs(battlefield:getPlayers()) do
            member:addTitle(xi.title.MIMIC_MASHER)
        end
    end
end

xi.amanTrove.onCofferTrigger = function(player, npc)
    if not sameBattlefield(player, npc) then
        return
    end

    npcUtil.openCrate(npc, function()
        local battlefield = player:getBattlefield()
        local arena       = arenaOf(battlefield)

        vanishUnopened(battlefield, 0)
        addSpoils(battlefield, forcedTier(player) or rollTier(orbs[arena.orb].cofferMinTier), player)

        -- Best tier first.
        local spoils = {}
        for i = 1, battlefield:getLocalVar('SpoilsCount') do
            table.insert(spoils, { itemId = battlefield:getLocalVar('SpoilsItem' .. i), tier = battlefield:getLocalVar('SpoilsTier' .. i) })
        end

        table.sort(spoils, function(a, b)
            return a.tier > b.tier
        end)

        for _, entry in ipairs(spoils) do
            player:addTreasure(entry.itemId, npc)
        end

        if player:getLocalVar('synGil') == 1 then
            local amount = player:getLocalVar('synGilAmount')
            amount = amount > 0 and amount or 5000000
            player:addGil(amount)
            player:messageSpecial(messageId(arena, text.gil), amount)
            say(player, 'gil bonus forced by synGil')
        end

        battlefield:setStatus(xi.battlefield.status.WON)
        battlefield:setLocalVar('cutsceneTimer', xi.battlefield.contents[battlefield:getID()].delayToExit)

        return true
    end)
end

-- Builds the battlefield definition for one arena. The caller registers it.
xi.amanTrove.newContent = function(zoneId, battlefieldId, index, orbItemId, crackedMessage, formedMessage)
    local content = Battlefield:new({
        zoneId        = zoneId,
        battlefieldId = battlefieldId,
        maxPlayers    = 6,
        timeLimit     = utils.minutes(30),
        index         = index,
        entryNpc      = 'BC_Entrance',
        exitNpc       = 'Burning_Circle',
        allowTrusts   = true,
        canLoseExp    = false,
        delayToExit   = 4,
        requiredItems = { orbItemId, wearMessage = formedMessage, wornMessage = crackedMessage },
    })

    function content:setupBattlefield(battlefield)
        xi.amanTrove.setupBattlefield(battlefield)
    end

    -- kuluu-next-f6s0.27.22.4: list the chests by id for each area. A name group makes addGroups split the
    -- 30 chests into equal id ranges from the lowest id. That range for area 2 starts at the area 1 Terminal
    -- Coffer, so area 2 got 9 chests and area 3 got one chest of area 2.
    local arena  = arenas[battlefieldId]
    local mobIds = {}
    for area = 1, #arena.coffers do
        mobIds[area] = chestIdsOf(arena, area)
    end

    content.groups = { { mobIds = mobIds } }

    return content
end
