#!/bin/bash
# 在真的視窗裡自動走一遍圖牆，只有 mac 能跑。用假的桌面和暫時的圖庫，不會動到真的桌布和圖庫。
#
#   ./check.sh 圖片資料夾 tour     每個操作走一遍，每步檢查並截圖（圖片要一千張左右的 JPEG）
#   ./check.sh 圖片資料夾 detail   看大圖和調裁切。要先用同一個 OUT 跑過 tour
#   ./check.sh 圖片資料夾 try      試看、還原、留下，還有試到一半就結束。也要先跑過 tour，可以寫成 tour detail try
#   ./check.sh 圖片資料夾 stuck    試看的面板讀不到資料，要自己還原。要接在 tour 後面，有合輯在輪播就會誤判
#   ./check.sh 圖片資料夾 albums   合輯的每個操作。也要先跑過 tour
#   ./check.sh 圖片資料夾 turn     沒開著時錯過的輪播，打開就補換。要接在 albums 後面
#   ./check.sh 圖片資料夾 desk     桌面頁的每個操作。也要先跑過 tour
#   ./check.sh 圖片資料夾 tidy     整理頁的每個操作。自己準備圖和另一個圖庫，用假的垃圾桶，圖片資料夾裡的檔案不會動到
#   ./check.sh 圖片資料夾 full     主視窗全螢幕時試看，會切換空間
#   ./check.sh 圖片資料夾 speed   量捲動和換大小順不順。也要先跑過 tour，而且同時不要編譯別的東西
#   ./check.sh 圖片資料夾 look     只截圖。NAME 是檔名，WIN=1 看 Windows 的樣子，THEME=dark 或 light，FINDER=true 打開找圖，BIG=true 打開大圖，ALBUMS=true 看合輯，DESK=true 看桌面，TIDY=true 看整理（要先用同一個 OUT 跑過 tidy）
#
# 截圖和暫時的圖庫放在 OUT，沒給就開一個暫存資料夾。視窗會蓋在最上面，跑完自己關。
# 先編譯：pnpm build && (cd src-tauri && cargo build --features probe,tauri/custom-protocol)
set -e
cd "$(dirname "$0")"
pics=$(cd "$1" && pwd)
shift
out=${OUT:-$(mktemp -d)}
images() { find "$pics" -type f \( -iname '*.jpg' -o -iname '*.png' -o -iname '*.heic' \) | sort; }
if [ ! -d "$out/桌布" ]; then
  mkdir -p "$out/桌布"
  n=0
  images | sed -n '3p;14p;27p;40p' | while read -r f; do
    n=$((n + 1))
    cp "$f" "$out/桌布/$n.${f##*.}"
  done
fi
export SEREN_SCRIPT="$out/script.js"
SEREN_FAKE=$(find "$out/桌布" -type f | sort | head -3 | paste -sd: -)
export SEREN_FAKE
draw() {
  mkdir -p "$(dirname "$out/整理/$3")"
  sips -s format jpeg --resampleWidth "$2" "$1" --out "$out/整理/$3" > /dev/null
}
# 兩組兩個版本、一組三個版本、五張太小的、兩張會搬走的，還有一顆會拔掉的硬碟
stock() {
  local pic=()
  while read -r f; do pic+=("$f"); done < <(images | awk 'NR % 41 == 7' | head -13)
  draw "${pic[0]}" 3840 圖/山.jpg
  draw "${pic[0]}" 1280 '圖/山 (1).jpg'
  draw "${pic[0]}" 700 下載/IMG_2204.jpg
  draw "${pic[1]}" 3840 圖/湖.jpg
  draw "${pic[1]}" 1600 下載/lake-aerial.jpg
  draw "${pic[2]}" 3840 圖/夜.jpg
  draw "${pic[2]}" 960 下載/夜-small.jpg
  for n in 1 2 3 4 5; do draw "${pic[$((n + 2))]}" $((560 + n * 110)) "圖/小$n.jpg"; done
  for n in 1 2; do draw "${pic[$((n + 7))]}" 3840 "圖/不見$n.jpg"; done
  for n in 1 2 3; do draw "${pic[$((n + 9))]}" 3840 "外接/桌布/旅行$n.jpg"; done
}
once() {
  local run=$1
  {
    echo "window.SEREN_CHECK = { run: '$run', out: '$out', pics: '$pics', total: ${total:-$(($(images | wc -l) + 3))}, name: '${NAME:-看}', at: ${AT:-0.45}, finder: ${FINDER:-false}, big: ${BIG:-false}, albums: ${ALBUMS:-false}, desk: ${DESK:-false}, tidy: ${TIDY:-false} }"
    [ -z "$WIN" ] || echo "window.SEREN_OS = 'win'"
    [ -z "$THEME" ] || echo "{ const old = matchMedia.bind(window); window.matchMedia = (q) => (q.includes('color-scheme') ? { matches: '$THEME' === 'dark', addEventListener() {} } : old(q)) }"
    cat probe/check.js
  } > "$SEREN_SCRIPT"
  echo "── $run"
  src-tauri/target/debug/seren-next
}
for run in "${@:-tour}"; do
  export SEREN_LIBRARY="$out/圖庫"
  [ "$run" != tidy ] && [ -z "$TIDY" ] || export SEREN_LIBRARY="$out/整理庫"
  if [ "$run" = tidy ] && [ ! -d "$out/整理" ]; then
    stock
    total=20 once stock
    mkdir "$out/整理/搬走"
    mv "$out/整理/圖/不見1.jpg" "$out/整理/圖/不見2.jpg" "$out/整理/搬走"
    mv "$out/整理/外接" "$out/整理/拔掉的硬碟"
  fi
  [ "$run" != turn ] || sqlite3 "$SEREN_LIBRARY/library.sqlite" 'UPDATE album SET turned = turned - 7200000'
  once "$run"
  if [ "$run" = tidy ]; then
    [ "$(find "$out/整理" -type f -name '*.jpg' | wc -l | tr -d ' ')" = 17 ] && echo "好　 復原後檔案都在原位" || { echo "壞了 有檔案沒回到原位"; exit 1; }
  fi
  if [ "$run" = try ]; then
    [ ! -e "$out/圖庫/trying.json" ] && echo "好　 結束時換回原本的桌布" || { echo "壞了 結束時沒有換回原本的桌布"; exit 1; }
  fi
done
echo "截圖在 $out"
