#!/bin/sh
set -e
bin="$1"; out="$2"
ver=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
rm -rf Cubify.app "$out"
mkdir -p Cubify.app/Contents/MacOS Cubify.app/Contents/Resources
cp "$bin" Cubify.app/Contents/MacOS/cubify
cp crates/cubify-app/assets/icon/cubify.icns Cubify.app/Contents/Resources/cubify.icns
cat > Cubify.app/Contents/Info.plist <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>Cubify</string>
  <key>CFBundleDisplayName</key><string>Cubify</string>
  <key>CFBundleIdentifier</key><string>io.github.bytheeightdivines.cubify</string>
  <key>CFBundleExecutable</key><string>cubify</string>
  <key>CFBundleIconFile</key><string>cubify</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>$ver</string>
  <key>CFBundleShortVersionString</key><string>$ver</string>
  <key>LSMinimumSystemVersion</key><string>11.0</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
PLIST
plutil -lint Cubify.app/Contents/Info.plist
codesign --force --deep -s - Cubify.app
ditto -c -k --keepParent Cubify.app "$out"
codesign --verify --deep Cubify.app
unzip -l "$out"
echo "made $out"
