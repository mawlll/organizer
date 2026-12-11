# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Analisi di una cartella (dal vecchio file-manager): peso per estensione e file più grandi."""
import csv
from collections import defaultdict
from pathlib import Path

from .sicuro import cammina
from .lingua import T


def misura(byte: float) -> str:
    for u in ("B", "KB", "MB", "GB", "TB"):
        if byte < 1024 or u == "TB":
            return f"{byte:.0f} {u}" if u == "B" else f"{byte:.1f} {u}"
        byte /= 1024


def analizza(cartella, annulla_evento=None, avanzamento=None, quanti_grandi=50) -> dict:
    per_est = defaultdict(lambda: [0, 0])
    grandi, n = [], 0
    for root, _dirs, files, _link in cammina(cartella):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        for f in files:
            p = Path(root) / f
            try:
                s = p.stat().st_size
            except OSError:
                continue
            e = p.suffix.lower() or "(nessuna)"
            per_est[e][0] += 1
            per_est[e][1] += s
            grandi.append((s, p))
            n += 1
        if len(grandi) > quanti_grandi * 20:
            grandi = sorted(grandi, key=lambda x: -x[0])[:quanti_grandi]
        if avanzamento:
            avanzamento(n, 0)
    return {"file": n, "byte": sum(v[1] for v in per_est.values()),
            "estensioni": sorted(((e, c, s) for e, (c, s) in per_est.items()), key=lambda x: -x[2]),
            "grandi": sorted(grandi, key=lambda x: -x[0])[:quanti_grandi]}


def esporta_csv(risultato: dict, file_csv) -> None:
    with open(file_csv, "w", newline="", encoding="utf-8-sig") as f:
        w = csv.writer(f, delimiter=";")
        w.writerow(["estensione", "file", "byte"])
        w.writerows(risultato["estensioni"])
        w.writerow([])
        w.writerow([T("file più grandi"), "byte"])
        w.writerows([[str(p), s] for s, p in risultato["grandi"]])
