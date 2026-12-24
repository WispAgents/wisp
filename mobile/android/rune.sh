#!/usr/bin/env bash
# Puts wisp's native app (apps/native) where Gradle looks for it: app/rune/java, Rune's own Kotlin host from the pinned
# revision, and app/rune/jniLibs, the app's library per ABI. Run it before Gradle; neither is in git.
#   rune.sh [arm64-v8a|x86_64|all] [--debug]
set -euo pipefail
# a phone downloads it: the whole program is optimised as one, which is slower to build and a good part smaller
export CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
here=$(cd "$(dirname "$0")" && pwd)
phone="$here/../../apps/native/phone"
abis=${1:-all}; shift || true
[ "$abis" = all ] && abis="arm64-v8a x86_64"
profile=release; [ "${1:-}" = --debug ] && profile=debug

sdk=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}
ndk=${ANDROID_NDK_HOME:-$(ls -d "$sdk"/ndk/* 2>/dev/null | sort -V | tail -1)}
[ -d "$ndk" ] || { echo "No Android NDK: install one with sdkmanager 'ndk;28.2.13676358'" >&2; exit 1; }
bin=$(echo "$ndk"/toolchains/llvm/prebuilt/*/bin)

cd "$phone"
read -r rune target < <(cargo metadata --format-version 1 | python3 -c '
import json, sys, os
m = json.load(sys.stdin)
print(next(os.path.dirname(p["manifest_path"]) for p in m["packages"] if p["name"] == "rune"), m["target_directory"])')

out="$here/app/rune"
rm -rf "$out"
mkdir -p "$out"
cp -R "$rune/android/src/main/java" "$out/java"

for abi in $abis; do
  case "$abi" in
    arm64-v8a) t=aarch64-linux-android ;;
    x86_64) t=x86_64-linux-android ;;
    *) echo "unknown ABI: $abi" >&2; exit 2 ;;
  esac
  up=$(echo "$t" | tr 'a-z-' 'A-Z_') low=$(echo "$t" | tr - _)
  # 16 KB pages: Play asks it of every app for Android 15 and on. NDK 28 does it by itself, an older one when told
  env "CARGO_TARGET_${up}_LINKER=$bin/${t}26-clang" "CC_$low=$bin/${t}26-clang" "CXX_$low=$bin/${t}26-clang++" "AR_$low=$bin/llvm-ar" \
    "CARGO_TARGET_${up}_RUSTFLAGS=-Clink-arg=-Wl,-z,max-page-size=16384" \
    cargo build --lib --target "$t" $([ "$profile" = release ] && echo --release)
  mkdir -p "$out/jniLibs/$abi"
  "$bin/llvm-strip" --strip-unneeded -o "$out/jniLibs/$abi/libwisp_phone.so" "$target/$t/$profile/libwisp_phone.so"
done
ls -l "$out"/jniLibs/*/
