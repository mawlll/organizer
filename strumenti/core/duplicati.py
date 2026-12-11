# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Duplicati. Tre modi:
- contenuto: file identici byte per byte (dimensione, poi hash): l'unico modo sicuro;
- nome: 'x.pdf', 'x (1).pdf', 'x_compressed.pdf' (come i vecchi duplicati.py);
- cartelle: cartelle con lo stesso contenuto fra due percorsi (come dup_folder.py).
Ogni gruppo ha un file da tenere; gli altri vanno nel cestino.
"""
import hashlib
import re
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

from .sicuro import cammina, cestino, collegamento, di_sistema, giro_cestino, tutti
from .lingua import T

# numero di copia: 1-3 cifre, cosi' "Dune (1984)" (un anno) non e' la copia di "Dune"
NOME_COPIA = re.compile(r"^(.*?)(?: \((\d{1,3})\))?(_compressed)?(\.[^.]*)?$", re.IGNORECASE)


@dataclass
class Gruppo:
    chiave: str
    elementi: list[Path]
    tieni: Path
    dimensioni: dict = field(default_factory=dict)
    modo: str = "contenuto"                       # contenuto | nome | cartelle | ebook | confronto
    diversi: set = field(default_factory=set)     # stesso nome ma contenuto diverso: non spuntati
    note: dict = field(default_factory=dict)      # file -> avviso da mostrare (es. «rotto: ...»)
    soglia: int = 0                               # foto simili: distanza massima fra le impronte

    @property
    def da_togliere(self) -> list[Path]:
        return [p for p in self.elementi if p != self.tieni]


def _file(cartella, sottocartelle=True, estensioni=None):
    est = {e.lower() if e.startswith(".") else "." + e.lower() for e in (estensioni or []) if e}
    it = tutti(cartella, sottocartelle)
    for p in it:
        if p.is_file() and not di_sistema(p.name) and (not est or p.suffix.lower() in est):
            yield p


INIZIO = 65536                                    # primo confronto: l'inizio del file


def _hash(p: Path, solo_inizio=False, annulla_evento=None, letto=None) -> str:
    """Un file grande si ferma anche a metà (InterruptedError); letto(byte) a ogni blocco."""
    h = hashlib.blake2b(digest_size=20)
    with open(p, "rb") as f:
        if solo_inizio:
            h.update(f.read(INIZIO))
        else:
            for blocco in iter(lambda: f.read(1 << 20), b""):
                if annulla_evento is not None and annulla_evento.is_set():
                    raise InterruptedError(T("fermato dall'utente"))
                h.update(blocco)
                if letto:
                    letto(len(blocco))
    return h.hexdigest()


def _scegli(elementi: list[Path], criterio: str, dim: dict) -> Path:
    if criterio == "piu_recente":
        return max(elementi, key=lambda p: p.stat().st_mtime)
    if criterio == "percorso_corto":
        return min(elementi, key=lambda p: (len(str(p)), str(p).lower()))
    if criterio == "piu_piccolo":
        return min(elementi, key=lambda p: (dim.get(p, 0), len(p.name)))
    if criterio == "piu_grande":
        return max(elementi, key=lambda p: (dim.get(p, 0), -len(p.name)))
    return min(elementi, key=lambda p: p.stat().st_mtime)            # piu_vecchio


def per_contenuto(cartella, sottocartelle=True, estensioni=None, criterio="piu_vecchio",
                  annulla_evento=None, avanzamento=None) -> list[Gruppo]:
    per_dim = defaultdict(list)
    for p in _file(cartella, sottocartelle, estensioni):
        try:
            s = p.stat().st_size
        except OSError:
            continue
        if s > 0:
            per_dim[s].append(p)
    candidati = [(s, l) for s, l in per_dim.items() if len(l) > 1]
    totale, fatto, gruppi = sum(len(l) for _, l in candidati), 0, []

    def aggiungi(impronta, elementi, s):
        if len(elementi) > 1:                      # dimensione gia' letta: niente stat su file spariti
            elementi = [p for p in elementi if p.exists()]
            dim = {p: s for p in elementi}
            try:
                tieni = _scegli(elementi, criterio, dim) if len(elementi) > 1 else None
            except OSError:                        # sparito proprio adesso: gruppo non proposto
                tieni = None
            if tieni is None:
                return
            gruppi.append(Gruppo(impronta[:12], elementi, tieni, dim))

    # 1) l'inizio di tutti i candidati: veloce, e scarta quasi tutto
    interi = []                                    # (dimensione, file) da leggere per intero
    for s, lista in candidati:
        per_inizio = defaultdict(list)
        for p in lista:
            if annulla_evento is not None and annulla_evento.is_set():
                return gruppi
            try:
                per_inizio[_hash(p, True)].append(p)
            except OSError:
                pass
            fatto += 1
            if avanzamento:
                avanzamento(fatto, totale)
        for h, sotto in per_inizio.items():
            if len(sotto) < 2:
                continue
            if s <= INIZIO:
                aggiungi(h, sotto, s)              # l'inizio era gia' tutto il file
            else:
                interi.append((s, sotto))
    # 2) lettura intera dei soli sospetti: avanzamento in MB, Ferma anche a meta' file
    da_leggere = sum(s * len(l) for s, l in interi) >> 20
    byte = 0

    def letto(n):
        nonlocal byte
        byte += n
        if avanzamento and da_leggere:
            avanzamento(min(byte >> 20, da_leggere), da_leggere, "MB")

    for s, sotto in interi:
        per_tutto = defaultdict(list)
        for p in sotto:
            try:
                per_tutto[_hash(p, False, annulla_evento, letto)].append(p)
            except InterruptedError:               # prima di OSError: ne e' un caso
                return gruppi
            except OSError:
                pass
        for h, el in per_tutto.items():
            aggiungi(h, el, s)
    return gruppi


def _separate(a: Path, b: Path) -> None:
    ra, rb = a.resolve(), b.resolve()
    if ra == rb or ra in rb.parents or rb in ra.parents:
        raise ValueError(T("le due cartelle sono la stessa o una sta dentro l'altra"))


def fra_cartelle(origine, altra, sottocartelle=True, estensioni=None,
                 annulla_evento=None, avanzamento=None) -> list[Gruppo]:
    """File di `altra` che esistono identici (byte per byte) in `origine`. In ogni gruppo si
    tiene la copia in `origine` e si propone solo quella in `altra`: `origine` non si tocca mai,
    nemmeno i suoi doppioni interni. Serve a liberare un disco che ripete l'altro."""
    a, b = Path(origine), Path(altra)
    _separate(a, b)
    in_a = defaultdict(list)
    for p in _file(a, sottocartelle, estensioni):
        try:
            sz = p.stat().st_size
        except OSError:
            continue
        if sz > 0:
            in_a[sz].append(p)
    in_b = defaultdict(list)
    for p in _file(b, sottocartelle, estensioni):
        try:
            sz = p.stat().st_size
        except OSError:
            continue
        if sz in in_a:
            in_b[sz].append(p)
    totale = sum(len(l) + len(in_a[sz]) for sz, l in in_b.items())
    fatto, gruppi, interi = 0, [], []

    def chiudi(impronta, ea, eb, sz):
        ea = [p for p in ea if p.exists()]
        eb = [p for p in eb if p.exists()]
        if ea and eb:
            tieni = sorted(ea, key=lambda p: str(p).lower())[0]
            gruppi.append(Gruppo(impronta[:12], [tieni] + sorted(eb, key=lambda p: str(p).lower()), tieni,
                                 {p: sz for p in [tieni] + eb}, "confronto"))

    for sz, lb in in_b.items():                   # 1) l'inizio, solo dove c'e' un candidato
        la = in_a[sz]
        teste = defaultdict(lambda: ([], []))
        for lato, lista in ((0, la), (1, lb)):
            for p in lista:
                if annulla_evento is not None and annulla_evento.is_set():
                    return gruppi
                try:
                    teste[_hash(p, True)][lato].append(p)
                except OSError:
                    pass
                fatto += 1
                if avanzamento:
                    avanzamento(fatto, totale)
        for h, (ea, eb) in teste.items():
            if ea and eb:
                if sz <= INIZIO:
                    chiudi(h, ea, eb, sz)
                else:
                    interi.append((sz, ea, eb))
    da_leggere = sum(sz * (len(ea) + len(eb)) for sz, ea, eb in interi) >> 20
    byte = 0

    def letto(n):
        nonlocal byte
        byte += n
        if avanzamento and da_leggere:
            avanzamento(min(byte >> 20, da_leggere), da_leggere, "MB")

    for sz, ea, eb in interi:                      # 2) lettura intera dei soli sospetti
        per_tutto = defaultdict(lambda: ([], []))
        try:
            for lato, lista in ((0, ea), (1, eb)):
                for p in lista:
                    try:
                        per_tutto[_hash(p, False, annulla_evento, letto)][lato].append(p)
                    except OSError:
                        pass
        except InterruptedError:
            return gruppi
        for h, (xa, xb) in per_tutto.items():
            chiudi(h, xa, xb, sz)
    return sorted(gruppi, key=lambda g: str(g.tieni).lower())


