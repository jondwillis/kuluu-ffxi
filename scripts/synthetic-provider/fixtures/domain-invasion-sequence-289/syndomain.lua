-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-f6s0.27.64). Not LSB-produced behaviour.
-- func: syndomain [step|run|clean]
-- desc: Plays a Domain Invasion encounter sequence in Escha - Ru'Aun (289) with fixed timing: Unity notice, elvorseal
-- admission, participation line, fence, phase strip, critical mass, evaluation, Domain Points award, Unity end, cleanup.
-- Line ids are the Ru'Aun zone message ids of docs/domain-invasion-research-20261202.md. Retail order, timing and carrier
-- of these lines are unobserved: the order below is a probe, not a record. Amounts are probes, not retail values.
--   unity      zone line 7041 (Unity tabulation begun)
--   admit      status 603 (Elvorseal) on the player, line 7607, move to the fence centre (0, -43.775, -238)
--   join       line 7772 (now participating)
--   fence      inject di-fence-blue-naga (0x075 blue fence, GateId 13)
--   phase      inject objective-phase-help-rows (generic 0x075 phase strip; no DI text exists in the pin)
--   critical   line 7786 with 5 minutes
--   evaluate   line 7767 with a count of 5
--   award      addCurrency domain_points (default 10, local var synDP) then line 7789 with acquired and held totals
--   unityend   zone line 7042 (Unity tabulation ended)
--   clean      inject di-fence-clear, objective-help-close, objective-clear-empty; remove status 603
--   run        every step above except clean, one per STEP_MS, then clean after the last
-- Run it only on the lock server. Selector: player:setLocalVar('synDP', n) sets the award amount.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 's',
}

local ZONE = 289
local STEP_MS = 4000
local ELVORSEAL = 603

local function inject(player, id)
    player:injectPacket('synthetic/' .. id .. '.bin')
end

local steps = {}

steps.unity = function(player)
    player:messageSpecial(7041)
end

steps.admit = function(player)
    player:addStatusEffect(ELVORSEAL, { power = 1, duration = 3600, origin = player, tick = 0, icon = ELVORSEAL })
    player:messageSpecial(7607, 0)
    -- No zone argument: a zone argument reloads the zone and drops the player timer that carries the run chain.
    player:setPos(0, -43.775, -238, 0)
end

steps.join = function(player)
    player:messageSpecial(7772)
end

steps.fence = function(player)
    inject(player, 'di-fence-blue-naga')
end

steps.phase = function(player)
    inject(player, 'objective-phase-help-rows')
end

steps.critical = function(player)
    player:messageSpecial(7786, 5)
end

steps.evaluate = function(player)
    player:messageSpecial(7767, 0, 5)
end

steps.award = function(player)
    local amount = player:getLocalVar('synDP')
    if amount == 0 then
        amount = 10
    end
    player:addCurrency('domain_points', amount)
    player:messageSpecial(7789, amount, player:getCurrency('domain_points'))
end

steps.unityend = function(player)
    player:messageSpecial(7042)
end

steps.clean = function(player)
    inject(player, 'di-fence-clear')
    inject(player, 'objective-help-close')
    inject(player, 'objective-clear-empty')
    player:delStatusEffect(ELVORSEAL)
end

local order = { 'unity', 'admit', 'join', 'fence', 'phase', 'critical', 'evaluate', 'award', 'unityend', 'clean' }

local function play(player, index)
    local name = order[index]
    if name == nil then
        return
    end
    steps[name](player)
    player:timer(STEP_MS, function(p)
        play(p, index + 1)
    end)
end

commandObj.onTrigger = function(player, step)
    step = step or 'run'
    if player:getZoneID() ~= ZONE then
        player:printToPlayer("Go to Escha - Ru'Aun (289) first.")
        return
    end
    if step == 'run' then
        play(player, 1)
    elseif steps[step] then
        steps[step](player)
    else
        player:printToPlayer('!syndomain [unity|admit|join|fence|phase|critical|evaluate|award|unityend|clean|run]')
    end
end

return commandObj
