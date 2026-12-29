#!/bin/sh
set -e
cd "$(dirname "$0")/src-tauri"
out="$PWD/target/windows-check"
mkdir -p "$out/bin"
cat > "$out/bin/fake" <<'F'
#!/bin/sh
for a in "$@"; do case "$a" in
  -Fo*|/Fo*) : > "${a#???}" ;;
  -out:*|/out:*|-OUT:*|/OUT:*) : > "${a#?????}" ;;
  *.lib|*.obj|*.o|*.a|*.res) [ -e "$a" ] || : > "$a" ;;
esac; done
F
chmod +x "$out/bin/fake"
ln -sf fake "$out/bin/llvm-rc"
export PATH="$out/bin:$PATH"
export CC_x86_64_pc_windows_msvc="$out/bin/fake" CXX_x86_64_pc_windows_msvc="$out/bin/fake" AR_x86_64_pc_windows_msvc="$out/bin/fake"
exec cargo "${1:-check}" --target x86_64-pc-windows-msvc --target-dir "$out"
