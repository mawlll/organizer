# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Pulizia (ex pulisci.py, eliminapdfdata.py): tutto finisce nel CESTINO, mai cancellato.
- tieni_solo: tutto quello che non ha le estensioni indicate;
- per_data: file modificati fra due date (estremi compresi);
- cartelle vuote.
"""
from datetime import date
from pathlib import Path

from .sicuro import cammina, cestino, data_modifica, giro_cestino, tutti
from .lingua import T


def _est(estensioni):
    return {e.lower() if e.startswith(".") else "." + e.lower() for e in (estensioni or []) if e}


def piano_tieni_solo(cartella, estensioni_da_tenere, sottocartelle=True) -> list[Path]:
    tieni = _est(estensioni_da_tenere)
    if not tieni:
        raise ValueError(T("indica almeno un'estensione da tenere"))
    it = tutti(cartella, sottocartelle)
    return sorted(p for p in it if p.is_file() and p.suffix.lower() not in tieni)


def piano_per_data(cartella, da: date, a: date, estensioni=None, sottocartelle=True) -> list[Path]:
    if da > a:
        raise ValueError(T("la data iniziale viene dopo quella finale"))
    est = _est(estensioni)
    it = tutti(cartella, sottocartelle)
    out = []
    for p in it:
        if p.is_file() and (not est or p.suffix.lower() in est):
            g = data_modifica(p)                    # None = data impossibile: mai nel piano
            if g and da <= g.date() <= a:
                out.append(p)
    return sorted(out)


def piano_cartelle_vuote(cartella) -> list[Path]:
    """Cartelle senza file (anche con dentro solo altre cartelle vuote). Le più interne
    prima: una sola voce per ramo vuoto (la più esterna)."""
    vuote = set()
    errori = []
    for root, dirs, files, link in cammina(cartella, dal_fondo=True, errori=errori):
        r = Path(root)
        if r == Path(cartella):
            continue
        if not files and not link and all((r / d) in vuote for d in dirs) \
                and not any(e.startswith(root) for e in errori):
            vuote.add(r)
    return sorted(v for v in vuote if v.parent not in vuote)


def _ha_contenuto(p) -> bool:
    """Una cartella e' vuota anche se contiene solo altre cartelle vuote (un ramo vuoto va
    al Cestino intero). Un file, un collegamento o una cartella illeggibile la riempiono."""
    errori = []
    for _root, _dirs, files, link in cammina(p, errori=errori):
        if files or link:
            return True
    return bool(errori)


def al_cestino(percorsi, annulla_evento=None, avanzamento=None, descrizione=None):
    with giro_cestino(descrizione or T("Pulizia")):
        return _al_cestino(percorsi, annulla_evento, avanzamento)


def _al_cestino(percorsi, annulla_evento, avanzamento):
    fatti, errori = 0, []
    for i, p in enumerate(percorsi):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        try:
            p = Path(p)
            if p.is_dir() and _ha_contenuto(p):               # un file o un collegamento la riempie
                errori.append(T("saltata, non è più vuota: {0}").format(p))    # ricontrollo prima del cestino
            else:
                cestino(p)
                fatti += 1
        except OSError as e:
            errori.append(f"{p}: {e}")
        finally:
            if avanzamento:
                avanzamento(i + 1, len(percorsi))
    return fatti, errori
