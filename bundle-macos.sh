#!/bin/sh
set -e

name="${1:?usage: ./bundle-macos.sh <example name>}"

cargo build --release --example "$name"

app="target/release/$name.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "target/release/examples/$name" "$app/Contents/MacOS/$name"
mkdir -p "$app/Contents/Resources"
rsync -a --exclude .DS_Store models textures "$app/Contents/Resources/"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>$name</string>
    <key>CFBundleIdentifier</key>
    <string>com.mobius.$name</string>
    <key>CFBundleName</key>
    <string>$name</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleVersion</key>
    <string>1.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
EOF

echo "Built $app"
