#!/usr/bin/env bash
# promix-update: update Promix to the latest stable release
set -euo pipefail

REPO="0exu/promix"
ASSET="promix"
DIR="/usr/share/promix"
FILE="promix"
VERSION_FILE="$DIR/version"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/promix-update"
LOGO_URL="https://raw.githubusercontent.com/$REPO/main/Ui-components/promix.png"
WIDTH=40

say() { echo -e "\033[1;31m[$1][🌿]:\033[0m $2"; }

draw_bar() {  # draw_bar <percent> <label>
  local pct="$1" filled bar
  [ "$pct" -gt 100 ] && pct=100
  filled=$(( pct * WIDTH / 100 ))
  bar=$(printf '%*s' "$filled" '' | tr ' ' '-')
  printf "\r\033[1;31m[%s>%*s]\033[0m %3s%%  %s" \
         "$bar" $(( WIDTH - filled )) '' "$pct" "$2"
}

mkdir -p "$CACHE"
TMP="$CACHE/promix.download"
VERSION_TMP="$CACHE/promix.version"
LOGO_TMP="$CACHE/promix.png"
LOG="$CACHE/aria2.log"
ERRLOG="$CACHE/aria2.err"
rm -f "$TMP" "$TMP.aria2" "$VERSION_TMP" "$LOGO_TMP" "$LOG" "$ERRLOG"
touch "$LOG" "$ERRLOG"
trap 'rm -f "$TMP" "$TMP.aria2" "$VERSION_TMP" "$LOGO_TMP" "$LOG" "$ERRLOG"' EXIT

for cmd in curl jq sudo sha256sum; do
  command -v "$cmd" >/dev/null || { say '!' "$cmd is required"; exit 1; }
done

