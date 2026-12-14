#!/usr/bin/env bash
# Render the iOS app icon appearances (light, dark, tinted) into a single-size
# asset catalog icon set, and install it into the generated Xcode project if present.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
client="$root/apps/client"
icons="$client/src-tauri/icons"
set_dir="$icons/ios-appearances/AppIcon.appiconset"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

render() { # <svg> <output png>
  (cd "$client" && npx tauri icon "$1" -o "$work/out" >/dev/null 2>&1)
  # App Store icons must be opaque: round-trip through JPEG to drop the alpha channel.
  sips -s format jpeg "$work/out/ios/AppIcon-512@2x.png" --out "$work/flat.jpg" >/dev/null
  sips -s format png "$work/flat.jpg" --out "$2" >/dev/null
  rm -rf "$work/out"
}

mkdir -p "$set_dir"
render "$icons/source-ios-light.svg" "$set_dir/AppIcon-Light.png"
render "$icons/source-ios.svg" "$set_dir/AppIcon-Dark.png"
render "$icons/source-ios-tinted.svg" "$set_dir/AppIcon-Tinted.png"
cat > "$set_dir/Contents.json" <<'JSON'
{
  "images" : [
    { "filename" : "AppIcon-Light.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" },
    { "appearances" : [ { "appearance" : "luminosity", "value" : "dark" } ], "filename" : "AppIcon-Dark.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" },
    { "appearances" : [ { "appearance" : "luminosity", "value" : "tinted" } ], "filename" : "AppIcon-Tinted.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" }
  ],
  "info" : { "author" : "xcode", "version" : 1 }
}
JSON

generated="$client/src-tauri/gen/apple/Assets.xcassets/AppIcon.appiconset"
if [ -d "$(dirname "$generated")" ]; then
  rm -rf "$generated"
  cp -R "$set_dir" "$generated"
  echo "Installed into $generated"
fi
