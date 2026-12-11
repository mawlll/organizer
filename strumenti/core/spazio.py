# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Rapporto spazio: quanto pesa ogni sottocartella (primo livello) e i file piu' grandi, piu' un
treemap (rettangoli proporzionali) per vederlo. Solo lettura: non cancella niente."""
from pathlib import Path

from .sicuro import cammina
from .lingua import T


def cartelle(radice, annulla_evento=None, avanzamento=None, quanti_grandi=100) -> dict:
    """{"voci": [(nome, byte, file)] ordinate per peso, "byte": totale, "file": n,
    "grandi": [(byte, Path)]}. I file direttamente nella radice sono la voce «(file qui)»."""
    radice = Path(radice)
    peso, quanti, grandi, n = {}, {}, [], 0
    for root, _d, files, _l in cammina(radice):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        rel = Path(root).relative_to(radice).parts
        nome = rel[0] if rel else T("(file qui)")
        for f in files:
            p = Path(root) / f
            try:
                s = p.stat().st_size
            except OSError:
                continue
            peso[nome] = peso.get(nome, 0) + s
            quanti[nome] = quanti.get(nome, 0) + 1
            grandi.append((s, p))
            n += 1
        if len(grandi) > quanti_grandi * 20:
            grandi = sorted(grandi, key=lambda x: -x[0])[:quanti_grandi]
        if avanzamento:
            avanzamento(n, 0)
    voci = sorted(((k, v, quanti[k]) for k, v in peso.items()), key=lambda x: -x[1])
    return {"voci": voci, "byte": sum(peso.values()), "file": n,
            "grandi": sorted(grandi, key=lambda x: -x[0])[:quanti_grandi]}


def treemap(pesi, larghezza, altezza):
    """Treemap «squarified». pesi = [numeri > 0] in ordine decrescente. Ritorna [(x, y, w, h, indice)]
    che riempiono il rettangolo senza sovrapporsi."""
    voci = [(i, float(w)) for i, w in enumerate(pesi) if w > 0]
    totale = sum(w for _, w in voci)
    if not voci or larghezza <= 0 or altezza <= 0:
        return []
    scala = larghezza * altezza / totale
    aree = [(i, w * scala) for i, w in voci]
    out = []
    x, y, w, h = 0.0, 0.0, float(larghezza), float(altezza)

    def peggiore(riga, lato):
        s = sum(a for _, a in riga)
        return max(max(lato * lato * a / (s * s), s * s / (lato * lato * a)) for _, a in riga)

    while aree:
        lato = min(w, h)
        riga = [aree[0]]
        k = 1
        while k < len(aree) and peggiore(riga + [aree[k]], lato) <= peggiore(riga, lato):
            riga.append(aree[k])
            k += 1
        aree = aree[k:]
        s = sum(a for _, a in riga)
        if w >= h:                                   # colonna a sinistra
            cw = s / h
            yy = y
            for i, a in riga:
                out.append((x, yy, cw, a / cw, i))
                yy += a / cw
            x, w = x + cw, w - cw
        else:                                        # riga in alto
            rh = s / w
            xx = x
            for i, a in riga:
                out.append((xx, y, a / rh, rh, i))
                xx += a / rh
            y, h = y + rh, h - rh
    return out
