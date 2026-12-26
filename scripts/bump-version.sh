#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "Usage: $0 <YYYY.M.N>" >&2
  exit 1
fi

NEW_VERSION="$1"
if [[ ! "$NEW_VERSION" =~ ^[0-9]{4}\.[1-9][0-9]?\.[0-9]+$ ]]; then
  echo "Invalid CalVer '$NEW_VERSION'. Expected YYYY.M.N without leading zero in month (e.g. 2026.12.1 or 2027.1.0)." >&2
  exit 1
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
printf '%s\n' "$NEW_VERSION" > "$REPO_ROOT/VERSION"

node -e '
const fs = require("fs");
const path = require("path");
const root = process.argv[1];
const ver = process.argv[2];

const cargoPath = path.join(root, "Cargo.toml");
const cargo = fs.readFileSync(cargoPath, "utf8");
const cargoNext = cargo.replace(/(^\[workspace\.package\]\r?\nversion\s*=\s*")[^"]+(")/m, `$1${ver}$2`);
if (cargoNext === cargo && !cargo.includes(`version = "${ver}"`)) {
  console.error("Failed to update [workspace.package] version in Cargo.toml");
  process.exit(1);
}
fs.writeFileSync(cargoPath, cargoNext, "utf8");

const pkgPath = path.join(root, "ui", "package.json");
const pkg = fs.readFileSync(pkgPath, "utf8");
fs.writeFileSync(pkgPath, pkg.replace(/("version"\s*:\s*")[^"]+(")/, `$1${ver}$2`), "utf8");

const lockPath = path.join(root, "ui", "package-lock.json");
if (fs.existsSync(lockPath)) {
  const lock = fs.readFileSync(lockPath, "utf8");
  fs.writeFileSync(
    lockPath,
    lock.replace(/("name"\s*:\s*"proxy-manager-ui",\s*"version"\s*:\s*")[^"]+(")/g, `$1${ver}$2`),
    "utf8"
  );
}
' "$REPO_ROOT" "$NEW_VERSION"

echo "Synced VERSION, Cargo.toml, and ui/package.json to $NEW_VERSION"
