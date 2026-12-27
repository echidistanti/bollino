#!/usr/bin/env bash
# Makes the AppImage from target/release/bollino. It carries where to look for updates ("gh-releases-zsync": the GitHub
# releases of this repository), so Gear Lever and the like see a new release and fetch only what changed. The .zsync file
# written beside it has to be attached to the release as well.
set -euo pipefail
v="${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}"
rm -rf AppDir dist
mkdir -p AppDir/usr/bin AppDir/usr/share/icons/hicolor/256x256/apps dist
cp target/release/bollino AppDir/usr/bin/
# Not every system has these, and without them the program does not start. The path is an RPATH and not a RUNPATH, so
# that the libraries find each other too.
mkdir -p AppDir/usr/lib
for l in libxkbcommon.so.0:libxkbcommon0 libxkbcommon-x11.so.0:libxkbcommon-x11-0 libxcb-xkb.so.1:libxcb-xkb1; do
  cp -L "/usr/lib/x86_64-linux-gnu/${l%%:*}" AppDir/usr/lib/
  mkdir -p "AppDir/usr/share/doc/${l##*:}"
  cp -L "/usr/share/doc/${l##*:}/copyright" "AppDir/usr/share/doc/${l##*:}/"
done
patchelf --force-rpath --set-rpath '$ORIGIN/../lib' AppDir/usr/bin/bollino
sed "s/^Type=Application$/Type=Application\nX-AppImage-Version=$v/" packaging/bollino.desktop > AppDir/bollino.desktop
cp assets/icon-256.png AppDir/bollino.png
cp assets/icon-256.png AppDir/usr/share/icons/hicolor/256x256/apps/bollino.png
ln -s usr/bin/bollino AppDir/AppRun
curl -fsSL -o appimagetool https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
chmod +x appimagetool
name="Bollino-$v-x86_64.AppImage"
(cd dist && ARCH=x86_64 ../appimagetool --appimage-extract-and-run \
  -u "gh-releases-zsync|echidistanti|bollino|latest|Bollino-*-x86_64.AppImage.zsync" ../AppDir "$name")
test -f "dist/$name.zsync"
