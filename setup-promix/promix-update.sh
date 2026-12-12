#!/usr/bin/env bash
# promix-update: update Promix to the latest stable release
set -euo pipefail

REPO="0exu/promix"
ASSET="promix"
DIR="/usr/share/promix"
FILE="promix"
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/promix-update"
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
LOG="$CACHE/aria2.log"
ERRLOG="$CACHE/aria2.err"
rm -f "$TMP" "$TMP.aria2" "$LOG" "$ERRLOG"
touch "$LOG" "$ERRLOG"
trap 'rm -f "$TMP" "$TMP.aria2" "$LOG" "$ERRLOG"' EXIT

for cmd in curl jq sudo sha256sum; do
  command -v "$cmd" >/dev/null || { say '!' "$cmd is required"; exit 1; }
done

# ---------- resolve download URL + expected sha256 ----------
say + "Finding the latest stable release..."
URL=""
TOTAL=0
SHA=""
META=$(curl -fsSL --retry 3 --retry-delay 2 --max-time 30 \
       "https://api.github.com/repos/$REPO/releases/latest" 2>/dev/null || true)
if [ -n "$META" ]; then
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

say + "Starting download..."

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
if [ -n "$SHA" ]; then
  ACTUAL=$(sha256sum "$TMP" | awk '{print $1}')
  if [ "$ACTUAL" != "$SHA" ]; then
    say '!' "Checksum mismatch — download corrupt, old file kept."
    exit 1
  fi
  say + "Checksum OK."
else
  say '!' "No checksum available; skipping verification."
fi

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

say "=" "I am done..."
