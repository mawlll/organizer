# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Copertina incorporata nei file audio: mp3 (APIC), flac, ogg/opus (METADATA_BLOCK_PICTURE),
m4a/m4b (covr). Si tocca solo la copertina davanti: le altre immagini restano dove sono.
Una copertina letta è una lista di (mime, byte): di solito vuota o con un elemento."""
import base64
import hashlib
import io
from pathlib import Path
from .lingua import T

ESTENSIONI = {".mp3", ".flac", ".ogg", ".oga", ".opus", ".m4a", ".m4b"}
TETTO = 10 * 1024 * 1024
DAVANTI = 3                                        # tipo "front cover" di ID3 e FLAC


def carica_immagine(percorso) -> tuple[str, bytes]:
    """(mime, byte) di un .jpg/.png vero. ValueError se non lo è o è troppo grande."""
    p = Path(percorso)
    if not p.is_file():
        raise ValueError(T("Immagine non trovata."))
    if p.stat().st_size > TETTO:
        raise ValueError(T("Immagine troppo grande (massimo 10 MB)."))
    dati = p.read_bytes()
    from PIL import Image
    try:
        with Image.open(io.BytesIO(dati)) as im:
            formato = im.format
            im.verify()
    except Exception:
        raise ValueError(T("Il file scelto non è un'immagine leggibile.")) from None
    if formato not in ("JPEG", "PNG"):
        raise ValueError(T("La copertina deve essere JPEG o PNG."))
    return "image/jpeg" if formato == "JPEG" else "image/png", dati


def impronta(lista) -> str:
    """Stringa che identifica una copertina; '' = nessuna."""
    return "+".join(hashlib.sha256(d).hexdigest() for _, d in lista)


def descrivi(lista) -> str:
    return f"{len(lista[0][1]) // 1024 or 1} KB" if lista else T("nessuna")


def _apri(p: Path):
    import mutagen
    ext = p.suffix.lower()
    if ext not in ESTENSIONI:
        raise ValueError(T("copertina non prevista per {0}").format(ext or T("questo file")))
    f = mutagen.File(p)
    if f is None:
        raise ValueError(T("formato audio non supportato"))
    return f


def _famiglia(f) -> str:
    nome = type(f).__name__
    if nome == "MP3":
        return "id3"
    if nome == "MP4":
        return "mp4"
    if nome == "FLAC":
        return "flac"
    if nome in ("OggVorbis", "OggOpus", "OggFlac", "OggSpeex"):
        return "ogg"
    raise ValueError(T("copertina non prevista per questo formato"))


def _blocchi_ogg(f):
    """[(testo originale, Picture o None)]: i blocchi rotti si conservano come sono."""
    from mutagen.flac import Picture
    out = []
    for testo in (f.tags.get("metadata_block_picture", []) if f.tags is not None else []):
        try:
            out.append((testo, Picture(base64.b64decode(testo))))
        except Exception:
            out.append((testo, None))
    return out


def leggi(p) -> list[tuple[str, bytes]]:
    f = _apri(Path(p))
    fam = _famiglia(f)
    if fam == "id3":
        return [(a.mime, a.data) for a in (f.tags.getall("APIC") if f.tags is not None else []) if a.type == DAVANTI]
    if fam == "mp4":
        from mutagen.mp4 import MP4Cover
        return [("image/png" if c.imageformat == MP4Cover.FORMAT_PNG else "image/jpeg", bytes(c))
                for c in (f.tags.get("covr", []) if f.tags is not None else [])]
    if fam == "flac":
        return [(i.mime, i.data) for i in f.pictures if i.type == DAVANTI]
    return [(i.mime, i.data) for _, i in _blocchi_ogg(f) if i is not None and i.type == DAVANTI]


def salva(f):
    """f.save() che lascia l'ID3 nella sua versione: un mp3 in v2.3 resta v2.3 (mutagen salverebbe in
    v2.4, che autoradio e lettori vecchi non leggono, e l'annullamento non lo rimetterebbe)."""
    id3 = getattr(f.tags, "_EasyID3__id3", f.tags)
    versione = getattr(id3, "version", None)
    if isinstance(versione, tuple) and versione[:2] == (2, 3):
        f.save(v2_version=3)
    else:
        f.save()


def _picture(mime: str, dati: bytes):
    from mutagen.flac import Picture
    i = Picture()
    i.type, i.mime, i.data = DAVANTI, mime, dati
    return i


def scrivi(p, lista: list[tuple[str, bytes]]):
    """Sostituisce la copertina davanti con `lista` (vuota = la toglie)."""
    f = _apri(Path(p))
    fam = _famiglia(f)
    if f.tags is None and fam != "flac":
        f.add_tags()
    if fam == "id3":
        from mutagen.id3 import APIC
        for a in [a for a in f.tags.getall("APIC") if a.type == DAVANTI]:
            f.tags.pop(a.HashKey, None)
        for n, (mime, dati) in enumerate(lista):
            usate = {a.desc for a in f.tags.getall("APIC")}
            desc = ""
            while desc in usate:                   # ID3 vuole descrizioni diverse
                desc += " "
            f.tags.add(APIC(encoding=3, mime=mime, type=DAVANTI, desc=desc, data=dati))
    elif fam == "mp4":
        from mutagen.mp4 import MP4Cover
        if lista:
            f.tags["covr"] = [MP4Cover(d, imageformat=MP4Cover.FORMAT_PNG if m == "image/png"
                                       else MP4Cover.FORMAT_JPEG) for m, d in lista]
        else:
            f.tags.pop("covr", None)
    elif fam == "flac":
        altre = [i for i in f.pictures if i.type != DAVANTI]
        f.clear_pictures()
        for i in altre + [_picture(m, d) for m, d in lista]:
            f.add_picture(i)
    else:
        tenute = [t for t, i in _blocchi_ogg(f) if i is None or i.type != DAVANTI]
        tutte = tenute + [base64.b64encode(_picture(m, d).write()).decode("ascii") for m, d in lista]
        if tutte:
            f.tags["metadata_block_picture"] = tutte
        elif "metadata_block_picture" in f.tags:
            del f.tags["metadata_block_picture"]
    salva(f)
