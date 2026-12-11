# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Esporta un elenco (le righe di una tabella) in CSV, per Excel e LibreOffice."""
import csv
import os
import uuid
from pathlib import Path

FORMULE = ("=", "+", "-", "@", "\t", "\r")


def cella(v) -> str:
    """Testo di una cella. Un nome di file che comincia con = + - @ in un foglio di calcolo
    diventerebbe una formula: gli si mette davanti un apostrofo."""
    s = "" if v is None else str(v)
    return "'" + s if s.startswith(FORMULE) else s


def scrivi_csv(file, intestazioni, righe) -> int:
    """Scrive il CSV (UTF-8 con BOM, punto e virgola: si apre bene in Excel italiano).
    Il file nasce intero o non nasce. Ritorna le righe scritte."""
    f = Path(file)
    tmp = f.with_name(f".orgtmp_{uuid.uuid4().hex[:10]}.csv")
    n = 0
    try:
        with open(tmp, "w", encoding="utf-8-sig", newline="") as out:
            w = csv.writer(out, delimiter=";")
            w.writerow([cella(x) for x in intestazioni])
            for r in righe:
                w.writerow([cella(x) for x in r])
                n += 1
        os.replace(tmp, f)                          # il nome l'ha scelto l'utente nella finestra «Salva»
    finally:
        if tmp.exists():
            tmp.unlink()
    return n
