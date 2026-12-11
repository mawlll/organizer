# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Impronte: un elenco di SHA-256 dei file di una cartella, salvato NELLA cartella
(`.organizer_impronte.json`, cosi' viaggia col disco). La verifica rilegge i file e dice quali sono
cambiati SENZA che nessuno li abbia toccati (stessa dimensione e stessa data, contenuto diverso =
disco che perde dati), quali mancano e quali sono nuovi. Non cancella e non sposta mai niente."""
import hashlib
import json
import os
import time
from pathlib import Path

from .sicuro import tutti
from .lingua import T

NOME = ".organizer_impronte.json"
VERSIONE = 1
PEZZO = 1024 * 1024


def _sha(p: Path, stop=None, letti=None) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        while True:
            if stop is not None and stop.is_set():
                raise InterruptedError
            b = f.read(PEZZO)
            if not b:
                break
            h.update(b)
            if letti is not None:
                letti(len(b))
    return h.hexdigest()


def _elenco(cartella: Path, sottocartelle: bool) -> dict:
    """{rel: (path, byte, mtime_ns)} dei file di adesso, senza il file delle impronte."""
    out = {}
    for p in tutti(cartella, sottocartelle):
        try:
            if not p.is_file() or p.name == NOME:
                continue
            st = p.stat()
            out[p.relative_to(cartella).as_posix()] = (p, st.st_size, st.st_mtime_ns)
        except (OSError, ValueError):
            continue
    return out


def leggi(cartella) -> dict | None:
    """Le impronte salvate ({rel: [sha, byte, mtime_ns]}), o None se non ci sono o non valgono."""
    try:
        d = json.loads((Path(cartella) / NOME).read_text(encoding="utf-8"))
        voci = d["file"]
        if d.get("versione") != VERSIONE or not isinstance(voci, dict):
            return None
        return {k: v for k, v in voci.items() if isinstance(v, list) and len(v) == 3}
    except (OSError, ValueError, KeyError, TypeError):
        return None


def _avanza(avanzamento, totale):
    fatti = [0]

    def letti(n):
        fatti[0] += n
        if avanzamento:
            avanzamento(fatti[0] // PEZZO, max(1, totale // PEZZO), "MB")
    return letti


def crea(cartella, sottocartelle=True, annulla_evento=None, avanzamento=None) -> dict:
    """Crea o aggiorna le impronte. Un file con dimensione e data uguali a quelle salvate tiene la
    sua impronta vecchia SENZA essere riletto: e' voluto, altrimenti un file rovinato dal disco
    verrebbe «benedetto» col contenuto rovinato. Ritorna {"file": n, "nuovi": n, "tolti": n}."""
    c = Path(cartella)
    vecchie = leggi(c) or {}
    ora = _elenco(c, sottocartelle)
    da_fare = {k: v for k, v in ora.items() if k not in vecchie or vecchie[k][1:] != [v[1], v[2]]}
    letti = _avanza(avanzamento, sum(v[1] for v in da_fare.values()))
    voci, nuovi = {}, 0
    for rel, (p, byte, mtime) in sorted(ora.items()):
        if rel in da_fare:
            try:
                voci[rel] = [_sha(p, annulla_evento, letti), byte, mtime]
                nuovi += 1
            except OSError:
                continue                           # illeggibile adesso: senza impronta, la verifica lo dira' nuovo
        else:
            voci[rel] = vecchie[rel]
    tmp = c / (NOME + ".tmp")
    tmp.write_text(json.dumps({"versione": VERSIONE, "creato": time.strftime("%Y-%m-%d %H:%M:%S"),
                               "sottocartelle": bool(sottocartelle), "file": voci},
                              ensure_ascii=False, indent=0), encoding="utf-8")
    os.replace(tmp, c / NOME)
    return {"file": len(voci), "nuovi": nuovi, "tolti": len([k for k in vecchie if k not in ora])}


def verifica(cartella, annulla_evento=None, avanzamento=None) -> dict:
    """{"controllati": n, "rovinati": [rel], "modificati": [rel], "mancanti": [rel], "nuovi": [rel],
    "illeggibili": [rel]}. rovinato = contenuto cambiato con dimensione e data uguali;
    modificato = data o dimensione diverse (qualcuno l'ha cambiato: non e' un guasto)."""
    c = Path(cartella)
    salvate = leggi(c)
    if salvate is None:
        raise ValueError(T("qui non ci sono impronte: creale prima"))
    try:
        sotto = bool(json.loads((c / NOME).read_text(encoding="utf-8")).get("sottocartelle", True))
    except (OSError, ValueError):
        sotto = True
    ora = _elenco(c, sotto)
    r = {"controllati": 0, "rovinati": [], "modificati": [], "mancanti": [], "nuovi": [], "illeggibili": []}
    letti = _avanza(avanzamento, sum(ora[k][1] for k in salvate if k in ora))
    for rel, (sha, byte, mtime) in sorted(salvate.items()):
        if rel not in ora:
            r["mancanti"].append(rel)
            continue
        p, byte_ora, mtime_ora = ora[rel]
        if byte_ora != byte or mtime_ora != mtime:
            r["modificati"].append(rel)
            continue
        try:
            uguale = _sha(p, annulla_evento, letti) == sha
        except OSError:
            r["illeggibili"].append(rel)
            continue
        r["controllati"] += 1
        if not uguale:
            r["rovinati"].append(rel)
    r["nuovi"] = sorted(k for k in ora if k not in salvate)
    return r
