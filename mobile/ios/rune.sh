#!/usr/bin/env bash
# Puts wisp's native app (apps/native) where the Xcode project looks for it: mobile/ios/RuneView, Rune's own Swift host
# from the pinned revision with the app's library beside it. Run it before Xcode; it isn't in git.
#   rune.sh [sim|device|all] [--debug]
set -euo pipefail
# a phone downloads it: the whole program is optimised as one, which is slower to build and a good part smaller
export CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
here=$(cd "$(dirname "$0")" && pwd)
native="$here/../../apps/native"
kind=${1:-all}; shift || true
rune=$(cd "$native" && cargo metadata --format-version 1 | python3 -c '
import json, sys, os
print(next(os.path.dirname(p["manifest_path"]) for p in json.load(sys.stdin)["packages"] if p["name"] == "rune"))')
rune=$(cd "$rune/../.." && pwd)
rm -rf "$here/RuneView"
cp -R "$rune/ios/RuneView" "$here/RuneView"
"$rune/scripts/ios-lib" --manifest-path "$native/phone/Cargo.toml" -p wisp-phone --name RuneView --target "$kind" --out "$here/RuneView/RuneView.xcframework" "$@"
# Swift's package tool keeps what a manifest said the last time it read the same words, and this one says whether the
# library is there: new words each time
echo "// $(date +%s)" >> "$here/RuneView/Package.swift"
