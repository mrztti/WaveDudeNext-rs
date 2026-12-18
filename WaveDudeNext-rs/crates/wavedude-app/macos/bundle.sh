#!/bin/sh
# Builds "WaveDude Next.app" on macOS: the release binary, Info.plist and the icon compiled from assets/icons/macos-icon.icon
# (Icon Composer file) by actool, which gives Assets.car for the system's own icon rendering and an .icns for older systems.
# Usage: crates/wavedude-app/macos/bundle.sh [output folder, default target/bundle]
set -eu
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
out=${1:-$root/target/bundle}
app="$out/WaveDude Next.app"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)

cargo build --release -p wavedude-app --manifest-path "$root/Cargo.toml"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$root/target/release/wavedude" "$app/Contents/MacOS/wavedude"

xcrun actool "$here/../assets/icons/macos-icon.icon" --compile "$app/Contents/Resources" --platform macosx \
	--minimum-deployment-target 26.0 --app-icon macos-icon --output-partial-info-plist "$out/icon-partial.plist" >/dev/null
rm -f "$out/icon-partial.plist"

cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleName</key><string>WaveDude Next</string>
	<key>CFBundleDisplayName</key><string>WaveDude Next</string>
	<key>CFBundleIdentifier</key><string>org.wavedudenext.app</string>
	<key>CFBundleExecutable</key><string>wavedude</string>
	<key>CFBundlePackageType</key><string>APPL</string>
	<key>CFBundleShortVersionString</key><string>$version</string>
	<key>CFBundleVersion</key><string>$version</string>
	<key>CFBundleIconFile</key><string>macos-icon</string>
	<key>CFBundleIconName</key><string>macos-icon</string>
	<key>LSMinimumSystemVersion</key><string>11.0</string>
	<key>NSHighResolutionCapable</key><true/>
	<key>CFBundleDocumentTypes</key>
	<array><dict>
		<key>CFBundleTypeName</key><string>WaveDude project</string>
		<key>CFBundleTypeExtensions</key><array><string>wdproj</string></array>
		<key>CFBundleTypeRole</key><string>Editor</string>
	</dict></array>
</dict>
</plist>
PLIST

# an ad-hoc signature, enough to run it from here; sign with a real identity to distribute
codesign --force --deep --sign - "$app" >/dev/null 2>&1 || true
echo "$app"
