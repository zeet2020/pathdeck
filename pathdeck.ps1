# pathdeck for PowerShell: keeps $env:Path and your pathdeck variables in step with the window/tray, even in
# terminals that were already open, and shows your switched-on folders in the prompt.
# Install: add this line to your profile (notepad $PROFILE):
#   . "C:\path\to\pathdeck.ps1"

$global:PathdeckDir = if ($env:PATHDECK_DIR) { $env:PATHDECK_DIR } else { Join-Path $env:APPDATA 'pathdeck' }
$global:PathdeckLast = $null
$global:PathdeckNames = ''
$global:PathdeckVars = @()

function global:Sync-Pathdeck {
    $files = @('paths', 'active') | ForEach-Object { Join-Path $global:PathdeckDir $_ }
    $state = ($files | ForEach-Object { Get-Content $_ -Raw -ErrorAction SilentlyContinue }) -join '|'
    if ($state -eq $global:PathdeckLast) { return }
    $global:PathdeckLast = $state

    $entries = @(Get-Content $files[0] -ErrorAction SilentlyContinue | Where-Object { $_ -match ' ' } | ForEach-Object {
        $n, $d = $_ -split ' ', 2; [pscustomobject]@{ Name = $n; Dir = $d.Trim() }
    })
    $active = @(Get-Content $files[1] -ErrorAction SilentlyContinue | ForEach-Object { $_.Trim() } | Where-Object { $_ })
    $norm = { param($p) $p.TrimEnd('\', '/').ToLower() }
    $mine = @($entries | ForEach-Object { & $norm $_.Dir })

    # each folder is a variable (NAME = folder) in this session too; drop ones that were removed
    foreach ($old in $global:PathdeckVars) {
        if (@($entries.Name) -notcontains $old) { Remove-Item "Env:$old" -ErrorAction SilentlyContinue }
    }
    foreach ($e in $entries) { if ($e.Name -ne 'PATH') { Set-Item "Env:$($e.Name)" $e.Dir } }
    $global:PathdeckVars = @($entries.Name)

    # same rule as the app: your switched-on folders first (list order), then everything else unchanged
    $rest = @($env:Path -split ';' | Where-Object { $_ -and ($mine -notcontains (& $norm $_)) })
    $on = @($entries | Where-Object { $active -contains $_.Name })
    $env:Path = (@($on.Dir) + $rest | Where-Object { $_ }) -join ';'
    $global:PathdeckNames = $on.Name -join ','
}

$global:PathdeckOrigPrompt = $function:prompt
function global:prompt {
    Sync-Pathdeck
    if ($global:PathdeckNames) { Write-Host "[$global:PathdeckNames] " -NoNewline -ForegroundColor Green }
    & $global:PathdeckOrigPrompt
}
