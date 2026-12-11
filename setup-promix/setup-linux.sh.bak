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
trap 'rm -f "$TMP" "$LOGO_TMP" "$UPDATE_TMP"' EXIT

say() { echo -e "\033[1;31m[$1][🌿]:\033[0m $2"; }

for cmd in curl wget jq sudo; do
  command -v "$cmd" >/dev/null || { say '!' "$cmd is required"; exit 1; }
done

say + "Finding the latest stable release..."
read -r URL TOTAL < <(
  curl -s "https://api.github.com/repos/$REPO/releases/latest" 2>/dev/null |
  jq -r --arg a "$ASSET" \
    '.assets[]? | select(.name==$a) | "\(.browser_download_url) \(.size)"' 2>/dev/null
)
[ -n "${URL:-}" ] || { say '!' "No stable release with an asset named '$ASSET' found"; exit 1; }

say + "Setting up the place..."
sudo mkdir -p "$DIR"

say + "Starting the download..."
wget -q -O "$TMP" "$URL" &
PID=$!

draw() {  # $1 = filled cells, $2 = percent
  local bar; bar=$(printf '%*s' "$1" '' | tr ' ' '-')
  printf "\r\033[1;31m[%s>%*s]\033[0m %s%%" "$bar" $(( WIDTH - $1 )) '' "$2"
}

while kill -0 "$PID" 2>/dev/null; do
  CUR=$(stat -c%s "$TMP" 2>/dev/null || echo 0)
  PCT=$(( CUR * 100 / TOTAL ))
  draw $(( PCT * WIDTH / 100 )) "$PCT"
  sleep 0.1
done

wait "$PID"; RC=$?
[ "$RC" -eq 0 ] && draw "$WIDTH" 100
echo

if [ "$RC" -ne 0 ] || [ ! -s "$TMP" ]; then
  say '!' "Download failed, nothing was changed."
  exit 1
fi

say + "Installing..."
sudo install -m 755 "$TMP" "$DIR/$ASSET"

say + "Downloading the logo..."
if wget -q -O "$LOGO_TMP" "$LOGO_URL" && [ -s "$LOGO_TMP" ]; then
  sudo install -m 644 "$LOGO_TMP" "$DIR/promix.png"
else
  say '!' "Could not fetch the logo (continuing without it)"
fi

say + "Downloading the update script..."
HAVE_UPDATER=0
if wget -q -O "$UPDATE_TMP" "$UPDATE_FILE_URL" && [ -s "$UPDATE_TMP" ]; then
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
if sudo wget -q -O "$ADIR/promix.desktop" "$DESKTOP_URL"; then
  sudo chmod 644 "$ADIR/promix.desktop"
else
  say '!' "Could not fetch promix.desktop (app menu entry skipped)"
fi

say = "I am done... run 'promix' to start, 'promix-update' to update."
