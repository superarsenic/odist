[CmdletBinding(PositionalBinding = $false)]
param(
    [Parameter(Position = 0)]
    [ValidateSet('check', 'test', 'deny', 'build', 'run', 'shell')]
    [string]$Command = 'check',
    [string]$Volume = (Split-Path -Leaf (Split-Path -Parent $PSScriptRoot)),
    [ValidateSet('wayland', 'x11')]
    [string]$Display = 'wayland',
    [int]$Jobs = 4,
    [Parameter(Position = 1, ValueFromRemainingArguments)]
    [string[]]$Rest = @()
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot

docker build --quiet --tag scribe-rust-linux --file "$PSScriptRoot/Dockerfile" $root | Out-Null
if ($LASTEXITCODE -ne 0) {
    throw 'The image could not be built. Is Docker Desktop running?'
}

$options = @(
    '--rm', '--init',
    '--volume', "${root}:/source:ro",
    '--volume', "$Volume-target:/target",
    '--volume', 'scribe-rust-cargo:/cache/cargo',
    '--env', "CARGO_BUILD_JOBS=$Jobs"
)
if ($Command -eq 'build') {
    $out = Join-Path $root 'dist/linux'
    New-Item -ItemType Directory -Force $out | Out-Null
    $options += '--volume', "${out}:/out"
}
if ($Command -in 'run', 'shell') {
    $options += @(
        '--volume', '/run/desktop/mnt/host/wslg:/mnt/wslg',
        '--volume', '/run/desktop/mnt/host/wslg/.X11-unix:/tmp/.X11-unix',
        '--volume', 'scribe-rust-home:/root',
        '--env', 'XDG_RUNTIME_DIR=/mnt/wslg/runtime-dir'
    )
    $options += if ($Display -eq 'x11') { '--env', 'DISPLAY=:0' } else { '--env', 'WAYLAND_DISPLAY=wayland-0' }
}
if ($Command -eq 'shell') {
    $options += '--interactive', '--tty'
}

docker run @options scribe-rust-linux $Command @Rest
exit $LASTEXITCODE