def _compresso(p: Path) -> bool:
    m = NOME_COPIA.match(p.name)
    return bool(m and m.group(3))


def per_nome(cartella, sottocartelle=True, estensioni=None, criterio="piu_piccolo",
             annulla_evento=None, avanzamento=None, compressa="originale") -> list[Gruppo]:
    """compressa = "originale": con una x_compressed si tiene l'originale (piena qualita') e la
    compressa va al Cestino; "compressa": si tiene la compressa e gli originali vanno al Cestino.
    Il criterio sceglie fra le copie dello stesso tipo."""
    """'x.pdf' con 'x (1).pdf' / 'x_compressed.pdf'. Serve che esista il nome semplice 'x.pdf':
    'Foto (1)' e 'Foto (2)' da soli sono due foto, non due copie. Le copie con contenuto
    diverso dall'originale (tranne _compressed, diverso per forza) finiscono in `diversi`."""
    per_base = defaultdict(list)
    for p in _file(cartella, sottocartelle, estensioni):
        m = NOME_COPIA.match(p.name)
        base = (m.group(1).strip() + (m.group(4) or "")).lower() if m else p.name.lower()
        semplice = not (m and (m.group(2) or m.group(3)))
        compresso = bool(m and m.group(3))
        per_base[base].append((p, semplice, compresso))
    gruppi = []
    for n, (base, voci) in enumerate(per_base.items()):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        semplici = [p for p, s, _ in voci if s]
        if len(voci) < 2 or not semplici:
            continue
        el = [p for p, _, _ in voci]
        try:
            dim = {p: p.stat().st_size for p in el}
        except OSError:
            continue
        g = Gruppo(base, el, el[0], dim, "nome")
        rif = semplici[0]
        h_rif = None                               # letto una volta sola, e solo se serve
        for p, s, compresso in voci:
            if p == rif or compresso:              # compresso: diverso per forza, si sceglie apposta
                continue
            try:
                if dim[p] != dim[rif]:
                    g.diversi.add(p)
                    continue
                if h_rif is None:
                    h_rif = _hash(rif, False, annulla_evento)
                if _hash(p, False, annulla_evento) != h_rif:
                    g.diversi.add(p)
            except InterruptedError:
                return gruppi                      # gruppo non confrontato per intero: non si propone
            except OSError:
                g.diversi.add(p)
        # da tenere solo fra le copie vere: mai tenere un file diverso e cestinare l'originale
        uguali = [p for p in el if p not in g.diversi]        # rif c'e' sempre
        compresse = [p for p in uguali if _compresso(p)]
        if compressa == "compressa" and compresse:
            uguali = compresse
        else:
            uguali = [p for p in uguali if not _compresso(p)]
        try:
            g.tieni = _scegli(uguali, criterio, dim)
        except OSError:
            continue
        gruppi.append(g)
        if avanzamento:
            avanzamento(n + 1, len(per_base))
    return gruppi


