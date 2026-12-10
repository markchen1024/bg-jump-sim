#!/bin/sh
# Checks the BgJumpSim addon in benilla's addon harness: the stock 1.12 interface in a VM with
# no window and no server, the addon loaded into it, and its events fired by hand.
#
#   WOW_DATA=<the 1.12.1 client's Data folder> sh crates/bgjs-sim/addon/check.sh
#
# Needs the harness built once:  cargo build -p benilla-app --example addon_harness
# The harness seats a level 60 Human Warrior, so the battlemaster is the Alliance's. It also
# keeps a target dummy selected that no call deselects, so the check starts by saying that
# nothing is selected.
# A `--tick 1` is one frame a second long: the addon sends one waiting server command in it.
#
# It also holds the addon to `crates/bgjs-play/practice.sql`: the kit is a premade gear template
# of the server's, one per class, and `/kit` must ask for the ones that file adds.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
sql="$here/../../bgjs-play/practice.sql"
# The templates the file adds, and how many items it puts in them.
sql_kits=$(sed -n "s/^(\(70[0-9][0-9]\), [0-9]*, 60, 0, 'jump-kit').*/\1/p" "$sql" | tr '\n' ' ' | sed 's/ $//')
sql_items=$(grep -c '^(70[0-9][0-9], [0-9]*, 0, 0)' "$sql" || true)
target=${CARGO_TARGET_DIR:-D:/bg-jump-sim-build/target}
harness=${BGJS_HARNESS:-$target/debug/examples/addon_harness}

