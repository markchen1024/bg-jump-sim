-- BgJumpSim: the chores between logging in and practising jumps in Warsong Gulch alone, on a
-- 1.12.1 server of your own where the character's account is an administrator.
--
--   /wsg    into Warsong Gulch: solo matches on, to the battlemaster, queue, enter. Typed
--           inside a battleground it starts the match, which opens the gates. The first time
--           the world comes up outside a battleground, this is done unasked
--   /kit    the jump kit put on: rocket boots and the parachute cloak, with the Engineering
--           they ask for. It is a premade gear template of the server's, applied by the server
--   /cd     every cooldown cleared (the thirty seconds after putting boots on, say)
--   /spot   remember where the character stands
--   /back   return to the remembered spot
--   /mid    to the middle of the field    (these three inside the match only)
--   /hbase  to the Horde flag room
--   /abase  to the Alliance flag room
--   /jump   the jump spots of the tutorial, listed; `/jump 2` goes to where the second starts
--
-- A match is started as soon as the character stands on a battleground, and the server's own
-- switch for it keeps the character free of cooldowns: this is for trying one jump many times.
--
-- Written in the 1.12 dialect (Lua 5.0: `this`, `event`, `arg1`). Every server command goes
-- out as a chat line that starts with a dot, the way a player types one. What the server can
-- hold by itself it holds: the addon asks for it once and does not look after it.
--
-- Its messages are in English: the 1.12 client's fonts have no Chinese in them.

BgJumpSim = {}

-- Each side's Warsong battlemaster and the `.go xyz` that lands beside it.
BgJumpSim.MASTERS = {
    Horde = { name = "Brakgul Deathbringer", go = ".go xyz 1990.41 -4794.15 55.90 1" },
    Alliance = { name = "Elfarran", go = ".go xyz -8454.62 318.85 120.97 0" },
}

-- The jump kit: the server's premade gear template for each class, by the class's name in the
-- client's own spelling. `crates/bgjs-play/practice.sql` adds the templates to the server.
BgJumpSim.KITS = {
    WARRIOR = 7001,
    PALADIN = 7002,
    HUNTER = 7003,
    ROGUE = 7004,
    PRIEST = 7005,
    SHAMAN = 7007,
    MAGE = 7008,
    WARLOCK = 7009,
    DRUID = 7011,
}

-- Places on the Warsong Gulch map. The server's `.go xyz` takes a height; its `.go xy` takes
-- none and puts the character on the ground there. The flag rooms are where the server puts
-- the flags, a yard and a half higher: a flag's own height is under the floor a character
-- stands on, and a character put there falls through it.
BgJumpSim.PLACES = {
    mid = ".go xy 1227 1457",
    hbase = ".go xyz 916.02 1434.40 346.91",
    abase = ".go xyz 1540.42 1481.32 353.33",
}

-- The jump spots of the tutorial, each with its name and the `.go xyz` to where it starts.
-- `Jumps.lua`, which the launcher writes from the jump file when the game starts, fills this.
BgJumpSim.JUMPS = {}

-- What the realm says when the solo-match lever goes on and off, in English and in German:
-- it answers in the language of the client's game data.
BgJumpSim.LEVER_ON = { "debugging", "Debuggen" }
BgJumpSim.LEVER_OFF = { "normal playercount", "normale Spielerzahl" }

-- Seconds between two server commands: each may depend on the one before it.
BgJumpSim.STEP = 0.7

-- Seconds between selecting the character itself and the command that needs it selected, and
-- how many times that is tried.
BgJumpSim.AIM = 0.3
BgJumpSim.MOST_AIMS = 3

-- How many times the solo-match lever is pulled before giving up on reading it.
BgJumpSim.MOST_PULLS = 3

-- Whether the character goes into Warsong Gulch unasked, and how many seconds after the world
-- first comes up: by then the server has said whether a battleground holds it already.
BgJumpSim.AUTO = true
BgJumpSim.AUTO_AFTER = 2

-- The battlemaster opens its list to a right-click, which a 1.12 addon has no call for. The
-- addon selects the battlemaster by name, and the launcher right-clicks a battlemaster that
-- becomes the selection with no mouse button behind it. Seconds from the trip to the
-- battlemaster to selecting it, seconds until it is selected again while no place is held,
-- seconds between letting a selection go and making it again (the launcher has to see it
-- gone), and how many times it is selected.
BgJumpSim.SELECT_AFTER = 2
BgJumpSim.SELECT_AGAIN = 6
BgJumpSim.SELECT_ANEW = 1
BgJumpSim.MOST_SELECTS = 4

-- Seconds the character stands on a battleground before its match is started, seconds until
-- the start is sent again when the server shows no countdown, and how many times it is sent.
BgJumpSim.START_AFTER = 3
BgJumpSim.START_AGAIN = 5
BgJumpSim.MOST_STARTS = 3

