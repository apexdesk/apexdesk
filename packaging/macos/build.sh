#!/bin/sh
# Builds ApexDesk.app for macOS (Apple silicon and Intel in one program) and
# packs it in a disk image. Runs on a Mac:
#
#   packaging/macos/build.sh     -> dist/apexdesk-<version>-macos.dmg
#
# Needs, once: the Xcode command line tools (xcode-select --install) and
#   rustup target add aarch64-apple-darwin x86_64-apple-darwin
# APEXDESK_ARCHS="aarch64" builds for one architecture only.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
archs=${APEXDESK_ARCHS:-"aarch64 x86_64"}

cd "$root"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
bins=""
for a in $archs; do
    cargo build --release --locked -p apex-app --target "$a-apple-darwin"
    bins="$bins target/$a-apple-darwin/release/apexdesk"
done

stage=$root/target/macos
app=$stage/ApexDesk.app
rm -rf "$stage"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$root/dist"
# shellcheck disable=SC2086
lipo -create $bins -output "$app/Contents/MacOS/apexdesk"
sed "s/@VERSION@/$version/g" "$here/Info.plist" > "$app/Contents/Info.plist"
# On GitHub's runners the two builds leave too little room for the disk
# image: their intermediate files go once the program is made.
if [ "${CI:-}" = true ]; then
    for a in $archs; do
        rm -rf "$root/target/$a-apple-darwin/release/deps" "$root/target/$a-apple-darwin/release/build" "$root/target/$a-apple-darwin/release/incremental"
    done
fi

# The icon, from the 256-pixel PNG.
set_dir=$stage/apexdesk.iconset
mkdir -p "$set_dir"
for s in 16 32 64 128 256; do
    sips -z $s $s "$root/packaging/linux/apexdesk-256.png" --out "$set_dir/icon_${s}x${s}.png" >/dev/null
done
for s in 16 32 64 128; do
    cp "$set_dir/icon_$((s * 2))x$((s * 2)).png" "$set_dir/icon_${s}x${s}@2x.png" 2>/dev/null || true
done
# 512 and 1024 pixels (Retina Finder and Dock) only from the drawing: the
# PNG is too small to make them sharp. rsvg-convert comes with librsvg
# (brew install librsvg); without it the icon goes up to 256.
if command -v rsvg-convert >/dev/null 2>&1; then
    rsvg-convert -w 512 -h 512 "$root/packaging/linux/apexdesk.svg" -o "$set_dir/icon_512x512.png"
    rsvg-convert -w 1024 -h 1024 "$root/packaging/linux/apexdesk.svg" -o "$set_dir/icon_512x512@2x.png"
    cp "$set_dir/icon_512x512.png" "$set_dir/icon_256x256@2x.png"
fi
iconutil -c icns "$set_dir" -o "$app/Contents/Resources/apexdesk.icns"

# Without a Developer ID the program is signed ad hoc: Gatekeeper asks the
# first time (right click → Open). With one, the hardened runtime and a
# secure timestamp, which notarization requires.
sign_id=${APEXDESK_SIGN_ID:--}
if [ "$sign_id" = - ]; then
    codesign --force --deep --sign - "$app"
else
    codesign --force --deep --options runtime --timestamp --sign "$sign_id" "$app"
fi

name=apexdesk-$version-macos
rm -f "$root/dist/$name.dmg"
# hdiutil fails now and then with "Resource busy" (Spotlight or XProtect
# looking at the new app); a few tries get past it.
for try in 1 2 3 4 5; do
    hdiutil create -volname ApexDesk -srcfolder "$app" -ov -format UDZO "$root/dist/$name.dmg" && break
    [ "$try" = 5 ] && exit 1
    sleep 10
done
"$root/scripts/sha256.sh" "$root/dist/$name.dmg"
echo "dist/$name.dmg"
