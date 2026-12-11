# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Cartella osservata: guarda una cartella (es. Download) e propone, o fa da solo se l'utente lo
sceglie, lo smistamento dei file NUOVI. Un file e' pronto solo quando e' stabile: stessa dimensione e
data per `stabile_s` secondi, non e' un file temporaneo di un download in corso e non e' aperto da un altro
programma. All'avvio i file gia' presenti non contano (baseline). Nessuna cancellazione: si sposta con
registro (annullabile). `passo` e' una funzione pura: stesso codice per finestra, riga di comando e prove."""
import os
import time
from pathlib import Path

from . import sposta
from .sicuro import collegamento, nome_storto
from .lingua import T

TEMPORANEI = {".part", ".crdownload", ".tmp", ".download", ".opdownload", ".partial", ".temp", ".!ut", ".aria2"}
REGOLE = ("estensione", "az", "raccogli", "data")


def _in_uso(p: Path) -> bool:
    """Windows: un programma che scrive ancora il file ne impedisce l'apertura in scrittura."""
    if os.name != "nt":
        return False
    try:
        if not os.stat(p).st_mode & 0o200:
            return False                          # sola lettura: r+b fallirebbe sempre; basta la stabilita'
    except OSError:
        return True
    try:
        with open(p, "r+b"):
            return False
    except OSError:
        return True


def _candidati(cartella: Path, estensioni):
    est = {e.lower() if e.startswith(".") else "." + e.lower() for e in (estensioni or []) if e}
    try:
        voci = list(os.scandir(cartella))
    except OSError:
        return []
    out = []
    for v in voci:
        p = Path(v.path)
        try:
            if not v.is_file(follow_symlinks=False) or collegamento(p):
                continue
            if getattr(v.stat(follow_symlinks=False), "st_file_attributes", 0) & 0x6:
                continue                                  # nascosto o di sistema (desktop.ini, thumbs.db)
        except OSError:
            continue
        if nome_storto(p.name):
            continue                                      # Windows non lo sa toccare (punto o spazio in fondo)
        if p.name.startswith(("~$", ".")) or p.suffix.lower() in TEMPORANEI:
            continue
        if est and p.suffix.lower() not in est:
            continue
        out.append(p)
    return out


def passo(cartella, stato: dict, adesso: float | None = None, stabile_s: float = 10,
          baseline: bool = False, estensioni=None) -> list[Path]:
    """Un giro di controllo. `stato` (dict, si aggiorna da solo) ricorda quello che si e' visto.
    baseline=True: i file che ci sono ora sono «gia' presenti» e non si propongono mai.
    Ritorna i file nuovi e stabili, pronti per essere smistati."""
    adesso = time.time() if adesso is None else adesso
    pronti, visti = [], set()
    for p in _candidati(Path(cartella), estensioni):
        k = str(p)
        visti.add(k)
        try:
            st = p.stat()
        except OSError:
            continue
        firma = [st.st_size, st.st_mtime_ns]
        v = stato.get(k)
        if v is None:
            stato[k] = {"firma": firma, "visto": adesso, "gia": bool(baseline)}
        elif v["firma"] != firma:
            stato[k] = {"firma": firma, "visto": adesso, "gia": False}       # cambia ancora: riparte l'attesa
        elif not v["gia"] and adesso - v["visto"] >= stabile_s and not _in_uso(p):
            pronti.append(p)
    for k in [k for k in stato if k not in visti]:
        del stato[k]                                                           # spostato o cancellato da altri
    return sorted(pronti, key=lambda p: p.name.lower())


def piano(pronti, regola: str, destinazione) -> list[tuple[Path, Path]]:
    """(da, a) per i file pronti; i nomi uguali non si sovrascrivono (nome (2))."""
    if regola not in REGOLE:
        raise ValueError(T("regola sconosciuta: {0}").format(regola))
    d = Path(destinazione)

    def dove(p: Path) -> Path:
        if regola == "estensione":
            return d / (p.suffix.lstrip(".").upper() or "SENZA_ESTENSIONE") / p.name
        if regola == "az":
            return d / sposta.lettera(p.name) / p.name
        if regola == "data":
            return d / sposta.cartella_data(p) / p.name
        return d / p.name

    coppie = []
    for p in pronti:
        try:
            coppie.append((p, dove(p)))
        except (OSError, ValueError, OverflowError):
            continue                                 # data illeggibile o file sparito: resta dov'e'
    return sposta._piano(coppie)
