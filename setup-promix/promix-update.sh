#!/usr/bin/env bash
LUSER=$USER
URL="https://github.com/0exu/promix/releases/latest/download/promix"
DIR="/usr/share/promix"
FILE="promix"
TMP="$(mktemp)"
WIDTH=40

echo -e "\033[1;31m[+][🌿]:\033[0m Starting download..."

# total size (last Content-Length after GitHub's redirects)
TOTAL=$(curl -sIL "$URL" | awk 'tolower($1)=="content-length:"{gsub("\r","",$2); n=$2} END{print n+0}')

# download quietly in the background, no sudo needed for /tmp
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
echo

if [ "$RC" -ne 0 ] || [ ! -s "$TMP" ]; then
  echo -e "\033[1;31m[!][🌿]:\033[0m Download failed, old file kept."
  rm -f "$TMP"; exit 1
fi

echo -e "\033[1;31m[+][🌿]:\033[0m Installing..."
sudo mv "$TMP" "$DIR/$FILE"
sudo chown $LUSER "$DIR/$FILE"
sudo chmod u+x "$DIR/$FILE"
echo -e "\033[1;31m[=][🌿]:\033[0m I am done..."
