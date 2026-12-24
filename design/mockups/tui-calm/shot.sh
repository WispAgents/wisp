#!/bin/sh
# each *.html here -> *.png, with the system's Chrome, headless, four at a time
one() {
  f=$1; size=1460,900; case $f in narrow*) size=740,620 ;; esac
  rm -f "${f%.html}.png"
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new --hide-scrollbars --force-device-scale-factor=1.5 \
    --user-data-dir="${TMPDIR:-/tmp}/tui-calm-chrome-${f%.html}" --window-size=$size --screenshot="$PWD/${f%.html}.png" "file://$PWD/$f" 2>/dev/null &
  pid=$!; n=0
  while [ ! -s "${f%.html}.png" ] && [ $n -lt 40 ]; do sleep 0.5; n=$((n + 1)); done
  sleep 0.5; kill $pid 2>/dev/null
}
i=0
for f in *.html; do one "$f" & i=$((i + 1)); [ $((i % 4)) -eq 0 ] && wait; done
wait
