#!/bin/bash
# Build dist/Ferrocast.app. No install or publishing side effects.
#   FERROCAST_SIGN_IDENTITY  codesign identity; default "-" (ad-hoc, local use only).
#                            With a "Developer ID Application: …" identity the hardened runtime
#                            and a secure timestamp are enabled, as notarization requires.
#   FERROCAST_DIST           output directory; default dist/ in the repository.
#   UNIVERSAL=1              build every Mach-O for arm64 and x86_64 (cross-compiled, lipo-merged) so one
#                            bundle runs on Apple Silicon and Intel. Default off: host architecture only
#                            (Homebrew source builds). Needs both rustup targets; release.yml sets it.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)".*/\1/')
identity=${FERROCAST_SIGN_IDENTITY:--}
# archs: the machine architectures every Mach-O is built for (host only unless UNIVERSAL=1)
if [ "${UNIVERSAL:-0}" = "1" ]; then
  archs=(arm64 x86_64)
else
  archs=("$(uname -m)")
fi
rust_triple() { case $1 in arm64 | aarch64) echo aarch64-apple-darwin ;; x86_64) echo x86_64-apple-darwin ;; *) echo "unsupported arch $1" >&2; return 1 ;; esac; }
tmp_arch=$(mktemp -d)
trap 'rm -rf "$tmp_arch"' EXIT
# merge_arch <output> <per-arch file…>: copy a single file, lipo several into one fat file
merge_arch() { local out=$1; shift; if [ $# -eq 1 ]; then cp "$1" "$out"; else lipo -create "$@" -output "$out"; fi; }
if [ "${UNIVERSAL:-0}" = "1" ]; then
  bins=()
  for a in "${archs[@]}"; do
    triple=$(rust_triple "$a")
    cargo build --release --locked -p ferrocast --target "$triple"
    bins+=("${CARGO_TARGET_DIR:-$PWD/target}/$triple/release/ferrocast")
  done
  bin_src="$tmp_arch/ferrocast"
  merge_arch "$bin_src" "${bins[@]}"
else
  cargo build --release --locked -p ferrocast
  bin_src="${CARGO_TARGET_DIR:-$PWD/target}/release/ferrocast"
fi
dist=${FERROCAST_DIST:-$PWD/dist}
app="$dist/Ferrocast.app"
helper_built=()
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin_src" "$app/Contents/MacOS/ferrocast"
chmod 755 "$app/Contents/MacOS/ferrocast"
# swiftc_archs <output> <swiftc args…>: swiftc for each arch in archs (macOS 13 minimum), lipo-merged.
swiftc_archs() {
  local out=$1 a parts=(); shift
  for a in "${archs[@]}"; do
    xcrun swiftc -target "$a-apple-macos13.0" "$@" -o "$tmp_arch/$(basename "$out").$a"
    parts+=("$tmp_arch/$(basename "$out").$a")
  done
  merge_arch "$out" "${parts[@]}"
}

# Apple Translation helper (Swift; the Translation framework needs the macOS 26 SDK). With an older
# SDK it is skipped and the app hides the Apple engine, so every build still works.
helper="$app/Contents/MacOS/ferrocast-translate"
sdk_major=$(xcrun --show-sdk-version 2>/dev/null | cut -d. -f1 || true)
if [ "${sdk_major:-0}" -ge 26 ] 2>/dev/null; then
  swiftc_archs "$helper" -O -parse-as-library \
    -Xlinker -weak_framework -Xlinker Translation \
    crates/macos/swift/translate/main.swift
  chmod 755 "$helper"
else
  echo "NOTE: macOS SDK ${sdk_major:-unknown} has no Translation framework; the Apple translation engine will be hidden."
fi

# build_swift_helper <name> <src_dir> [weak framework…]
# Compiles every .swift file in <src_dir> to Contents/MacOS/<name> for every arch in archs, macOS 13 minimum,
# linking the listed frameworks weakly so the helper still launches on older systems. Skips with a
# NOTE (never a failure) when swiftc is missing. Signing happens later, with the app's flags.
# Records built helpers in helper_built so one signing loop covers every helper.
build_swift_helper() {
  local name=$1 src=$2; shift 2
  if ! command -v swiftc >/dev/null 2>&1 || ! xcrun --find swiftc >/dev/null 2>&1; then
    echo "NOTE: swiftc not found; $name is not built and its feature is disabled"
    return 0
  fi
  local files=("$src"/*.swift)
  [ -e "${files[0]}" ] || { echo "NOTE: no Swift sources in $src; $name is not built"; return 0; }
  local weak=() fw
  for fw in "$@"; do weak+=(-Xlinker -weak_framework -Xlinker "$fw"); done
  swiftc_archs "$app/Contents/MacOS/$name" -O ${weak[@]+"${weak[@]}"} "${files[@]}"
  chmod 755 "$app/Contents/MacOS/$name"
  helper_built+=("$name")
}

build_swift_helper ferrocast-capture crates/macos/swift/capture ScreenCaptureKit
build_swift_helper ferrocast-calendar crates/macos/swift/calendar EventKit

# MediaRemoteAdapter.framework (third_party/mediaremote-adapter, BSD-3) for the notch player: compiled
# with clang for the archs of the Ferrocast binary (one -arch flag per entry in archs), no cmake. It is
# bundled but never linked: Ferrocast runs /usr/bin/perl, which loads it. A copy is left in
# target/mediaremote-adapter for `cargo run` (the app looks there when it is not in a bundle).
mra_src=third_party/mediaremote-adapter
mra_out="${CARGO_TARGET_DIR:-$PWD/target}/mediaremote-adapter"
mra_fw="$mra_out/MediaRemoteAdapter.framework"
mkdir -p "$mra_out"
find "$mra_fw" -mindepth 1 -delete 2>/dev/null || true
mkdir -p "$mra_fw/Versions/A/Resources"
clang_arch=()
for a in "${archs[@]}"; do clang_arch+=(-arch "$a"); done
xcrun clang -dynamiclib "${clang_arch[@]}" -mmacosx-version-min=13.0 -fobjc-arc -fvisibility=default -O2 \
  -I "$mra_src/include" -I "$mra_src/src" \
  -install_name @rpath/MediaRemoteAdapter.framework/Versions/A/MediaRemoteAdapter \
  -framework Foundation -framework AppKit -weak_framework UniformTypeIdentifiers \
  "$mra_src"/src/adapter/*.m "$mra_src"/src/private/*.m "$mra_src"/src/utility/*.m \
  -o "$mra_fw/Versions/A/MediaRemoteAdapter"
cp "$mra_src/Info.plist" "$mra_fw/Versions/A/Resources/Info.plist"
ln -s A "$mra_fw/Versions/Current"
ln -s Versions/Current/MediaRemoteAdapter "$mra_fw/MediaRemoteAdapter"
ln -s Versions/Current/Resources "$mra_fw/Resources"
cp "$mra_src/bin/mediaremote-adapter.pl" "$mra_out/mediaremote-adapter.pl"
mkdir -p "$app/Contents/Frameworks"
ditto "$mra_fw" "$app/Contents/Frameworks/MediaRemoteAdapter.framework"
cp "$mra_src/bin/mediaremote-adapter.pl" "$app/Contents/Resources/mediaremote-adapter.pl"
cp THIRD_PARTY_NOTICES.md "$app/Contents/Resources/THIRD_PARTY_NOTICES.md"
cp "$mra_src/LICENSE" "$app/Contents/Resources/mediaremote-adapter-LICENSE"

[ -f resources/Ferrocast.icns ] || python3 scripts/make_icon.py
cp resources/Ferrocast.icns "$app/Contents/Resources/Ferrocast.icns"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Ferrocast</string>
  <key>CFBundleDisplayName</key><string>Ferrocast</string>
  <key>CFBundleIdentifier</key><string>dev.ferrocast.launcher</string>
  <key>CFBundleExecutable</key><string>ferrocast</string>
  <key>CFBundleIconFile</key><string>Ferrocast</string>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleLocalizations</key><array><string>en</string><string>es</string><string>de</string><string>fr</string><string>pt-BR</string><string>ja</string><string>zh-Hans</string></array>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSUIElement</key><true/>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>MIT licensed. Not affiliated with Raycast.</string>
  <key>CFBundleURLTypes</key><array><dict>
    <key>CFBundleURLName</key><string>dev.ferrocast.url</string>
    <key>CFBundleURLSchemes</key><array><string>ferrocast</string></array>
  </dict></array>
  <key>NSAppleEventsUsageDescription</key><string>Ferrocast uses Automation for system commands you explicitly run.</string>
  <key>NSCalendarsFullAccessUsageDescription</key><string>Ferrocast shows your calendar events in the My Schedule and Next Event widgets.</string>
  <key>NSCalendarsUsageDescription</key><string>Ferrocast shows your calendar events in the My Schedule and Next Event widgets.</string>
  <key>NSMicrophoneUsageDescription</key><string>Ferrocast listens to your microphone only while you dictate into a note or when you turn it on in a recording.</string>
  <key>NSCameraUsageDescription</key><string>Ferrocast records your camera only when you turn it on in a recording.</string>
  <key>NSScreenCaptureUsageDescription</key><string>Ferrocast captures your screen only when you run a capture or recording command.</string>
  <key>NSSpeechRecognitionUsageDescription</key><string>Ferrocast turns your speech into text only while you dictate into a note.</string>
</dict></plist>
PLIST
plutil -lint "$app/Contents/Info.plist"
flags=(--force --sign "$identity" -i dev.ferrocast.launcher --entitlements resources/Ferrocast.entitlements)
if [ "$identity" != "-" ]; then
  flags+=(--options runtime --timestamp)
else
  # An ad-hoc signature's default requirement is the binary hash, which changes on every build and
  # makes macOS forget Accessibility permission after each upgrade. Pin it to the bundle identifier
  # instead so builds of this app share one requirement.
  flags+=(--requirements '=designated => identifier "dev.ferrocast.launcher"')
fi
# Signing happens after every lipo above: signing a thin slice and merging afterwards would void it.
# the helper is signed first: the app's seal covers it, and notarization wants every binary signed
if [ -x "$helper" ]; then
  helper_flags=(--force --sign "$identity" -i dev.ferrocast.launcher.translate)
  [ "$identity" != "-" ] && helper_flags+=(--options runtime --timestamp)
  codesign "${helper_flags[@]}" "$helper"
fi
# the nested framework is signed before the app seals it (inside-out), hardened runtime when notarizing
fw_flags=(--force --sign "$identity" -i com.vandenbe.MediaRemoteAdapter)
[ "$identity" != "-" ] && fw_flags+=(--options runtime --timestamp)
codesign "${fw_flags[@]}" "$app/Contents/Frameworks/MediaRemoteAdapter.framework"
# Helpers first, each with its own identifier, then the bundle. Only the capture helper needs the
# app's Automation/audio/camera entitlements; the calendar helper only uses EventKit.
for h in ${helper_built[@]+"${helper_built[@]}"}; do
  hflags=(--force --sign "$identity" -i "dev.ferrocast.launcher.${h#ferrocast-}")
  if [ "$identity" != "-" ]; then
    hflags+=(--options runtime --timestamp)
  else
    hflags+=(--requirements "=designated => identifier \"dev.ferrocast.launcher.${h#ferrocast-}\"")
  fi
  if [ "$h" = "ferrocast-capture" ]; then
    hflags+=(--entitlements resources/Ferrocast.entitlements)
  fi
  codesign "${hflags[@]}" "$app/Contents/MacOS/$h"
done
codesign "${flags[@]}" "$app"
codesign --verify --deep --strict --verbose=1 "$app"
if [ "$identity" = "-" ]; then
  echo "NOTE: ad-hoc signature. Fine for local use; macOS may re-ask for permissions after each rebuild."
fi
printf '\nBundle ready: %s (v%s)\nRun: open "%s"\n' "$app" "$version" "$app"