out=$("$harness" "$here" --probe BgJumpSim \
    --eval 'BgJumpSim.AUTO = false; return type(SlashCmdList.BGJSWSG) .. " " .. type(SlashCmdList.BGJSKIT) .. " " .. type(SlashCmdList.BGJSBACK)' \
    --eval 'UnitExists = function() return false end; STARTS = 0; SENT = ""; local send = SendChatMessage; SendChatMessage = function(line, kind) SENT = SENT .. "[" .. line .. "]" if line == ".bg start" then STARTS = STARTS + 1 end return send(line, kind) end; return "watching"' \
    --eval 'for name, line in pairs(BgJumpSim.PLACES) do if not (string.find(line, "^%.go xy [%-%d%.]+ [%-%d%.]+$") or string.find(line, "^%.go xyz [%-%d%.]+ [%-%d%.]+ [%-%d%.]+$")) then return "place " .. name .. " is malformed: " .. line end end return "places well formed"' \
    --eval 'return BgJumpSim.PLACES.hbase .. " | " .. BgJumpSim.PLACES.abase' \
    --eval 'local ids = {} for _, id in pairs(BgJumpSim.KITS) do table.insert(ids, id) end table.sort(ids) return "kits " .. table.concat(ids, " ")' \
    --tick 1 --tick 1 \
    --eval 'local got = SENT; SENT = ""; return "first arrival " .. got' \
    --event PLAYER_LEAVING_WORLD \
    --event PLAYER_ENTERING_WORLD \
    --tick 1 --tick 1 --tick 1 \
    --eval 'local got = SENT; SENT = ""; return "arrived again " .. tostring(got == "[.cheat cooldown on " .. UnitName("player") .. "]") .. " " .. got' \
    --eval 'BgJumpSim.Wsg(); return (BgJumpSim.State())' \
    --tick 1 --tick 1 \
    --event CHAT_MSG_SYSTEM 'Schlachtfelder sind auf normale Spielerzahl eingestellt.' \
    --eval 'local stage, waiting = BgJumpSim.State(); return stage .. " " .. waiting' \
    --tick 1 \
    --event CHAT_MSG_SYSTEM 'Battlegrounds are set to 1v0 for debugging.' \
    --eval 'local stage, waiting = BgJumpSim.State(); return stage .. " " .. waiting' \
    --tick 1 \
    --event BATTLEFIELDS_SHOW \
    --eval 'return (BgJumpSim.State())' \
    --event UPDATE_BATTLEFIELD_STATUS \
    --eval 'GetBattlefieldStatus = function(i) if i == 1 then return "active", "Warsong Gulch", 1 end return "none", "", 0 end; return "seated"' \
    --event UPDATE_BATTLEFIELD_STATUS \
    --event PLAYER_LEAVING_WORLD \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return tostring((BgJumpSim.State())) .. " on the way " .. STARTS' \
    --event PLAYER_ENTERING_WORLD \
    --tick 1 --tick 1 \
    --eval 'return "just arrived " .. STARTS' \
    --tick 1 --tick 1 \
    --eval 'return "settled " .. STARTS' \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return "no countdown " .. STARTS' \
    --event CHAT_MSG_BG_SYSTEM_NEUTRAL 'The battle for Warsong Gulch begins in 1 minute.' \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return "countdown seen " .. STARTS' \
    --eval 'BgJumpSim.Wsg(); return "asked inside"' \
    --tick 1 --tick 1 \
    --event CHAT_MSG_BG_SYSTEM_NEUTRAL 'Let the battle for Warsong Gulch begin!' \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return "by hand " .. STARTS' \
    --eval 'BgJumpSim.Spot(); return "asked"' \
    --tick 1 \
    --event CHAT_MSG_SYSTEM 'X: -12.500000 Y: 34.250000 Z: 5.000000 Orientation: 1.000000' \
    --eval 'local _, _, spot = BgJumpSim.State(); return spot[1] .. " " .. spot[2] .. " " .. spot[3]' \
    --eval 'SENT = ""; BgJumpSim.Back(); BgJumpSim.Kit(); BgJumpSim.Cooldowns(); local _, waiting = BgJumpSim.State(); return waiting' \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return "went out " .. SENT' \
    --eval 'LINES = ""; local send = SendChatMessage; SendChatMessage = function(line, kind) LINES = LINES .. line return send(line, kind) end; SELF = false; UnitExists = function(unit) return unit == "target" end; UnitIsUnit = function() return SELF end; TargetUnit = function(unit) LINES = LINES .. "<" .. unit .. ">" SELF = true end; BgJumpSim.Cooldowns(); return "something else selected"' \
    --tick 1 \
    --eval 'return "aiming [" .. LINES .. "]"' \
    --tick 1 \
    --eval 'local lines = LINES; LINES = ""; UnitExists = function() return false end; return "aimed [" .. lines .. "]"' \
    --eval 'GetInventoryItemLink = function(unit, slot) if slot == 8 then return "|cff1eff00|Hitem:10724:0:0:0|h[Gnomish Rocket Boots]|h|r" end end; GetInventoryItemCooldown = function(unit, slot) if slot == 8 then return 100, 1800, 1 end return 0, 0, 1 end; return "rocket boots cooling"' \
    --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return "nothing watched [" .. LINES .. "]"' \
    --eval 'LINES = ""; UnitExists = function(unit) return unit == "target" end; UnitIsUnit = function() return false end; TARGETED = 0; TargetUnit = function() TARGETED = TARGETED + 1 end; BgJumpSim.Cooldowns(); return "a selection that stays"' \
    --tick 1 --tick 1 --tick 1 \
    --eval 'return "held [" .. LINES .. "]"' \
    --tick 1 \
    --eval 'return "sent anyway [" .. LINES .. "]"' \
    --eval 'LINES = ""; TARGETED = 0; BgJumpSim.Spot(); return "asked by name"' \
    --tick 1 \
    --eval 'return "by name " .. tostring(LINES == ".gps " .. UnitName("player")) .. " " .. TARGETED' \
    --eval 'return "jump command " .. type(SlashCmdList.BGJSJUMP) .. ", " .. table.getn(BgJumpSim.JUMPS) .. " shipped"' \
    --eval 'LINES = ""; UnitExists = function() return false end; BgJumpSim.Jump("1"); return "no list"' \
    --tick 1 \
    --eval 'return "nowhere to go [" .. LINES .. "]"' \
    --eval 'BgJumpSim.JUMPS = { { name = "The crate", go = ".go xyz 10.00 20.00 5.50" }, { name = "jump 2", go = ".go xyz 0.00 0.00 0.50" } }; BgJumpSim.Jump(""); BgJumpSim.Jump("7"); BgJumpSim.Jump("2"); return "asked for the second"' \
    --tick 1 --tick 1 \
    --eval 'local lines = LINES; LINES = ""; return "jumped [" .. lines .. "]"' \
    --eval 'GetBattlefieldStatus = function() return "none", "", 0 end; BgJumpSim.Jump("1"); return "asked outside"' \
    --tick 1 --tick 1 \
    --eval 'return "outside [" .. LINES .. "]"' \
    2>&1) || { echo "$out"; echo "CHECK: the harness failed"; exit 1; }

