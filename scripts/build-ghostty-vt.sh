#!/bin/sh
# Builds Ghostty's terminal engine (libghostty-vt) into src-tauri/vendor/.
# Needed once per machine. Cargo links the result, so daily builds need no Zig.
set -eu

# The commit that the pinned libghostty-vt crate has its bindings for.
GHOSTTY_COMMIT=a887df42c56f6de86c0fe6da9c4eeca37931e083
ZIG_VERSION=0.15.2

root=$(cd "$(dirname "$0")/.." && pwd)
target="$root/src-tauri/vendor/ghostty-vt"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

case "$(uname -s)-$(uname -m)" in
  Darwin-arm64)
    zig_name=zig-aarch64-macos-$ZIG_VERSION
    zig_sha=3cc2bab367e185cdfb27501c4b30b1b0653c28d9f73df8dc91488e66ece5fa6b
    ;;
  *)
    echo "This script supports Apple silicon Macs only so far." >&2
    exit 1
    ;;
esac

cd "$work"
curl -fsSLO "https://ziglang.org/download/$ZIG_VERSION/$zig_name.tar.xz"
echo "$zig_sha  $zig_name.tar.xz" | shasum -a 256 -c -
tar xJf "$zig_name.tar.xz"

git init -q ghostty
git -C ghostty fetch -q --depth 1 https://github.com/ghostty-org/ghostty.git "$GHOSTTY_COMMIT"
git -C ghostty checkout -q FETCH_HEAD

# Zig 0.15 cannot link against the macOS 26.4+ SDK, which dropped the plain
# arm64 entries. Point it at an older SDK when one is installed.
sdk=$(ls -d /Library/Developer/CommandLineTools/SDKs/MacOSX15*.sdk 2>/dev/null | tail -1 || true)
if [ -n "$sdk" ]; then
  mkdir shim
  printf '#!/bin/sh\ncase "$*" in *--show-sdk-path*) echo "%s";; *) exec /usr/bin/xcrun "$@";; esac\n' "$sdk" > shim/xcrun
  chmod +x shim/xcrun
  PATH="$work/shim:$PATH"
fi

cd ghostty
PATH="$work/$zig_name:$PATH" zig build -Demit-lib-vt=true -Demit-xcframework=false \
  -Dapp-runtime=none -Doptimize=ReleaseFast -Dcpu=baseline --prefix "$work/out"

rm -rf "$target"
mkdir -p "$target/lib" "$target/pkgconfig"
cp "$work/out/lib/libghostty-vt.a" "$target/lib/"
cp -R "$work/out/include" "$target/include"
cp LICENSE "$target/LICENSE"
cat > "$target/pkgconfig/libghostty-vt-static.pc" <<'PC'
prefix=${pcfiledir}/..
Name: libghostty-vt-static
Description: Ghostty terminal engine
Version: 0.1.0
Cflags: -I${prefix}/include
Libs: ${prefix}/lib/libghostty-vt.a
PC
echo "Installed to $target"
