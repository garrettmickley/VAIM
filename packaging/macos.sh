#!/bin/sh
set -eu
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
app="$stage/VAIM.app"
mkdir -p dist
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "${1:-target/release/vaim}" "$app/Contents/MacOS/vaim"
cp src/assets/app-icon/vaim.icns "$app/Contents/Resources/"
release=$(awk -F'"' '/^version = / {print $2; exit}' Cargo.toml)
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>org.vaim.desktop</string>
<key>CFBundleExecutable</key><string>vaim</string>
<key>CFBundleIconFile</key><string>vaim.icns</string>
<key>CFBundleName</key><string>VAIM</string>
<key>CFBundleDisplayName</key><string>VAIM Beta</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>5</string>
<key>CFBundleShortVersionString</key><string>${release%%-*}</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
codesign --force --sign - "$app"
codesign --verify --strict "$app"
arch=$(lipo -archs "$app/Contents/MacOS/vaim")
if [ "$arch" = "$(uname -m)" ]; then
    ditto --norsrc --noextattr "$app" dist/VAIM.app
fi
ditto --norsrc --noextattr -c -k --keepParent "$app" "dist/VAIM-macOS-$arch.zip"
