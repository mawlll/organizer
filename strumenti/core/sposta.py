# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Sposta e smista (ex spostapdf/epub/rar/zip, unificafile, spostaedividi):
- raccogli: file (di certe estensioni o tutti) da tutte le sottocartelle in una cartella;
- smista_az: in cartelle A..Z, il resto in '#';
- smista_estensione: in cartelle PDF, EPUB...
Mai sovrascrivere: nome occupato = 'x (2).pdf'. Gli spostamenti si possono annullare.
"""
import os
import unicodedata
from pathlib import Path

from .sicuro import cammina, nome_libero, scrivi_registro, sposta_file, tutti
from .lingua import T


def _est(estensioni):
    return {e.lower() if e.startswith(".") else "." + e.lower() for e in (estensioni or []) if e}


def _file(sorgente, sottocartelle, estensioni, escludi: Path | None = None):
    est = _est(estensioni)
    it = tutti(sorgente, sottocartelle)
    if escludi is not None:
        escludi = Path(os.path.abspath(escludi))      # assoluto: «ordinati» e «C:\\x\\ordinati» sono la stessa
        if _stessa_cartella(escludi, Path(os.path.abspath(sorgente))):
            escludi = None                            # smista sul posto: i gia' a posto li salta _piano
    for p in it:
        if not p.is_file() or (est and p.suffix.lower() not in est):
            continue
        if escludi is not None:
            pa = Path(os.path.abspath(p))
            if pa.parent == escludi or escludi in pa.parents:
                continue                              # destinazione dentro la sorgente
        yield p


def _stessa_cartella(a: Path, b: Path) -> bool:
    if a == b:
        return True
    try:
        return os.path.samefile(a, b)
    except OSError:
        return os.path.normcase(os.path.abspath(a)) == os.path.normcase(os.path.abspath(b))


def _piano(coppie):
    occupati, piano = set(), []
    for p, dest in coppie:
        if dest.name.lower() == p.name.lower() and _stessa_cartella(dest.parent, p.parent):
            continue                                  # gia' al suo posto (anche scritta in un altro modo: ., 8.3)
        piano.append((p, nome_libero(dest, occupati)))
    return piano


def piano_raccogli(sorgente, destinazione, estensioni=None, sottocartelle=True):
    d = Path(destinazione)
    return _piano((p, d / p.name) for p in sorted(_file(sorgente, sottocartelle, estensioni, d)))


def lettera(nome: str) -> str:
    c = unicodedata.normalize("NFKD", nome[:1])[:1].upper()
    return c if "A" <= c <= "Z" else "#"


def piano_smista_az(sorgente, destinazione, estensioni=None, sottocartelle=False):
    d = Path(destinazione)
    return _piano((p, d / lettera(p.name) / p.name)
                  for p in sorted(_file(sorgente, sottocartelle, estensioni, d)))


def piano_smista_estensione(sorgente, destinazione, estensioni=None, sottocartelle=False):
    d = Path(destinazione)
    return _piano((p, d / (p.suffix.lstrip(".").upper() or "SENZA_ESTENSIONE") / p.name)
                  for p in sorted(_file(sorgente, sottocartelle, estensioni, d)))


def cartella_data(p: Path) -> str:
    """'2026/2026-12': anno e mese dello scatto (EXIF) per le foto, altrimenti della data di modifica."""
    from datetime import datetime
    from .rinomina import ESTENSIONI_FOTO, _exif_data
    d = _exif_data(p) if p.suffix.lower() in ESTENSIONI_FOTO else None
    if d is None:
        d = datetime.fromtimestamp(p.stat().st_mtime)
    return f"{d:%Y}/{d:%Y-%m}"


def piano_smista_data(sorgente, destinazione, estensioni=None, sottocartelle=False):
    """Anno/Anno-Mese dalla data di scatto: le foto del telefono tornano in ordine di tempo."""
    d = Path(destinazione)
    coppie = []
    for p in sorted(_file(sorgente, sottocartelle, estensioni, d)):
        try:
            coppie.append((p, d / cartella_data(p) / p.name))
        except (OSError, ValueError, OverflowError):
            continue                                  # sparito, illeggibile o con una data impossibile: non si propone
    return _piano(coppie)


def esegui(piano, copia=False, togli_vuote_da=None, annulla_evento=None, avanzamento=None):
    """Ritorna (fatti, errori, registro). Copia = nessun registro (l'originale resta)."""
    fatte, errori = [], []
    for i, (da, a) in enumerate(piano):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        try:
            a.parent.mkdir(parents=True, exist_ok=True)
            sposta_file(da, a, copia)
            fatte.append((da, a))
        except Exception as e:
            errori.append(f"{da.name}: {e}")
        if avanzamento:
            avanzamento(i + 1, len(piano))
    reg = None
    if not copia:
        try:
            reg = scrivi_registro("sposta", fatte, T("{0} file").format(len(fatte)))
        except OSError as e:                          # i file sono gia' spostati: dirlo
            errori.append(T("spostati, ma registro non scritto (annullamento non disponibile): {0}").format(e))
    if togli_vuote_da and not copia:
        togli_cartelle_vuote(togli_vuote_da)
    return len(fatte), errori, (str(reg) if reg else None)


def togli_cartelle_vuote(radice) -> int:
    """Toglie le sottocartelle rimaste vuote (os.rmdir rifiuta quelle non vuote)."""
    n = 0
    for root, _dirs, _files, _link in cammina(radice, dal_fondo=True):
        if Path(root) == Path(radice):
            continue
        try:
            os.rmdir(root)
            n += 1
        except OSError:
            pass
    return n
