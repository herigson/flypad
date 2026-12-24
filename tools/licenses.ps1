# Writes one text file with the license of FlyPad and of everything built into it. The app shows it in Settings.
#   licenses.ps1 -Out <file>
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'

Push-Location "$PSScriptRoot/../fdspace"
$tree = cargo tree -p fd-app --edges normal --target x86_64-pc-windows-msvc --prefix none --format '{p}' --locked
if ($LASTEXITCODE) { throw 'cargo tree failed' }
$meta = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | Out-String | ConvertFrom-Json
if ($LASTEXITCODE) { throw 'cargo metadata failed' }
Pop-Location

# "name v1.2.3 (proc-macro)" -> "name 1.2.3"
$used = $tree | ForEach-Object { ($_ -split ' ')[0..1] -join ' ' -replace ' v', ' ' } | Sort-Object -Unique
$packages = $meta.packages | Where-Object { $_.source -and $used -contains "$($_.name) $($_.version)" } | Sort-Object name, version
if (-not $packages) { throw 'No packages found' }

# The same text is common to many libraries: write it once, under all their names.
$texts = [ordered]@{}
$list = foreach ($p in $packages) {
    $files = Get-ChildItem (Split-Path $p.manifest_path) -File | Where-Object Name -match '^(LICEN[SC]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)'
    foreach ($f in $files) {
        $text = ([IO.File]::ReadAllText($f.FullName) -replace "`r", '').Trim()
        if (-not $texts.Contains($text)) { $texts[$text] = [Collections.Generic.List[string]]::new() }
        $texts[$text].Add("$($p.name) $($p.version)")
    }
    $by = if ($files) { '' } else { "  (no license file in the package; authors: $($p.authors -join ', '))" }
    "$($p.name) $($p.version)  $($p.license)  $($p.repository)$by"
}

$line = '=' * 80
$root = "$PSScriptRoot/.."
$parts = @("FlyPad. Source code: https://github.com/herigson/flypad", "")
$own = [ordered]@{
    "FlyPad" = "LICENSE"
    "DSZ, on which the virtual DualSense is based" = "licenses/DSZ.txt"
    "usbip-win2, the driver" = "licenses/usbip-win2.txt"
    "Geist, the font" = "fdspace/crates/fd-app/assets/fonts/OFL.txt"
}
foreach ($name in $own.Keys) {
    $parts += $line, $name, $line, "", ([IO.File]::ReadAllText((Resolve-Path "$root/$($own[$name])")) -replace "`r", "").Trim(), ""
}
$parts += $line, "Libraries", $line, "" + $list
foreach ($entry in $texts.GetEnumerator()) {
    $parts += '', $line, (($entry.Value | Sort-Object -Unique) -join ', '), $line, '', $entry.Key
}
[IO.File]::WriteAllText($Out, (($parts -join "`n") -replace "`n", "`r`n"), [Text.UTF8Encoding]::new($false))
"$(@($packages).Count) libraries, $($texts.Count) license texts"
