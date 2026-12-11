# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Cartelle quasi uguali: confronto per percorso relativo. Per ogni file dice se c'e' solo di qua,
solo di la', uguale o diverso (stessa posizione, contenuto diverso). Mai cancella: l'unica azione
e' COPIARE i mancanti da una cartella all'altra, senza sovrascrivere niente."""
import os
import shutil
import unicodedata
import uuid
from pathlib import Path

from . import duplicati, sicuro
from .sicuro import MAC, cammina, di_sistema
from .lingua import T

MAIUSCOLE_UGUALI = os.name == "nt"                # dischi di Windows: Foto.jpg e foto.jpg sono lo stesso file


def _confonde(radice: Path) -> bool:
    """True se il disco di `radice` tratta Foto.jpg e foto.jpg come lo stesso file: Windows, ma
    anche una chiavetta FAT o una condivisione montata su Linux. Si prova su un nome che c'e'."""
    if not os.path.isdir(radice):
        return True                               # non si sa: dalla parte prudente
    visti = 0
    try:
        for root, dirs, files in os.walk(radice):
            for nome in dirs + files:
                altro = nome.swapcase()
                if altro != nome:
                    q = os.path.join(root, altro)
                    return os.path.lexists(q) and os.path.samefile(os.path.join(root, nome), q)
                visti += 1
                if visti > 5000:                  # solo nomi senza lettere (2023, 2024...): si smette di cercare
                    return True
    except OSError:
        return True
    return False                                  # nessun nome con lettere: non c'e' niente da confondere


def _mappa(radice: Path, estensioni, annulla_evento, errori=None, minuscole=MAIUSCOLE_UGUALI, collegamenti=False):
    """{chiave: (percorso, byte)}. In `errori` finisce tutto cio' che non si e' potuto leggere e,
    con `collegamenti`, anche collegamenti e nomi saltati: chi confronta deve sapere che la
    mappa non e' completa (un file "solo in B" potrebbe stare in A dietro quel nome)."""
    est = {e.lower() if e.startswith(".") else "." + e.lower() for e in (estensioni or []) if e}
    out = {}
    for root, _d, files, link in cammina(radice, errori=errori):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        if collegamenti and errori is not None:
            errori.extend(os.path.join(root, n) for n in link)
        for f in files:
            if di_sistema(f):
                continue                          # .DS_Store, Thumbs.db: non sono differenze
            p = Path(root) / f
            if est and p.suffix.lower() not in est:
                continue
            try:
                rel = p.relative_to(radice).as_posix()
                if MAC:                            # «è» scritto in due modi (HFS+, chiavette) resta lo stesso nome
                    rel = unicodedata.normalize("NFC", rel)
                # maiuscole uguali solo dove il disco le confonde: su Linux Foto.jpg e foto.jpg sono due file
                out[rel.lower() if minuscole else rel] = (p, p.stat().st_size)
            except (OSError, ValueError):
                if errori is not None:            # non letto NON vuol dire che non c'e'
                    errori.append(str(p))
    return out


def confronta(a, b, estensioni=None, a_fondo=False, annulla_evento=None, avanzamento=None) -> dict:
    """{"uguali": n, "percentuale": 0-100, "solo_a": [(rel, path, byte)], "solo_b": [...],
    "diversi": [(rel, path_a, path_b, byte_a, byte_b)]}. Uguale = stessa dimensione e stesso
    inizio (64 KB); a_fondo = stesso contenuto intero (legge tutto)."""
    a, b = Path(a), Path(b)
    duplicati._separate(a, b)
    illeggibili = []
    minuscole = MAIUSCOLE_UGUALI or _confonde(a) or _confonde(b)
    # i collegamenti di A contano come «non letto»: dietro quel nome B puo' avere file veri
    ma = _mappa(a, estensioni, annulla_evento, illeggibili, minuscole, collegamenti=True)
    mb = _mappa(b, estensioni, annulla_evento, illeggibili, minuscole)
    comuni = sorted(set(ma) & set(mb))
    uguali, diversi = 0, []
    for i, k in enumerate(comuni):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        (pa, sa), (pb, sb) = ma[k], mb[k]
        stesso = sa == sb
        if stesso and sa > 0:
            try:
                stesso = (duplicati._hash(pa, not a_fondo, annulla_evento)
                          == duplicati._hash(pb, not a_fondo, annulla_evento))
            except InterruptedError:
                break
            except OSError:
                stesso = False
        if stesso:
            uguali += 1
        else:
            diversi.append((pa.relative_to(a).as_posix(), pa, pb, sa, sb))
        if avanzamento:
            avanzamento(i + 1, len(comuni))
    solo_a = [(p.relative_to(a).as_posix(), p, s) for k, (p, s) in sorted(ma.items()) if k not in mb]
    solo_b = [(p.relative_to(b).as_posix(), p, s) for k, (p, s) in sorted(mb.items()) if k not in ma]
    tot = len(set(ma) | set(mb))
    # incompleto = fermato a meta' o cartelle non lette: un file "solo in B" puo' esserci anche in A
    incompleto = bool(illeggibili) or (annulla_evento is not None and annulla_evento.is_set())
    return {"uguali": uguali, "percentuale": round(100 * uguali / tot, 1) if tot else 100.0,
            "solo_a": solo_a, "solo_b": solo_b, "diversi": diversi,
            "incompleto": incompleto, "illeggibili": illeggibili}