echo "$out"

# A second session, left to itself: the addon goes into Warsong Gulch unasked. The battlemaster
# is selected by name, which the launcher answers with the right-click; here the selection is
# only written down. A tick is a second.
auto=$("$harness" "$here" --probe BgJumpSim \
    --eval 'SENT = ""; AIMS = ""; TARGET = nil; local send = SendChatMessage; SendChatMessage = function(line, kind) SENT = SENT .. "[" .. line .. "]" return send(line, kind) end; UnitExists = function(unit) return unit == "target" and TARGET ~= nil end; UnitIsUnit = function() return false end; ClearTarget = function() TARGET = nil; AIMS = AIMS .. "<clear>" end; TargetByName = function(name) TARGET = name; AIMS = AIMS .. "<" .. name .. ">" end; local name = UnitName; UnitName = function(unit) if unit == "target" then return TARGET end return name(unit) end; return "left alone"' \
    --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'local sent = SENT; SENT = ""; return "by itself " .. tostring(string.find(sent, "[.gm off][.debug bg]", 1, true) ~= nil) .. " " .. tostring((BgJumpSim.State()))' \
    --event CHAT_MSG_SYSTEM 'Battlegrounds are set to 1v0 for debugging.' \
    --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'local sent = SENT; SENT = ""; return "to the battlemaster " .. sent .. " " .. AIMS' \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return "no answer " .. AIMS' \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'local n = 0; for _ in string.gfind(AIMS, "<Elfarran>") do n = n + 1 end; return "gave up after " .. n' \
    --eval 'AIMS = ""; BgJumpSim.Wsg(); return "asked by hand"' \
    --tick 1 --tick 1 \
    --event CHAT_MSG_SYSTEM 'Battlegrounds are set to 1v0 for debugging.' \
    --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return "by hand " .. AIMS' \
    --event BATTLEFIELDS_SHOW \
    --eval 'GetBattlefieldStatus = function(i) if i == 1 then return "queued", "Warsong Gulch", 0 end return "none", "", 0 end; AIMS = ""; return (BgJumpSim.State())' \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return "in the queue [" .. AIMS .. "]"' \
    --eval 'GetBattlefieldStatus = function() return "none", "", 0 end; SENT = ""; return "out of it"' \
    --event PLAYER_LEAVING_WORLD \
    --event PLAYER_ENTERING_WORLD \
    --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 --tick 1 \
    --eval 'return "once " .. tostring(string.find(SENT, ".debug bg", 1, true) == nil)' \
    2>&1) || { echo "$auto"; echo "CHECK: the harness failed"; exit 1; }
echo "$auto"

fail=0
want() {
    if ! printf '%s\n' "$out" | grep -qF -- "$1"; then
        echo "CHECK: missing: $1"
        fail=1
    fi
}
# The slash commands are there.
want '= function function function'
# The server's `.go xyz` takes a height and its `.go xy` takes none: a place is one or the other.
want '= places well formed'
# A flag's own height is under the floor a character stands on, and a character put there falls
# through it: the flag rooms are entered a yard and a half above the flags.
want '= .go xyz 916.02 1434.40 346.91 | .go xyz 1540.42 1481.32 353.33'
# /wsg pulls the lever; told it went off, it pulls again (one command waiting); told it is on,
# it sends the character to the battlemaster (one command waiting).
want '= lever'
want '= lever 1'
want '= master 1'
# The battlemaster's list opens: the queue is taken.
want '= queued'
# Seated inside, the match is started, which opens the gates, but not while the character is
# still on the way there, nor in its first two seconds on the battleground: the server undoes a
# start that comes before its own first tick with the character on the map.
want '= nil on the way 0'
want '= just arrived 0'
want '= settled 1'
# With no countdown from the server the start is sent again; a countdown line ends that.
want '= no countdown 2'
want '= countdown seen 2'
# /wsg typed inside the battleground starts the match by hand.
want '= by hand 3'
# /spot reads the server's own line, and /back, /kit and /cd queue 1 + 2 + 1 commands. The kit
# is the server's own premade gear template for the character's class (the harness seats a
# warrior), and the thirty seconds a worn item is held after being put on are cleared after it.
want '= -12.500000 34.250000 5.000000'
want '= 4'
want '= went out [.go xyz -12.500000 34.250000 5.000000][.character premade gear 7001][.cooldown clear][.cooldown clear]'
# The templates `/kit` asks for are the ones practice.sql adds, with three items in each.
[ -n "$sql_kits" ] || { echo "CHECK: no jump-kit templates in $sql"; fail=1; }
want "= kits $sql_kits"
[ "$sql_items" = "$(( $(printf '%s\n' $sql_kits | wc -l) * 3 ))" ] || { echo "CHECK: $sql_items items for the templates [$sql_kits], three each wanted"; fail=1; }
# Cooldowns are switched off on the server, for the character by name, each time the world comes
# up; the first time, what was left running from before is cleared as well. The harness has
# logged its character in before the first step here: the switch went out then, and the clear,
# which acts on what is selected, was held by the harness's target dummy until the check said
# that nothing is selected.
want '= first arrival [.cooldown clear]'
want '= arrived again true'
# The server's commands act on what is selected: with something else selected, the character
# selects itself first, and the command follows in a later frame.
want '= aiming [<player>]'
want '= aimed [<player>.cooldown clear]'
# A selection that will not move holds a command for three tries, not for ever.
want '= held []'
want '= sent anyway [.cooldown clear]'
# A command that names the character goes out at once, whatever is selected, and selects nothing.
want '= by name true 0'
# Nothing is watched and cleared behind the player's back: rocket boots on cooldown stay so.
want '= nothing watched []'
# /jump is there, and the copy of the list the addon ships has nothing in it: with no list it
# goes nowhere.
want '= jump command function, 0 shipped'
want '= nowhere to go []'
# /jump with nothing lists the spots, and with a number that is none of them says so: neither
# sends anything. With a spot's number it sends that spot's own command, inside a match only.
want '= jumped [.go xyz 0.00 0.00 0.50]'
want '= outside []'
# Left to itself, the addon does what /wsg does a moment after the world first comes up outside
# a battleground: solo matches on, then to the battlemaster, who is then selected by name.
want_auto() {
    if ! printf '%s\n' "$auto" | grep -qF -- "$1"; then
        echo "CHECK: missing (left alone): $1"
        fail=1
    fi
}
want_auto '= by itself true lever'
want_auto '= to the battlemaster [.go xyz -8454.62 318.85 120.97 0] <Elfarran>'
# No list opens: the selection is let go and made again, four times in all, and then no more.
want_auto '= no answer <Elfarran><clear><Elfarran>'
want_auto '= gave up after 4'
# /wsg by hand selects the battlemaster too, and starts the count again. The battlemaster is
# still the selection from before, so it is let go first.
want_auto '= by hand <clear><Elfarran>'
# With a place in the queue there is nothing left to ask the battlemaster.
want_auto '= queued'
want_auto '= in the queue []'
# It happens once: back in the world outside a battleground, nothing is done unasked.
want_auto '= once true'
if printf '%s\n' "$out$auto" | grep -q 'ERROR\|RAISED\|SYNTAX'; then
    echo "CHECK: the addon raised"
    fail=1
fi
[ "$fail" = 0 ] && echo "CHECK: ok"
exit "$fail"
