#!/bin/sh
# Builds Delve for one target and packs its download, into dist/.
#
#   scripts/package-release.sh [--bin PATH] [--out DIR] TARGET
#
# TARGET is one of:
#   x86_64-unknown-linux-gnu  delve-<version>-x86_64-linux.tar.gz: the
#                             program, share/delve.desktop, share/delve.svg,
#                             README.md, LICENSE, THIRD-PARTY-NOTICES.md, font licences and
#                             install.sh, in one folder named like the
#                             archive.
#   universal-apple-darwin    delve-<version>-macos-universal.zip: Delve.app,
#                             with LICENSE, THIRD-PARTY-NOTICES.md and font licences in its
#                             Resources, one program for Apple silicon and
#                             Intel (lipo
#                             over the aarch64-apple-darwin and
#                             x86_64-apple-darwin builds). macOS only: it
#                             uses lipo, sips, iconutil, codesign and ditto.
#
# <version> is `version` under [package] in Cargo.toml. Each build is
# `$CARGO build --release --locked --target ...` (CARGO defaults to
# cargo). --bin packs a program already built instead, and --out writes
# the archive somewhere other than dist/. The last line printed is the
# archive's path. .github/workflows/release.yml runs it on a version tag.
set -eu

ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
CARGO="${CARGO:-cargo}"
BIN=""
OUT="$ROOT/dist"
while [ $# -gt 0 ]; do
  case "$1" in
    --bin) BIN="${2:?package-release: --bin needs a path}"; shift 2 ;;
    --out) OUT="${2:?package-release: --out needs a folder}"; shift 2 ;;
    -*) echo "package-release: unknown option $1 (--bin PATH, --out DIR)" >&2; exit 2 ;;
    *) break ;;
  esac
done
if [ $# -ne 1 ]; then
  echo "usage: scripts/package-release.sh [--bin PATH] [--out DIR] TARGET" >&2
  exit 2
fi
TARGET="$1"

VERSION="$(sed -n '/^\[package\]/,/^\[/s/^version *= *"\(.*\)"/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
if [ -z "$VERSION" ]; then
  echo "package-release: no version under [package] in Cargo.toml" >&2
  exit 1
fi

mkdir -p "$OUT"
copy_notices() {
  cp "$ROOT/LICENSE" "$ROOT/THIRD-PARTY-NOTICES.md" "$ROOT"/share/fonts/*-OFL.txt "$1/"
  chmod 644 "$1/LICENSE" "$1/THIRD-PARTY-NOTICES.md" "$1"/*-OFL.txt
}
OUT="$(CDPATH= cd -- "$OUT" && pwd)"
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/delve-release.XXXXXX")"
trap 'rm -r "$STAGE"' EXIT

# build TARGET: the release build for TARGET (cargo's output on stderr),
# then prints the program's path.
build() {
  (cd "$ROOT" && "$CARGO" build --release --locked --target "$1" >&2)
  printf '%s\n' "$ROOT/target/$1/release/delve"
}

case "$TARGET" in
  x86_64-unknown-linux-gnu)
    [ -n "$BIN" ] || BIN="$(build "$TARGET")"
    NAME="delve-$VERSION-x86_64-linux"
    DIR="$STAGE/$NAME"
    mkdir -p "$DIR/share"
    cp "$BIN" "$DIR/delve"
    cp "$ROOT/share/delve.desktop" "$ROOT/share/delve.svg" "$DIR/share/"
    cp "$ROOT/README.md" "$DIR/"
    copy_notices "$DIR"
    cp "$ROOT/share/linux/install.sh" "$DIR/install.sh"
    chmod 755 "$DIR/delve" "$DIR/install.sh"
    chmod 644 "$DIR/share/delve.desktop" "$DIR/share/delve.svg" "$DIR/README.md"
    ARCHIVE="$OUT/delve-$VERSION-x86_64-linux.tar.gz"
    # Owned by root in the archive, not by whoever packed it.
    tar -C "$STAGE" --owner=0 --group=0 --numeric-owner -czf "$ARCHIVE" "$NAME"
    ;;
  universal-apple-darwin)
    if [ -z "$BIN" ]; then
      arm="$(build aarch64-apple-darwin)"
      intel="$(build x86_64-apple-darwin)"
      BIN="$STAGE/delve-universal"
      lipo -create -output "$BIN" "$arm" "$intel"
    fi
    APP="$STAGE/Delve.app"
    mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
    cp "$BIN" "$APP/Contents/MacOS/delve"
    chmod 755 "$APP/Contents/MacOS/delve"
    # The licence and the third-party notices (Lucide's ISC notice asks
    # to travel with every copy), before codesign seals the bundle.
    copy_notices "$APP/Contents/Resources"
    sed "s/@VERSION@/$VERSION/g" "$ROOT/share/macos/Info.plist" > "$APP/Contents/Info.plist"
    # The icon: share/delve.svg drawn at every size iconutil wants.
    ICONSET="$STAGE/delve.iconset"
    mkdir -p "$ICONSET"
    sips -s format png -z 1024 1024 "$ROOT/share/delve.svg" --out "$STAGE/delve-1024.png" >/dev/null
    for size in 16 32 128 256 512; do
      sips -z "$size" "$size" "$STAGE/delve-1024.png" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
      double=$((size * 2))
      sips -z "$double" "$double" "$STAGE/delve-1024.png" --out "$ICONSET/icon_${size}x${size}@2x.png" >/dev/null
    done
    iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/delve.icns"
    # Signed ad hoc (no Apple account), so the bundle holds together and
    # macOS offers to open it rather than calling it damaged. It is still
    # not signed by a known developer: the README says how to open it.
    codesign --force --deep --sign - "$APP"
    ARCHIVE="$OUT/delve-$VERSION-macos-universal.zip"
    rm -f "$ARCHIVE"
    # ditto zips the bundle as Finder would (no ._ files).
    ditto -c -k --keepParent "$APP" "$ARCHIVE"
    ;;
  *)
    echo "package-release: unknown target $TARGET (x86_64-unknown-linux-gnu or universal-apple-darwin)" >&2
    exit 2
    ;;
esac

echo "$ARCHIVE"
