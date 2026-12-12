#!/bin/sh
# Avvio del desktop di prova: schermo virtuale, XFCE, VNC solo interno, noVNC sulla porta 6080.
# Uguale su Debian, Ubuntu e Arch (cambia solo dove sta noVNC).
set -eu
export DISPLAY=:1
Xvfb :1 -screen 0 1600x900x24 -nolisten tcp >/tmp/xvfb.log 2>&1 &
sleep 1

# Organizer sul desktop: collegamento al binario piu' recente della cartella montata
B=$(ls -t /opt/organizer/Master-Organizer-*-linux-x86_64 2>/dev/null | head -1 || true)
mkdir -p "$HOME/Desktop" "$HOME/prova"
if [ -n "$B" ]; then
  ln -sf "$B" "$HOME/organizer"
  cat > "$HOME/Desktop/organizer.desktop" <<FINE
[Desktop Entry]
Type=Application
Name=Organizer
Exec=$HOME/organizer
Terminal=false
FINE
  chmod +x "$HOME/Desktop/organizer.desktop"
fi

# Prova dell'aggiornamento: se desktop.ps1 -ProvaAggiornamento ha preparato il sito finto
# (versione.json firmato con la chiave di prova e i file in download/), lo si serve SOLO dentro
# il contenitore su 127.0.0.1:8099 e una seconda icona apre una copia scrivibile del programma
# che lo legge al posto del sito vero (ORGANIZER_VERSIONE_PROVA accetta solo indirizzi locali).
S=/opt/organizer/aggiornamento
if [ -f "$S/versione.json" ] && [ -f "$S/prova.env" ] && [ -n "$B" ]; then
  python3 -m http.server 8099 --bind 127.0.0.1 --directory "$S" >/tmp/sito_prova.log 2>&1 &
  mkdir -p "$HOME/aggiornamento"
  cp "$B" "$HOME/aggiornamento/organizer" && chmod +x "$HOME/aggiornamento/organizer"
  {
    echo '#!/bin/sh'
    sed -e 's/\r$//' -e 's/^/export /' "$S/prova.env"
    echo "exec $HOME/aggiornamento/organizer \"\$@\""
  } > "$HOME/aggiornamento/avvia.sh"
  chmod +x "$HOME/aggiornamento/avvia.sh"
  cat > "$HOME/Desktop/organizer-aggiornamento.desktop" <<FINE
[Desktop Entry]
Type=Application
Name=Organizer (prova aggiornamento)
Exec=$HOME/aggiornamento/avvia.sh
Terminal=false
FINE
  chmod +x "$HOME/Desktop/organizer-aggiornamento.desktop"
fi

# qualche file per provare duplicati e rinomina
[ -f "$HOME/prova/a.txt" ] || { echo ciao > "$HOME/prova/a.txt"; echo ciao > "$HOME/prova/b.txt"; echo altro > "$HOME/prova/c.txt"; }

dbus-launch --exit-with-session startxfce4 >/tmp/xfce.log 2>&1 &
x11vnc -display :1 -localhost -nopw -forever -shared -quiet >/tmp/vnc.log 2>&1 &
sleep 1
WEB=/usr/share/novnc
[ -d "$WEB" ] || WEB=/usr/share/webapps/novnc
exec websockify --web "$WEB" 6080 localhost:5900
