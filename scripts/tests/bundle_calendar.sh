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

if command -v swiftc >/dev/null 2>&1 && xcrun --find swiftc >/dev/null 2>&1; then
  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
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
