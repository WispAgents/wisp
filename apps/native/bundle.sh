#!/bin/sh
# Builds the macOS app: `apps/native/bundle.sh [folder]` leaves wisp.app there (default: this crate's target folder).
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
new=$(mktemp -d "$out/wisp-app.XXXXXX")
mkdir -p "$new/Contents/MacOS" "$new/Contents/Resources"
cp "$target/$kind/wisp-native" "$new/Contents/MacOS/wisp-native"
cp ../../desktop/src-tauri/icons/icon.icns "$new/Contents/Resources/icon.icns"
sed "s/@VERSION@/${version:?no version in Cargo.toml}/" assets/Info.plist > "$new/Contents/Info.plist"
chmod 755 "$new"
codesign --force --sign - "$new" 2>/dev/null
# made aside and swapped in whole: a running one keeps its own files
if [ -e "$app" ]; then rm -r "$app"; fi
mv "$new" "$app"
echo "$app"
