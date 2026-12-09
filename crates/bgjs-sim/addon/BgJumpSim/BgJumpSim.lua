-- BgJumpSim: the chores between logging in and practising jumps in Warsong Gulch alone, on a
-- 1.12.1 server of your own where the character's account is an administrator.
--
--   /wsg    into Warsong Gulch: solo matches on, to the battlemaster, queue, enter, and the
--           match started at once, so the gates open
--   /kit    the jump kit into the bags, and every cooldown cleared
--   /cd     every cooldown cleared
--   /spot   remember where the character stands
--   /back   return to the remembered spot
--   /mid    to the middle of the field    (these three inside the match only)
--   /hbase  to the Horde flag room
--   /abase  to the Alliance flag room
--
-- Written in the 1.12 dialect (Lua 5.0: `this`, `event`, `arg1`). Every server command goes
-- out as a chat line that starts with a dot, the way a player types one.
--
-- Its messages are in English: the 1.12 client's fonts have no Chinese in them.

BgJumpSim = {}

-- Each side's Warsong battlemaster and the `.go xyz` that lands beside it.
BgJumpSim.MASTERS = {
    Horde = { name = "Brakgul Deathbringer", go = ".go xyz 1990.41 -4794.15 55.90 1" },
    Alliance = { name = "Elfarran", go = ".go xyz -8454.62 318.85 120.97 0" },
}

-- Goblin Rocket Boots, Gnomish Rocket Boots, Parachute Cloak.
BgJumpSim.KIT = { 7189, 10724, 10518 }

-- Places on the Warsong Gulch map. With no height given the server puts the character on the
-- ground there.
BgJumpSim.PLACES = {
    mid = ".go xyz 1227 1457",
    hbase = ".go xyz 916.02 1434.40 345.41",
    abase = ".go xyz 1540.42 1481.32 351.83",
}

-- What the realm says when the solo-match lever goes on and off, in English and in German:
-- it answers in the language of the client's game data.
BgJumpSim.LEVER_ON = { "debugging", "Debuggen" }
BgJumpSim.LEVER_OFF = { "normal playercount", "normale Spielerzahl" }

-- Seconds between two server commands: each may depend on the one before it.
BgJumpSim.STEP = 0.7

-- How many times the solo-match lever is pulled before giving up on reading it.
BgJumpSim.MOST_PULLS = 3

local queue = {}
local wait = 0
-- How far a `/wsg` has got: nil (none under way), "lever", "master", "queued".
local stage = nil
local pulls = 0
-- A `/spot` is waiting for the server to say where the character is.
local asking = false
-- The remembered spot: x, y, z as the server wrote them.
local spot = nil

-- Where things stand, for a check from outside: the stage of a `/wsg`, how many server
-- commands are still waiting to go out, and the remembered spot.
function BgJumpSim.State()
    return stage, table.getn(queue), spot
end

local function say(text)
    DEFAULT_CHAT_FRAME:AddMessage("|cffffd24dBgJumpSim|r " .. text)
end

local function command(line)
    table.insert(queue, line)
end

local function has_any(text, words)
    for i = 1, table.getn(words) do
        if strfind(text, words[i], 1, true) then
            return true
        end
    end
    return false
end

local function inside()
    for i = 1, MAX_BATTLEFIELD_QUEUES do
        if GetBattlefieldStatus(i) == "active" then
            return true
        end
    end
    return false
end

-- Whether the server holds a place for the character: in a queue, invited, or inside.
local function placed()
    for i = 1, MAX_BATTLEFIELD_QUEUES do
        local status = GetBattlefieldStatus(i)
        if status == "queued" or status == "confirm" or status == "active" then
            return true
        end
    end
    return false
end

local function to_master()
    local master = BgJumpSim.MASTERS[UnitFactionGroup("player")]
    if not master then
        say("this character has no side, so no battlemaster.")
        stage = nil
        return
    end
    stage = "master"
    command(master.go)
    say("right-click " .. master.name .. ". The queue and the entry are taken for you; if nothing happens in ten seconds, right-click again.")
end

-- Solo matches are a switch of the whole realm that only flips, and the realm says which way
-- it went: a flip the wrong way is flipped back.
local function pull_lever()
    pulls = pulls + 1
    stage = "lever"
    command(".debug bg")
end

function BgJumpSim.Wsg()
    if inside() then
        say("already inside a battleground.")
        return
    end
    pulls = 0
    -- In GM mode the character belongs to neither side, and a battleground seats by side.
    command(".gm off")
    pull_lever()
end

-- Once for the server, and once for the cooldowns the client still shows.
local function clear_cooldowns()
    command(".cooldown clear")
    command(".cooldown clearclientside")
end

function BgJumpSim.Kit()
    for i = 1, table.getn(BgJumpSim.KIT) do
        command(".additem " .. BgJumpSim.KIT[i])
    end
    clear_cooldowns()
    say("rocket boots and the parachute cloak are in your bags; cooldowns cleared.")
end

