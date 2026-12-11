# Desktop Linux di prova per Organizer: Debian o Ubuntu con XFCE, aperto nel browser (noVNC).
# Solo per provare a mano il programma: il binario arriva da fuori (cartella montata in /opt/organizer).
# Base a scelta: --build-arg BASE=debian:12 (predefinita) oppure ubuntu:24.04.
ARG BASE=debian:12
FROM ${BASE}
ENV DEBIAN_FRONTEND=noninteractive
# le librerie grafiche sono le stesse che il pacchetto .deb chiede (crea_deb.sh), piu' il desktop
RUN apt-get update && apt-get install -y --no-install-recommends \
        xvfb x11vnc novnc websockify dbus-x11 xfce4 xfce4-terminal xfce4-notifyd libnotify-bin thunar \
        libgl1 libegl1 libgl1-mesa-dri libxkbcommon0 libxkbcommon-x11-0 libx11-6 libxcursor1 libxi6 libxrandr2 \
        libwayland-client0 libwayland-cursor0 libwayland-egl1 xdg-utils fonts-dejavu-core \
        sudo ca-certificates curl file zip unzip \
    && rm -rf /var/lib/apt/lists/*
# utente normale come su un PC vero; sudo senza password perche' il contenitore e' usa e getta
RUN useradd -m -s /bin/bash prova \
    && echo 'prova ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/prova && chmod 440 /etc/sudoers.d/prova
COPY avvio.sh /usr/local/bin/avvio.sh
RUN tr -d '\r' < /usr/local/bin/avvio.sh > /tmp/a && install -m755 /tmp/a /usr/local/bin/avvio.sh && rm /tmp/a
USER prova
WORKDIR /home/prova
ENV LIBGL_ALWAYS_SOFTWARE=1 DISPLAY=:1
EXPOSE 6080
CMD ["/usr/local/bin/avvio.sh"]
