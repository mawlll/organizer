#!/bin/sh
# Avvio del desktop di prova: schermo virtuale, XFCE, VNC solo interno, noVNC sulla porta 6080.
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
# qualche file per provare duplicati e rinomina
[ -f "$HOME/prova/a.txt" ] || { echo ciao > "$HOME/prova/a.txt"; echo ciao > "$HOME/prova/b.txt"; echo altro > "$HOME/prova/c.txt"; }

dbus-launch --exit-with-session startxfce4 >/tmp/xfce.log 2>&1 &
x11vnc -display :1 -localhost -nopw -forever -shared -quiet >/tmp/vnc.log 2>&1 &
sleep 1
exec websockify --web /usr/share/novnc 6080 localhost:5900
