$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$settings = @{ Volume = Split-Path -Leaf $root; Display = 'wayland'; Jobs = '4' }
$words = [System.Collections.Generic.List[string]]::new()
for ($index = 0; $index -lt $args.Count; $index++) {
    $name = "$($args[$index])".TrimStart('-').TrimEnd(':')
    if ("$($args[$index])".StartsWith('-') -and $settings.ContainsKey($name)) {
        $index++
        $settings[$name] = "$($args[$index])"
    } else {
        $words.Add("$($args[$index])")
    }
}
$Command = if ($words.Count) { $words[0] } else { 'check' }
$Rest = @($words | Select-Object -Skip 1)
$Volume = $settings.Volume
$Jobs = $settings.Jobs
$Display = $settings.Display
if ($Command -notin 'check', 'test', 'deny', 'build', 'run', 'shell') {
    throw "Unknown command: $Command (use check, test, deny, build, run or shell)"
}
if ($Display -notin 'wayland', 'x11') {
    throw "Unknown display: $Display (use wayland or x11)"
}

$isRelease = $Command -eq 'build'
$dockerfile = if ($isRelease) { 'Dockerfile.release' } else { 'Dockerfile' }
$tag = if ($isRelease) { 'odist-rust-release' } else { 'odist-rust-linux' }
$target = if ($isRelease) { "$Volume-release-target" } else { "$Volume-target" }

$options = @(
    '--rm', '--init',
    '--volume', "${root}:/source:ro",
    '--volume', "${target}:/target",
    '--volume', 'odist-rust-cargo:/cache/cargo',
    '--env', "CARGO_BUILD_JOBS=$Jobs"
)
if ($isRelease) {
    $out = Join-Path $root 'dist/linux'
    New-Item -ItemType Directory -Force $out | Out-Null
    $options += '--volume', "${out}:/out"
}
if ($Command -in 'run', 'shell') {
    $options += @(
        '--volume', '/run/desktop/mnt/host/wslg:/mnt/wslg',
        '--volume', '/run/desktop/mnt/host/wslg/.X11-unix:/tmp/.X11-unix',
        '--volume', 'odist-rust-home:/root',
        '--env', 'XDG_RUNTIME_DIR=/mnt/wslg/runtime-dir'
    )
    $options += if ($Display -eq 'x11') { '--env', 'DISPLAY=:0' } else { '--env', 'WAYLAND_DISPLAY=wayland-0' }
}
if ($Command -eq 'shell') {
    $options += '--interactive', '--tty'
}

$turn = [System.Threading.Mutex]::new($false, 'odist-rust-linux')
$takesTurns = $Command -notin 'run', 'shell'
$hasTurn = $false
try {
    $isWaiting = $false
    while ($takesTurns -and -not $hasTurn) {
        try {
            $hasTurn = $turn.WaitOne(1000)
        } catch [System.Threading.AbandonedMutexException] {
            $hasTurn = $true
        }
        if (-not $hasTurn -and -not $isWaiting) {
            $isWaiting = $true
            Write-Host 'Waiting until another Linux build is finished'
        }
    }
    $image = docker build --quiet --tag $tag --file "$PSScriptRoot/$dockerfile" $root | Select-Object -Last 1
    if ($LASTEXITCODE -ne 0) {
        throw 'The image could not be built. Is Docker Desktop running?'
    }
    docker run @options $image $Command @Rest
    $result = $LASTEXITCODE
} finally {
    if ($hasTurn) {
        $turn.ReleaseMutex()
    }
    $turn.Dispose()
}
exit $result
