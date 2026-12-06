-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-vxne.54). Not LSB-produced behaviour.
-- func: synpvp <attacker> <victim> [hit|miss] [damage]
-- desc: Sends one melee battle action (s2c 0x028, category 1) from one player to another player in the same zone.
-- LSB has no player-versus-player melee outside Ballista and Conflict, and GM takeDamage sends no action packet.
-- The packet goes to every player in range of the attacker, the attacker included, so both paired clients see it.
-- No HP changes: the packet only drives the client's battle line and Damage Display popup.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 'ssss',
}

local CATEGORY_BASIC_ATTACK = 1
local RESOLUTION_HIT        = 0
local RESOLUTION_MISS       = 1
local MSG_HIT               = 1  -- "<actor> hits <target> for <number> points of damage."
local MSG_MISS              = 15 -- "<actor> misses <target>."
local DEFAULT_DAMAGE        = 5

local function usage(player)
    player:printToPlayer('!synpvp <attacker> <victim> [hit|miss] [damage]')
end

commandObj.onTrigger = function(player, attackerName, victimName, outcome, damage)
    if not attackerName or not victimName then
        usage(player)
        return
    end

    local attacker = GetPlayerByName(attackerName)
    local victim   = GetPlayerByName(victimName)
    if not attacker or not victim then
        player:printToPlayer('Both players must be online.')
        return
    end

    if attacker:getZoneID() ~= victim:getZoneID() then
        player:printToPlayer('The players are in different zones.')
        return
    end

    local miss = outcome == 'miss'
    local param = miss and 0 or (tonumber(damage) or DEFAULT_DAMAGE)

    attacker:injectActionPacket(
        victim:getID(),
        CATEGORY_BASIC_ATTACK,
        0,
        0,
        miss and RESOLUTION_MISS or RESOLUTION_HIT,
        miss and MSG_MISS or MSG_HIT,
        0,
        param)
    player:printToPlayer(string.format('Sent %s action %s -> %s (%d).', miss and 'miss' or 'hit', attacker:getName(), victim:getName(), param))
end

return commandObj
