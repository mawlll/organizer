# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Programmi su Linux: apt (Debian, Ubuntu e derivate) o pacman (Arch e derivate); su macOS
Homebrew, che installa come utente (niente pkexec).
I permessi li chiede pkexec (finestra della password del sistema). I nomi dei pacchetti
passano da una lista bianca: finiscono in una riga di comando eseguita come root.
"""
import os
import re
import shutil
import subprocess
import sys
from pathlib import Path
from .lingua import T

# l'ultimo carattere mai "-": per apt "nome-" vuol dire RIMUOVI (e gira da root); "g++" resta valido
NOME_OK = re.compile(r"^[a-z0-9](?:[a-z0-9@._+-]{0,98}[a-z0-9+])?$")


def leggi_os_release(testo: str | None = None) -> dict:
    if testo is None:
        for f in ("/etc/os-release", "/usr/lib/os-release"):
            try:
                testo = Path(f).read_text(encoding="utf-8")
                break
            except OSError:
                continue
        else:
            return {}
    out = {}
    for riga in testo.splitlines():
        if "=" in riga and not riga.startswith("#"):
            k, v = riga.split("=", 1)
            out[k.strip()] = v.strip().strip('"').strip("'")
    return out


def brew() -> str | None:
    """Percorso di Homebrew. Un'app aperta dal Finder ha un PATH corto (/usr/bin:/bin...):
    si guardano anche i due posti dove Homebrew si installa (Apple Silicon e Intel)."""
    for p in (shutil.which("brew"), "/opt/homebrew/bin/brew", "/usr/local/bin/brew"):
        if p and os.path.isfile(p) and os.access(p, os.X_OK):
            return p
    return None


def famiglia(info: dict | None = None) -> str | None:
    """'apt', 'pacman', 'brew' (macOS con Homebrew) o None (sistema non supportato)."""
    if info is None and sys.platform == "darwin":
        return "brew" if brew() else None
    info = leggi_os_release() if info is None else info
    nomi = {info.get("ID", "").lower(), *info.get("ID_LIKE", "").lower().split()}
    if nomi & {"debian", "ubuntu"}:
        return "apt"
    if nomi & {"arch", "archlinux"}:
        return "pacman"
    return None


def nome_sistema(info: dict | None = None) -> str:
    if info is None and sys.platform == "darwin":
        import platform
        return ("macOS " + platform.mac_ver()[0]).strip()
    info = leggi_os_release() if info is None else info
    return info.get("PRETTY_NAME") or info.get("NAME") or "Linux"


def pacchetto(voce: dict, fam: str) -> str | None:
    """Nome del pacchetto per questa famiglia, solo se valido."""
    p = voce.get(fam) if isinstance(voce, dict) else None
    return p if isinstance(p, str) and NOME_OK.match(p) else None


def installato(nome: str, fam: str) -> bool:
    if not NOME_OK.match(nome):
        return False
    try:
        if fam == "apt":
            r = subprocess.run(["dpkg-query", "-W", "-f=${Status}", nome], capture_output=True, text=True, timeout=20)
            return r.returncode == 0 and r.stdout.strip().endswith(" installed")
        if fam == "pacman":
            return subprocess.run(["pacman", "-Q", nome], capture_output=True, timeout=20).returncode == 0
        if fam == "brew" and brew():
            r = subprocess.run([brew(), "list", "--versions", nome], capture_output=True, text=True, timeout=60)
            return r.returncode == 0 and bool(r.stdout.strip())
    except (OSError, subprocess.TimeoutExpired):
        pass
    return False


def comando(fam: str, nomi: list[str], root: bool | None = None) -> list[str]:
    """Riga di comando che installa `nomi`. Alza ValueError su nomi non validi."""
    cattivi = [n for n in nomi if not NOME_OK.match(n)]
    if cattivi or not nomi:
        raise ValueError(T("nomi di pacchetto non validi: ") + ", ".join(cattivi or ["(nessuno)"]))
    if fam == "brew":
        return [brew() or "brew", "install", *nomi]          # Homebrew non vuole root
    if root is None:
        root = hasattr(os, "geteuid") and os.geteuid() == 0
    prima = [] if root else ["pkexec"]
    if fam == "apt":
        # un solo pkexec = una sola password: aggiorna gli indici e installa
        script = ("export DEBIAN_FRONTEND=noninteractive; apt-get update && apt-get install -y -- ") + " ".join(nomi)
        return prima + ["/bin/sh", "-c", script]
    if fam == "pacman":
        return prima + ["pacman", "-S", "--needed", "--noconfirm", "--"] + nomi
    raise ValueError(T("sistema non supportato: servono apt, pacman o Homebrew"))


def manca_pkexec() -> bool:
    if sys.platform == "darwin":
        return False                               # Homebrew gira come utente
    return not (hasattr(os, "geteuid") and os.geteuid() == 0) and shutil.which("pkexec") is None
