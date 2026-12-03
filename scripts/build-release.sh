#!/usr/bin/env bash
# Windows release of Organimizer: Organimizer.exe (x86_64-pc-windows-gnu,
# static CRT, build-machine paths remapped), the portable zip and the NSIS
# installer. Needs mingw-w64, makensis (NSIS 3) and python3.
# Usage: scripts/build-release.sh            (outputs into dist/)
set -euo pipefail
cd "$(dirname "$0")/.."
SRC="$(pwd)"
CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
SYSROOT="$(rustc --print sysroot)"
TARGET=x86_64-pc-windows-gnu

# ---- identity (keep in sync with src/about.rs and src/settings.rs)
APP_NAME="Organimizer"               # shown name: window title, shortcut, Add/Remove Programs
PREV_APP_NAME="PrimeCrew Organimizer"  # 3.0.0/3.0.1 visible name (leftover Start Menu / desktop shortcuts)
APP_SHORT="Organimizer"              # file names, %APPDATA%\<PUBLISHER>\<APP_SHORT>
APP_ID="Organimizer"                 # Add/Remove Programs key
APP_DIRNAME="Organimizer"            # install folder name (like Encode FFS: no brand level)
APP_EXE="Organimizer.exe"
PUBLISHER="PrimeCrew Software"       # brand Start Menu folder, shared with Encode FFS
MARKER="Organimizer.installed"
INI_NAME="Organimizer.ini"
# the 2.x name: setup replaces an installed PhotoSorter (see installer/installer.nsi)
LEGACY_NAME="PhotoSorter"
LEGACY_ID="PhotoSorter"
LEGACY_DIRNAME="PhotoSorter"
LEGACY_EXE="PhotoSorter.exe"
LEGACY_MARKER="PhotoSorter.installed"
LEGACY_INI="PhotoSorter.ini"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
# NSIS VIProductVersion must be numeric x.y.z.w; strip a -test / -rc suffix.
VERSION4="$(echo "$VERSION" | sed 's/-.*//').0"
DOC_DIR="dist/v$VERSION"
grep -q "pub const PUBLISHER: &str = \"$PUBLISHER\"" src/about.rs || { echo "PUBLISHER differs from src/about.rs" >&2; exit 1; }
grep -q "pub const INSTALLED_MARKER: &str = \"$MARKER\"" src/settings.rs || { echo "MARKER differs from src/settings.rs" >&2; exit 1; }
grep -q "pub const PRODUCT: &str = \"$APP_NAME\"" src/about.rs || { echo "APP_NAME differs from src/about.rs" >&2; exit 1; }
grep -q "pub const PREV_PRODUCT: &str = \"$PREV_APP_NAME\"" src/about.rs || { echo "PREV_APP_NAME differs from src/about.rs" >&2; exit 1; }
grep -q "pub const INI_NAME: &str = \"$INI_NAME\"" src/settings.rs || { echo "INI_NAME differs from src/settings.rs" >&2; exit 1; }
for f in README.txt; do [ -f "$DOC_DIR/$f" ] || { echo "missing $DOC_DIR/$f" >&2; exit 1; }; done

# ---- exe. Same flags as the target section of .cargo/config.toml (an env
# var replaces those), plus the path remapping (rustc uses the last matching
# prefix, so the most specific ones come last).
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="\
-C target-feature=+crt-static -C link-arg=-static -C link-arg=-static-libgcc \
--remap-path-prefix=$HOME=home \
--remap-path-prefix=$RUSTUP_HOME=rustup \
--remap-path-prefix=$SYSROOT=rust \
--remap-path-prefix=$CARGO_HOME=cargo \
--remap-path-prefix=$CARGO_HOME/git/checkouts=git \
--remap-path-prefix=$CARGO_HOME/registry/src=crates \
--remap-path-prefix=$SRC=organimizer"
cargo build --release --target "$TARGET" --locked
EXE="target/$TARGET/release/$APP_EXE"
if strings -a "$EXE" | grep -qE "$SRC|$HOME/|$CARGO_HOME"; then
  echo "build-machine path found in $EXE" >&2; exit 1
