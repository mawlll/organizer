#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Organizer per macOS: collaudi (due giri), Organizer.app, prova dell'app, .dmg con impronta.
# Gira su un Mac (o sul runner macOS del workflow .github/workflows/macos.yml), dalla radice del progetto.
# Esce in rilascio/: Master-Organizer-<versione>-macos-<arm64|x86_64>.dmg e il suo .sha256
set -eu
RADICE=$(pwd)
cd "$RADICE/strumenti"
V=$(sed -n 's/^VERSIONE = "\(.*\)"/\1/p' organizer_file.pyw | tr -d '\r')
ARCH=$(uname -m)                               # arm64 (Apple Silicon) o x86_64 (Intel)
LAVORO=$(mktemp -d)
trap 'rm -rf "$LAVORO"' EXIT

# icona .icns dall'icona del progetto
SET="$LAVORO/Organizer.iconset"
mkdir "$SET"
for t in 16 32 128 256 512; do
  sips -z $t $t "$RADICE/linux/icona.png" --out "$SET/icon_${t}x${t}.png" >/dev/null
  d=$((t * 2))
  sips -z $d $d "$RADICE/linux/icona.png" --out "$SET/icon_${t}x${t}@2x.png" >/dev/null
done
iconutil -c icns "$SET" -o "$LAVORO/Organizer.icns"

# collaudi due volte e compilazione (build.py si ferma se un giro e' rosso)
ORGANIZER_ICNS="$LAVORO/Organizer.icns" python build.py
APP="$RADICE/rilascio/mac/Organizer.app"
test -d "$APP"

# Info.plist: versione, macOS minimo, schermi Retina; poi firma ad hoc (gli Apple Silicon la vogliono)
P="$APP/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $V" "$P"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $V" "$P" 2>/dev/null || /usr/libexec/PlistBuddy -c "Add :CFBundleVersion string $V" "$P"
/usr/libexec/PlistBuddy -c "Add :LSMinimumSystemVersion string 12.0" "$P" 2>/dev/null || /usr/libexec/PlistBuddy -c "Set :LSMinimumSystemVersion 12.0" "$P"
/usr/libexec/PlistBuddy -c "Add :NSHighResolutionCapable bool true" "$P" 2>/dev/null || true
/usr/libexec/PlistBuddy -c "Add :CFBundleDisplayName string Organizer" "$P" 2>/dev/null || true
codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

# prova dell'app vera: riga di comando su una cartella con un doppione, poi la finestra per 10 secondi
PROVA="$LAVORO/prova"
mkdir -p "$PROVA/dati" "$PROVA/cartella"
printf 'uguale' > "$PROVA/cartella/a.txt"
printf 'uguale' > "$PROVA/cartella/b.txt"
export ORGANIZER_DATI="$PROVA/dati" ORGANIZER_SENZA_RETE=1 ORGANIZER_LINGUA=it
"$APP/Contents/MacOS/Organizer" duplicati contenuto "$PROVA/cartella" > "$LAVORO/cli.txt" 2>&1 || { cat "$LAVORO/cli.txt"; exit 1; }
grep -q "b.txt\|a.txt" "$LAVORO/cli.txt" || { echo "riga di comando: doppione non trovato"; cat "$LAVORO/cli.txt"; exit 1; }
"$APP/Contents/MacOS/Organizer" > "$LAVORO/finestra.txt" 2>&1 &
PID=$!
sleep 10
if ! kill -0 $PID 2>/dev/null; then
  echo "la finestra si e' chiusa da sola:"; cat "$LAVORO/finestra.txt"; exit 1
fi
kill $PID; wait $PID 2>/dev/null || true
if grep -E "Traceback|TclError" "$LAVORO/finestra.txt"; then exit 1; fi
unset ORGANIZER_DATI ORGANIZER_SENZA_RETE ORGANIZER_LINGUA

# .dmg: l'app e un collegamento ad Applicazioni, da trascinare
mkdir "$LAVORO/dmg"
cp -R "$APP" "$LAVORO/dmg/"
ln -s /Applications "$LAVORO/dmg/Applications"
F="Master-Organizer-$V-macos-$ARCH.dmg"
rm -f "$RADICE/rilascio/$F"
hdiutil create -volname "Organizer $V" -srcfolder "$LAVORO/dmg" -fs HFS+ -format UDZO -ov "$RADICE/rilascio/$F" >/dev/null

# il .dmg si apre e dentro c'e' l'app che parte
MONTA="$LAVORO/monta"
mkdir "$MONTA"
hdiutil attach -nobrowse -readonly -mountpoint "$MONTA" "$RADICE/rilascio/$F" >/dev/null
"$MONTA/Organizer.app/Contents/MacOS/Organizer" --help > /dev/null
hdiutil detach "$MONTA" >/dev/null

cd "$RADICE/rilascio"
shasum -a 256 "$F" > "$F.sha256"
cat "$F.sha256"
ls -l "$F"
