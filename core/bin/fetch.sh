# The download of the dfw program. The launcher reads this file for "dfw setup --binary"; the build
# writes the same text into install.sh, which is fetched alone. Edit it in core/bin/fetch.sh, then run
# "npm run build". Only functions; the caller sets REPO (<owner>/<repository>).
# The program gets its name only when it is complete, checked and executable (a rename in its own
# folder), so a run that fails or is killed leaves no dfw.

# dfw_platform: sets OS, ARCH and EXT as the release files are named.
dfw_platform() {
  EXT=""
  case "$(uname -s)" in
    Darwin) OS=darwin ;;
    Linux) OS=linux ;;
    MINGW* | MSYS* | CYGWIN*) OS=win32 EXT=".exe" ;;
    *) echo "dfw: unsupported OS $(uname -s)" >&2; return 1 ;;
  esac
  case "$(uname -m)" in
    arm64 | aarch64) ARCH=arm64 ;;
    x86_64 | amd64) ARCH=x64 ;;
    *) echo "dfw: unsupported CPU $(uname -m)" >&2; return 1 ;;
  esac
}

# dfw_get <https url>: the file on standard output, what went wrong on standard error. curl stays on
# https after a redirect; wget has no option for that (its --https-only is for recursive downloads).
dfw_get() {
  if command -v curl >/dev/null 2>&1; then
    curl --proto =https --proto-redir =https --connect-timeout 30 --speed-limit 1 --speed-time 60 -fsSL "$1"
  elif ! wget -qO- "$1"; then
    # "wget -q" does not say why.
    wget --spider "$1" >&2
    return 1
  fi
}

# dfw_read <https url>: a small text, in TEXT. 4: the server has no such file.
dfw_read() {
  TEXT=$(dfw_get "$1" 2>&1) && return 0
  case "$TEXT" in *"error: 404"* | *" 404 "*) return 4 ;; esac
  echo "dfw: could not read $1; nothing installed" >&2
  [ -z "$TEXT" ] || printf '%s\n' "$TEXT" | sed 's/^/  /' >&2
  return 1
}

# dfw_newest: the version of the newest release, in NEWEST.
dfw_newest() {
  dfw_read "https://api.github.com/repos/$REPO/releases/latest" || return 1
  NEWEST=$(printf '%s\n' "$TEXT" | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"v\{0,1\}\([^"]*\)".*/\1/p' | head -n 1)
  [ -n "$NEWEST" ]
}

# dfw_listed <version>: the checksum the release lists for this machine's file, in WANT, with the
# file's name in NAME and the release's address in FROM. 4: the release has no files (yet).
dfw_listed() {
  # The version becomes a part of an address and of a path.
  case "$1" in
    "" | .* | *..* | *[!0-9A-Za-z.-]*) echo "dfw: \"$1\" is not a version" >&2; return 1 ;;
  esac
  NAME="dfw-$1-$OS-$ARCH$EXT"
  FROM="https://github.com/$REPO/releases/download/v$1"
  dfw_read "$FROM/SHA256SUMS" || return $?
  WANT=$(printf '%s\n' "$TEXT" | tr -d '\r' | while read -r SUM FILE; do
    [ "${FILE#\*}" != "$NAME" ] || printf '%s ' "$SUM"
  done)
  WANT=${WANT% }
  case "$WANT" in *" "*) echo "dfw: SHA256SUMS of release v$1 lists $NAME more than once; nothing installed" >&2; return 1 ;; esac
  case "$WANT" in *[!0-9a-f]*) WANT="" ;; esac
  [ ${#WANT} = 64 ] || { echo "dfw: release v$1 has no binary for $OS-$ARCH; nothing installed" >&2; return 1; }
}

dfw_sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum <"$1"; else shasum -a 256 <"$1"; fi | cut -d' ' -f1
}

# dfw_fetch <version> <dfw home>: puts the program into <dfw home>/bin/<version>/; its path in DEST.
# 4: the release has no files (yet). Any failure installs nothing.
dfw_fetch() {
  dfw_platform || return 1
  echo "› dfw $1 for $OS-$ARCH"
  dfw_listed "$1" || return $?
  DEST_DIR="$2/bin/$1"
  DEST="$DEST_DIR/dfw$EXT"
  [ ! -d "$DEST" ] || { echo "dfw: $DEST is a folder, where the program belongs; nothing installed. Remove or rename it, then run this again" >&2; return 1; }
  mkdir -p "$DEST_DIR" || return 1
  # What killed runs left; not the file of another run that is still busy.
  find "$DEST_DIR" -name '.dfw.*' -type f -mmin +60 -exec rm -f {} + 2>/dev/null
  PART=$(mktemp "$DEST_DIR/.dfw.XXXXXX") || return 1
  trap dfw_clean EXIT
  trap 'exit 130' INT TERM HUP
  CODE=0
  dfw_place || CODE=1
  dfw_clean
  trap - EXIT INT TERM HUP
  return $CODE
}

# The file of this run, when it was not put in place, and the folder when nothing else is in it.
dfw_clean() {
  rm -f "$PART"
  rmdir "$DEST_DIR" 2>/dev/null || :
}

# Downloads into PART, checks it and gives it its name.
dfw_place() {
  dfw_get "$FROM/$NAME" >"$PART" || { echo "dfw: the download of $NAME did not finish; nothing installed" >&2; return 1; }
  [ "$(dfw_sha256 "$PART")" = "$WANT" ] || { echo "dfw: checksum mismatch for $NAME; nothing installed" >&2; return 1; }
  chmod 755 "$PART" || return 1
  # Windows does not replace a program that runs: right when it is the same one.
  mv -f "$PART" "$DEST" 2>/dev/null || [ "$(dfw_sha256 "$DEST" 2>/dev/null)" = "$WANT" ] ||
    { echo "dfw: could not write $DEST; nothing installed" >&2; return 1; }
  echo "  installed $DEST"
}