# Existing installs predate the version file. Match the installed binary
# against release asset digests to recover their version on the first run.
detect_installed_version() {
  local hash meta n page tag
  [ -f "$DIR/$FILE" ] || return 0
  hash=$(sha256sum "$DIR/$FILE" | awk '{print $1}') || return 0
  for page in 1 2 3; do
    meta=$(curl -fsSL --retry 1 --retry-delay 1 --max-time 20 \
           "https://api.github.com/repos/$REPO/releases?per_page=100&page=$page" 2>/dev/null) || break
    n=$(jq 'length' <<<"$meta" 2>/dev/null || echo 0)
    if [ "$n" -eq 0 ]; then
      break
    fi
    tag=$(jq -r --arg h "$hash" --arg a "$ASSET" '
      [ .[] | .tag_name as $t | .assets[]? |
        select(.name == $a) |
        select((.digest // "") == ("sha256:" + $h)) | $t
      ][0] // empty
    ' <<<"$meta" 2>/dev/null || true)
    if [ -n "$tag" ]; then
      printf '%s\n' "$tag"
      return 0
    fi
  done
}

save_version() {
  [ -n "$TAG" ] || return 0
  printf '%s\n' "$TAG" > "$VERSION_TMP"
  sudo install -m 644 "$VERSION_TMP" "$VERSION_FILE.new"
  sudo mv -f "$VERSION_FILE.new" "$VERSION_FILE"
}

# ---------- resolve download URL + expected sha256 ----------
say + "Finding the latest stable release..."
URL=""
TOTAL=0
TAG=""
SHA=""
META=$(curl -fsSL --retry 3 --retry-delay 2 --max-time 30 \
       "https://api.github.com/repos/$REPO/releases/latest" 2>/dev/null || true)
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
  # API rate-limited/down: use the stable latest/download URL instead
  URL="https://github.com/$REPO/releases/latest/download/$ASSET"
  CODE=$(curl -sIL -o /dev/null -w '%{http_code}' --connect-timeout 10 --max-time 20 "$URL" || true)
  if [ "$CODE" != "200" ]; then
    say '!' "No stable release with an asset named '$ASSET' found"
    exit 1
  fi
  TOTAL=$(curl -sIL --retry 2 --max-time 20 "$URL" |
          awk 'tolower($1)=="content-length:"{gsub("\r","",$2); n=$2} END{print n+0}')
fi
TOTAL="${TOTAL:-0}"

if [ -z "$TAG" ]; then
  TAG=$(curl -sI --max-time 20 "$URL" |
        sed -n 's#^[Ll]ocation: .*/download/\([^/]*\)/.*#\1#p' | tr -d '\r' | head -n1)
fi

# ---------- report old and new versions ----------
OLD_VERSION=""
if [ -f "$DIR/$FILE" ]; then
  if [ -r "$VERSION_FILE" ]; then
    OLD_VERSION=$(head -n1 "$VERSION_FILE" 2>/dev/null | tr -d '[:space:]' || true)
  fi
  if [ -z "$OLD_VERSION" ]; then
    say + "Detecting installed version..."
    OLD_VERSION=$(detect_installed_version || true)
  fi
else
  OLD_VERSION="not installed"
fi

TARGET_VERSION="${TAG:-latest}"
say + "Current version: ${OLD_VERSION:-unknown}"
say + "Target version:  $TARGET_VERSION"
if [ -n "$TAG" ] && [ "$OLD_VERSION" = "$TAG" ]; then
  say "=" "Already up to date: $TAG. Nothing to install."
  exit 0
fi

if ! [[ "$SHA" =~ ^[0-9a-fA-F]{64}$ ]]; then
  say '!' "No valid SHA-256 checksum available; refusing to install unverified binary."
  exit 1
fi
SHA=$(printf '%s' "$SHA" | tr 'A-F' 'a-f')

say + "Downloading Promix $TARGET_VERSION..."

# ---------- download (aria2c preferred) ----------
if command -v aria2c >/dev/null 2>&1; then
  # stdbuf keeps aria2's progress readout line-buffered, so we can parse it live
  STD=""
  command -v stdbuf >/dev/null 2>&1 && STD="stdbuf -oL -eL"
  $STD aria2c -x16 -s16 -k1M --file-allocation=none --allow-overwrite=true \
         --auto-file-renaming=false --summary-interval=0 --console-log-level=warn \
         --max-tries=3 --retry-wait=2 --timeout=30 -l "$ERRLOG" \
         -d "$CACHE" -o "$(basename "$TMP")" "$URL" >"$LOG" 2>&1 &
  PID=$!

  while kill -0 "$PID" 2>/dev/null; do
    LINE=$(tr '\r' '\n' <"$LOG" 2>/dev/null | grep '^\[#' | tail -n1 || true)
    PCT=$(sed -n 's/.*(\([0-9]\+\)%).*/\1/p' <<<"$LINE")
    GOT=$(sed -n 's/^\[#[^ ]* \([0-9.]*[KMG]iB\)\/.*/\1/p' <<<"$LINE")
    DL=$(sed -n 's/.*DL:\([0-9.]*[KMG]iB\).*/\1/p' <<<"$LINE")
    ETA=$(sed -n 's/.*ETA:\([0-9a-z]*\).*/\1/p' <<<"$LINE")
    if [ -n "$PCT" ]; then
      draw_bar "$PCT" "${GOT:-?}  ${DL:-?}/s  ETA:${ETA:-?}   "
    else
      printf '\r\033[1;31m[>%*s]\033[0m   0%%  connecting...   ' $(( WIDTH - 1 )) ''
    fi
    sleep 0.25
  done
else
  say '!' "aria2c not found; using curl (single connection, slower)"
  curl -fLsS --retry 3 --retry-delay 2 --connect-timeout 10 -o "$TMP" "$URL" &
  PID=$!

  START=$(date +%s)
  while kill -0 "$PID" 2>/dev/null; do
    CUR=$(stat -c%s "$TMP" 2>/dev/null || echo 0)
    if [ "$TOTAL" -gt 0 ]; then
      PCT=$(( CUR * 100 / TOTAL ))
      ELAPSED=$(( $(date +%s) - START )); [ "$ELAPSED" -lt 1 ] && ELAPSED=1
      draw_bar "$PCT" "$(( CUR / 1048576 )) MB  $(( CUR / ELAPSED / 1048576 )) MB/s   "
    else
      printf '\r\033[1;31m[>%*s]\033[0m  %s MB   ' \
             $(( WIDTH - 1 )) '' "$(( CUR / 1048576 ))"
    fi
    sleep 0.25
  done
fi

RC=0
wait "$PID" || RC=$?
echo

if [ "$RC" -ne 0 ] || [ ! -s "$TMP" ]; then
  say '!' "Download failed, old file kept."
  [ -s "$ERRLOG" ] && tail -n 3 "$ERRLOG"
  exit 1
fi

# ---------- verify ----------
ACTUAL=$(sha256sum "$TMP" | awk '{print $1}')
if [ "$ACTUAL" != "$SHA" ]; then
  say '!' "Checksum mismatch — download corrupt, old file kept."
  exit 1
fi
say + "Checksum OK."

MAGIC=$(head -c4 "$TMP" | od -An -tx1 | tr -d ' \n')
if [ "$MAGIC" != "7f454c46" ]; then
  say '!' "Downloaded file is not a Linux executable, old file kept."
  exit 1
fi

# ---------- install ----------
say + "Installing..."
sudo mkdir -p "$DIR"
sudo install -m 755 "$TMP" "$DIR/$FILE.new"
sudo mv -f "$DIR/$FILE.new" "$DIR/$FILE"

if ! save_version; then
  say '!' "Could not record version metadata (continuing)."
fi

    # ---------- update logo (only runs when a new release was installed) ----------
say + "Updating logo..."
if curl -fsSL --retry 3 --retry-delay 2 --connect-timeout 10 -o "$LOGO_TMP" "$LOGO_URL" && [ -s "$LOGO_TMP" ]; then
  LOGO_MAGIC=$(head -c4 "$LOGO_TMP" | od -An -tx1 | tr -d ' \n')
  if [ "$LOGO_MAGIC" = "89504e47" ]; then
    sudo install -m 644 "$LOGO_TMP" "$DIR/promix.png.new"
    sudo mv -f "$DIR/promix.png.new" "$DIR/promix.png"
    sudo rm -f "$DIR/promix.svg"
  else
    say '!' "Downloaded logo is not a valid PNG (keeping existing icon)."
  fi
else
  say '!' "Could not fetch logo (keeping existing icon)."
fi

if [ "$OLD_VERSION" = "not installed" ]; then
  say "=" "Done — Promix $TARGET_VERSION installed."
else
  say "=" "Done — Promix updated: $OLD_VERSION -> $TARGET_VERSION"
fi
