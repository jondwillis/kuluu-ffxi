-----------------------------------
-- SYNTHETIC PROVIDER GM COMMAND (kuluu-next-1yjl.20.3). Not LSB-produced behaviour. Lock server only.
-- func: syncampaign [n|all]
-- desc: Sends the Campaign battle zone lines of Jugner Forest [S] (zone 82) to the commanding GM as
-- zone messages (s2c 0x02A), one per call, as a line source for Chat Filters row 48
-- (Campaign-Related Data). LSB runs no Campaign, so no natural sender exists.
--   1  7302 "A Campaign battle has begun."
--   2  7304 "The Beastman Confederate forces have retreated!"
--   3  7305 "The Allied Forces of Altana have retreated..."
--   4  7293 "San d'Orian Army Unit 12 leaves. Result: Victory"
--   5  7294 "Bastokan Army freelance 7 leaves. Result: Defeat..."
--   6  7303 "The Campaign battle has ended."
--   all sends 1 to 6 in that order. The default is all.
-- The id resolves against the current zone table, so the GM must stand in zone 82.
-- The line goes to the commanding character only: run it on each observer.
-----------------------------------
---@type TCommand
local commandObj = {}

commandObj.cmdprops =
{
    permission = 4,
    parameters = 's',
}

local ZONE_ID = 82 -- Jugner Forest [S]

-- { message id, param 0, param 1, param 2 }
local LINES =
{
    { 7302 },
    { 7304 },
    { 7305 },
    { 7293, 0, 12, 0 },
    { 7294, 1, 7, 1 },
    { 7303 },
}

local function send(player, line)
    if #line == 1 then
        player:messageSpecial(line[1])
    else
        player:messageSpecial(line[1], line[2], line[3], line[4])
    end
end

commandObj.onTrigger = function(player, which)
    which = which or 'all'
    if player:getZoneID() ~= ZONE_ID then
        player:printToPlayer('Go to Jugner Forest [S] (zone 82) first.')
        return
    end

    local n = tonumber(which)
    if which == 'all' then
        for _, line in ipairs(LINES) do
            send(player, line)
        end
    elseif n and LINES[n] then
        send(player, LINES[n])
    else
        player:printToPlayer('!syncampaign [1-6 or all]')
    end
end

return commandObj
