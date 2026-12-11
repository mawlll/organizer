#!/bin/sh
# Dentro il container di linux/Dockerfile.appimage: collaudi, programma «a cartella», AppImage.
# /src = progetto (sola lettura), /out = rilascio. Avvio: linux/build_linux.ps1
set -eu
rm -rf /work /tmp/ril /tmp/AppDir && mkdir /work && cd /src
tar --exclude=.venv --exclude=build --exclude=__pycache__ --exclude=rilascio --exclude=sito --exclude=.codegraph --exclude=.claude -cf - . | tar -xf - -C /work
cd /work/strumenti
V=$(sed -n 's/^VERSIONE = "\(.*\)"/\1/p' organizer_file.pyw | tr -d '\r')   # sorgente con a-capo Windows
# build.py fa i collaudi due volte (aprono la finestra: serve uno schermo finto), poi compila
ORGANIZER_RILASCIO=/tmp/ril ORGANIZER_FORME=cartella xvfb-run -a /venv/bin/python build.py

# AppDir: il programma con le sue librerie, la voce di menu, l'icona e lo script di avvio
A=/tmp/AppDir
mkdir -p "$A/usr/bin" "$A/usr/share/applications" "$A/usr/share/icons/hicolor/512x512/apps"
cp -a /tmp/ril/cartella/Organizer/. "$A/usr/bin/"
tr -d '\r' < /work/linux/organizer.desktop | sed 's/^Exec=.*/Exec=Organizer/' > "$A/organizer.desktop"
cp "$A/organizer.desktop" "$A/usr/share/applications/organizer.desktop"
install -m644 /work/linux/icona.png "$A/organizer.png"
install -m644 /work/linux/icona.png "$A/usr/share/icons/hicolor/512x512/apps/organizer.png"
ln -s organizer.png "$A/.DirIcon"
cat > "$A/AppRun" <<'AVVIO'
#!/bin/sh
qui="$(dirname "$(readlink -f "$0")")"
exec "$qui/usr/bin/Organizer" "$@"
AVVIO
chmod 755 "$A/AppRun"

F="Master-Organizer-$V-x86_64.AppImage"
# nel container non c'e' FUSE: lo strumento si estrae da solo; la testa e' quella fissata nell'immagine
ARCH=x86_64 /opt/appimagetool --appimage-extract-and-run --no-appstream --runtime-file /opt/testa-x86_64 "$A" "/out/$F" >/tmp/appimagetool.log 2>&1 \
  || { cat /tmp/appimagetool.log; exit 1; }
chmod 755 "/out/$F"
cd /out && sha256sum "$F" > "$F.sha256"
echo "fatto: /out/$F ($(du -m "$F" | cut -f1) MB)"
