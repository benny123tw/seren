#!/bin/bash
# Walks through the photo wall in a real window, macOS only. A fake desktop and a temporary library, so the real wallpaper and library are untouched.
#
#   ./check.sh PICTURES tour     every action once, checked and screenshotted at each step (needs about a thousand JPEGs)
#   ./check.sh PICTURES detail   big picture view and crop. Run tour with the same OUT first
#   ./check.sh PICTURES try      try-on, restore, keep, and quitting mid try-on. Run tour first too; can be written tour detail try
#   ./check.sh PICTURES stuck    the try-on panel cannot read its data and has to restore itself. Run after tour; misjudges if an album is rotating
#   ./check.sh PICTURES albums   every album action. Run tour first too
#   ./check.sh PICTURES turn     a rotation missed while closed is made up on open. Run after albums
#   ./check.sh PICTURES desk     every action on the desktop page. Run tour first too
#   ./check.sh PICTURES tray     really clicks the menu bar icon and walks through the popover. Run tour first too; deletes the test albums
#   ./check.sh PICTURES tidy     every action on the tidy page. Makes its own pictures and library, fake trash; files in PICTURES are untouched
#   ./check.sh PICTURES prefs    every setting, then open at login and the Windows settings page. Makes its own pictures and library; start at login is not really changed
#   ./check.sh PICTURES menu     the context menu, trashing from the library, copying, and the global shortcut. Makes its own pictures and library, fake trash and clipboard
#   ./check.sh PICTURES film     videos: dragged in, on the wall, hung, copied and trashed. Makes its own pictures, videos and library; needs ffmpeg
#   ./check.sh PICTURES play     videos playing behind the icons, but in windows outside every real screen. Makes its own videos and library; needs ffmpeg
#   ./check.sh PICTURES update   the app updates itself, from a server on this Mac. Builds two versions of it with a name of their own, which takes minutes; BUNDLES keeps them for the next time
#   ./check.sh PICTURES full    try-on while the main window is full screen; switches Spaces
#   ./check.sh PICTURES speed    measures how smooth scrolling and resizing are. Run tour first too, and compile nothing else meanwhile
#   ./check.sh PICTURES look     screenshots only. NAME is the file name, WIN=1 shows the Windows look, THEME=dark or light, FINDER=true opens search, BIG=true opens the big picture view, ALBUMS=true shows albums, DESK=true the desktop page, TIDY=true the tidy page (run tidy with the same OUT first)
#
# Screenshots and the temporary library go in OUT, or a new temporary folder. The window stays on top and closes itself when done.
# Build first: pnpm build && (cd src-tauri && cargo build --features probe,tauri/custom-protocol)
set -eo pipefail
cd "$(dirname "$0")"
pics=$(cd "$1" && pwd)
shift
out=${OUT:-$(mktemp -d)}
# A folder that may not be read is no reason to stop
images() { { find "$pics" -type f \( -iname '*.jpg' -o -iname '*.png' -o -iname '*.heic' \) || true; } | sort; }
if [ ! -d "$out/wallpapers" ]; then
  mkdir -p "$out/wallpapers"
  n=0
  images | sed -n '3p;14p;27p;40p' | while read -r f; do
    n=$((n + 1))
    cp "$f" "$out/wallpapers/$n.${f##*.}"
  done
