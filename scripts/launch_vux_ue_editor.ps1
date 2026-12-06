<#
.SYNOPSIS
    Launches the VectorUX Unreal Engine 5.8 Comprehensive Editor & Multi-Hardware Simulator.
.PARAMETER Mode
    "standalone" (default) launches the dedicated UE 5.8 interactive studio window (-game).
    "editor" opens the full Unreal Engine 5.8 Editor with the dockable "VectorUX Comprehensive Editor" Nomad Tab.
    "build" recompiles VuxEditorEditor (capped to 8 parallel actions per Host KAGE Guard).
    "import-assets" re-imports all ArtCraft SolidCraft/MaterialCraft/VectorCraft assets into UE 5.8 .uassets.
    "test" runs the headless UE 5.8 C++ Automation Test Suite (`VuxEditor.*`).
#>
param(
    [ValidateSet("standalone", "editor", "build", "import-assets", "test")]
    [string]$Mode = "standalone",
    [string]$CaptureDir = ""
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
$UeRoot = "C:\Program Files (x86)\Epic Games\UE_5.8"
$UProj = Join-Path $RepoRoot "ue_editor\VuxEditor.uproject"
$AutoSdk = Join-Path $env:LOCALAPPDATA "VuxUnrealAutoSDK"
if (Test-Path $AutoSdk) {
    $env:UE_SDKS_ROOT = $AutoSdk
}

switch ($Mode) {
    "build" {
        & "$UeRoot\Engine\Build\BatchFiles\Build.bat" VuxEditorEditor Win64 Development "-Project=$UProj" -WaitMutex -FromMsBuild -MaxParallelActions=8
    }
    "import-assets" {
        $PyScript = (Join-Path $RepoRoot "ue_editor\Scripts\import_artcraft_assets.py").Replace("\", "/")
        & "$UeRoot\Engine\Binaries\Win64\UnrealEditor-Cmd.exe" "$UProj" "-ExecutePythonScript=$PyScript" -unattended -nop4 -nosplash -NullRHI
    }
    "test" {
        & "$UeRoot\Engine\Binaries\Win64\UnrealEditor-Cmd.exe" "$UProj" -unattended -nop4 -nosplash -NullRHI -ExecCmds="Automation RunTests VuxEditor; Quit" -TestExit="Automation Test Queue Empty"
    }
    "editor" {
        Start-Process -FilePath "$UeRoot\Engine\Binaries\Win64\UnrealEditor.exe" -ArgumentList "`"$UProj`""
    }
    "standalone" {
        $Args = @("`"$UProj`"", "-game", "-windowed", "-ResX=1600", "-ResY=920", "-nosplash")
        if ($CaptureDir -ne "") {
            $Args += "-VuxCaptureDir=`"$CaptureDir`""
        }
        & "$UeRoot\Engine\Binaries\Win64\UnrealEditor.exe" @Args
    }
}