function BgJumpSim.Cooldowns()
    clear_cooldowns()
    say("cooldowns cleared.")
end

function BgJumpSim.Spot()
    asking = true
    command(".gps")
end

function BgJumpSim.Back()
    if not spot then
        say("no spot remembered yet. /spot first.")
        return
    end
    command(".go xyz " .. spot[1] .. " " .. spot[2] .. " " .. spot[3])
end

local function go(place)
    return function()
        if not inside() then
            say("that works inside the match only. /wsg first.")
            return
        end
        command(BgJumpSim.PLACES[place])
    end
end

local function on_system(text)
    if not text then
        return
    end
    if asking then
        local _, _, x, y, z = strfind(text, "X: ([%-%d%.]+) Y: ([%-%d%.]+) Z: ([%-%d%.]+)")
        if x then
            asking = false
            spot = { x, y, z }
            say("spot remembered. /back returns to it.")
        end
    end
    if stage ~= "lever" then
        return
    end
    if has_any(text, BgJumpSim.LEVER_ON) then
        to_master()
    elseif has_any(text, BgJumpSim.LEVER_OFF) then
        if pulls < BgJumpSim.MOST_PULLS then
            pull_lever()
        else
            stage = nil
            say("solo matches would not stay on. Is the account an administrator (level 6)?")
        end
    end
end

-- The battlemaster's own dialogue first, where the server gives it one.
local function on_gossip()
    if stage ~= "master" and stage ~= "queued" then
        return
    end
    local options = { GetGossipOptions() }
    for i = 1, table.getn(options), 2 do
        if options[i + 1] == "battlemaster" then
            SelectGossipOption((i + 1) / 2)
            return
        end
    end
end

-- The server may turn a join down without a word (the character still arriving, say), so a
-- second right-click on the battlemaster asks again for as long as no place is held.
local function on_list()
    if stage ~= "master" and stage ~= "queued" then
        return
    end
    stage = "queued"
    if not placed() then
        JoinBattlefield(0)
    end
    HideUIPanel(BattlefieldFrame)
end

local function on_status()
    if not stage then
        return
    end
    for i = 1, MAX_BATTLEFIELD_QUEUES do
        local status = GetBattlefieldStatus(i)
        if status == "confirm" then
            AcceptBattlefieldPort(i, 1)
            StaticPopup_Hide("CONFIRM_BATTLEFIELD_ENTRY")
        elseif status == "active" then
            stage = nil
            -- The server holds a match shut for two minutes; this starts it now, gates and all.
            command(".bg start")
            say("inside, and the match is started: the gates open in a moment. /kit for the boots and the cloak.")
        end
    end
end

local frame = CreateFrame("Frame")
frame:RegisterEvent("CHAT_MSG_SYSTEM")
frame:RegisterEvent("GOSSIP_SHOW")
frame:RegisterEvent("BATTLEFIELDS_SHOW")
frame:RegisterEvent("UPDATE_BATTLEFIELD_STATUS")
frame:RegisterEvent("PLAYER_ENTERING_WORLD")
frame:SetScript("OnEvent", function()
    if event == "CHAT_MSG_SYSTEM" then
        on_system(arg1)
    elseif event == "GOSSIP_SHOW" then
        on_gossip()
    elseif event == "BATTLEFIELDS_SHOW" then
        on_list()
    elseif event == "UPDATE_BATTLEFIELD_STATUS" then
        on_status()
    elseif event == "PLAYER_ENTERING_WORLD" then
        if not BgJumpSim.greeted then
            BgJumpSim.greeted = true
            say("/wsg into Warsong Gulch alone  -  /kit boots and parachute  -  /cd cooldowns  -  /spot and /back  -  /mid /hbase /abase")
        end
    end
end)
frame:SetScript("OnUpdate", function()
    if table.getn(queue) == 0 then
        return
    end
    wait = wait - arg1
    if wait <= 0 then
        SendChatMessage(table.remove(queue, 1), "SAY")
        wait = BgJumpSim.STEP
    end
end)

SLASH_BGJSWSG1 = "/wsg"
SlashCmdList["BGJSWSG"] = BgJumpSim.Wsg
SLASH_BGJSKIT1 = "/kit"
SlashCmdList["BGJSKIT"] = BgJumpSim.Kit
SLASH_BGJSCD1 = "/cd"
SlashCmdList["BGJSCD"] = BgJumpSim.Cooldowns
SLASH_BGJSSPOT1 = "/spot"
SlashCmdList["BGJSSPOT"] = BgJumpSim.Spot
SLASH_BGJSBACK1 = "/back"
SlashCmdList["BGJSBACK"] = BgJumpSim.Back
SLASH_BGJSMID1 = "/mid"
SlashCmdList["BGJSMID"] = go("mid")
SLASH_BGJSHBASE1 = "/hbase"
SlashCmdList["BGJSHBASE"] = go("hbase")
SLASH_BGJSABASE1 = "/abase"
SlashCmdList["BGJSABASE"] = go("abase")
