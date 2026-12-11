#!/bin/sh
# Prova dell'AppImage su un sistema pulito: mette solo uno schermo finto, poi apre la finestra per
# 10 secondi (ancora viva = parte) e lancia un comando senza finestra. Nei container non c'e' FUSE:
# l'AppImage si estrae da sola (APPIMAGE_EXTRACT_AND_RUN), su un PC vero si monta e basta.
# Un desktop vero ha sempre fontconfig e almeno un font: senza, Tk non disegna niente. Qui si mettono.
# Argomenti: versione, famiglia (apt | apt-vecchio | dnf | zypper | pacman)
set -eu
V="$1"; FAMIGLIA="$2"
case "$FAMIGLIA" in
  apt-vecchio)   # distribuzione fuori supporto: i pacchetti stanno nell'archivio
        sed -i -e 's|deb.debian.org|archive.debian.org|g' -e 's|security.debian.org|archive.debian.org|g' -e '/-updates/d' /etc/apt/sources.list
        apt-get -o Acquire::Check-Valid-Until=false update -qq >/dev/null && apt-get install -y -qq xvfb fontconfig fonts-dejavu-core >/dev/null 2>&1 ;;
  apt)  apt-get update -qq >/dev/null && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq xvfb fontconfig fonts-dejavu-core >/dev/null 2>&1 ;;
  dnf)  dnf install -y -q xorg-x11-server-Xvfb fontconfig dejavu-sans-fonts >/dev/null 2>&1 ;;
  zypper) zypper -q -n install xorg-x11-server-Xvfb fontconfig dejavu-fonts >/dev/null 2>&1 || zypper -q -n install xvfb-run fontconfig dejavu-fonts >/dev/null 2>&1 ;;
  pacman) pacman -Sy --noconfirm --needed xorg-server-xvfb fontconfig ttf-dejavu >/dev/null 2>&1 ;;
esac
command -v Xvfb >/dev/null
cp "/out/Master-Organizer-$V-x86_64.AppImage" /tmp/o.AppImage && chmod +x /tmp/o.AppImage
export APPIMAGE_EXTRACT_AND_RUN=1 HOME=/tmp/casa ORGANIZER_SENZA_RETE=1
mkdir -p /tmp/casa /tmp/prova && echo ciao > /tmp/prova/a.txt && echo ciao > /tmp/prova/b.txt
NOME="$(. /etc/os-release; echo "$PRETTY_NAME") (glibc $(ldd --version 2>&1 | head -1 | grep -o '[0-9]*\.[0-9]*$'))"

# senza finestra: i due file uguali devono risultare un gruppo di doppioni
ORGANIZER_LINGUA=en /tmp/o.AppImage duplicati contenuto /tmp/prova >/tmp/cli.txt 2>&1 || { echo "KO $NOME: riga di comando"; cat /tmp/cli.txt; exit 1; }
grep -q "1 groups" /tmp/cli.txt || { echo "KO $NOME: risposta inattesa"; cat /tmp/cli.txt; exit 1; }

set +e
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
XPID=$!
sleep 2
DISPLAY=:99 timeout 10 /tmp/o.AppImage >/tmp/out.txt 2>&1
R=$?
kill $XPID 2>/dev/null
set -e
if [ "$R" = 124 ] && ! grep -q "Traceback\|PYI-.*ERROR\|TclError" /tmp/out.txt; then
  echo "OK $NOME: finestra aperta, riga di comando ok"
else
  echo "KO $NOME: uscita $R"; cat /tmp/out.txt; exit 1
fi
