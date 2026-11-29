#!/bin/sh
set -eu

source_dir=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$source_dir/../../.." && pwd)
cd "$root"
export CMAKE_POLICY_VERSION_MINIMUM="${CMAKE_POLICY_VERSION_MINIMUM:-3.5}"
cargo build --release --locked --example zalo_macos_prototype "$@"

app="$root/target/Zalo Swift.app"
contents="$app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources"
cp target/release/examples/zalo_macos_prototype "$contents/Resources/zalo_macos_prototype"
# The designer's outline icons, shared with the egui build. Text uses the system font.
rm -rf "$contents/Resources/fonts" "$contents/Resources/icons"
mkdir -p "$contents/Resources/icons"
cp src/assets/icons/*.svg "$contents/Resources/icons/"
# App icons: every variant for the in-app picker, and the default one as the bundle icon
# (Finder, Launchpad, and the Dock while the app isn't running).
rm -rf "$contents/Resources/AppIcons"
cp -R "$source_dir/AppIcons" "$contents/Resources/AppIcons"
iconset="$root/target/zalo-swift-AppIcon.iconset"
rm -rf "$iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
    sips -z $size $size "$source_dir/AppIcons/Default.png" --out "$iconset/icon_${size}x${size}.png" >/dev/null
    double=$((size * 2))
    sips -z $double $double "$source_dir/AppIcons/Default.png" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$contents/Resources/AppIcon.icns"
rm -rf "$iconset"
xcrun swiftc -swift-version 6 -default-isolation MainActor     -enable-upcoming-feature NonisolatedNonsendingByDefault     -target "$(uname -m)-apple-macosx15.0" -O -parse-as-library     -module-cache-path "$root/target/zalo-swift-module-cache"     -o "$contents/MacOS/ZaloSwift" "$source_dir/ZaloChat.swift" "$source_dir/LiveConnection.swift" "$source_dir/Design.swift" "$source_dir/Media.swift" "$source_dir/Actions.swift" "$source_dir/Extras.swift" "$source_dir/Groups.swift" "$source_dir/Settings.swift" "$source_dir/Tools.swift" "$source_dir/Calls.swift"
cat > "$contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleIdentifier</key><string>local.zalo.swiftui-prototype</string>
    <key>CFBundleName</key><string>Zalo Swift</string>
    <key>CFBundleDisplayName</key><string>Zalo Swift</string>
    <key>CFBundleExecutable</key><string>ZaloSwift</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleVersion</key><string>1.0.0</string>
    <key>CFBundleShortVersionString</key><string>1.0.0</string>
    <key>LSMinimumSystemVersion</key><string>15.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSMicrophoneUsageDescription</key><string>Zalo cần micrô để truyền âm thanh trong cuộc gọi.</string>
    <key>NSCameraUsageDescription</key><string>Zalo cần camera để truyền hình ảnh trong cuộc gọi video.</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$contents/Resources/zalo_macos_prototype"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"
printf '%s\n' "$app"
