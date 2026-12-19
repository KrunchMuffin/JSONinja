#!/usr/bin/env bash
# Run from src-rune. Signing for the updater happens separately.
set -euo pipefail
version=$(cargo metadata --locked --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["packages"][0]["version"])')
out="$PWD/target/packages"
mkdir -p "$out"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [[ $(uname) == Darwin ]]; then
  app="$work/disk/JSONinja Rune.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
  cp ../src-tauri/icons/icon.icns "$app/Contents/Resources/"
  rustup target add aarch64-apple-darwin x86_64-apple-darwin
  for arch in aarch64 x86_64; do
    cargo build --locked --release --target "$arch-apple-darwin"
  done
  exe="$app/Contents/MacOS/jsoninja-rune"
  lipo -create target/{aarch64,x86_64}-apple-darwin/release/jsoninja-rune -output "$exe"
  lipo -verify_arch arm64 x86_64 "$exe"
  cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>jsoninja-rune</string>
<key>CFBundleIdentifier</key><string>com.dabworx.jsoninja.rune</string>
<key>CFBundleName</key><string>JSONinja Rune</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleIconFile</key><string>icon.icns</string>
<key>CFBundleShortVersionString</key><string>${version%%-*}</string>
<key>CFBundleVersion</key><string>${version%%-*}</string>
<key>NSHighResolutionCapable</key><true/>
<key>CFBundleDocumentTypes</key><array><dict>
<key>CFBundleTypeName</key><string>JSON document</string>
<key>CFBundleTypeRole</key><string>Editor</string>
<key>LSHandlerRank</key><string>Alternate</string>
<key>CFBundleTypeExtensions</key><array><string>json</string><string>jsonl</string><string>ndjson</string><string>jsonc</string><string>json5</string></array>
</dict></array>
</dict></plist>
EOF
  plutil -lint "$app/Contents/Info.plist"
  codesign --force --sign - "$app"
  codesign --verify --strict --all-architectures "$app"
  ln -s /Applications "$work/disk/Applications"
  dmg="$out/JSONinja-Rune-$version-macos-universal.dmg"
  hdiutil create -volname "JSONinja Rune" -srcfolder "$work/disk" -format UDZO "$dmg"
  hdiutil verify "$dmg"
else
  cargo build --locked --release
  dir="$work/AppDir"
  mkdir -p "$dir"
  install -m755 target/release/jsoninja-rune "$dir/AppRun"
  cp ../src-tauri/icons/128x128@2x.png "$dir/jsoninja-rune.png"
  cat > "$dir/jsoninja-rune.desktop" <<EOF
[Desktop Entry]
Name=JSONinja Rune
Exec=AppRun %F
Icon=jsoninja-rune
Type=Application
Categories=Development;Utility;
MimeType=application/json;
Terminal=false
EOF
  curl -fLsS --retry 3 https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage -o "$work/tool"
  echo "e8c1169c4af66c3184d7ee110713d4be04befe671fa358e2c1591ee840553b03  $work/tool" | sha256sum -c -
  chmod +x "$work/tool"
  curl -fLsS --retry 3 https://github.com/AppImage/type2-runtime/releases/download/continuous/runtime-x86_64 -o "$work/runtime"
  echo "617aa77314d57c8b8e4fae9c3f0b35af7b30d5529cb69e98f64f92510ed98a46  $work/runtime" | sha256sum -c -
  image="$out/JSONinja-Rune-$version-linux-x86_64.AppImage"
  ARCH=x86_64 "$work/tool" --appimage-extract-and-run --runtime-file "$work/runtime" "$dir" "$image"
  (cd "$work" && "$image" --appimage-extract >/dev/null && cmp squashfs-root/AppRun "$dir/AppRun")
fi
