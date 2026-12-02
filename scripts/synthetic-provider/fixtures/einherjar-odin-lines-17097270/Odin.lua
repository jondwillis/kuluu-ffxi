-----------------------------------
-- SYNTHETIC PROVIDER OVERLAY (kuluu-next-f6s0.27.69.2). Not LSB-produced behaviour.
-- Area: Hazhalm Testing Grounds (78)
--  NPC: Odin, actor 17097270 (npcs.yaml script Odin, status status_7, at -280, 33.5, -40)
-- No event in ROM4/0/83.DAT references dialog 8012-8047, so retail sends them from the server.
-- Talk speaks one line every 6 s with npc:showText, so the client names Odin as the speaker.
-- Line 8031 ({Num:0}...) is the countdown after 8030; it goes to every player in the zone with
-- messageSpecial, from 10 down to 1 at 1 s steps, because showText takes no number parameter here.
-- Lines are in dialog id order, not in retail battle order. No battle, phase, timer or reward logic exists.
-- A second Talk while a run is active does nothing.
-----------------------------------
---@type TNpcEntity
local entity = {}

local firstLine = 8012
local lastLine = 8047
local countdownLine = 8031
local periodMs = 6000

local function eachPlayer(npc, fn)
    for _, person in pairs(npc:getZone():getPlayers()) do
        fn(person)
    end
end

local function countdown(npc, n, after)
    if n < 1 then
        after(npc)
        return
    end

    eachPlayer(npc, function(person)
        person:messageSpecial(countdownLine, n)
    end)
    npc:timer(1000, function(npcArg)
        countdown(npcArg, n - 1, after)
    end)
end

local function speak(npc, id)
    if id > lastLine then
        npc:setLocalVar('synRunning', 0)
        return
    end

    local nextLine = id + 1
    if id == countdownLine then
        countdown(npc, 10, function(npcArg)
            npcArg:timer(periodMs, function(n)
                speak(n, nextLine)
            end)
        end)
        return
    end

    npc:showText(npc, id)
    npc:timer(periodMs, function(npcArg)
        speak(npcArg, nextLine)
    end)
end

entity.onTrigger = function(player, npc)
    if npc:getLocalVar('synRunning') == 1 then
        return
    end

    npc:setLocalVar('synRunning', 1)
    speak(npc, firstLine)
end

return entity
