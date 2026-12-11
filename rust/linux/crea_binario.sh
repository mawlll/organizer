#!/bin/sh
# Binario Linux e AppImage di Organizer (Rust), nel contenitore organizer_rust_linux:alma8.
# AlmaLinux 8 = glibc 2.28: lo stesso binario gira dalle distribuzioni del 2019 in poi.
# Entra: /src (sorgente, sola lettura), /target (cache di cargo). Esce: /out.
set -eu
cd /src/rust
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1 | tr -d '\r')
[ -n "$V" ] || { echo "versione non trovata in Cargo.toml"; exit 1; }

cargo auditable build -q --release --locked -p organizer
B=/target/release/organizer
BIN="/out/Master-Organizer-$V-linux-x86_64"
install -m755 "$B" "$BIN"
cd /out && sha256sum "Master-Organizer-$V-linux-x86_64" > "Master-Organizer-$V-linux-x86_64.sha256"

# le librerie che il binario chiede da subito (le grafiche si caricano dopo, solo se servono)
echo "librerie collegate:"; ldd "$BIN" | awk '{print "  " $1}'
# glibc piu' recente richiesta: deve restare <= 2.28
echo "glibc richiesta: $(objdump -T "$BIN" | grep -o 'GLIBC_[0-9.]*' | sort -t. -k2 -n -u | tail -1)"

A=/tmp/AppDir
rm -rf "$A" && mkdir -p "$A/usr/bin" "$A/usr/share/applications" "$A/usr/share/icons/hicolor/512x512/apps"
install -m755 "$B" "$A/usr/bin/organizer"
tr -d '\r' < /src/linux/organizer.desktop > "$A/organizer.desktop"
cp "$A/organizer.desktop" "$A/usr/share/applications/organizer.desktop"
install -m644 /src/linux/icona.png "$A/organizer.png"
install -m644 /src/linux/icona.png "$A/usr/share/icons/hicolor/512x512/apps/organizer.png"
ln -s organizer.png "$A/.DirIcon"
cat > "$A/AppRun" <<'AVVIO'
#!/bin/sh
qui="$(dirname "$(readlink -f "$0")")"
exec "$qui/usr/bin/organizer" "$@"
AVVIO
chmod 755 "$A/AppRun"
F="Master-Organizer-$V-x86_64.AppImage"
T=/home/collaudo/attrezzi
ARCH=x86_64 "$T/appimagetool" --appimage-extract-and-run --no-appstream --runtime-file "$T/testa-x86_64" "$A" "/tmp/$F" >/tmp/appimagetool.log 2>&1 \
  || { cat /tmp/appimagetool.log; exit 1; }
install -m755 "/tmp/$F" "/out/$F"
cd /out && sha256sum "$F" > "$F.sha256"
echo "fatto: $BIN e /out/$F ($(du -m "$F" | cut -f1) MB)"
