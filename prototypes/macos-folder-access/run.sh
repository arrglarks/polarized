#!/bin/bash
# PROTOTYPE for #533, throwaway. Run it in Terminal: ./run.sh
# Checks what macOS lets an ad-hoc signed app read in ~/Documents, with and
# without choosing the folder in the open panel, and across an update.
# ./run.sh 4 does only steps 4 to 6 and adds them to results.tsv.
# Everything it makes is removed at the end, except results.tsv.
set -euo pipefail
cd "$(dirname "$0")"

RUN=$(date +%H%M%S)
TEST="${TEST_PARENT:-$HOME/Documents}/PolarizedAccessTest-$RUN"   # TEST_PARENT, AUTO: only for trying the script
LOGS="$TEST/logs"
BUILD="$PWD/build"
OUT="$PWD/results.tsv"
AUTO="${AUTO:-}"
FROM="${1:-1}"
KINDS="panel direct"; [ "$FROM" = 1 ] || KINDS=direct
ID=io.github.arrglarks.polarized.accesstest$RUN   # new every run, so macOS remembers nothing about it

cleanup() {
  for kind in panel direct; do
    tccutil reset SystemPolicyDocumentsFolder "$ID.$kind" >/dev/null 2>&1 || true
  done
  rm -rf "$BUILD"
  case "$TEST" in */PolarizedAccessTest-"$RUN") rm -rf "$TEST" ;; esac
}
trap cleanup EXIT

say() { printf '\n\033[1m%s\033[0m\n' "$*"; }
pause() { [ -n "$AUTO" ] || read -r -p "Press Return to go on. " _; }
prompted() {
  local a=n
  if [ -z "$AUTO" ]; then
    while read -r -p "Did macOS ask for permission to the Documents folder? [y/n] " a; do
      case "$a" in y|n) break ;; esac
    done
  fi
  printf '%s\t%s\tpermission prompt shown\t%s\t\n' "$1" "$2" "$a" >> "$OUT"
}

build() { # kind version
  local kind=$1 version=$2 app="$BUILD/$2/Access test $1.app"
  mkdir -p "$app/Contents/MacOS" "$BUILD/src"
  echo "let buildName = \"$kind v$version\"" > "$BUILD/src/version.swift"
  swiftc -O main.swift "$BUILD/src/version.swift" -o "$app/Contents/MacOS/accesstest"
  cat > "$app/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$ID.$kind</string>
<key>CFBundleName</key><string>Access test $kind</string>
<key>CFBundleExecutable</key><string>accesstest</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSUIElement</key><true/>
</dict></plist>
P
  codesign --force --sign - --options runtime "$app" 2>/dev/null   # as Polarized's releases are
  printf 'signature\t%s v%s\t%s\t\t\n' "$kind" "$version" \
    "$(codesign -dvvv "$app" 2>&1 | grep '^CDHash=')" >> "$OUT"
}
install() { # kind version: replaces the app in the same place, as an update does
  local name="Access test $1.app"
  mkdir -p "$BUILD/installed"
  rm -rf "$BUILD/installed/$name"
  cp -R "$BUILD/$2/$name" "$BUILD/installed/$name"
}
launch() { # kind step [flags]: through `open`, or Terminal's own permission would count
  local kind=$1 step=$2; shift 2
  open -n -W "$BUILD/installed/Access test $kind.app" --args \
    --folder "$LOGS" --out "$OUT" --step "$step" "$@" 2>/dev/null || true   # fails if the app quits first
  if ! grep -q "^$step"$'\t' "$OUT"; then echo "The test app reported nothing. Stopping."; exit 1; fi
  grep "^$step"$'\t' "$OUT" | cut -f3- | sed 's/^/    /'
}

say "Building the test apps"
printf 'macOS\t%s\t%s\t\t\n' "$(sw_vers -productVersion)" "$(uname -m)" > "$OUT.head"
if [ "$FROM" = 1 ]; then : > "$OUT"; elif [ -f "$OUT" ]; then grep -vE '^[456]-' "$OUT" > "$OUT.old" || true; mv "$OUT.old" "$OUT"; fi
cat "$OUT.head" >> "$OUT"; rm "$OUT.head"
for kind in $KINDS; do for v in 1 2; do build $kind $v; done; done

say "Making a test folder: $LOGS"
echo "macOS may ask whether Terminal can use Documents. Allow it: that is only for this script."
mkdir -p "$LOGS/Chatlogs" "$LOGS/Gamelogs"
echo "written before" > "$LOGS/Chatlogs/old.txt"
pause

if [ "$FROM" = 1 ]; then
say "1 of 6. Choosing the folder"
echo "A window opens in $(basename "$TEST"). Select \"logs\" and click Open."
echo "If macOS asks for permission as well, click DON'T ALLOW, here and in steps 2 and 3."
pause
install panel 1
for try in 1 2 3; do
  launch panel "1.$try-choose" --panel ${AUTO:+--cancel-after 1}
  if grep -q "^1.$try-choose.*choose folder"$'\t'ok "$OUT"; then break; fi
  [ -z "$AUTO" ] || break
  [ "$try" -lt 3 ] || { echo "Stopping: the folder wasn't chosen."; exit 1; }
  echo "That wasn't the \"logs\" folder. Try again."
done
prompted 1-choose "panel v1"

say "2 of 6. Same app, started again, with a file made since"
echo "No window opens in this step: the app reads the files in the background and quits."
echo "Click DON'T ALLOW if macOS asks."
echo "written after" > "$LOGS/Chatlogs/new.txt"
pause
launch panel 2-restart --new
prompted 2-restart "panel v1"

say "3 of 6. The app updated"
echo "No window opens in this step: the app reads the files in the background and quits."
echo "Click DON'T ALLOW if macOS asks."
pause
install panel 2
launch panel 3-update --new
prompted 3-update "panel v2"
fi

say "4 of 6. Another app, reading the folder without choosing it"
echo "No window opens from here on, except a permission prompt if macOS shows one."
echo "If it does, click ALLOW."
echo "written after" > "$LOGS/Chatlogs/new.txt"
pause
install direct 1
launch direct 4-direct --new
prompted 4-direct "direct v1"

say "5 of 6. Same app, started again (no window)"
pause
launch direct 5-restart --new
prompted 5-restart "direct v1"

say "6 of 6. That app updated (no window)"
echo "Click ALLOW if macOS asks."
pause
install direct 2
launch direct 6-update --new
prompted 6-update "direct v2"

say "Done. Results, also in $OUT:"
column -t -s $'\t' "$OUT"
