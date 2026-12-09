# pathdeck for PowerShell: shows active folders in the prompt and keeps $env:Path in step
# with the pathdeck window/tray, even in terminals that were already open.
# Install: add this line to your profile (notepad $PROFILE):
#   . "C:\path\to\pathdeck.ps1"

$global:PathdeckDir = if ($env:PATHDECK_DIR) { $env:PATHDECK_DIR } else { Join-Path $env:APPDATA 'pathdeck' }
$global:PathdeckLast = $null
$global:PathdeckNames = ''

function global:Sync-Pathdeck {
    $files = @('paths', 'active') | ForEach-Object { Join-Path $global:PathdeckDir $_ }
    $state = ($files | ForEach-Object { Get-Content $_ -Raw -ErrorAction SilentlyContinue }) -join '|'
    if ($state -eq $global:PathdeckLast) { return }
    $global:PathdeckLast = $state

    $entries = @(Get-Content $files[0] -ErrorAction SilentlyContinue | Where-Object { $_ -match ' ' } | ForEach-Object {
        $n, $d = $_ -split ' ', 2; [pscustomobject]@{ Name = $n; Dir = $d.Trim() }
    })
    $active = @(Get-Content $files[1] -ErrorAction SilentlyContinue | Where-Object { $_.Trim() } | ForEach-Object { $_.Trim() })
    $norm = { param($p) $p.TrimEnd('\', '/').ToLower() }
    $registered = @($entries | ForEach-Object { & $norm $_.Dir })

    # drop every registered folder, then put the active ones first (same rule as the app)
    $rest = @($env:Path -split ';' | Where-Object { $_ -and ($registered -notcontains (& $norm $_)) })
    $front = @(foreach ($a in $active) { ($entries | Where-Object Name -eq $a | Select-Object -First 1).Dir })
    $env:Path = (@($front) + $rest | Where-Object { $_ }) -join ';'
    $global:PathdeckNames = $active -join ','
}

$global:PathdeckOrigPrompt = $function:prompt
function global:prompt {
    Sync-Pathdeck
    if ($global:PathdeckNames) { Write-Host "[$global:PathdeckNames] " -NoNewline -ForegroundColor Green }
    & $global:PathdeckOrigPrompt
}
