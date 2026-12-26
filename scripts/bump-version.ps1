param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$NewVersion
)

$ErrorActionPreference = 'Stop'

if ($NewVersion -notmatch '^\d{4}\.[1-9]\d?\.\d+$') {
    Write-Error "Invalid CalVer '$NewVersion'. Expected YYYY.M.N without leading zero in month (e.g. 2026.12.1 or 2027.1.0)."
    exit 1
}

$RepoRoot = Split-Path -Parent $PSScriptRoot
$VersionFile = Join-Path $RepoRoot 'VERSION'
$CargoToml = Join-Path $RepoRoot 'Cargo.toml'
$PackageJson = Join-Path $RepoRoot 'ui\package.json'
$PackageLock = Join-Path $RepoRoot 'ui\package-lock.json'

[System.IO.File]::WriteAllText($VersionFile, "$NewVersion`n", (New-Object System.Text.UTF8Encoding($false)))

$cargoContent = [System.IO.File]::ReadAllText($CargoToml)
$cargoUpdated = [regex]::Replace(
    $cargoContent,
    '(?m)(^\[workspace\.package\]\r?\nversion\s*=\s*")[^"]+(")',
    "`${1}$NewVersion`${2}",
    1
)
if ($cargoUpdated -eq $cargoContent -and $cargoContent -notmatch "(?m)^\[workspace\.package\]\r?\nversion\s*=\s*`"$([regex]::Escape($NewVersion))`"") {
    Write-Error "Failed to update [workspace.package] version in Cargo.toml"
    exit 1
}
[System.IO.File]::WriteAllText($CargoToml, $cargoUpdated, (New-Object System.Text.UTF8Encoding($false)))

$pkgContent = [System.IO.File]::ReadAllText($PackageJson)
$pkgUpdated = [regex]::Replace(
    $pkgContent,
    '("version"\s*:\s*")[^"]+(")',
    "`${1}$NewVersion`${2}",
    1
)
[System.IO.File]::WriteAllText($PackageJson, $pkgUpdated, (New-Object System.Text.UTF8Encoding($false)))

if (Test-Path $PackageLock) {
    $lockContent = [System.IO.File]::ReadAllText($PackageLock)
    $lockUpdated = [regex]::Replace(
        $lockContent,
        '(?s)("name"\s*:\s*"proxy-manager-ui",\s*"version"\s*:\s*")[^"]+(")',
        "`${1}$NewVersion`${2}"
    )
    [System.IO.File]::WriteAllText($PackageLock, $lockUpdated, (New-Object System.Text.UTF8Encoding($false)))
}

Write-Host "Synced VERSION, Cargo.toml, and ui/package.json to $NewVersion"
