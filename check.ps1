param(
    [string[]]$Package = @(),
    [int]$Jobs = 3
)

$ErrorActionPreference = 'Stop'
$tools = Join-Path $env:USERPROFILE '.cargo\bin'
$env:PATH = "$tools;$env:PATH"
$cargo = Join-Path $tools 'cargo.exe'
$selection = @(if ($Package) { $Package | ForEach-Object { '--package', $_ } } else { '--workspace' })

function Invoke-Cargo {
    & $cargo @args
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }
}

Set-Location $PSScriptRoot
Invoke-Cargo fmt --all --check
Invoke-Cargo clippy @selection --all-targets --jobs $Jobs '--' -D warnings
Invoke-Cargo test @selection --jobs $Jobs
