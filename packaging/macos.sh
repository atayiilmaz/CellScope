#!/bin/bash
set -euo pipefail
version=$(cargo metadata --no-deps --locked --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["packages"][0]["version"])')
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
root="$stage/image"
app="$root/CellScope.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$stage/AppIcon.iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" packaging/icon.png --out "$stage/AppIcon.iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" packaging/icon.png --out "$stage/AppIcon.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$stage/AppIcon.iconset" -o "$app/Contents/Resources/AppIcon.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>CellScope</string>
<key>CFBundleIdentifier</key><string>com.atayiilmaz.cellscope</string>
<key>CFBundleName</key><string>CellScope</string>
<key>CFBundleDisplayName</key><string>CellScope</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleIconFile</key><string>AppIcon.icns</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>NSLocalNetworkUsageDescription</key><string>CellScope measures latency to your local gateway.</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
exe="$app/Contents/MacOS/CellScope"
lipo -create target/release/cellscope target/aarch64-apple-darwin/release/cellscope -output "$exe"
chmod +x "$exe"
lipo "$exe" -verify_arch arm64 x86_64
cp LICENSE README.md "$app/Contents/Resources/"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict --verbose=2 "$app"
"$exe" --version
ln -s /Applications "$root/Applications"
dmg=cellscope-macos-universal.dmg
for attempt in 1 2 3; do
  hdiutil create -volname CellScope -srcfolder "$root" -format UDZO -ov "$dmg" && break
  sleep 3
done
hdiutil verify "$dmg"
hdiutil attach -readonly -nobrowse -mountpoint "$stage/mounted" "$dmg"
test -x "$stage/mounted/CellScope.app/Contents/MacOS/CellScope"
test -L "$stage/mounted/Applications"
hdiutil detach "$stage/mounted" || (sleep 2 && hdiutil detach "$stage/mounted")
