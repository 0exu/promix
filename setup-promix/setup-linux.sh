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

CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/promix-setup"
mkdir -p "$CACHE" 2>/dev/null || CACHE="${TMPDIR:-/tmp}"
WORK="$(mktemp -d "$CACHE/promix-setup.XXXXXX")" || exit 1
TMP="$WORK/$ASSET"
LOGO_TMP="$WORK/promix.png"
UPDATE_TMP="$WORK/promix-update.sh"
DESK_TMP="$WORK/promix.desktop"
LOG="$WORK/download.log"
ERRLOG="$WORK/download.err"
: >"$LOG"; : >"$ERRLOG"
trap 'rm -rf "$WORK"' EXIT

say() { echo -e "\033[1;31m[$1][🌿]:\033[0m $2"; }

draw() {  # $1 = filled cells, $2 = percent text, $3 = extra label
  local bar; bar=$(printf '%*s' "$1" '' | tr ' ' '-')
  printf "\r\033[1;31m[%s>%*s]\033[0m %s%%  %s" \
         "$bar" $(( WIDTH - $1 )) '' "$2" "${3:-}"
}

# download <url> <dest-file> [total-bytes]
# aria2c (16 connections) when available, curl otherwise.
download() {
  local url="$1" dest="$2" total="${3:-0}" pid rc cur pct line got dl eta
  : >"$LOG"; : >"$ERRLOG"

  if command -v aria2c >/dev/null 2>&1 && [ "$total" -ge 1048576 ]; then
    local std=""
    command -v stdbuf >/dev/null 2>&1 && std="stdbuf -oL -eL"
    $std aria2c -x16 -s16 -k1M --file-allocation=none --allow-overwrite=true \
           --auto-file-renaming=false --summary-interval=0 --console-log-level=warn \
           --max-tries=3 --retry-wait=2 --timeout=30 -l "$ERRLOG" \
           -d "$WORK" -o "$(basename "$dest")" "$url" >"$LOG" 2>&1 </dev/null &
    pid=$!

    while kill -0 "$pid" 2>/dev/null; do
      line=$(tr '\r' '\n' <"$LOG" 2>/dev/null | grep '^\[#' | tail -n1 || true)
      pct=$(sed -n 's/.*(\([0-9]\+\)%).*/\1/p' <<<"$line")
      got=$(sed -n 's/^\[#[^ ]* \([0-9.]*[KMG]iB\)\/.*/\1/p' <<<"$line")
      dl=$(sed -n 's/.*DL:\([0-9.]*[KMG]iB\).*/\1/p' <<<"$line")
      eta=$(sed -n 's/.*ETA:\([0-9a-z]*\).*/\1/p' <<<"$line")
      if [ -n "$pct" ]; then
        draw "$(( pct * WIDTH / 100 ))" "$pct" "${got:-?} ${dl:-?}/s ETA:${eta:-?}"
      else
        draw 0 0 "connecting..."
      fi
      sleep 0.2
    done
  else
    if [ "$total" -ge 1048576 ] && ! command -v aria2c >/dev/null 2>&1; then
      say '!' "aria2c not found; using curl (single connection, slower)"
    fi
    if [ "$total" -le 0 ]; then
      total=$(curl -sIL --retry 2 --max-time 20 "$url" 2>/dev/null |
              awk 'tolower($1)=="content-length:"{gsub("\r","",$2); n=$2} END{print n+0}')
    fi
    curl -fLsS --retry 3 --retry-delay 2 --connect-timeout 10 -o "$dest" "$url" </dev/null &
    pid=$!

    while kill -0 "$pid" 2>/dev/null; do
      cur=$(stat -c%s "$dest" 2>/dev/null || echo 0)
      if [ "$total" -gt 0 ]; then
        pct=$(( cur * 100 / total )); [ "$pct" -gt 100 ] && pct=100
        draw "$(( pct * WIDTH / 100 ))" "$pct" "$(( cur / 1048576 )) MB"
      else
        draw 0 ">>" "$(( cur / 1048576 )) MB"
      fi
      sleep 0.2
    done
  fi

  wait "$pid"; rc=$?
  [ "$rc" -eq 0 ] && draw "$WIDTH" 100
  echo
  if [ "$rc" -ne 0 ] && [ -s "$ERRLOG" ]; then
    tail -n 3 "$ERRLOG" >&2
  fi
  return "$rc"
}

