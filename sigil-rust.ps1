param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$CliArgs
)

$ErrorActionPreference = "Stop"
$Root = $PSScriptRoot
$Exe = Join-Path $Root "target\release\sigil-studio.exe"
$DemoStudioDir = Join-Path $Root "examples\sigil-demo"

function Ensure-Binary {
    if (-not (Test-Path $Exe)) {
        Write-Host "[rust-sigil] Building sigil-studio (workspace release)..." -ForegroundColor Cyan
        Push-Location $Root
        try {
            cargo build --release -p sigil-studio
            if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
        } finally {
            Pop-Location
        }
    }
}

function Is-GitUrl([string]$s) {
    return $s -match '^(https?://|git@|ssh://|gh:)'
}

function Is-SigilProject([string]$Resolved) {
    if ((Test-Path $Resolved -PathType Container) -and (Test-Path (Join-Path $Resolved "project.sigil.json"))) {
        return $true
    }
    if ((Test-Path $Resolved -PathType Leaf) -and ((Split-Path $Resolved -Leaf).ToLower() -eq "project.sigil.json")) {
        return $true
    }
    return $false
}

function Build-InputArgs([string]$Target) {
    if (Is-GitUrl $Target) {
        return @("--git", $Target)
    }
    $Resolved = (Resolve-Path $Target).Path
    if (Is-SigilProject $Resolved) {
        return @("--project", $Resolved)
    }
    if ((Test-Path $Resolved -PathType Leaf) -and ($Resolved.ToLower().EndsWith(".json"))) {
        return @("--json", $Resolved)
    }
    if ((Test-Path $Resolved -PathType Leaf) -and ($Resolved.ToLower().EndsWith(".rs") -or ((Split-Path $Resolved -Leaf).ToLower() -eq "cargo.toml"))) {
        return @("--rust", $Resolved)
    }
    if ((Test-Path $Resolved -PathType Container) -and (Test-Path (Join-Path $Resolved "Cargo.toml"))) {
        return @("--rust", $Resolved)
    }
    return @("--parse-dir", $Resolved)
}

function Show-Help {
@"
RUST-SIGIL v3.1 // Unified SIGIL Visual Studio (Rust + SigilIR + Lean 4 Overlay)

COMMANDS:
  sigil-rust.cmd                             Open SIGIL Studio on examples\sigil-demo
  sigil-rust.cmd studio [project_dir]        Open SIGIL project (Rust + Lean 4 overlay)
  sigil-rust.cmd telemetry                   Open SIGIL Telemetry Verifier example
  sigil-rust.cmd <rust_path> [lean_path]     Open Rust crate/src + optional attached .lean proofs
  sigil-rust.cmd build                       Rebuild release binary (target\release\sigil-studio.exe)
  sigil-rust.cmd mcp                         Start unified 26-tool MCP server over stdio
  sigil-rust.cmd agent <rust_dir> [lean]     Headless joint Rust+Lean Markdown digest
  sigil-rust.cmd agent-json <rust_dir> [lean] Headless joint Rust+Lean JSON digest
  sigil-rust.cmd check <rust_dir> [lean]     Headless joint Rust+Lean integrity gate
"@ | Write-Host
}

if (-not $CliArgs -or $CliArgs.Count -eq 0) {
    Ensure-Binary
    Start-Process -FilePath $Exe -WorkingDirectory $Root -ArgumentList "--project", $DemoStudioDir
    exit 0
}

$cmd = $CliArgs[0].ToLower()
switch ($cmd) {
    "help"   { Show-Help; exit 0 }
    "-h"     { Show-Help; exit 0 }
    "--help" { Show-Help; exit 0 }
    "build" {
        Push-Location $Root
        try { cargo build --release -p sigil-studio } finally { Pop-Location }
        exit $LASTEXITCODE
    }
    "studio" {
        Ensure-Binary
        $target = if ($CliArgs.Count -ge 2) { (Resolve-Path $CliArgs[1]).Path } else { $DemoStudioDir }
        Start-Process -FilePath $Exe -WorkingDirectory $Root -ArgumentList "--project", $target
        exit 0
    }
    "telemetry" {
        Ensure-Binary
        $target = Join-Path $Root "examples\sigil-telemetry"
        Start-Process -FilePath $Exe -WorkingDirectory $Root -ArgumentList "--project", $target
        exit 0
    }
    "mcp" {
        Ensure-Binary
        & $Exe --mcp
        exit $LASTEXITCODE
    }
    "agent" {
        if ($CliArgs.Count -lt 2) { throw "Usage: sigil-rust.cmd agent <rust_or_project_dir> [attach_lean]" }
        Ensure-Binary
        $runArgs = (Build-InputArgs $CliArgs[1]) + @("--agent-md")
        if ($CliArgs.Count -ge 3) { $runArgs += @("--attach-lean", (Resolve-Path $CliArgs[2]).Path) }
        & $Exe @runArgs
        exit $LASTEXITCODE
    }
    "agent-json" {
        if ($CliArgs.Count -lt 2) { throw "Usage: sigil-rust.cmd agent-json <rust_or_project_dir> [attach_lean]" }
        Ensure-Binary
        $runArgs = (Build-InputArgs $CliArgs[1]) + @("--agent-json")
        if ($CliArgs.Count -ge 3) { $runArgs += @("--attach-lean", (Resolve-Path $CliArgs[2]).Path) }
        & $Exe @runArgs
        exit $LASTEXITCODE
    }
    "check" {
        if ($CliArgs.Count -lt 2) { throw "Usage: sigil-rust.cmd check <rust_or_project_dir> [attach_lean]" }
        Ensure-Binary
        $runArgs = (Build-InputArgs $CliArgs[1]) + @("--integrity-check")
        if ($CliArgs.Count -ge 3) { $runArgs += @("--attach-lean", (Resolve-Path $CliArgs[2]).Path) }
        & $Exe @runArgs
        exit $LASTEXITCODE
    }
    default {
        Ensure-Binary
        if ($CliArgs[0].StartsWith("-")) {
            & $Exe @CliArgs
            exit $LASTEXITCODE
        }
        $inArgs = Build-InputArgs $CliArgs[0]
        if ($CliArgs.Count -ge 2 -and -not $CliArgs[1].StartsWith("-")) {
            $leanP = (Resolve-Path $CliArgs[1]).Path
            Start-Process -FilePath $Exe -WorkingDirectory $Root -ArgumentList ($inArgs + @("--attach-lean", $leanP))
        } else {
            Start-Process -FilePath $Exe -WorkingDirectory $Root -ArgumentList $inArgs
        }
        exit 0
    }
}