def _impronta_cartella(c: Path, con_hash=False, annulla_evento=None):
    voci, errori = [], []
    for root, _dirs, files, link in cammina(c, errori=errori):
        if link:
            return None                           # collegamenti dentro: mai "uguale"
        for f in files:
            if di_sistema(f):
                continue                          # .DS_Store, Thumbs.db: non decidono se due cartelle sono uguali
            p = Path(root) / f
            try:
                voci.append((str(p.relative_to(c)).lower(), p.stat().st_size,
                             _hash(p, False, annulla_evento) if con_hash else ""))
            except InterruptedError:
                raise
            except OSError:
                return None                       # illeggibile: mai "uguale"
    if errori:
        return None                               # sottocartella illeggibile: contenuto ignoto
    return tuple(sorted(voci))


def cartelle_doppie(percorso1, percorso2, tieni="primo", annulla_evento=None, avanzamento=None) -> list[Gruppo]:
    """Sottocartelle (primo livello) con lo stesso nome nei due percorsi e lo stesso
    contenuto: stessi nomi relativi, stesse dimensioni e stesso hash di ogni file.
    Diverse = non proposte."""
    p1, p2 = Path(percorso1), Path(percorso2)
    if p1.resolve() == p2.resolve():
        raise ValueError(T("i due percorsi sono la stessa cartella"))
    nomi2 = {d.name.lower(): d for d in p2.iterdir() if d.is_dir() and not collegamento(d)}
    coppie = [(d, nomi2[d.name.lower()]) for d in p1.iterdir()
              if d.is_dir() and not collegamento(d) and d.name.lower() in nomi2]
    gruppi = []
    for i, (a, b) in enumerate(coppie):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        ia = _impronta_cartella(a)
        if ia and ia == _impronta_cartella(b):
            try:
                ha = _impronta_cartella(a, True, annulla_evento)
                uguali = ha and ha == _impronta_cartella(b, True, annulla_evento)
            except InterruptedError:
                break
            if uguali:
                peso = sum(v[1] for v in ia)
                gruppi.append(Gruppo(a.name, [a, b], a if tieni == "primo" else b,
                                     {a: peso, b: peso}, "cartelle"))
        if avanzamento:
            avanzamento(i + 1, len(coppie))
    return gruppi


