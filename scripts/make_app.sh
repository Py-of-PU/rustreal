#!/usr/bin/env bash
# Builds the macOS bundle "rustreal.app" with the icon from assets/rustreal.icns.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT/target/rustreal.app"
BIN="$ROOT/target/release/rustreal"
VERSION="0.0.0.1"

cd "$ROOT"
cargo build --release

rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$APP/Contents/Frameworks"
cp "$BIN" "$APP/Contents/MacOS/rustreal"
cp "$ROOT/assets/rustreal.icns" "$APP/Contents/Resources/rustreal.icns"

# Assimp is a native dependency of russimp. Bundle the Homebrew dylib so the
# app does not depend on the user's Homebrew prefix at runtime.
ASSIMP_LIB=""
for candidate in \
    /opt/homebrew/opt/assimp/lib/libassimp.6.dylib \
    /opt/homebrew/lib/libassimp.6.dylib \
    /usr/local/opt/assimp/lib/libassimp.6.dylib \
    /usr/local/lib/libassimp.6.dylib; do
    if [ -f "$candidate" ]; then
        ASSIMP_LIB="$candidate"
        break
    fi
done

if [ -n "$ASSIMP_LIB" ]; then
    cp "$ASSIMP_LIB" "$APP/Contents/Frameworks/libassimp.6.dylib"
    install_name_tool -change \
        "$ASSIMP_LIB" \
        "@executable_path/../Frameworks/libassimp.6.dylib" \
        "$APP/Contents/MacOS/rustreal"
    install_name_tool -id \
        "@executable_path/../Frameworks/libassimp.6.dylib" \
        "$APP/Contents/Frameworks/libassimp.6.dylib"
else
    echo "warning: libassimp.6.dylib not found; 3D import will require Assimp installed" >&2
fi

# install_name_tool rewrites invalidate the linker signature; re-sign ad-hoc.
codesign --force --sign - "$APP/Contents/Frameworks/libassimp.6.dylib" >/dev/null 2>&1 || true
codesign --force --sign - "$APP/Contents/MacOS/rustreal" >/dev/null 2>&1 || true
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true

cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key>
    <string>rustreal</string>
    <key>CFBundleDisplayName</key>
    <string>rustreal</string>
    <key>CFBundleIdentifier</key>
    <string>studio.rustreal.editor</string>
    <key>CFBundleVersion</key>
    <string>$VERSION</string>
    <key>CFBundleShortVersionString</key>
    <string>$VERSION</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleExecutable</key>
    <string>rustreal</string>
    <key>CFBundleIconFile</key>
    <string>rustreal</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

echo "Built: $APP"
echo "Run: open \"$APP\""
