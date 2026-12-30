$ErrorActionPreference = 'Stop'

$RepoRoot = Split-Path -Parent $PSScriptRoot
Push-Location $RepoRoot

function Fail($msg) {
    Write-Error "VERIFY FAILED: $msg"
    Pop-Location
    exit 1
}

try {
    Write-Host "[1/6] Checking VERSION sync & CalVer format (VER-01, VER-02, VG-03)..."
    $versionPath = Join-Path $RepoRoot 'VERSION'
    if (-not (Test-Path $versionPath)) { Fail "Missing root VERSION file" }
    $ver = (Get-Content -Raw $versionPath).Trim()
    if ($ver -notmatch '^\d{4}\.[1-9]\d?\.\d+$') {
        Fail "Invalid CalVer '$ver' in VERSION (leading zero in month forbidden)"
    }

    $cargoText = Get-Content -Raw (Join-Path $RepoRoot 'Cargo.toml')
    $cargoMatch = [regex]::Match($cargoText, '(?m)^\[workspace\.package\]\r?\nversion\s*=\s*"([^"]+)"')
    if (-not $cargoMatch.Success -or $cargoMatch.Groups[1].Value -ne $ver) {
        Fail "Cargo.toml version '$($cargoMatch.Groups[1].Value)' != VERSION '$ver'"
    }

    $pkgJson = Get-Content -Raw (Join-Path $RepoRoot 'ui\package.json') | ConvertFrom-Json
    if ($pkgJson.version -ne $ver) {
        Fail "ui/package.json version '$($pkgJson.version)' != VERSION '$ver'"
    }
    Write-Host "  OK: VERSION = Cargo.toml = ui/package.json = $ver"

    Write-Host "[2/6] Running UI standards, R-047 SLOC ratchet & AI-slop gate (VG-02, VG-04, DS-22, PORT-04)..."
    node scripts/check-sloc.mjs --root . --include crates --include ui/src --baseline scripts/sloc-baseline.json --quiet-warnings
    if ($LASTEXITCODE -ne 0) { Fail "check-sloc (R-047) failed" }
    Push-Location (Join-Path $RepoRoot 'ui')
    npm run check:ui
    if ($LASTEXITCODE -ne 0) { Pop-Location; Fail "npm run check:ui failed" }

    Write-Host "[3/6] Building UI (tsc -b && vite build) and running UI tests (VG-02, VG-05)..."
    npm run build
    if ($LASTEXITCODE -ne 0) { Pop-Location; Fail "ui npm run build failed" }
    npm test
    if ($LASTEXITCODE -ne 0) { Pop-Location; Fail "ui npm test failed" }
    Pop-Location

    Write-Host "[4/6] Running Rust workspace check, clippy & tests (VG-02, VG-05)..."
    cargo check --workspace
    if ($LASTEXITCODE -ne 0) { Fail "cargo check --workspace failed" }
    cargo clippy --workspace --all-targets -- -D warnings -A deprecated
    if ($LASTEXITCODE -ne 0) { Fail "cargo clippy --workspace --all-targets failed" }
    cargo test --workspace
    if ($LASTEXITCODE -ne 0) { Fail "cargo test --workspace failed" }

    Write-Host "[5/6] Checking Secret Scan Gate across tracked & staged files (VG-06)..."
    $tracked = git ls-files
    $forbiddenFiles = $tracked | Where-Object {
        $_ -match '(?i)(^|/)\.env(\.|$)|\.(jks|keystore|pem|key|p12|ipa|apk)$|cookies|^data/'
    }
    if ($forbiddenFiles) {
        Fail "Forbidden sensitive/binary files tracked in git: $($forbiddenFiles -join ', ')"
    }

    $secretPatterns = @(
        'BEGIN (RSA |EC |OPENSSH |PGP )?PRIVATE KEY',
        '(?<![A-Za-z0-9_])sk-[A-Za-z0-9_\-]{20,}',
        'ghp_[A-Za-z0-9]{30,}',
        'AIza[0-9A-Za-z\-_]{35}',
        'STORE_PASSWORD\s*=\s*\S+',
        '(?i:[A-Za-z]:\\Users\\[^\\\s"'']+)',
        '(?<![A-Za-z0-9_])/Users/[^/\s"'']+'
    )
    $secretRegex = ($secretPatterns -join '|')
    foreach ($f in $tracked) {
        if ($f -match '\.(png|jpg|jpeg|webp|ico|svg|woff2?|lock)$') { continue }
        if ($f -eq 'scripts/verify.ps1' -or $f -eq 'scripts/verify.sh') { continue }
        $full = Join-Path $RepoRoot $f
        if (-not (Test-Path $full)) { continue }
        $hits = Select-String -Path $full -Pattern $secretRegex -CaseSensitive
        if ($hits) {
            Fail "Secret pattern detected in ${f}: $($hits[0].LineNumber)"
        }
    }
    Write-Host "  OK: 0 secret leaks, 0 forbidden files."

    Write-Host "[6/6] All gates green."
    Write-Host "VERIFIED"
}
finally {
    Pop-Location
}
