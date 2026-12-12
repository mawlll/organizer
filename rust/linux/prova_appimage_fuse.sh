#!/bin/sh
# Prova l'AppImage MONTATA DAVVERO (FUSE), senza libfuse2 installata: e' il caso di Ubuntu 22.04+
# e di Fedora. Serve il contenitore con /dev/fuse (vedi rilascia_appimage.ps1).
# Uso: prova_appimage_fuse.sh <versione>
set -eu
V="$1"
A="/out/Master-Organizer-$V-x86_64.AppImage"
[ -f "$A" ] || { echo "manca $A"; exit 1; }
# la libreria vecchia (libfuse2) NON deve esserci: l'AppImage porta il suo FUSE
if ldconfig -p 2>/dev/null | grep -q 'libfuse.so.2'; then echo "libfuse2 presente: la prova non vale"; exit 1; fi
cp "$A" /tmp/o.AppImage && chmod +x /tmp/o.AppImage
unset APPIMAGE_EXTRACT_AND_RUN
OUT=$(/tmp/o.AppImage --version 2>&1) || { echo "ERRORE: l'AppImage non parte montata: $OUT"; exit 1; }
echo "montata, senza libfuse2: $OUT"
case "$OUT" in *"$V"*) ;; *) echo "versione inattesa"; exit 1 ;; esac