fi
EXE_SHA=$(sha256sum "$EXE" | cut -d' ' -f1)
echo "== $APP_NAME $VERSION  exe sha256 $EXE_SHA"

# ---- offline user guide (docs/guide/*.md -> HTML + images; Help › User Guide opens docs\index.html next to the exe)
DOCS_HTML="$PWD/target/guide-html"
rm -rf "$DOCS_HTML"
python3 scripts/docs_to_html.py docs/guide "$DOCS_HTML"

# ---- docs shipped with both: README (exe SHA filled in), LICENSE, COPYRIGHT, notices, user guide
python3 scripts/gen-third-party-notices.py "$DOC_DIR/THIRD-PARTY-NOTICES.txt"
python3 - "$DOC_DIR/README.txt" "$EXE_SHA" <<'PY'
import re, sys
p, sha = sys.argv[1:3]
s = open(p, encoding="utf-8").read()
s2 = re.sub(r"(SHA-256 \(Organimizer\.exe\)\n  )\S+", r"\g<1>" + sha, s)
assert "SHA-256 (Organimizer.exe)" in s2
open(p, "w", encoding="utf-8").write(s2)
PY
cp "$EXE" "$DOC_DIR/$APP_EXE"

# ---- portable zip (settings are created next to the exe on first start)
ZIP="dist/$APP_SHORT-v$VERSION-win64.zip"
rm -f "$ZIP"
python3 - "$ZIP" "$EXE" "$DOC_DIR" "$DOCS_HTML" <<'PY'
import sys, zipfile
z, exe, d, docs = sys.argv[1:5]
with zipfile.ZipFile(z, "w", zipfile.ZIP_DEFLATED) as f:
    f.write(exe, "Organimizer.exe")
    f.write(f"{d}/README.txt", "README.txt")
    f.write(f"{d}/THIRD-PARTY-NOTICES.txt", "THIRD-PARTY-NOTICES.txt")
    f.write("LICENSE", "LICENSE")
    f.write("COPYRIGHT", "COPYRIGHT")
    import os
    for root, _, files in sorted(os.walk(docs)):
        for n in sorted(files):
            p = os.path.join(root, n)
            f.write(p, "docs/" + os.path.relpath(p, docs).replace(os.sep, "/"))
PY

# ---- installer
command -v makensis >/dev/null || { echo "makensis not found (apt install nsis)" >&2; exit 1; }
SETUP="dist/$APP_SHORT-v$VERSION-setup.exe"
makensis -V2 -INPUTCHARSET UTF8 \
  -DAPP_NAME="$APP_NAME" -DAPP_SHORT="$APP_SHORT" -DINI_NAME="$INI_NAME" \
  -DLEGACY_NAME="$LEGACY_NAME" -DLEGACY_ID="$LEGACY_ID" -DLEGACY_DIRNAME="$LEGACY_DIRNAME" \
  -DLEGACY_EXE="$LEGACY_EXE" -DLEGACY_MARKER="$LEGACY_MARKER" -DLEGACY_INI="$LEGACY_INI" \
  -DAPP_ID="$APP_ID" -DAPP_DIRNAME="$APP_DIRNAME" -DAPP_EXE="$APP_EXE" \
  -DAPP_VERSION="$VERSION" -DVERSION4="$VERSION4" -DPUBLISHER="$PUBLISHER" -DMARKER="$MARKER" \
  -DPREV_APP_NAME="$PREV_APP_NAME" \
  -DICON="$SRC/assets/icon.ico" -DEXE_PATH="$SRC/$EXE" -DSRC_DIR="$SRC" -DDOC_DIR="$SRC/$DOC_DIR" \
  -DDOCS_DIR="$DOCS_HTML" \
  -DOUTFILE="$SRC/$SETUP" installer/installer.nsi

( cd dist && sha256sum "$(basename "$ZIP")" "$(basename "$SETUP")" > "$APP_SHORT-v$VERSION-SHA256SUMS.txt" \
  && sha256sum "v$VERSION/$APP_EXE" >> "$APP_SHORT-v$VERSION-SHA256SUMS.txt" )
cat "dist/$APP_SHORT-v$VERSION-SHA256SUMS.txt"
