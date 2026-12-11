# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Aggiornamenti dei programmi gia' installati: elenco (winget upgrade, apt list --upgradable,
pacman -Qu) e riga di comando per aggiornare SOLO quelli scelti. Si leggono le uscite dei programmi
di sistema: tutto quello che non ha la forma attesa si scarta, e gli id passano una lista bianca
prima di tornare su una riga di comando."""
import os
import re
import subprocess

from .pacchetti_linux import NOME_OK
from .lingua import T

ID_WINGET = re.compile(r"^[A-Za-z0-9][A-Za-z0-9.+_-]{1,120}$")
VERSIONE = re.compile(r"^[0-9A-Za-z][0-9A-Za-z.+_~:-]{0,60}$")


def analizza_winget(testo: str) -> list[tuple[str, str, str, str]]:
    """Uscita di `winget upgrade` -> [(nome, id, versione, disponibile)]. Le intestazioni cambiano con
    la lingua di Windows: si parte dalla riga di trattini e si legge ogni riga da destra
    (origine, disponibile, versione, id; il resto e' il nome)."""
    righe = [r.split("\r")[-1].rstrip() for r in testo.splitlines()]
    out, dentro = [], False
    for r in righe:
        if not dentro:
            dentro = len(r) > 10 and set(r.strip()) == {"-"}
            continue
        if set(r.strip()) == {"-"}:                # seconda tabella (aggiornamenti "da indicare a mano")
            continue
        p = r.split()
        if len(p) < 5:
            if not r.strip():
                dentro = False                     # fine tabella: dopo puo' essercene un'altra
            continue
        nome, ident, attuale, nuova = " ".join(p[:-4]), p[-4], p[-3], p[-2]
        if attuale == "<" or p[-4] == "<":         # "< 1.2.3": versione non precisa, si salta
            continue
        if ID_WINGET.match(ident) and VERSIONE.match(attuale) and VERSIONE.match(nuova) and nome:
            out.append((nome, ident, attuale, nuova))
    return out


def analizza_apt(testo: str) -> list[tuple[str, str, str, str]]:
    """`apt list --upgradable`: 'nome/suite nuova arch [upgradable from: vecchia]'."""
    out = []
    for r in testo.splitlines():
        m = re.match(r"^([^/\s]+)/\S+\s+(\S+)\s+\S+\s+\[.*?:\s*(\S+)\]\s*$", r)
        if m and NOME_OK.match(m.group(1)) and VERSIONE.match(m.group(2)) and VERSIONE.match(m.group(3)):
            out.append((m.group(1), m.group(1), m.group(3), m.group(2)))
    return out


def analizza_pacman(testo: str) -> list[tuple[str, str, str, str]]:
    """`pacman -Qu`: 'nome vecchia -> nuova'."""
    out = []
    for r in testo.splitlines():
        m = re.match(r"^(\S+)\s+(\S+)\s+->\s+(\S+)", r)
        if m and NOME_OK.match(m.group(1)) and VERSIONE.match(m.group(2)) and VERSIONE.match(m.group(3)):
            out.append((m.group(1), m.group(1), m.group(2), m.group(3)))
    return out


def analizza_brew(testo: str) -> list[tuple[str, str, str, str]]:
    """`brew outdated --verbose`: 'nome (vecchia) < nuova' (formule) o 'nome (vecchia) != nuova' (cask)."""
    out = []
    for r in testo.splitlines():
        m = re.match(r"^(\S+)\s+\(([^)]+)\)\s+(?:<|!=)\s+(\S+)\s*$", r)
        if not m:
            continue
        vecchia = m.group(2).split(",")[-1].strip()              # piu' versioni installate: l'ultima
        if NOME_OK.match(m.group(1)) and VERSIONE.match(vecchia) and VERSIONE.match(m.group(3)):
            out.append((m.group(1), m.group(1), vecchia, m.group(3)))
    return out


def _esegui(cmd, timeout=180) -> str:
    extra = {"creationflags": 0x08000000} if os.name == "nt" else {}        # niente finestra nera
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace",
                       timeout=timeout, env=dict(os.environ, LC_ALL="C", LANG="C"), **extra)
    return r.stdout or ""


def disponibili(fam: str) -> list[tuple[str, str, str, str]]:
    """fam = winget | apt | pacman | brew. Alza OSError se il programma di sistema manca o non risponde."""
    try:
        if fam == "winget":
            return analizza_winget(_esegui(["winget", "upgrade", "--accept-source-agreements",
                                            "--disable-interactivity"]))
        if fam == "apt":
            return analizza_apt(_esegui(["apt", "list", "--upgradable"]))
        if fam == "pacman":
            return analizza_pacman(_esegui(["pacman", "-Qu"]))
        if fam == "brew":
            from .pacchetti_linux import brew
            if not brew():
                raise OSError(T("Homebrew non c'è su questo Mac"))
            return analizza_brew(_esegui([brew(), "outdated", "--verbose"], timeout=300))
    except subprocess.TimeoutExpired:
        raise OSError(T("il sistema non ha risposto in tempo")) from None
    raise ValueError(T("sistema non supportato"))


def comando(fam: str, ids: list[str], root: bool | None = None) -> list[str]:
    """Riga di comando che aggiorna SOLO `ids`. Alza ValueError su id non validi.
    pacman: gli aggiornamenti a pezzi rompono Arch, quindi si aggiorna tutto il sistema."""
    regola = ID_WINGET if fam == "winget" else NOME_OK
    cattivi = [i for i in ids if not regola.match(i)]
    if cattivi or not ids:
        raise ValueError(T("nomi non validi: ") + ", ".join(cattivi or ["(nessuno)"]))
    if fam == "winget":
        uno = (("winget upgrade --id {} --exact --silent --accept-package-agreements --accept-source-agreements --disable-interactivity"))
        return ["cmd.exe", "/k", " & ".join(uno.format(i) for i in ids)]
    if fam == "brew":
        from .pacchetti_linux import brew
        return [brew() or "brew", "upgrade", *ids]
    if root is None:
        root = hasattr(os, "geteuid") and os.geteuid() == 0
    prima = [] if root else ["pkexec"]
    if fam == "apt":
        script = (("export DEBIAN_FRONTEND=noninteractive; apt-get update && apt-get install -y --only-upgrade -- ") + " ".join(ids))
        return prima + ["/bin/sh", "-c", script]
    if fam == "pacman":
        return prima + ["pacman", "-Syu", "--noconfirm"]
    raise ValueError(T("sistema non supportato"))
