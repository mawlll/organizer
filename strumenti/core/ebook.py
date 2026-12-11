# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Ebook: lo stesso libro in formati diversi (x.epub, x.mobi, x.azw, x.pdf). Si tiene il formato
preferito, gli altri vanno al Cestino. Mai tenere un file rotto: il formato preferito
vale solo se il file è integro (core.integrita); se nessuno è integro il gruppo non si propone.
Due file dello stesso formato non sono «copie»: restano fuori (modo Duplicati «nome»)."""
import re
import unicodedata
from collections import defaultdict
from pathlib import Path

from . import integrita
from .duplicati import NOME_COPIA, Gruppo
from .sicuro import tutti
from .lingua import T

PREFERITI = ["epub", "azw3", "mobi", "azw", "pdf", "fb2"]


def titolo(p: Path) -> str:
    """Nome senza estensione, senza «(1)» e «_compressed», senza accenti né punteggiatura."""
    m = NOME_COPIA.match(p.name)
    base = m.group(1) if m else p.stem
    s = unicodedata.normalize("NFKD", base)
    s = "".join(c for c in s if not unicodedata.combining(c)).casefold()
    return re.sub(r"[\W_]+", " ", s).strip()


def _estensioni(formati):
    return [("." + f.strip().lstrip(".").lower()) for f in formati if f and f.strip().lstrip(".")]


def per_titolo(cartella, sottocartelle=True, formati=None, stessa_cartella=True, a_fondo=False,
               annulla_evento=None, avanzamento=None) -> list[Gruppo]:
    """`formati` = ordine di preferenza (il primo vince). `stessa_cartella`: solo file nella
    stessa cartella; spento, anche fra cartelle diverse (più rischioso: edizioni diverse)."""
    ordine = _estensioni(formati or PREFERITI)
    if not ordine:
        raise ValueError(T("indica almeno un formato"))
    per = defaultdict(list)
    for p in tutti(cartella, sottocartelle):
        if p.is_file() and p.suffix.lower() in ordine and titolo(p):
            per[(str(p.parent).lower() if stessa_cartella else "", titolo(p))].append(p)
    candidati = [(k, el) for k, el in per.items() if len({p.suffix.lower() for p in el}) >= 2]
    gruppi = []
    for n, ((_, nome), el) in enumerate(candidati):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        try:
            dim = {p: p.stat().st_size for p in el}
        except OSError:
            continue
        if any(integrita.illeggibile(p) for p in el):
            continue                                 # di un file che non si apre non si sa niente: gruppo saltato
        rotti = {p: m for p in el if (m := integrita.controlla(p, a_fondo))}
        tieni = None
        for ext in ordine:
            buoni = [p for p in el if p.suffix.lower() == ext and p not in rotti]
            if buoni:
                tieni = max(buoni, key=lambda p: (dim[p], -len(p.name)))
                break
        if tieni is None:
            continue                                   # nessun file integro: niente da proporre
        g = Gruppo(nome, sorted(el, key=lambda p: (p != tieni, str(p).lower())), tieni, dim, "ebook")
        # altro file dello stesso formato di quello tenuto: non e' un formato in piu', non si tocca
        g.diversi = {p for p in el if p != tieni and p.suffix.lower() == tieni.suffix.lower()}
        g.note = {p: "rotto: " + m for p, m in rotti.items()}
        gruppi.append(g)
        if avanzamento:
            avanzamento(n + 1, len(candidati))
    return sorted(gruppi, key=lambda g: g.chiave)
