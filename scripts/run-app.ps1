param(
    [string]$AppArgs = "",
    [string]$Vcvars = $env:VXE_VCVARS
)

$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot

if (-not $Vcvars) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} "Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path -LiteralPath $vswhere) {
        $install = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath 2>$null | Select-Object -First 1
        if ($install) {
            $candidate = Join-Path $install "VC\Auxiliary\Build\vcvars64.bat"
            if (Test-Path -LiteralPath $candidate) { $Vcvars = $candidate }
        }
    }
}

$prefix = "cd /d `"$root`" && "
if ($Vcvars -and (Test-Path -LiteralPath $Vcvars)) {
    $prefix += "call `"$Vcvars`" >nul && "
}
$line = $prefix + "cargo run -p vxe-app -- $AppArgs"
Write-Host ">> $line"
cmd.exe /d /s /c $line
exit $LASTEXITCODE
