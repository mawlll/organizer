# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Foto simili: stessa immagine con risoluzione, compressione o formato diversi. Impronta
percettiva dHash a 64 bit (differenze fra pixel vicini, in grigio, 9x8), distanza di Hamming
sotto una soglia = simili. Si tiene la piu' grande (pixel, poi byte). Mai cancellazione diretta:
al Cestino, dopo l'anteprima affiancata. L'impronta si ricorda in un file (percorso, dimensione,
data), cosi' la seconda volta non rilegge le foto."""
import json
import os
from collections import defaultdict
from pathlib import Path

from .duplicati import Gruppo
from .sicuro import cartella_dati, tutti

ESTENSIONI = {".jpg", ".jpeg", ".png", ".bmp", ".gif", ".webp", ".tif", ".tiff"}
SOGLIA = 6                                        # su 64 bit: 0 identiche, 6 simili, oltre = rischio errori


def dhash(p) -> tuple[int, int, int]:
    """(impronta 64 bit, larghezza, altezza). Alza OSError/ValueError su file illeggibili."""
    from PIL import Image, ImageOps
    with Image.open(p) as im:
        w, h = im.size                            # PRIMA di draft: dopo, la misura e' ridotta
        im.draft("L", (128, 128))                 # JPEG: decodifica ridotta, molto piu' veloce
        im = ImageOps.exif_transpose(im)
        g = im.convert("L").resize((9, 8), Image.LANCZOS)
    px = list(g.getdata())
    bit = 0
    for r in range(8):
        for c in range(8):
            bit = (bit << 1) | (px[r * 9 + c] > px[r * 9 + c + 1])
    return bit, w, h


def distanza(a: int, b: int) -> int:
    return bin(a ^ b).count("1")


def _cache_file() -> Path:
    return cartella_dati() / "foto_cache.json"


def _carica():
    try:
        d = json.loads(_cache_file().read_text(encoding="utf-8"))
        return d if isinstance(d, dict) else {}
    except (OSError, ValueError):
        return {}


def _salva(cache: dict):
    f = _cache_file()
    try:
        tmp = f.with_suffix(".tmp")
        tmp.write_text(json.dumps(cache), encoding="utf-8")
        os.replace(tmp, f)
    except OSError:
        pass                                      # la cache e' solo una comodita'


def _chiave(p: Path, st) -> str:
    return f"v2|{p}|{st.st_size}|{st.st_mtime_ns}"


def impronte(cartella, sottocartelle=True, estensioni=None, annulla_evento=None, avanzamento=None) -> dict:
    """{percorso: (impronta, w, h, byte)} per le foto leggibili."""
    est = {e.lower() if e.startswith(".") else "." + e.lower() for e in (estensioni or []) if e} or ESTENSIONI
    lista = [p for p in tutti(cartella, sottocartelle) if p.is_file() and p.suffix.lower() in est]
    cache, nuova, out = _carica(), {}, {}
    for i, p in enumerate(lista):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        try:
            st = p.stat()
            k = _chiave(p, st)
            v = cache.get(k)
            if v is None:
                v = list(dhash(p))
            nuova[k] = v
            out[p] = (v[0], v[1], v[2], st.st_size)
        except Exception:                              # PIL alza di tutto sui file rotti
            pass
        if avanzamento:
            avanzamento(i + 1, len(lista))
    if nuova:
        cache.update(nuova)
        _salva(cache)
    return out


def _scegli_tenuta(el, info):
    return max(el, key=lambda p: (info[p][1] * info[p][2], info[p][3], -len(p.name)))


def simili(cartella, sottocartelle=True, estensioni=None, soglia=SOGLIA, annulla_evento=None,
           avanzamento=None) -> list[Gruppo]:
    soglia = max(0, min(int(soglia), 12))
    info = impronte(cartella, sottocartelle, estensioni, annulla_evento, avanzamento)
    if annulla_evento is not None and annulla_evento.is_set():
        return []
    percorsi = list(info)
    padre = list(range(len(percorsi)))

    def radice(i):
        while padre[i] != i:
            padre[i] = padre[padre[i]]
            i = padre[i]
        return i

    # soglia+1 pezzi: due impronte a distanza <= soglia hanno almeno un pezzo uguale
    n_pezzi = soglia + 1
    taglio = [round(64 * k / n_pezzi) for k in range(n_pezzi + 1)]
    for k in range(n_pezzi):
        sec, maschera = taglio[k], (1 << (taglio[k + 1] - taglio[k])) - 1
        secchi = defaultdict(list)
        for i, p in enumerate(percorsi):
            secchi[(info[p][0] >> sec) & maschera].append(i)
        for membri in secchi.values():
            if annulla_evento is not None and annulla_evento.is_set():
                return []
            for a in range(len(membri)):
                for b in range(a + 1, len(membri)):
                    i, j = membri[a], membri[b]
                    if radice(i) != radice(j) and distanza(info[percorsi[i]][0], info[percorsi[j]][0]) <= soglia:
                        padre[radice(i)] = radice(j)
    gruppi_idx = defaultdict(list)
    for i in range(len(percorsi)):
        gruppi_idx[radice(i)].append(percorsi[i])
    gruppi = []
    for el in gruppi_idx.values():
        if len(el) < 2:
            continue
        el.sort(key=lambda p: str(p).lower())
        tieni = _scegli_tenuta(el, info)
        g = Gruppo(f"{info[tieni][0]:016x}"[:12], sorted(el, key=lambda p: (p != tieni, str(p).lower())),
                   tieni, {p: info[p][3] for p in el}, "foto")
        g.note = {p: f"{info[p][1]}x{info[p][2]}" for p in el}
        g.soglia = soglia
        gruppi.append(g)
    return sorted(gruppi, key=lambda g: str(g.tieni).lower())
