#!/bin/bash
# Checks the calendar helper integration without building the app. Structural checks read bundle.sh
# and main.swift; when swiftc is available the helper is compiled in a temp directory and its
# prompt-free status command is exercised. Never requests calendar access.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
fail() { echo "FAIL: $*" >&2; exit 1; }
swift="$root/crates/macos/swift/calendar/main.swift"
[ -f "$swift" ] || fail "calendar helper source missing"
grep -q 'build_swift_helper ferrocast-calendar crates/macos/swift/calendar EventKit' "$root/scripts/bundle.sh" \
  || fail "bundle.sh does not build ferrocast-calendar with EventKit"
grep -q 'authorizationStatus(for: .event)' "$swift" || fail "helper does not query event authorization status"
grep -q 'requestFullAccessToEvents' "$swift" || fail "helper misses macOS 14+ full event access request"
grep -q 'requestAccess(to: .event)' "$swift" || fail "helper misses legacy event access request"
if grep -Eq 'event\.(notes|attendees)\b|print\(' "$swift"; then
  fail "helper must not read notes/attendees or log"
fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# Run the helper signing loop against a stub codesign to check per-helper flags without building the
# app: the calendar helper must not inherit the app's entitlements, while capture keeps them.
sign_loop=$(awk '
  index($0, "for h in ${helper_built") == 1 { on = 1 }
  on { print }
  on && $0 == "done" { exit }
' "$root/scripts/bundle.sh")
[ -n "$sign_loop" ] || fail "could not extract the helper signing loop from bundle.sh"

sign_case() {
  identity=$1
  log=$2
  app=/tmp/ferrocast-test.app
  flags=(--force --sign "$identity" -i dev.ferrocast.launcher --entitlements resources/Ferrocast.entitlements)
  if [ "$identity" != "-" ]; then
    flags+=(--options runtime --timestamp)
  else
    flags+=(--requirements '=designated => identifier "dev.ferrocast.launcher"')
  fi
  helper_built=(ferrocast-capture ferrocast-calendar)
  eval "$sign_loop"
}
codesign() {
  local arg
  {
    printf 'CALL'
    for arg in "$@"; do printf '|%s' "$arg"; done
    printf '\n'
  } >> "$log"
}

adhoc_log="$tmp/sign-adhoc.log"
sign_case - "$adhoc_log"
adhoc_capture=$(grep 'ferrocast-capture$' "$adhoc_log" || true)
adhoc_calendar=$(grep 'ferrocast-calendar$' "$adhoc_log" || true)
[ -n "$adhoc_capture" ] || fail "ad-hoc signing did not sign the capture helper"
[ -n "$adhoc_calendar" ] || fail "ad-hoc signing did not sign the calendar helper"
echo "$adhoc_capture" | grep -q -- '|--entitlements|resources/Ferrocast.entitlements' \
  || fail "ad-hoc capture helper must keep the app entitlements"
if echo "$adhoc_calendar" | grep -q -- '--entitlements'; then
  fail "calendar helper must not be signed with app entitlements"
fi
echo "$adhoc_calendar" | grep -q -- '|-i|dev.ferrocast.launcher.calendar|' \
  || fail "calendar helper lost its unique identifier"
echo "$adhoc_calendar" | grep -q -- '=designated => identifier "dev.ferrocast.launcher.calendar"' \
  || fail "ad-hoc calendar requirement is not tied to its identifier"
if echo "$adhoc_calendar" | grep -q -- '--options'; then
  fail "ad-hoc calendar signing must not enable hardened runtime options"
fi

dev_log="$tmp/sign-dev.log"
sign_case "Developer ID Application: Test (TEAMID)" "$dev_log"
dev_capture=$(grep 'ferrocast-capture$' "$dev_log" || true)
dev_calendar=$(grep 'ferrocast-calendar$' "$dev_log" || true)
[ -n "$dev_capture" ] || fail "Developer ID signing did not sign the capture helper"
[ -n "$dev_calendar" ] || fail "Developer ID signing did not sign the calendar helper"
echo "$dev_capture" | grep -q -- '|--options|runtime|--timestamp|--entitlements|resources/Ferrocast.entitlements' \
  || fail "Developer ID capture helper lost runtime, timestamp or entitlements"
if echo "$dev_calendar" | grep -q -- '--entitlements'; then
  fail "Developer ID calendar helper must not be signed with app entitlements"
fi
echo "$dev_calendar" | grep -q -- '|-i|dev.ferrocast.launcher.calendar|' \
  || fail "Developer ID calendar helper lost its unique identifier"
echo "$dev_calendar" | grep -q -- '|--options|runtime|--timestamp' \
  || fail "Developer ID calendar signing must enable hardened runtime and timestamp"
if echo "$dev_calendar" | grep -q -- '--requirements'; then
  fail "Developer ID calendar signing must not pin an ad-hoc requirement"
fi

if command -v swiftc >/dev/null 2>&1 && xcrun --find swiftc >/dev/null 2>&1; then
  arch=$(uname -m)
  xcrun swiftc -target "$arch-apple-macos13.0" -O \
    -Xlinker -weak_framework -Xlinker EventKit \
    "$swift" -o "$tmp/ferrocast-calendar" >/dev/null
  out=$(printf '%s' '{"cmd":"status"}' | "$tmp/ferrocast-calendar")
  echo "$out" | grep -Eq '^\{"status":"(authorized|denied|restricted|not_determined|unavailable|error)"\}$' \
    || fail "helper status returned unexpected output: $out"
  set +e
  err=$(printf '%s' '{"cmd":"unknown"}' | "$tmp/ferrocast-calendar")
  code=$?
  set -e
  [ "$code" -ne 0 ] || fail "unknown command must exit non-zero"
  echo "$err" | grep -q '"status":"error"' || fail "unknown command must answer with error status: $err"
else
  echo "NOTE: swiftc not found; skipping calendar helper compile check"
fi
echo "bundle calendar: ok"
