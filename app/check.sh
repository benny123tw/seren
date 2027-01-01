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
once() {
  local run=$1
  {
    echo "window.SEREN_CHECK = { run: '$run', out: '$out', pics: '$pics', total: ${total:-$(($(images | wc -l) + 3))}, name: '${NAME:-look}', at: ${AT:-0.45}, finder: ${FINDER:-false}, big: ${BIG:-false}, albums: ${ALBUMS:-false}, desk: ${DESK:-false}, tidy: ${TIDY:-false} }"
    [ -z "$WIN" ] || echo "window.SEREN_OS = 'win'"
    [ -z "$THEME" ] || echo "{ const old = matchMedia.bind(window); window.matchMedia = (q) => (q.includes('color-scheme') ? { matches: '$THEME' === 'dark', addEventListener() {} } : old(q)) }"
    cat probe/check.js
  } > "$SEREN_SCRIPT"
  echo "── $run"
  local app=(src-tauri/target/debug/seren-next)
  [ "$run" != quiet ] || app+=(--quiet)
  "${app[@]}" | tee "$out/$run.txt"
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