local queue = {}
local wait = 0
local aims = 0
-- How far a `/wsg` has got: nil (none under way), "lever", "master", "queued".
local stage = nil
local pulls = 0
-- A `/spot` is waiting for the server to say where the character is.
local asking = false
-- The remembered spot: x, y, z as the server wrote them.
local spot = nil
-- Between the world coming up and the next loading screen.
local in_world = false
-- Seconds the character has stood on a battleground since it arrived.
local dwell = 0
-- Whether this arrival's match has been asked for, and whether the server's countdown showed
-- that a start took.
local asked = false
local begun = false
-- Seconds until the start goes out (again); nil while none is owed. And how many went out.
local start_in = nil
local starts = 0
-- Whether the cooldowns left running from before this session have been cleared.
local cleared = false
-- Seconds until the character goes into Warsong Gulch unasked; nil when that is not owed.
-- And whether this session has owed it once.
local auto_in = nil
local went = false
-- Seconds until the battlemaster is selected (again); nil while that is not owed. And how
-- many times it has been.
local select_in = nil
local selects = 0

-- Where things stand, for a check from outside: the stage of a `/wsg`, how many server
-- commands are still waiting to go out, and the remembered spot.
function BgJumpSim.State()
    return stage, table.getn(queue), spot
end

local function say(text)
    DEFAULT_CHAT_FRAME:AddMessage("|cffffd24dBgJumpSim|r " .. text)
end

-- A server command waits its turn. Most act on the character or name it; `command_on_self` is
-- for the ones that act on whatever the character has selected (see `aimed`).
local function command(line)
    table.insert(queue, { line = line })
end

local function command_on_self(line)
    table.insert(queue, { line = line, aim = true })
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
    select_in = nil
    table.insert(queue, { line = master.go, master = true })
    say("to " .. master.name .. ", who is asked for a place. The queue and the entry are taken for you.")
end

-- The battlemaster is selected for the launcher to right-click, for as long as the server
-- holds no place for the character. One that is the selection already is let go first: the
-- launcher answers a selection that is new.
local function tend_master(elapsed)
    if not select_in or not in_world then
        return
    end
    select_in = select_in - elapsed
    if select_in > 0 then
        return
    end
    local master = BgJumpSim.MASTERS[UnitFactionGroup("player")]
    if (stage ~= "master" and stage ~= "queued") or placed() or not master then
        select_in = nil
        return
    end
    if selects >= BgJumpSim.MOST_SELECTS then
        select_in = nil
        say("no list from " .. master.name .. ". Right-click " .. master.name .. ", or /wsg again.")
        return
    end
    if UnitExists("target") and UnitName("target") == master.name then
        ClearTarget()
        select_in = BgJumpSim.SELECT_ANEW
        return
    end
    selects = selects + 1
    TargetByName(master.name)
    select_in = BgJumpSim.SELECT_AGAIN
end

-- Once a session, a moment after the world first comes up: into Warsong Gulch, unless a
-- battleground holds the character already.
local function tend_auto(elapsed)
    if not auto_in or not in_world then
        return
    end
    auto_in = auto_in - elapsed
    if auto_in > 0 then
        return
    end
    auto_in = nil
    if BgJumpSim.AUTO and not stage and not placed() then
        BgJumpSim.Wsg()
    end
end

-- Solo matches are a switch of the whole realm that only flips, and the realm says which way
-- it went: a flip the wrong way is flipped back.
local function pull_lever()
    pulls = pulls + 1
    stage = "lever"
    command(".debug bg")
end

-- A battleground stays shut for two minutes, and `.bg start` begins its match at once, gates
-- and all. The server undoes a start that reaches it before its own first tick with the
-- character on the map (that tick sets the two minutes), so the start waits until the
-- character stands there, and is sent again until the server's countdown shows it took.
local function start_match()
    starts = 0
    start_in = 0
end

function BgJumpSim.Wsg()
    if inside() then
        asked = true
        start_match()
        say("starting the match, which opens the gates.")
        return
    end
    pulls = 0
    -- In GM mode the character belongs to neither side, and a battleground seats by side.
    command(".gm off")
    pull_lever()
end

-- The server tells the client, so the buttons light up again too. It takes no name: it acts on
-- what is selected.
local function clear_cooldowns()
    command_on_self(".cooldown clear")
end

-- The server's own switch: while it is on, nothing the character uses goes on cooldown. It is
-- the server that holds it, for the character it is given by name. It does not end a cooldown
-- that is already running, and not the thirty seconds an item is held after being put on.
local function cooldowns_off()
    command(".cheat cooldown on " .. UnitName("player"))
end

-- The server gives the kit: its template takes off what is worn, puts the boots and the cloak
-- on, and raises Engineering to what they ask.
function BgJumpSim.Kit()
    local _, class = UnitClass("player")
    local kit = BgJumpSim.KITS[class or ""]
    if not kit then
        say("no jump kit for this class.")
        return
    end
    command_on_self(".character premade gear " .. kit)
    clear_cooldowns()
    say("the server's jump kit: rocket boots and the parachute cloak are on, the other boots in your bags.")
end

function BgJumpSim.Cooldowns()
    clear_cooldowns()
    say("cooldowns cleared.")
end

-- By name, the server answers with the character's place whatever is selected.
function BgJumpSim.Spot()
    asking = true
    command(".gps " .. UnitName("player"))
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

