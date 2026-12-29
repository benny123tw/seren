#!/bin/sh
# 在 mac 上檢查 Windows 的程式對不對，不會產生能執行的檔案。
# 要先裝：rustup target add x86_64-pc-windows-msvc
# SQLite 之類的 C 程式用假的編譯器帶過，因為這裡只看 Rust 的部分。
set -e
cd "$(dirname "$0")"
out="$PWD/target/windows-check"
mkdir -p "$out"
cat > "$out/fake-cc" <<'F'
#!/bin/sh
for a in "$@"; do case "$a" in
  -Fo*|/Fo*) : > "${a#???}" ;;
  -out:*|/out:*|-OUT:*|/OUT:*) : > "${a#?????}" ;;
  *.lib|*.obj|*.o|*.a) [ -e "$a" ] || : > "$a" ;;
esac; done
F
chmod +x "$out/fake-cc"
export CC_x86_64_pc_windows_msvc="$out/fake-cc" CXX_x86_64_pc_windows_msvc="$out/fake-cc" AR_x86_64_pc_windows_msvc="$out/fake-cc"
exec cargo "${1:-check}" --all-targets --target x86_64-pc-windows-msvc --target-dir "$out"