def _ancora_doppio(g: Gruppo, p: Path, annulla_evento=None) -> str | None:
    """Ricontrollo subito prima del cestino. Ritorna il motivo per saltare, o None."""
    if not g.tieni.exists():
        return T("il file da tenere non c'è più: {0}").format(g.tieni)
    if not p.exists():
        return T("non c'è più: {0}").format(p)
    try:
        if g.modo == "cartelle":
            if (_impronta_cartella(p, True, annulla_evento)
                    != _impronta_cartella(g.tieni, True, annulla_evento)):
                return T("cartella cambiata dopo l'anteprima: {0}").format(p)
        elif g.modo in ("contenuto", "confronto"):
            if p.stat().st_size != g.tieni.stat().st_size or (
                    _hash(p, False, annulla_evento) != _hash(g.tieni, False, annulla_evento)):
                return T("contenuto cambiato dopo l'anteprima: {0}").format(p)
        elif g.modo == "foto":                     # ancora simile alla tenuta, stessa dimensione
            from . import foto
            if p.stat().st_size != g.dimensioni.get(p, -1):
                return T("file cambiato dopo l'anteprima: {0}").format(p)
            try:
                lontano = foto.distanza(foto.dhash(p)[0], foto.dhash(g.tieni)[0]) > g.soglia
            except Exception:                      # PIL alza di tutto sui file rotti
                return T("foto illeggibile: {0}").format(p)
            if lontano:
                return T("non è più simile alla foto da tenere: {0}").format(p)
        elif g.modo == "ebook":                    # altro formato: basta che il tenuto sia ancora integro
            from . import integrita
            if p in g.diversi:
                return T("stesso formato del file da tenere: {0}").format(p)
            if p.stat().st_size != g.dimensioni.get(p, -1):
                return T("file cambiato dopo l'anteprima: {0}").format(p)
            if integrita.illeggibile(g.tieni) or integrita.controlla(g.tieni):
                return T("il file da tenere non è più integro: {0}").format(g.tieni)
        else:                                      # per nome: si toglie solo una copia identica
            if p in g.diversi:
                return T("contenuto diverso: {0}").format(p)
            if _compresso(p) or _compresso(g.tieni):   # versione compressa: basta che non sia cambiato
                if p.stat().st_size != g.dimensioni.get(p, -1):
                    return T("file cambiato dopo l'anteprima: {0}").format(p)
            elif p.stat().st_size != g.tieni.stat().st_size or (
                    _hash(p, False, annulla_evento) != _hash(g.tieni, False, annulla_evento)):
                return T("non e' piu' una copia identica del file da tenere: {0}").format(p)
    except InterruptedError:
        raise
    except OSError as e:
        return f"{p}: {e}"
    return None


def togli(gruppi: list[Gruppo], esclusi: set | None = None, annulla_evento=None, avanzamento=None):
    """Manda al cestino i da_togliere, tranne `esclusi`. Mai il file da tenere."""
    esclusi = esclusi or set()
    lista = [(g, p) for g in gruppi for p in g.da_togliere if p not in esclusi]
    fatti, errori = 0, []
    with giro_cestino(T("Doppioni")):
        return _togli(lista, annulla_evento, avanzamento, fatti, errori)


def _togli(lista, annulla_evento, avanzamento, fatti, errori):
    for i, (g, p) in enumerate(lista):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        try:
            motivo = _ancora_doppio(g, p, annulla_evento)
            if motivo:
                errori.append(T("saltato, {0}").format(motivo))
                continue
            cestino(p)
            fatti += 1
        except InterruptedError:
            break
        except OSError as e:
            errori.append(f"{p}: {e}")
        finally:
            if avanzamento:
                avanzamento(i + 1, len(lista))
    return fatti, errori