-- With no number, the spots are listed; with one, the character goes to that spot's start.
function BgJumpSim.Jump(text)
    local jumps = BgJumpSim.JUMPS
    local count = table.getn(jumps)
    if count == 0 then
        say("no jump spots: the launcher found no jump file for this battleground.")
        return
    end
    local n = tonumber(text or "")
    if not n then
        for i = 1, count do
            say("/jump " .. i .. "  -  " .. jumps[i].name)
        end
        return
    end
    local jump = jumps[n]
    if not jump then
        say("no jump " .. n .. ": there are " .. count .. ".")
        return
    end
    if not inside() then
        say("that works inside the match only. /wsg first.")
        return
    end
    command(jump.go)
    say("at the start of jump " .. n .. ": " .. jump.name)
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
        end
    end
end

-- The server's countdown lines ("... begins in 1 minute", and so on) come one after another
-- once a start has taken.
local function on_countdown()
    if start_in and starts > 0 then
        start_in = nil
        begun = true
        say("the match is started: the gates are opening.")
    end
end

local function tend_match(elapsed)
    if not inside() then
        begun = false
    end
    if in_world and inside() then
        dwell = dwell + elapsed
        if not asked and not begun and dwell >= BgJumpSim.START_AFTER then
            asked = true
            start_match()
        end
    else
        dwell = 0
        asked = false
    end
    if not start_in then
        return
    end
    start_in = start_in - elapsed
    if start_in > 0 then
        return
    end
    if starts >= BgJumpSim.MOST_STARTS then
        start_in = nil
        say("no countdown from the server: the match is under way already, or the start was refused. /wsg sends it again.")
        return
    end
    starts = starts + 1
    command(".bg start")
    start_in = BgJumpSim.START_AGAIN
end

-- Each time the world comes up the server is asked to keep the character free of cooldowns;
-- how long it would remember the switch by itself has not been looked into. The first time,
-- what was left running from before is cleared too.
local function on_arrival()
    cooldowns_off()
    if not cleared then
        cleared = true
        clear_cooldowns()
    end
end

-- Some of the server's commands (`.cooldown clear`, `.character premade gear`) take no name
-- and act on whatever the character has selected, on the character itself only when that is
-- itself or nothing: `/cd` with the battlemaster selected clears the battlemaster's cooldowns.
-- So with something else selected the character selects itself first, and the command follows
-- in a later frame, because the client tells the server of a new selection in its own time.
-- After a few tries the command goes out whatever is selected.
local function aimed()
    if aims < BgJumpSim.MOST_AIMS and UnitExists("target") and not UnitIsUnit("target", "player") then
        aims = aims + 1
        TargetUnit("player")
        return false
    end
    aims = 0
    return true
end

local frame = CreateFrame("Frame")
frame:RegisterEvent("CHAT_MSG_SYSTEM")
frame:RegisterEvent("GOSSIP_SHOW")
frame:RegisterEvent("BATTLEFIELDS_SHOW")
frame:RegisterEvent("UPDATE_BATTLEFIELD_STATUS")
frame:RegisterEvent("PLAYER_ENTERING_WORLD")
frame:RegisterEvent("PLAYER_LEAVING_WORLD")
frame:RegisterEvent("CHAT_MSG_BG_SYSTEM_NEUTRAL")
frame:SetScript("OnEvent", function()
    if event == "CHAT_MSG_SYSTEM" then
        on_system(arg1)
    elseif event == "CHAT_MSG_BG_SYSTEM_NEUTRAL" then
        on_countdown()
    elseif event == "PLAYER_LEAVING_WORLD" then
        in_world = false
        start_in = nil
    elseif event == "GOSSIP_SHOW" then
        on_gossip()
    elseif event == "BATTLEFIELDS_SHOW" then
        on_list()
    elseif event == "UPDATE_BATTLEFIELD_STATUS" then
        on_status()
    elseif event == "PLAYER_ENTERING_WORLD" then
        in_world = true
        on_arrival()
        if not went then
            went = true
            auto_in = BgJumpSim.AUTO_AFTER
        end
        if not BgJumpSim.greeted then
            BgJumpSim.greeted = true
            say("/wsg into Warsong Gulch alone  -  /kit boots and parachute  -  /cd cooldowns  -  /spot and /back  -  /mid /hbase /abase  -  /jump the jump spots")
        end
    end
end)
frame:SetScript("OnUpdate", function()
    tend_match(arg1)
    tend_auto(arg1)
    tend_master(arg1)
    if table.getn(queue) == 0 then
        return
    end
    wait = wait - arg1
    if wait > 0 then
        return
    end
    local first = queue[1]
    if not first.aim or aimed() then
        table.remove(queue, 1)
        SendChatMessage(first.line, "SAY")
        wait = BgJumpSim.STEP
        if first.master then
            selects = 0
            select_in = BgJumpSim.SELECT_AFTER
        end
    else
        wait = BgJumpSim.AIM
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
SLASH_BGJSJUMP1 = "/jump"
SlashCmdList["BGJSJUMP"] = BgJumpSim.Jump
