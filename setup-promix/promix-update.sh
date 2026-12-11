#!/usr/bin/env bash
# promix-update: update Promix to the latest stable release
set -u

URL="https://github.com/0exu/promix/releases/latest/download/promix"
DIR="/usr/share/promix"
FILE="promix"
WIDTH=40
TMP="$(mktemp)"
trap 'rm -f "$TMP"' EXIT

say() { echo -e "\033[1;31m[$1][🌿]:\033[0m $2"; }

say + "Starting download..."

# total size (last Content-Length after GitHub's redirects)
TOTAL=$(curl -sIL "$URL" | awk 'tolower($1)=="content-length:"{gsub("\r","",$2); n=$2} END{print n+0}')

wget -q -O "$TMP" "$URL" &
PID=$!

i=0
while kill -0 "$PID" 2>/dev/null; do
  CUR=$(stat -c%s "$TMP" 2>/dev/null || echo 0)
  if [ "$TOTAL" -gt 0 ]; then
    PCT=$(( CUR * 100 / TOTAL ))
    FILLED=$(( PCT * WIDTH / 100 ))
  else                       # size unknown: bounce the arrow
    PCT=">>"
    FILLED=$(( i % WIDTH )); i=$((i+1))
  fi
  BAR=$(printf '%*s' "$FILLED" '' | tr ' ' '-')
  printf "\r\033[1;31m[%s>%*s]\033[0m %s%%" "$BAR" $(( WIDTH - FILLED )) '' "$PCT"
  sleep 0.1
done

wait "$PID"; RC=$?
if [ "$RC" -eq 0 ] && [ "$TOTAL" -gt 0 ]; then
  BAR=$(printf '%*s' "$WIDTH" '' | tr ' ' '-')
  printf "\r\033[1;31m[%s>]\033[0m 100%%" "$BAR"
fi
echo

if [ "$RC" -ne 0 ] || [ ! -s "$TMP" ]; then
  say '!' "Download failed, old file kept."
  exit 1
fi

say + "Installing..."
sudo install -m 755 "$TMP" "$DIR/$FILE.new" && sudo mv -f "$DIR/$FILE.new" "$DIR/$FILE"
#sudo chmod u+x "$DIR/$FILE"   # explicit, as you wanted

say = "I am done..."
