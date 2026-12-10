# Starts the 1.12.1 server on this machine if it is not up, then the game: benilla's full client
# with the collision overlay (`bgjs-play`), logged in to that server.
#
# The server is vmangos, run by Docker Compose from a checkout of
# https://github.com/mserajnik/vmangos-deploy whose ports are bound to 127.0.0.1. Nothing here
# reaches past this machine.
#
#   powershell -ExecutionPolicy Bypass -File crates\bgjs-play\play.ps1
#
# Each setting can be given as a parameter or left to its environment variable or default.
param(
    # The vmangos-deploy checkout, with its compose.yaml.
    [string]$Server = $(if ($env:BGJS_SERVER) { $env:BGJS_SERVER } else { 'D:\vmangos-deploy' }),
    # The 1.12.1 client's Data folder. An English one is taken before any other.
    [string]$Data = $(if ($env:WOW_DATA) { $env:WOW_DATA }
        elseif (Test-Path 'D:\wow-1.12.1-enUS\Data') { 'D:\wow-1.12.1-enUS\Data' }
        else { 'D:\wow-1.12.1\Data' }),
    # The account on the local server. It exists on this machine alone.
    [string]$User = $(if ($env:WOW_USER) { $env:WOW_USER } else { 'JUMPER' }),
    [string]$Pass = $(if ($env:WOW_PASS) { $env:WOW_PASS } else { 'jumper' }),
    # The realm to take from the list without a click; vmangos names its realm this.
    [string]$Realm = $(if ($env:WOW_REALM) { $env:WOW_REALM } else { 'VMaNGOS' }),
    # A character to enter the world as at once. Empty stops at the character screen.
    [string]$Character = $(if ($env:WOW_CHAR) { $env:WOW_CHAR } else { '' }),
    # Where the client keeps its settings and addons: out of the checkout.
    [string]$State = $(if ($env:BENILLA_HOME) { $env:BENILLA_HOME } else { 'D:\bg-jump-sim-build\benilla-home' })
)
# The game's own log of a session is kept in `Logs\play.log` under that folder, and the session
# before it in `Logs\play.previous.log`: what happened can be read afterwards.

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path

function Test-Port([int]$port) {
    $client = New-Object System.Net.Sockets.TcpClient
    try {
        $client.Connect('127.0.0.1', $port)
        return $true
    } catch {
        return $false
    } finally {
        $client.Close()
    }
}

function Wait-Until([scriptblock]$ready, [int]$seconds, [string]$what) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while (-not (& $ready)) {
        if ((Get-Date) -gt $deadline) { throw "gave up waiting for $what after $seconds s" }
        Start-Sleep -Seconds 2
    }
}

if (-not (Test-Path (Join-Path $Data 'dbc.MPQ'))) {
    throw "no 1.12.1 game data at $Data (set WOW_DATA to the client's Data folder)"
}
if (-not (Test-Path (Join-Path $Server 'compose.yaml'))) {
    throw "no server at $Server (set BGJS_SERVER to the vmangos-deploy checkout)"
}

# Docker itself. Asked through cmd: Windows PowerShell turns a native program's redirected
# warnings into errors, and `docker info` warns on a healthy engine.
function Test-Docker {
    cmd /c 'docker info >nul 2>&1'
    return $LASTEXITCODE -eq 0
}
if (-not (Test-Docker)) {
    Write-Host 'Starting Docker Desktop...'
    Start-Process 'C:\Program Files\Docker\Docker\Docker Desktop.exe'
    Wait-Until { Test-Docker } 180 'Docker'
}

# The server: the database, the login server and the world server.
if (-not ((Test-Port 3724) -and (Test-Port 8085))) {
    Write-Host 'Starting the local server...'
    Push-Location $Server
    try { cmd /c 'docker compose up -d 2>&1' } finally { Pop-Location }
    Wait-Until { (Test-Port 3724) -and (Test-Port 8085) } 300 'the server'
}

# What practising asks of the server beyond its settings: the jump kit, as premade gear templates
# of the server's own kind (`practice.sql`). The world server reads them when it starts, so adding
# them restarts it, which takes ten seconds. That happens once, and again after an update of the
# server that rebuilt its world database.
function Invoke-Compose([string]$line) {
    Push-Location $Server
    try { return cmd /c "docker compose $line 2>nul" } finally { Pop-Location }
}
$practice = Join-Path $PSScriptRoot 'practice.sql'
$wanted = '{0} {1}' -f @(Select-String -Path $practice -Pattern "^\(\d+, \d+, 60, 0, 'jump-kit'\)").Count,
    @(Select-String -Path $practice -Pattern '^\(\d+, \d+, 0, 0\)').Count
$mariadb = 'exec -T database mariadb -umangos -pmangos -N -B mangos'
$count = "SELECT CONCAT((SELECT COUNT(*) FROM player_premade_item_template WHERE name = 'jump-kit'), ' '," +
    " (SELECT COUNT(*) FROM player_premade_item WHERE entry IN" +
    " (SELECT entry FROM player_premade_item_template WHERE name = 'jump-kit')))"
$answer = Invoke-Compose "$mariadb -e `"$count`""
$there = "$answer".Trim()
if ($there -notmatch '^\d+ \d+$') {
    Write-Warning "the server's database did not say whether the jump kit is there; /kit may find none"
} elseif ($there -ne $wanted) {
    Write-Host 'Adding the jump kit to the server, and restarting its world...'
    Push-Location $Server
    try { cmd /c "docker compose $mariadb < `"$practice`" 2>&1" } finally { Pop-Location }
    if ($LASTEXITCODE -ne 0) { throw "the jump kit could not be added to the server ($practice)" }
    Invoke-Compose 'restart mangosd' | Out-Null
    Wait-Until {
        $health = Invoke-Compose 'ps --format "{{.Health}}" mangosd'
        "$health".Trim() -eq 'healthy'
    } 180 'the world server'
}

# The game.
$env:WOW_DATA = $Data
$env:WOW_HOST = '127.0.0.1:3724'
$env:WOW_USER = $User
$env:WOW_PASS = $Pass
$env:WOW_REALM = $Realm
if ($Character) { $env:WOW_CHAR = $Character }
$env:BENILLA_HOME = $State
$env:NO_COLOR = '1'
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'D:\bg-jump-sim-build\target' }
$exe = Join-Path $target 'debug\bgjs-play.exe'
$game = if (Test-Path $exe) { @{ FilePath = $exe } }
    else { @{ FilePath = 'cargo'; ArgumentList = 'run', '-p', 'bgjs-play' } }

$logs = Join-Path $State 'Logs'
New-Item -ItemType Directory -Force $logs | Out-Null
$log = Join-Path $logs 'play.log'
$printed = Join-Path $logs 'play.printed.log'
foreach ($file in $log, $printed) {
    if (Test-Path $file) { Move-Item -Force $file ($file -replace '\.log$', '.previous.log') }
}
Write-Host "The game is starting. Its log: $log"
# Started as a process of its own with its output in files: Windows PowerShell turns a native
# program's redirected lines into errors. The game writes its log to the error stream, and prints
# little else.
Start-Process @game -WorkingDirectory $repo -NoNewWindow -Wait `
    -RedirectStandardError $log -RedirectStandardOutput $printed
