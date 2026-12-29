#!/usr/bin/env bash
# Builds Floppa Shot for Windows and Linux, puts both with version.json into site/ (served by Cloudflare Pages
# at https://floppashot.pages.dev, which the app's updater reads), then rebuilds the website.
# Usage: ./release.sh "what changed, in plain language"
# Needs: rustup target x86_64-pc-windows-gnu + mingw-w64, cargo-zigbuild + zig (Linux build for glibc 2.31+).
set -euo pipefail
cd "$(dirname "$0")"
# FROM=<folder>: takes both files from there (built by .github/workflows/build.yml) instead of building
if [ -z "${FROM:-}" ]; then
cargo test --quiet
cargo build --release --target x86_64-pc-windows-gnu
cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.31
FROM=$(mktemp -d)
cp target/x86_64-pc-windows-gnu/release/FloppaShot.exe "$FROM/"
cp target/x86_64-unknown-linux-gnu/release/FloppaShot "$FROM/floppa-shot-linux-x86_64"
fi
VER=$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)
mkdir -p site
cp "$FROM/FloppaShot.exe" "$FROM/floppa-shot-linux-x86_64" site/
WSHA=$(sha256sum site/FloppaShot.exe | cut -d' ' -f1)
LSHA=$(sha256sum site/floppa-shot-linux-x86_64 | cut -d' ' -f1)
NOTES=${1:-""}
DATE=$(TZ=Europe/Berlin date +%F)
python3 - "$VER" "$WSHA" "$LSHA" "$NOTES" "$DATE" <<'PY'
import json, sys, os
v, wsha, lsha, notes, date = sys.argv[1:6]
json.dump({"version": v, "notes": notes, "date": date,
           "windows": {"file": "FloppaShot.exe", "sha256": wsha},
           "linux": {"file": "floppa-shot-linux-x86_64", "sha256": lsha}},
          open("site/version.json", "w"), indent=2)
path = "site/changelog.json"
log = json.load(open(path)) if os.path.exists(path) else []
log = [e for e in log if e.get("version") != v]
log.insert(0, {"version": v, "date": date, "notes": notes})
json.dump(log, open(path, "w"), indent=1, ensure_ascii=False)
PY
python3 tools/build_site.py
python3 tools/seo_check.py site
python3 tools/csp_check.py --lint site
echo "released $VER  windows $WSHA  linux $LSHA"
