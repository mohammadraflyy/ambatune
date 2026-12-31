#!/usr/bin/env bash
# Packs target/release/ambatune-v2 as an AppImage and a Flatpak bundle in target/linux.
# Run after `cargo build --release -p app`. Needs curl, flatpak and flatpak-builder.
set -euo pipefail
cd "$(dirname "$0")/.."
id=io.github.mohammadraflyy.Ambatune
arch=$(uname -m)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' app/Cargo.toml | head -1)
name="Ambatune_${version}_${arch}"
out=$PWD/target/linux
stage=$out/stage
appdir=$out/AppDir

case $arch in
  x86_64)
    tool_sha=ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0
    runtime_sha=617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46 ;;
  aarch64)
    tool_sha=f0837e7448a0c1e4e650a93bb3e85802546e60654ef287576f46c71c126a9158
    runtime_sha=9a72a744d221576c9347ec074243acc5c3c7568896b12714e0e82e9f0bf47900 ;;
  *) echo "no Linux package for $arch" >&2; exit 1 ;;
esac

rm -rf "$out"
mkdir -p "$stage" "$appdir/usr/bin"
install -m755 target/release/ambatune-v2 "$stage/ambatune"
cp "linux/$id.desktop" app/icons/icon.png "$stage"

fetch() {
  curl -fsSL -o "$3" "$1"
  echo "$2  $3" | sha256sum -c -
}
fetch "https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-$arch.AppImage" "$tool_sha" "$out/appimagetool"
# This runtime is static, so the AppImage doesn't need libfuse2.
fetch "https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-$arch" "$runtime_sha" "$out/runtime"
chmod +x "$out/appimagetool"

cp "$stage/ambatune" "$appdir/usr/bin/"
ln -s usr/bin/ambatune "$appdir/AppRun"
cp "$stage/$id.desktop" "$appdir/"
cp "$stage/icon.png" "$appdir/$id.png"
ln -s "$id.png" "$appdir/.DirIcon"
ARCH=$arch "$out/appimagetool" --appimage-extract-and-run --no-appstream --runtime-file "$out/runtime" "$appdir" "$out/$name.AppImage"

flathub=https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak remote-add --user --if-not-exists flathub "$flathub"
flatpak-builder --user --install-deps-from=flathub --force-clean --state-dir="$out/builder" --repo="$out/repo" "$out/flatpak" "linux/$id.yml"
flatpak build-bundle --runtime-repo="$flathub" "$out/repo" "$out/$name.flatpak" "$id"
ls -l "$out"/Ambatune_*