for cmd in curl jq sudo sha256sum; do
  command -v "$cmd" >/dev/null || { say '!' "$cmd is required"; exit 1; }
done

# Ask for the sudo password now, before any progress bar is drawn
say + "Asking for sudo access..."
sudo -v </dev/tty || { say '!' "sudo failed"; exit 1; }

say + "Finding the latest stable release..."
META=$(curl -fsSL --connect-timeout 10 --max-time 20 \
       "https://api.github.com/repos/$REPO/releases/latest" 2>/dev/null </dev/null || true)
URL=""
TOTAL=0
TAG=""
SHA=""
if [ -n "$META" ]; then
  TAG=$(jq -r '.tag_name // empty' <<<"$META" 2>/dev/null || true)
  URL=$(jq -r --arg a "$ASSET" \
        '[.assets[]? | select(.name==$a)][0].browser_download_url // empty' <<<"$META" 2>/dev/null || true)
  TOTAL=$(jq -r --arg a "$ASSET" \
          '[.assets[]? | select(.name==$a)][0].size // 0' <<<"$META" 2>/dev/null || true)
  SHA=$(jq -r --arg a "$ASSET" \
        '[.assets[]? | select(.name==$a)][0].digest // ""' <<<"$META" 2>/dev/null || true)
  SHA=${SHA#sha256:}
fi
if [ -z "$URL" ]; then
  URL="https://github.com/$REPO/releases/latest/download/$ASSET"
  CODE=$(curl -sIL -o /dev/null -w '%{http_code}' --connect-timeout 10 --max-time 20 "$URL" </dev/null || true)
  [ "$CODE" = "200" ] || { say '!' "No stable release with an asset named '$ASSET' found"; exit 1; }
  TOTAL=$(curl -sIL --retry 2 --max-time 20 "$URL" 2>/dev/null |
          awk 'tolower($1)=="content-length:"{gsub("\r","",$2); n=$2} END{print n+0}')
fi
TOTAL="${TOTAL:-0}"

if [ -z "$TAG" ]; then
  TAG=$(curl -sI --max-time 20 "$URL" |
        sed -n 's#^[Ll]ocation: .*/download/\([^/]*\)/.*#\1#p' | tr -d '\r' | head -n1)
fi

if ! [[ "$SHA" =~ ^[0-9a-fA-F]{64}$ ]]; then
  say '!' "No valid SHA-256 checksum available; refusing to install unverified binary."
  exit 1
fi
SHA=$(printf '%s' "$SHA" | tr 'A-F' 'a-f')

say + "Setting up the place..."
sudo mkdir -p "$DIR"

# ---------- report old and new versions ----------
OLD_VERSION=""
if [ -r "$DIR/version" ]; then
  OLD_VERSION=$(head -n1 "$DIR/version" 2>/dev/null | tr -d '[:space:]' || true)
fi
if [ -f "$DIR/$ASSET" ]; then
  [ -n "$OLD_VERSION" ] || OLD_VERSION="unknown"
else
  OLD_VERSION="not installed"
fi

TARGET_VERSION="${TAG:-latest}"
say + "Current version: $OLD_VERSION"
say + "Target version:  $TARGET_VERSION"
if [ -n "$TAG" ] && [ "$OLD_VERSION" = "$TAG" ]; then
  say + "Already on $TAG; reinstalling the same release."
fi

say + "Starting the download..."
if ! download "$URL" "$TMP" "$TOTAL" || [ ! -s "$TMP" ]; then
  say '!' "Download failed, nothing was changed."
  exit 1
fi

ACTUAL=$(sha256sum "$TMP" | awk '{print $1}')
if [ "$ACTUAL" != "$SHA" ]; then
  say '!' "Checksum mismatch, nothing was changed."
  exit 1
fi
say + "Checksum OK."

say + "Installing..."
sudo install -m 755 "$TMP" "$DIR/$ASSET.new"
sudo mv -f "$DIR/$ASSET.new" "$DIR/$ASSET"

if [ -n "$TAG" ]; then
  printf '%s\n' "$TAG" > "$WORK/promix.version"
  if sudo install -m 644 "$WORK/promix.version" "$DIR/version.new" &&
     sudo mv -f "$DIR/version.new" "$DIR/version"; then
    :
  else
    say '!' "Could not record version metadata (continuing)."
  fi
fi

say + "Downloading the logo..."
if download "$LOGO_URL" "$LOGO_TMP" && [ -s "$LOGO_TMP" ]; then
  sudo install -m 644 "$LOGO_TMP" "$DIR/promix.png"
  sudo rm -f "$DIR/promix.svg"
else
  say '!' "Could not fetch the logo (continuing without it)"
fi

# Prefer the updater from this checkout when setup runs locally; otherwise fetch
# it from main. Either way, an already-installed updater gets refreshed.
say + "Updating the update command..."
HAVE_UPDATER=0
UPDATE_OK=0
SELF="${BASH_SOURCE[0]:-}"
SELF_DIR=""
if [ -n "$SELF" ] && [ -f "$SELF" ]; then
  SELF_DIR=$(cd -- "$(dirname -- "$SELF")" && pwd)
fi
if [ -n "$SELF_DIR" ] && [ -f "$SELF_DIR/promix-update.sh" ]; then
  cp "$SELF_DIR/promix-update.sh" "$UPDATE_TMP"
  bash -n "$UPDATE_TMP" 2>/dev/null && UPDATE_OK=1
fi
if [ "$UPDATE_OK" -eq 0 ]; then
  if download "$UPDATE_FILE_URL" "$UPDATE_TMP" && [ -s "$UPDATE_TMP" ] &&
     bash -n "$UPDATE_TMP" 2>/dev/null; then
    UPDATE_OK=1
  fi
fi
if [ "$UPDATE_OK" -eq 1 ]; then
  sudo install -m 755 "$UPDATE_TMP" "$DIR/promix-update.sh.new"
  sudo mv -f "$DIR/promix-update.sh.new" "$DIR/promix-update.sh"
  HAVE_UPDATER=1
else
  say '!' "Could not fetch promix-update.sh (old one kept)"
fi

say + "Linking commands..."
sudo mkdir -p "$BIN_DIR"
sudo ln -sfn "$DIR/$ASSET" "$BIN_DIR/promix"
if [ "$HAVE_UPDATER" -eq 1 ]; then
  sudo ln -sfn "$DIR/promix-update.sh" "$BIN_DIR/promix-update"
fi

say + "Application setup time..."
if download "$DESKTOP_URL" "$DESK_TMP" && [ -s "$DESK_TMP" ]; then
  sudo install -m 644 "$DESK_TMP" "$ADIR/promix.desktop"
else
  say '!' "Could not fetch promix.desktop (app menu entry skipped)"
fi

if [ "$OLD_VERSION" = "not installed" ]; then
  say "=" "I am done... Promix $TARGET_VERSION installed. Run 'promix' to start, 'promix-update' to update."
elif [ "$OLD_VERSION" = "$TARGET_VERSION" ]; then
  say "=" "I am done... Promix $TARGET_VERSION reinstalled. Run 'promix' to start, 'promix-update' to update."
else
  say "=" "I am done... Promix updated: $OLD_VERSION -> $TARGET_VERSION. Run 'promix' to start, 'promix-update' to update."
fi
