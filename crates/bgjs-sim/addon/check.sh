#!/bin/sh
# Checks the BgJumpSim addon in benilla's addon harness: the stock 1.12 interface in a VM with
# no window and no server, the addon loaded into it, and its events fired by hand.
#
#   WOW_DATA=<the 1.12.1 client's Data folder> sh crates/bgjs-sim/addon/check.sh
#
# Needs the harness built once:  cargo build -p benilla-app --example addon_harness
# The harness seats a level 60 Human Warrior, so the battlemaster is the Alliance's.
# A `--tick 1` is one frame a second long: the addon sends one waiting server command in it.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
target=${CARGO_TARGET_DIR:-D:/bg-jump-sim-build/target}
harness=${BGJS_HARNESS:-$target/debug/examples/addon_harness}

out=$("$harness" "$here" --probe BgJumpSim \
    --eval 'return type(SlashCmdList.BGJSWSG) .. " " .. type(SlashCmdList.BGJSKIT) .. " " .. type(SlashCmdList.BGJSBACK)' \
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
    --eval 'local stage, waiting = BgJumpSim.State(); return tostring(stage) .. " " .. waiting' \
    --event UPDATE_BATTLEFIELD_STATUS \
    --eval 'local stage, waiting = BgJumpSim.State(); return "again " .. waiting' \
    --tick 1 \
    --eval 'BgJumpSim.Spot(); return "asked"' \
    --tick 1 \
    --event CHAT_MSG_SYSTEM 'X: -12.500000 Y: 34.250000 Z: 5.000000 Orientation: 1.000000' \
    --eval 'local _, _, spot = BgJumpSim.State(); return spot[1] .. " " .. spot[2] .. " " .. spot[3]' \
    --eval 'BgJumpSim.Back(); BgJumpSim.Kit(); BgJumpSim.Cooldowns(); local _, waiting = BgJumpSim.State(); return waiting' \
    --tick 1 --tick 1 --tick 1 \
    2>&1) || { echo "$out"; echo "CHECK: the harness failed"; exit 1; }

echo "$out"
fail=0
want() {
    if ! printf '%s\n' "$out" | grep -qF -- "$1"; then
        echo "CHECK: missing: $1"
        fail=1
    fi
}
# The slash commands are there.
want '= function function function'
# /wsg pulls the lever; told it went off, it pulls again (one command waiting); told it is on,
# it sends the character to the battlemaster (one command waiting).
want '= lever'
want '= lever 1'
want '= master 1'
# The battlemaster's list opens: the queue is taken.
want '= queued'
# Seated inside, the match is started at once (one command waiting), which opens the gates, and
# a later status event does not start it again.
want '= nil 1'
want '= again 1'
# /spot reads the server's own line, and /back, /kit and /cd queue 1 + 5 + 2 commands:
# clearing cooldowns takes one command for the server and one for what the client shows.
want '= -12.500000 34.250000 5.000000'
want '= 8'
if printf '%s\n' "$out" | grep -q 'ERROR\|RAISED\|SYNTAX'; then
    echo "CHECK: the addon raised"
    fail=1
fi
[ "$fail" = 0 ] && echo "CHECK: ok"
exit "$fail"
