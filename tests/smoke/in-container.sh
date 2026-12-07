#!/bin/sh
# Runs inside one Linux container of the release workflow (release-binaries.yml, step "install.sh
# and the binary in old and musl Linux containers"): install.sh against the fake release, then the
# installed binary. No Node.js here: the fake curl, claude and copilot on PATH are sh scripts from
# tests/support/ (fake-release.mjs, fake-hosts.mjs).
#   sh in-container.sh glibc|musl     the C library of the container's system
# Needs DFW_VERSION, install.sh at /dfw/install.sh. Output is read whole and matched with case
# (a pipe into grep -q can fail under pipefail).
set -u
libc=${1:-}
case "$libc" in glibc | musl) ;; *) echo "usage: in-container.sh glibc|musl" >&2; exit 2 ;; esac
: "${DFW_VERSION:?DFW_VERSION is not set}"
export FAKE_LOG=/tmp/fake-calls.log FAKE_LIST='[]'

fail() {
  echo "in-container ($libc): $1" >&2
  [ -n "${2:-}" ] && printf '%s\n' "$2" >&2
  exit 1
}

out=$(sh /dfw/install.sh --no-runtime 2>&1) || fail "install.sh exited $?" "$out"
printf '%s\n' "$out"
dfw="$HOME/.local/bin/dfw"
[ -x "$dfw" ] || fail "install.sh made no $dfw"

out=$("$dfw" version 2>&1) || fail "dfw version exited $?" "$out"
case "$out" in "dfw $DFW_VERSION (native)"*) ;; *) fail "dfw version printed something else" "$out" ;; esac
echo "$out"

# The doctor exits 1 when something it checks is missing (no host plugin, no browser); any other
# code (a crash, a signal) fails.
doctor=$("$dfw" doctor 2>&1)
code=$?
case "$code" in 0 | 1) ;; *) fail "dfw doctor exited $code" "$doctor" ;; esac
printf '%s\n' "$doctor"

mkdir -p /tmp/project && cd /tmp/project || fail "no /tmp/project"
out=$("$dfw" init 2>&1) || fail "dfw init exited $?" "$out"
out=$("$dfw" lint 2>&1) || fail "dfw lint exited $?" "$out"
echo "init and lint: ok"

[ "$libc" = musl ] || exit 0

# Without glibc dfw downloads no headless Chrome (a glibc build): it names the system Chromium and
# DFW_BROWSER instead, and leaves no browser folder behind.
out=$("$dfw" setup --browser 2>&1)
code=$?
[ "$code" = 1 ] || fail "dfw setup --browser exited $code, not 1" "$out"
case "$out" in *"apk add chromium"*) ;; *) fail "setup --browser does not name apk add chromium" "$out" ;; esac
case "$out" in *DFW_BROWSER*) ;; *) fail "setup --browser does not name DFW_BROWSER" "$out" ;; esac
[ ! -e "$HOME/.config/dfw/browser" ] || fail "setup --browser left $HOME/.config/dfw/browser"
echo "setup --browser: refused with the next step"

# The doctor's browser line is a warning with the same next step.
line=""
saved=$IFS
IFS='
'
set -f
for l in $doctor; do
  case "$l" in *"browser for screenshots"*) line=$l ;; esac
done
set +f
IFS=$saved
case "$line" in *WARN*"apk add chromium"*DFW_BROWSER*) ;; *) fail "the doctor's browser line is not a WARN with the next step: $line" "$doctor" ;; esac
echo "doctor browser line: $line"
