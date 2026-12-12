#!/bin/sh
# Prova di Organizer (Rust) su una distribuzione pulita: installa il pacchetto (deb, arch) o prende
# l'AppImage (apt-vecchio, apt, dnf, zypper, pacman = famiglia per gli attrezzi della prova), poi
# riga di comando, --version e finestra vera sotto Xvfb con la grafica software di Mesa.
# Finestra aperta = ancora viva dopo 10 s (uscita 124) e nessuna riga «Organizer: grafica».
set -eu
V="$1"; MODO="$2"
export DEBIAN_FRONTEND=noninteractive
apt_x() { apt-get install -y -qq --no-install-recommends xvfb xauth libgl1-mesa-dri "$@" >/dev/null 2>&1; }
case "$MODO" in
  deb)  apt-get update -qq >/dev/null && apt_x "/out/organizer_${V}_amd64.deb"
        PROG=organizer ;;
  arch) pacman -Sy --noconfirm --needed xorg-server-xvfb mesa >/dev/null 2>&1
        pacman -U --noconfirm "/out/organizer-$V-1-x86_64.pkg.tar.zst" >/dev/null 2>&1
        PROG=organizer ;;
  rpm)  dnf install -y -q --setopt=install_weak_deps=False xorg-x11-server-Xvfb mesa-dri-drivers findutils \
            "/out/organizer-$V-1.x86_64.rpm" >/dev/null 2>&1
        PROG=organizer ;;
  apt-vecchio)   # distribuzione fuori supporto: i pacchetti stanno nell'archivio
        sed -i -e 's|deb.debian.org|archive.debian.org|g' -e 's|security.debian.org|archive.debian.org|g' -e '/-updates/d' /etc/apt/sources.list
        apt-get -o Acquire::Check-Valid-Until=false update -qq >/dev/null && apt_x libgl1 libegl1 libxkbcommon-x11-0 libxcursor1 libxi6 libxrandr2 ;;
  apt)  apt-get update -qq >/dev/null && apt_x libgl1 libegl1 libxkbcommon-x11-0 libxcursor1 libxi6 libxrandr2 ;;
  dnf)  dnf install -y -q --setopt=install_weak_deps=False xorg-x11-server-Xvfb mesa-dri-drivers mesa-libGL mesa-libEGL \
            libxkbcommon-x11 libXcursor libXi libXrandr findutils >/dev/null 2>&1 ;;
  zypper) zypper -q -n install xvfb-run Mesa-dri Mesa-libGL1 Mesa-libEGL1 libxkbcommon-x11-0 libXcursor1 libXi6 libXrandr2 >/dev/null 2>&1 ;;
  pacman) pacman -Sy --noconfirm --needed xorg-server-xvfb mesa libxkbcommon-x11 libxcursor libxi libxrandr >/dev/null 2>&1 ;;
  *) echo "modo sconosciuto: $MODO"; exit 2 ;;
esac
case "$MODO" in
  deb|arch|rpm) command -v "$PROG" >/dev/null
            test -f /usr/share/applications/organizer.desktop
            test -f /usr/share/icons/hicolor/512x512/apps/organizer.png ;;
  *) cp "/out/Master-Organizer-$V-x86_64.AppImage" /tmp/o.AppImage && chmod +x /tmp/o.AppImage
     export APPIMAGE_EXTRACT_AND_RUN=1
     PROG=/tmp/o.AppImage ;;
esac
command -v Xvfb >/dev/null
export HOME=/tmp/casa ORGANIZER_SENZA_RETE=1
mkdir -p /tmp/casa /tmp/prova && echo ciao > /tmp/prova/a.txt && echo ciao > /tmp/prova/b.txt
GLIBC=$(ldd --version 2>&1 | head -1 | grep -o '[0-9]*\.[0-9]*$' || true)
NOME="$(. /etc/os-release; echo "$PRETTY_NAME") (glibc $GLIBC, $MODO)"

"$PROG" --version > /tmp/v.txt 2>&1 || { echo "KO $NOME: --version"; cat /tmp/v.txt; exit 1; }
grep -qx "organizer $V" /tmp/v.txt || { echo "KO $NOME: versione inattesa"; cat /tmp/v.txt; exit 1; }
ORGANIZER_LINGUA=en "$PROG" --json duplicati contenuto /tmp/prova > /tmp/cli.txt 2>&1 || { echo "KO $NOME: riga di comando"; cat /tmp/cli.txt; exit 1; }
grep -q "a.txt" /tmp/cli.txt && grep -q "b.txt" /tmp/cli.txt || { echo "KO $NOME: risposta inattesa"; cat /tmp/cli.txt; exit 1; }

set +e
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 &
XPID=$!
sleep 2
DISPLAY=:99 WAYLAND_DISPLAY= timeout 10 "$PROG" >/tmp/out.txt 2>&1
R=$?
kill $XPID 2>/dev/null
set -e
if [ "$R" = 124 ] && ! grep -q "Organizer: grafica\|panicked" /tmp/out.txt; then
  echo "OK $NOME: finestra aperta, riga di comando ok"
else
  echo "KO $NOME: uscita $R"; cat /tmp/out.txt; exit 1
fi
