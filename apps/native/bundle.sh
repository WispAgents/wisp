#!/bin/sh
# Builds the macOS app: `apps/native/bundle.sh [folder]` leaves wisp.app there (default: this crate's target folder).
# It holds the wisp it runs and that one's web pages, so nothing else has to be installed. WISP_BIN and WISP_WEB_DIR take
# ones made elsewhere, as desktop/scripts/package.mjs does; else both are built here (`npm install` first, for the pages).
# PROFILE=dev makes a debug one. Signed for this computer only; a release needs a Developer ID.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
cd "$here"
profile=${PROFILE:-release}
cargo build --profile "$profile"
target=${CARGO_TARGET_DIR:-$here/target}
kind=$profile
[ "$kind" = dev ] && kind=debug
out=${1:-$target}
app="$out/wisp.app"
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' ../../Cargo.toml)
wisp=${WISP_BIN:-}
if [ -z "$wisp" ]; then
  (cd ../.. && cargo build --release -p wisp --bin wisp)
  wisp=${CARGO_TARGET_DIR:-../../target}/release/wisp
fi
web=${WISP_WEB_DIR:-}
if [ -z "$web" ]; then
  (cd ../.. && npm run build)
  web=../../apps/web/dist
fi
[ -f "$web/index.html" ] || { echo "No web build in $web" >&2; exit 1; }
new=$(mktemp -d "$out/wisp-app.XXXXXX")
mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources/app"
cp "$target/$kind/wisp-native" "$new/Contents/MacOS/wisp-native"
cp ../../desktop/src-tauri/icons/icon.icns "$new/Contents/Resources/icon.icns"
cp "$wisp" "$new/Contents/Resources/app/wisp"
cp -R "$web" "$new/Contents/Resources/app/web"
sed "s/@VERSION@/${version:?no version in Cargo.toml}/" assets/Info.plist > "$new/Contents/Info.plist"
chmod 755 "$new"
codesign --force --sign - "$new/Contents/Resources/app/wisp" 2>/dev/null
codesign --force --sign - "$new" 2>/dev/null
# made aside and swapped in whole: a running one keeps its own files
if [ -e "$app" ]; then rm -r "$app"; fi
mv "$new" "$app"
echo "$app"