def piano_copia(voci, destinazione) -> list[tuple[Path, Path]]:
    """voci = [(rel, percorso_sorgente, byte)]: dove copiare. Un file gia' presente non si sovrascrive."""
    d = Path(destinazione)
    piano = [(p, d / rel) for rel, p, _s in voci if not (d / rel).exists()]
    for _p, dest in piano:
        dentro(dest, d)                           # OSError: una copia uscirebbe dalla cartella
    return piano


def piano_specchio(r, b, togli_extra=False) -> list[tuple]:
    """Azioni per rendere B uguale ad A, da un risultato di `confronta`:
    ("copia", file_di_A, dove_in_B) per i mancanti, ("aggiorna", file_di_A, file_di_B) per i
    diversi, ("togli", file_di_B, None) per quelli che in A non ci sono (solo con togli_extra).
    Un confronto incompleto non toglie niente: quel file potrebbe esserci anche in A."""
    b = Path(b)
    if togli_extra and r.get("incompleto"):
        raise ValueError(T("confronto incompleto (fermato o cartelle non lette): niente si toglie da B"))
    azioni = [("copia", p, b / rel) for rel, p, _s in r["solo_a"]]
    azioni += [("aggiorna", pa, pb) for _rel, pa, pb, _sa, _sb in r["diversi"]]
    if togli_extra:
        azioni += [("togli", p, None) for _rel, p, _s in r["solo_b"]]
    return azioni


def azioni_specchio(scelti, b) -> list[tuple]:
    """Come piano_specchio, ma dalle righe spuntate della scheda: ("a", file, rel) = manca in B,
    ("d", file_di_A, file_di_B) = diverso, ("b", file, rel) = c'e' solo in B."""
    b = Path(b)
    azioni = []
    for lato, p, altro in scelti:
        if lato == "a":
            if not (b / altro).exists():
                azioni.append(("copia", p, b / altro))
        elif lato == "d":
            azioni.append(("aggiorna", p, altro))
        elif lato == "b":
            azioni.append(("togli", p, None))
    return azioni


def _aggiorna(da: Path, a: Path):
    """Mette `da` al posto di `a`: la copia nuova e' pronta accanto PRIMA di toccare quella
    vecchia, che va nel Cestino (mai sovrascritta)."""
    tmp = a.with_name(f".orgtmp_{uuid.uuid4().hex[:10]}{a.suffix}")
    try:
        shutil.copy2(da, tmp)
        sicuro._sul_disco(tmp)
        if tmp.stat().st_size != da.stat().st_size:
            raise OSError(T("copia incompleta"))
        sicuro.cestino(a)
        sicuro.rinomina_esclusiva(tmp, a)
    finally:
        if tmp.exists():
            sicuro._togli_nostro(tmp)


def dentro(dest: Path, b):
    """La copia deve restare dentro la cartella di arrivo `b`: una sua sottocartella che e' un
    collegamento o una giunzione porterebbe il file da un'altra parte."""
    if b is None:
        raise ValueError(T("copia senza la cartella B: rifiutata"))
    rel = dest.relative_to(b)                     # ValueError se e' fuori
    q = Path(b)
    for pezzo in rel.parts[:-1]:
        if pezzo == "..":
            raise ValueError(str(dest))
        q = q / pezzo
        if sicuro.collegamento(q):
            raise OSError(T("«{0}» è un collegamento: non ci copio dentro").format(q))


def esegui_specchio(azioni, annulla_evento=None, avanzamento=None, b=None) -> dict:
    """{"copiati", "aggiornati", "tolti", "errori"}. Tutto cio' che esce da B va nel Cestino,
    in un solo registro: dalla scheda Registro lo si rimette dove era. `b` = la cartella B:
    serve per le copie, che non devono uscirne."""
    fatti = {"copia": 0, "aggiorna": 0, "togli": 0}
    errori = []
    with sicuro.giro_cestino(T("specchio: {0} azioni").format(len(azioni))):
        for i, (cosa, da, a) in enumerate(azioni):
            if annulla_evento is not None and annulla_evento.is_set():
                break
            try:
                if cosa == "copia":
                    dentro(a, b)
                    a.parent.mkdir(parents=True, exist_ok=True)
                    sicuro.sposta_file(da, a, copia=True)
                elif cosa == "aggiorna":
                    if not a.is_file():
                        raise FileNotFoundError(str(a))
                    _aggiorna(da, a)
                elif cosa == "togli":
                    sicuro.cestino(da)
                else:
                    raise ValueError(cosa)
                fatti[cosa] += 1
            except Exception as e:
                errori.append(f"{da.name}: {e}")
            if avanzamento:
                avanzamento(i + 1, len(azioni))
    return {"copiati": fatti["copia"], "aggiornati": fatti["aggiorna"], "tolti": fatti["togli"],
            "errori": errori}
