#!/bin/sh
# Prova su un sistema pulito: installa il pacchetto, apre la finestra su uno schermo finto
# per 10 secondi. Ancora viva dopo 10 s (timeout = 124) = parte. Argomento: deb | arch | bin
set -eu
V="$1"; MODO="$2"
case "$MODO" in
  deb)  apt-get update -qq >/dev/null && apt-get install -y -qq xvfb "/out/organizer_${V}_amd64.deb" >/dev/null 2>&1
        PROG=organizer ;;
  arch) pacman -Sy --noconfirm --needed xorg-server-xvfb which >/dev/null 2>&1
        pacman -U --noconfirm "/out/organizer-$V-1-x86_64.pkg.tar.zst" >/dev/null
        PROG=organizer ;;
esac
command -v "$PROG" >/dev/null
test -f /usr/share/applications/organizer.desktop
set +e
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
XPID=$!
sleep 2
HOME=/tmp/casa DISPLAY=:99 timeout 10 "$PROG" >/tmp/out.txt 2>&1
R=$?
kill $XPID 2>/dev/null
set -e
if [ "$R" = 124 ] && ! grep -qi "error\|traceback" /tmp/out.txt; then
  echo "OK $(. /etc/os-release; echo "$PRETTY_NAME"): finestra aperta"
else
  echo "KO $(. /etc/os-release; echo "$PRETTY_NAME"): uscita $R"; cat /tmp/out.txt; exit 1
fi
