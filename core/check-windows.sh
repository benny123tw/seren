#!/bin/sh
# Install first: rustup target add x86_64-pc-windows-msvc
# C code such as SQLite goes through a fake compiler; only the Rust is checked here.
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
