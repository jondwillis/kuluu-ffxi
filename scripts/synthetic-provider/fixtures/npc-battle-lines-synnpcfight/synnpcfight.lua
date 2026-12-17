-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-ij6n). Not LSB-produced behaviour. Lock server only.
-- func: synnpcfight [hold|fight|skill|off] [skill id] [ally|foe]
-- desc: Holds two masterless dynamic mobs near the GM and makes them fight, as a battle-line source
-- for Chat Filters rows 42-45 (NPC rows). Neither combatant is a PC, a party member, a pet of one,
-- or a mob claimed by a PC, so every observer files their lines under the NPC rows.
--   hold (default) inserts Synth_Soldier (allegiance player, a PC look) 8 yalms east of the GM
--     and Synth_Funguar (allegiance mob, model 376) 1.5 yalms further east. Both are passive.
--     `hold 0 npc` gives the Soldier the Funguar model, so no actor has a PC look.
--   fight gives each combatant enmity for the other, so both auto-attack.
--   skill [id] [ally|foe] makes the Funguar (or, with ally, the Soldier) use a mob skill on the
--     other combatant. The default id is 308 (Frogkick). 309 is Spore.
--   off despawns both combatants.
-- Both combatants use the GM_HOME Garrison group (groupId 1 in zone 210), as scripts/globals/garrison.lua does.
-- The combatants have different allegiances, so the mob controller does not drop the target.
-- They are unkillable and cannot move. A GM chat line is limited to about 130 bytes.
-- The command loads at map start. Run `off` before the lock release.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 'sis',
}

local GROUP_ID = 1
local GROUP_ZONE = 210 -- GM_HOME
local LEVEL = 10
local SOLDIER_LOOK = '0x01000C030010262000303A403A5008611B700000' -- garrison_data.lua, level 20 San d'Oria ally
local FUNGUAR_MODEL = 376 -- Forest_Funguar render model, data/zones/west_ronfaure/mobs.yaml
local FUNGUAR_SKILLS = 116 -- Forest_Funguar skill_list_id
local DEFAULT_SKILL = 308 -- frogkick

local pair = {}

local function usage(player)
    player:printToPlayer('!synnpcfight [hold|fight|skill|off] [skill id] [ally|foe]')
end

local function allegiance(key, fallback)
    return (xi.allegiance and xi.allegiance[key]) or fallback
end

local function setMod(mob, key, value)
    if xi.mobMod and xi.mobMod[key] then
        mob:setMobMod(xi.mobMod[key], value)
    end
end

local function insert(player, name, offset, side, look, skillList)
    local x = player:getXPos() + offset
    local y = player:getYPos()
    local z = player:getZPos()
    local mob = player:getZone():insertDynamicEntity({
        objtype = xi.objType.MOB,
        allegiance = side,
        name = name,
        x = x,
        y = y,
        z = z,
        rotation = 0,
        look = look,
        skillList = skillList,
        groupId = GROUP_ID,
        groupZoneId = GROUP_ZONE,
        minLevel = LEVEL,
        maxLevel = LEVEL,
        releaseIdOnDisappear = true,
        onMobDeath = function() end,
    })
    if not mob then
        player:printToPlayer(string.format('insertDynamicEntity returned nil for %s: check mob_groups 1 in zone 210.', name))
        return nil
    end
    mob:setSpawn(x, y, z, 0)
    if xi.roamFlag and xi.roamFlag.SCRIPTED then
        mob:setRoamFlags(xi.roamFlag.SCRIPTED)
    end
    setMod(mob, 'NO_DROPS', 1)
    setMod(mob, 'NO_DESPAWN', 1)
    setMod(mob, 'NO_MOVE', 1)
    setMod(mob, 'DETECTION', 0x003) -- sight and hearing, so the deaggro timer stays fresh
    mob:spawn()
    mob:setAllegiance(side)
    mob:setAggressive(false)
    mob:setMagicCastingEnabled(false)
    mob:setUnkillable(true)
    return mob
end

local function despawn()
    local count = 0
    for _, mob in pairs(pair) do
        DespawnMob(mob:getID())
        count = count + 1
    end
    pair = {}
    return count
end

local function hold(player, npcLook)
    if pair.soldier or pair.funguar then
        player:printToPlayer('A pair is already held: run !synnpcfight off first.')
        return
    end
    local soldier = insert(player, 'Synth_Soldier', 8, allegiance('PLAYER', 1), npcLook and FUNGUAR_MODEL or SOLDIER_LOOK, nil)
    if not soldier then
        return
    end
    pair.soldier = soldier
    local funguar = insert(player, 'Synth_Funguar', 9.5, allegiance('MOB', 0), FUNGUAR_MODEL, FUNGUAR_SKILLS)
    if not funguar then
        despawn()
        return
    end
    pair.funguar = funguar
    player:printToPlayer(string.format('Held Synth_Soldier %d and Synth_Funguar %d.', soldier:getID(), funguar:getID()))
end

local function fight(player)
    local soldier, funguar = pair.soldier, pair.funguar
    if not soldier or not funguar then
        player:printToPlayer('No pair is held: run !synnpcfight hold first.')
        return
    end
    soldier:addEnmity(funguar, 1, 1)
    funguar:addEnmity(soldier, 1, 1)
    soldier:updateEnmity(funguar)
    funguar:updateEnmity(soldier)
    player:printToPlayer('Synth_Soldier and Synth_Funguar engage each other.')
end

local function skill(player, id, who)
    local soldier, funguar = pair.soldier, pair.funguar
    if not soldier or not funguar then
        player:printToPlayer('No pair is held: run !synnpcfight hold first.')
        return
    end
    local user, target = funguar, soldier
    if who == 'ally' then
        user, target = soldier, funguar
    end
    id = id or DEFAULT_SKILL
    user:useMobAbility(id, target)
    player:printToPlayer(string.format('%s uses mob skill %d.', user == funguar and 'Synth_Funguar' or 'Synth_Soldier', id))
end

commandObj.onTrigger = function(player, mode, id, who)
    mode = mode or 'hold'
    if mode == 'hold' then
        hold(player, who == 'npc')
    elseif mode == 'fight' then
        fight(player)
    elseif mode == 'skill' then
        skill(player, id, who)
    elseif mode == 'off' then
        player:printToPlayer(string.format('Despawned %d mobs.', despawn()))
    else
        usage(player)
    end
end

return commandObj
