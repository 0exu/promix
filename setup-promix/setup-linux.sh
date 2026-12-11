#!/usr/bin/env bash
# Setup script for Promix (Linux), stable releases only
set -u

REPO="0exu/promix"
ASSET="promix"
DIR="/usr/share/promix"
ADIR="/usr/share/applications"
BIN_DIR="/usr/local/bin"
DESKTOP_URL="https://raw.githubusercontent.com/$REPO/main/setup-promix/promix.desktop"
UPDATE_FILE_URL="https://raw.githubusercontent.com/$REPO/main/setup-promix/promix-update.sh"
LOGO_URL="https://raw.githubusercontent.com/$REPO/main/Ui-components/promix.png"
WIDTH=40
TMP="$(mktemp)"
LOGO_TMP="$(mktemp)"
UPDATE_TMP="$(mktemp)"
DESK_TMP="$(mktemp)"
trap 'rm -f "$TMP" "$LOGO_TMP" "$UPDATE_TMP" "$DESK_TMP"' EXIT

say() { echo -e "\033[1;31m[$1][🌿]:\033[0m $2"; }

draw() {  # $1 = filled cells, $2 = percent text
  local bar; bar=$(printf '%*s' "$1" '' | tr ' ' '-')
  printf "\r\033[1;31m[%s>%*s]\033[0m %s%%" "$bar" $(( WIDTH - $1 )) '' "$2"
}

# download <url> <dest-file> [total-bytes]
# Shows the progress bar; returns wget's exit code.
# Exact bar when total-bytes is given, bouncing arrow otherwise.
download() {
  local url="$1" dest="$2" total="${3:-0}" pid rc cur pct filled i=0

  wget -q -4 --timeout=10 --tries=2 -O "$dest" "$url" </dev/null &
  pid=$!

  while kill -0 "$pid" 2>/dev/null; do
    cur=$(stat -c%s "$dest" 2>/dev/null || echo 0)
    if [ "$total" -gt 0 ]; then
      pct=$(( cur * 100 / total )); [ "$pct" -gt 100 ] && pct=100
      filled=$(( pct * WIDTH / 100 ))
    else
      pct=">>"
      filled=$(( i % WIDTH )); i=$((i+1))
    fi
    draw "$filled" "$pct"
    sleep 0.05
  done

  wait "$pid"; rc=$?
  [ "$rc" -eq 0 ] && draw "$WIDTH" 100
  echo
  return "$rc"
}

for cmd in curl wget jq sudo; do
  command -v "$cmd" >/dev/null || { say '!' "$cmd is required"; exit 1; }
done

# Ask for the sudo password now, before any progress bar is drawn
say + "Asking for sudo access..."
sudo -v </dev/tty || { say '!' "sudo failed"; exit 1; }

say + "Finding the latest stable release..."
read -r URL TOTAL < <(
  curl -s4 --connect-timeout 10 --max-time 20 \
    "https://api.github.com/repos/$REPO/releases/latest" 2>/dev/null </dev/null |
  jq -r --arg a "$ASSET" \
    '.assets[]? | select(.name==$a) | "\(.browser_download_url) \(.size)"' 2>/dev/null
)
[ -n "${URL:-}" ] || { say '!' "No stable release with an asset named '$ASSET' found"; exit 1; }
TOTAL="${TOTAL:-0}"

say + "Setting up the place..."
sudo mkdir -p "$DIR"

say + "Starting the download..."
if ! download "$URL" "$TMP" "$TOTAL" || [ ! -s "$TMP" ]; then
  say '!' "Download failed, nothing was changed."
  exit 1
fi

say + "Installing..."
sudo install -m 755 "$TMP" "$DIR/$ASSET"

say + "Downloading the logo..."
if download "$LOGO_URL" "$LOGO_TMP" && [ -s "$LOGO_TMP" ]; then
  sudo install -m 644 "$LOGO_TMP" "$DIR/promix.png"
else
  say '!' "Could not fetch the logo (continuing without it)"
fi

say + "Downloading the update script..."
HAVE_UPDATER=0
if download "$UPDATE_FILE_URL" "$UPDATE_TMP" && [ -s "$UPDATE_TMP" ]; then
  sudo install -m 755 "$UPDATE_TMP" "$DIR/promix-update.sh"
  HAVE_UPDATER=1
else
  say '!' "Could not fetch promix-update.sh (update command skipped)"
fi

say + "Linking commands..."
sudo mkdir -p "$BIN_DIR"
sudo ln -sf "$DIR/$ASSET" "$BIN_DIR/promix"
if [ "$HAVE_UPDATER" -eq 1 ]; then
  sudo ln -sf "$DIR/promix-update.sh" "$BIN_DIR/promix-update"
fi

say + "Application setup time..."
if download "$DESKTOP_URL" "$DESK_TMP" && [ -s "$DESK_TMP" ]; then
  sudo install -m 644 "$DESK_TMP" "$ADIR/promix.desktop"
else
  say '!' "Could not fetch promix.desktop (app menu entry skipped)"
fi

say = "I am done... run 'promix' to start, 'promix-update' to update."
