#!/bin/sh
# Dentro archlinux:base-devel: PKGBUILD dal modello, makepkg da utente normale (non root).
set -eu
V="$1"
pacman -Sy --noconfirm --needed archlinux-keyring >/dev/null 2>&1 || true
useradd -m costruttore 2>/dev/null || true
rm -rf /tmp/arch && mkdir /tmp/arch && cd /tmp/arch
cp "/out/Master-Organizer-$V-linux-x86_64" /src/linux/organizer.desktop /src/linux/icona.png .
sed -e "s/@VERSIONE@/$V/" \
    -e "s/@SHA_BIN@/$(sha256sum Master-Organizer-$V-linux-x86_64 | cut -d' ' -f1)/" \
    -e "s/@SHA_DESKTOP@/$(sha256sum organizer.desktop | cut -d' ' -f1)/" \
    -e "s/@SHA_ICONA@/$(sha256sum icona.png | cut -d' ' -f1)/" /src/linux/PKGBUILD.in > PKGBUILD
chown -R costruttore /tmp/arch
su costruttore -c "PKGEXT=.pkg.tar.zst makepkg -f --nodeps" >/dev/null
P=$(ls organizer-$V-1-x86_64.pkg.tar.zst)
cp "$P" PKGBUILD /out/ && mv /out/PKGBUILD "/out/PKGBUILD-$V"
cd /out && sha256sum "$P" > "$P.sha256"
echo "fatto: $P"
