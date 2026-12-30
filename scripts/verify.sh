#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

echo "[1/6] Checking VERSION sync & CalVer format (VER-01, VER-02, VG-03)..."
if [[ ! -f VERSION ]]; then
  echo "VERIFY FAILED: Missing root VERSION file" >&2
  exit 1
fi
VER="$(tr -d '\r\n' < VERSION)"
if [[ ! "$VER" =~ ^[0-9]{4}\.[1-9][0-9]?\.[0-9]+$ ]]; then
  echo "VERIFY FAILED: Invalid CalVer '$VER' in VERSION (leading zero in month forbidden)" >&2
  exit 1
fi

node -e '
const fs = require("fs");
const ver = process.argv[1];
const cargo = fs.readFileSync("Cargo.toml", "utf8");
const m = cargo.match(/^\[workspace\.package\]\r?\nversion\s*=\s*"([^"]+)"/m);
if (!m || m[1] !== ver) {
  console.error(`VERIFY FAILED: Cargo.toml version "${m ? m[1] : ""}" != VERSION "${ver}"`);
  process.exit(1);
}
const pkg = JSON.parse(fs.readFileSync("ui/package.json", "utf8"));
if (pkg.version !== ver) {
  console.error(`VERIFY FAILED: ui/package.json version "${pkg.version}" != VERSION "${ver}"`);
  process.exit(1);
}
console.log(`  OK: VERSION = Cargo.toml = ui/package.json = ${ver}`);
' "$VER"

echo "[2/6] Running UI standards, R-047 SLOC ratchet & AI-slop gate (VG-02, VG-04, DS-22, PORT-04)..."
node scripts/check-sloc.mjs --root . --include crates --include ui/src --baseline scripts/sloc-baseline.json --quiet-warnings
(cd ui && npm run check:ui)

echo "[3/6] Building UI (tsc -b && vite build) and running UI tests (VG-02, VG-05)..."
(cd ui && npm run build && npm test)

echo "[4/6] Running Rust workspace check, clippy & tests (VG-02, VG-05)..."
cargo check --workspace
cargo clippy --workspace --all-targets -- -D warnings -A deprecated
cargo test --workspace

echo "[5/6] Checking Secret Scan Gate across tracked files (VG-06)..."
if git ls-files | grep -E -i '(^|/)\.env(\.|$)|\.(jks|keystore|pem|key|p12|ipa|apk)$|cookies|^data/'; then
  echo "VERIFY FAILED: Forbidden sensitive/binary files tracked in git" >&2
  exit 1
fi

node -e '
const { execSync } = require("child_process");
const fs = require("fs");
const files = execSync("git ls-files", { encoding: "utf8" }).split(/\r?\n/).filter(Boolean);
const secretRe = /BEGIN (RSA |EC |OPENSSH |PGP )?PRIVATE KEY|(?<![A-Za-z0-9_])sk-[A-Za-z0-9_-]{20,}|ghp_[A-Za-z0-9]{30,}|AIza[0-9A-Za-z\-_]{35}|STORE_PASSWORD\s*=\s*\S+/;
const pathRe = /[A-Za-z]:\\Users\\[^\\\s"']+|(?<![A-Za-z0-9_])\/Users\/[^/\s"']+/i;
for (const f of files) {
  if (/\.(png|jpg|jpeg|webp|ico|svg|woff2?|lock)$/.test(f)) continue;
  if (f === "scripts/verify.ps1" || f === "scripts/verify.sh") continue;
  if (!fs.existsSync(f)) continue;
  const text = fs.readFileSync(f, "utf8");
  if (secretRe.test(text) || pathRe.test(text)) {
    console.error(`VERIFY FAILED: Secret pattern detected in ${f}`);
    process.exit(1);
  }
}
console.log("  OK: 0 secret leaks, 0 forbidden files.");
'

echo "[6/6] All gates green."
echo "VERIFIED"