fi
export SEREN_SCRIPT="$out/script.js"
SEREN_FAKE=$(find "$out/wallpapers" -type f | sort | head -3 | paste -sd: -)
export SEREN_FAKE
draw() {
  local to="$out/${4:-tidy}/$3"
  mkdir -p "$(dirname "$to")"
  sips -s format jpeg --resampleWidth "$2" "$1" --out "$to" > /dev/null
}
# Two groups of two versions, one of three, five that are too small, two that will be moved away, and a drive that will be unplugged.
# The 夜 pair keeps a Chinese name on purpose, to test non-English paths.
stock() {
  local pic=()
  while read -r f; do pic+=("$f"); done < <(images | awk 'NR % 41 == 7' | head -13)
  draw "${pic[0]}" 3840 pictures/mountain.jpg
  draw "${pic[0]}" 1280 'pictures/mountain (1).jpg'
  draw "${pic[0]}" 700 downloads/IMG_2204.jpg
  draw "${pic[1]}" 3840 pictures/lake.jpg
  draw "${pic[1]}" 1600 downloads/lake-aerial.jpg
  draw "${pic[2]}" 3840 pictures/夜.jpg
  draw "${pic[2]}" 960 downloads/夜-small.jpg
  for n in 1 2 3 4 5; do draw "${pic[$((n + 2))]}" $((560 + n * 110)) "pictures/small$n.jpg"; done
  for n in 1 2; do draw "${pic[$((n + 7))]}" 3840 "pictures/gone$n.jpg"; done
  for n in 1 2 3; do draw "${pic[$((n + 9))]}" 3840 "external/wallpapers/trip$n.jpg"; done
}
furnish() {
  local pic=()
  while read -r f; do pic+=("$f"); done < <(images | awk 'NR % 37 == 5' | head -13)
  for n in 1 2 3 4 5 6; do draw "${pic[$n]}" 3000 "wallpapers/$n.jpg" prefs; done
  for n in 1 2; do draw "${pic[$((n + 6))]}" 2800 "downloads/wide$n.jpg" prefs; done
  for n in 1 2 3; do draw "${pic[$((n + 8))]}" 900 "downloads/narrow$n.jpg" prefs; done
  for n in 0 12; do draw "${pic[$n]}" 2000 "new/$n.jpg" prefs; done
}
# Trashing moves files, so these are copies.
spare() {
  local n=0
  while read -r f; do
    n=$((n + 1))
    draw "$f" 2400 "$n.jpg" menu
  done < <(images | awk 'NR % 53 == 9' | head -8)
}
# A still picture is enough for a video, and a frame a second keeps twelve minutes small
roll() {
  ffmpeg -v error -loop 1 -framerate "$4" -t "$3" -i "$1" -vf "scale=$5:force_original_aspect_ratio=increase,crop=$5,setsar=1,format=yuv420p" -c:v libx264 -preset ultrafast "$out/film/$2.mp4" < /dev/null
}
reel() {
  local pic=()
  while read -r f; do pic+=("$f"); done < <(images | awk 'NR % 43 == 11' | head -12)
  for n in 1 2 3 4 5 6 7 8; do draw "${pic[$n]}" 2400 "$n.jpg" film; done
  roll "${pic[0]}" short 3 30 1920:1080
  roll "${pic[9]}" long 754 1 3840:2160
  roll "${pic[10]}" tall 4 30 1080:1920
  echo 'not a video' > "$out/film/broken.mp4"
}
# Moving pictures, or nobody could tell that they play
spin() {
  ffmpeg -v error -f lavfi -i "$2=size=$3:rate=30:duration=$4" -vf "setsar=1,format=yuv420p" -c:v libx264 -preset ultrafast -g 30 -movflags +faststart "$out/$1.mp4" < /dev/null
}
studio() {
  mkdir "$out/play" "$out/raw"
  spin play/one testsrc2 1920x1080 20
  spin play/two testsrc 1280x720 20
  spin play/tall testsrc2 1080x1920 20
  spin raw/short testsrc2 1280x720 1
  spin raw/whole testsrc2 640x360 8
  ffmpeg -v error -itsoffset 0.5 -i "$out/raw/short.mp4" -c copy "$out/play/late.mp4" < /dev/null
  # The index at its front still promises eight seconds
  head -c $(($(stat -f %z "$out/raw/whole.mp4") / 4)) "$out/raw/whole.mp4" > "$out/play/torn.mp4"
}
# Signed with a key made on the spot, which has nothing to do with the real one
publish() {
  local to=$out/update/feed/$1 from=$2 as=$3 says=$4
  mkdir -p "$to"
  (cd "$from" && COPYFILE_DISABLE=1 tar --no-xattrs -czf "$to/Seren_${as}_aarch64.app.tar.gz" 'Seren Check.app')
  echo 'not an installer' > "$to/Seren_${as}_x64-setup.exe"
  for f in "$to"/Seren_*; do pnpm -s tauri signer sign -f "$out/update/key" -p '' --app-version "$as" "$f" > /dev/null 2>&1; done
  node latest.mjs "$to" "$as" "http://127.0.0.1:$port/$1" "$(cat "$out/update/key.pub")"
  [ "$as" = "$says" ] || sed -i '' "s/\"version\": \"$as\"/\"version\": \"$says\"/" "$to/latest.json"
}
bundles() {
  for v in 0.0.1 0.0.2; do
    [ -d "$1/$v/Seren Check.app" ] && continue
    echo "── building $v"
    pnpm -s tauri build --debug --bundles app --features probe --config "{\"version\":\"$v\",\"productName\":\"Seren Check\",\"identifier\":\"studio.benny.seren.check\"}" > "$out/build-$v.txt" 2>&1 || { tail -20 "$out/build-$v.txt"; exit 1; }
    mkdir -p "$1/$v"
    mv 'src-tauri/target/debug/bundle/macos/Seren Check.app' "$1/$v/"
  done
}
# After an update the system opens the app, without our variables, so a bundle reads them from a file next to it
told() {
  local at=$1 feed=$2
  for v in SEREN_FAKE SEREN_LIBRARY SEREN_SCRIPT; do echo "$v=${!v}"; done > "$at/Seren Check.env"
  echo "SEREN_LOG=$out/update.txt
SEREN_FEED=http://127.0.0.1:$port/$feed/latest.json
SEREN_FEED_KEY=$(cat "$out/update/key.pub")" >> "$at/Seren Check.env"
}
once() {
  local run=$1
  {
    echo "window.SEREN_CHECK = { run: '$run', out: '$out', pics: '$pics', total: ${total:-$(($(images | wc -l) + 3))}, name: '${NAME:-look}', look: '${THEME:-light}', at: ${AT:-0.45}, finder: ${FINDER:-false}, big: ${BIG:-false}, albums: ${ALBUMS:-false}, desk: ${DESK:-false}, tidy: ${TIDY:-false} }"
    [ -z "$WIN" ] || echo "window.SEREN_OS = 'win'"
    [ -z "$THEME" ] || echo "{ const old = matchMedia.bind(window); window.matchMedia = (q) => (q.includes('color-scheme') ? { matches: '$THEME' === 'dark', addEventListener() {} } : old(q)) }"
    cat probe/check.js
  } > "$SEREN_SCRIPT"
  echo "── $run"
  local app=("${APP:-src-tauri/target/debug/seren-next}")
  [ "$run" != quiet ] || app+=(--quiet)
  if [ "${APP:-}" = opened ]; then
    open -n -g "$out/update/app/Seren Check.app"
    for _ in $(seq 180); do grep -qE '^(done|FAIL)' "$out/$run.txt" && break; sleep 0.5; done
    cat "$out/$run.txt"
    grep -q '^done' "$out/$run.txt" || { pkill -f "$out/update/app/Seren Check.app"; echo "FAIL it did not come back"; exit 1; }
  else
    "${app[@]}" | tee "$out/$run.txt"
  fi
  # The exit code only counts the failures of the window that quits
  if grep -q '^FAIL' "$out/$run.txt"; then exit 1; fi
}
for run in "${@:-tour}"; do
  export SEREN_LIBRARY="$out/library"
  [ "$run" != tidy ] && [ -z "$TIDY" ] || export SEREN_LIBRARY="$out/tidy-library"
  if [ "$run" = tidy ] && [ ! -d "$out/tidy" ]; then
    stock
    total=20 once stock
    mkdir "$out/tidy/moved"
    mv "$out/tidy/pictures/gone1.jpg" "$out/tidy/pictures/gone2.jpg" "$out/tidy/moved"
    mv "$out/tidy/external" "$out/tidy/unplugged-drive"
  fi
  if [ "$run" = prefs ]; then
    export SEREN_LIBRARY="$out/prefs-library"
    [ ! -d "$SEREN_LIBRARY" ] || { echo "prefs needs a new OUT"; exit 1; }
    furnish
    total=14 once prefs
    plutil -lint -s "$out/prefs-library.login/"*.plist && echo "ok   the system can read the start at login file" || { echo "FAIL the start at login file is wrong"; exit 1; }
    mv "$out/prefs/downloads" "$out/prefs/moved-away"
    once quiet
    mv "$out/prefs/moved-away" "$out/prefs/downloads"
    WIN=1 once page
    continue
  fi
  if [ "$run" = menu ]; then
    export SEREN_LIBRARY="$out/menu-library"
    [ ! -d "$SEREN_LIBRARY" ] || { echo "menu needs a new OUT"; exit 1; }
    spare
    total=11 once menu
    [ "$(find "$out/menu" -type f | wc -l | tr -d ' ')" = 8 ] && echo "ok   every trashed file is back in place after undo" || { echo "FAIL some files did not come back"; exit 1; }
    grep -q '^2400 x [0-9]*, [0-9]* bytes$' "$out/menu-library.clip" && echo "ok   the whole picture was copied: $(cat "$out/menu-library.clip")" || { echo "FAIL the picture was not copied"; exit 1; }
    continue
  fi
  if [ "$run" = film ]; then
    export SEREN_LIBRARY="$out/film-library"
    [ ! -d "$SEREN_LIBRARY" ] || { echo "film needs a new OUT"; exit 1; }
    reel
    total=14 once film
    [ "$(find "$out/film" -type f | wc -l | tr -d ' ')" = 12 ] && echo "ok   the trashed video is back in place after undo" || { echo "FAIL a file did not come back"; exit 1; }
    grep -q '^3840 x 2160, ' "$out/film-library.clip" && echo "ok   its first frame was copied: $(cat "$out/film-library.clip")" || { echo "FAIL the first frame was not copied"; exit 1; }
    continue
  fi
  if [ "$run" = play ]; then
    export SEREN_LIBRARY="$out/play-library"
    [ ! -d "$SEREN_LIBRARY" ] || { echo "play needs a new OUT"; exit 1; }
    studio
    once play
    continue
  fi
  if [ "$run" = update ]; then
    export SEREN_LIBRARY="$out/update-library"
    [ ! -d "$SEREN_LIBRARY" ] || { echo "update needs a new OUT"; exit 1; }
    mkdir -p "$out/update/app" "$out/update/image"
    made=${BUNDLES:-$out/update/bundles}
    bundles "$made"
    images | awk 'NR % 31 == 3' | head -4 | while read -r f; do draw "$f" 1600 "$(basename "$f" | tr ' ' _).jpg" update/pictures; done
    pnpm -s tauri signer generate --ci -w "$out/update/key" > /dev/null 2>&1
    port=$((20000 + RANDOM % 20000))
    publish good "$made/0.0.2" 0.0.2 0.0.2
    publish older "$made/0.0.1" 0.0.1 0.0.3
    publish altered "$made/0.0.2" 0.0.2 0.0.2
    printf x | dd of="$out/update/feed/altered/Seren_0.0.2_aarch64.app.tar.gz" bs=1 seek=5000000 conv=notrunc 2> /dev/null
    python3 -m http.server "$port" --bind 127.0.0.1 --directory "$out/update/feed" > "$out/update/server.txt" 2>&1 &
    server=$!
    trap 'kill $server' EXIT
    here="$out/update/app"
    ditto "$made/0.0.1/Seren Check.app" "$here/Seren Check.app"
    export APP="$here/Seren Check.app/Contents/MacOS/Seren" total=7
    told "$here" nowhere && sed -i '' "s/:$port/:1/" "$here/Seren Check.env" && NAME=offline once update
    told "$here" altered && NAME=altered once update
    told "$here" older && NAME=older WIN=1 once update
    ditto "$here/Seren Check.app" "$out/update/image/Seren Check.app"
    told "$out/update/image" good
    hdiutil create -quiet -srcfolder "$out/update/image" -format UDRO "$out/update/image.dmg"
    hdiutil attach -quiet -nobrowse -readonly -mountpoint "$out/update/disk" "$out/update/image.dmg"
    APP="$out/update/disk/Seren Check.app/Contents/MacOS/Seren" NAME=image once update || { hdiutil detach -quiet "$out/update/disk"; exit 1; }
    hdiutil detach -quiet "$out/update/disk"
    told "$here" good
    : > "$out/update.txt"
    APP=opened NAME=good THEME=${THEME:-dark} once update
    log="$out/update.txt"
    [ "$(plutil -extract CFBundleShortVersionString raw "$here/Seren Check.app/Contents/Info.plist")" = 0.0.2 ] && codesign --verify --deep --strict "$here/Seren Check.app" && echo "ok   the app was replaced and its signature is valid" || { echo "FAIL the app was not replaced"; exit 1; }
    last=$(sed '/opened again/,$d' "$log" | grep 'display 1 shows' | tail -1)
    [ "${last##* }" = "${SEREN_FAKE%%:*}" ] && echo "ok   the wallpaper was put back before the update" || { echo "FAIL the try-on was left on the desktop: $last"; exit 1; }
    unset APP total
    kill "$server"
    trap - EXIT
    continue
  fi
  [ "$run" != turn ] || sqlite3 "$SEREN_LIBRARY/library.sqlite" 'UPDATE album SET turned = turned - 7200000'
  once "$run"
  if [ "$run" = tidy ]; then
    [ "$(find "$out/tidy" -type f -name '*.jpg' | wc -l | tr -d ' ')" = 17 ] && echo "ok   every file is back in place after undo" || { echo "FAIL some files did not come back"; exit 1; }
  fi
  if [ "$run" = try ]; then
    [ ! -e "$out/library/trying.json" ] && echo "ok   quitting restores the original wallpaper" || { echo "FAIL quitting did not restore the original wallpaper"; exit 1; }
  fi
done
echo "screenshots are in $out"
