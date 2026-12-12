#!/bin/sh
# Avvio nel contenitore: schermo virtuale, openbox, VNC solo interno, noVNC su 6080 (verso il browser).
# Se chiudi Organizer, riparte da solo. ORGANIZER_VNC_PASSWORD = password del browser (se manca ne
# nasce una a caso, scritta nel log; «nessuna» la toglie). ORGANIZER_SCHERMO = «1600x900» (predefinito).
set -eu
export DISPLAY=:1
Xvfb :1 -screen 0 "${ORGANIZER_SCHERMO:-1600x900}x24" -nolisten tcp >/tmp/xvfb.log 2>&1 &
sleep 1
openbox >/tmp/openbox.log 2>&1 &
PW=""
# Password del browser: quella data, oppure una a caso scritta nel log (`docker logs`).
# ORGANIZER_VNC_PASSWORD=nessuna = nessuna password (solo se la porta resta su 127.0.0.1 e il PC e' tuo).
# Il VNC ne legge solo 8 caratteri: la casuale e' gia' di 8.
PASSWORD="${ORGANIZER_VNC_PASSWORD:-}"
unset ORGANIZER_VNC_PASSWORD
if [ "$PASSWORD" = "nessuna" ]; then
  PW="-nopw"
else
  if [ -z "$PASSWORD" ]; then
    PASSWORD=$(head -c 256 /dev/urandom | tr -dc 'a-km-np-z2-9' | head -c 8)
    echo "Organizer nel browser: password = $PASSWORD"
  fi
  x11vnc -storepasswd "$PASSWORD" /tmp/vnc.pass >/dev/null 2>&1
  PW="-rfbauth /tmp/vnc.pass"
fi
unset PASSWORD
# VNC solo dentro il contenitore (-localhost): fuori esce soltanto noVNC
# shellcheck disable=SC2086
x11vnc -display :1 -localhost $PW -forever -shared -quiet >/tmp/vnc.log 2>&1 &
websockify --web /usr/share/novnc 6080 localhost:5900 >/tmp/novnc.log 2>&1 &
while true; do
  /opt/organizer/organizer || true
  sleep 1
done
