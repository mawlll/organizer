# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Raccolte diverse dal video: musica, audiolibri, libri, fumetti/manga, foto.
Strutture usate dai server liberi più diffusi (Jellyfin/Navidrome, Audiobookshelf,
Calibre, Komga/Kavita). Stesse regole: anteprima, mai sovrascrivere, annullabile.
I contenuti dei file non vengono mai modificati qui.
"""
import re
import zipfile
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path
from xml.etree import ElementTree

from . import media
from .sicuro import data_modifica, tutti
from .media import Spostamento, accompagnatori, nome_sicuro
from .rinomina import ESTENSIONI_FOTO, _exif_data, _meta_epub, _meta_pdf
from .lingua import T

AUDIO = {".mp3", ".flac", ".m4a", ".m4b", ".aac", ".ogg", ".opus", ".wav", ".wma", ".aiff", ".ape"}
LIBRI = {".epub", ".pdf", ".mobi", ".azw3", ".azw", ".fb2", ".djvu"}
FUMETTI = {".cbz", ".cbr", ".cb7", ".cbt"}
FOTO = set(ESTENSIONI_FOTO) | {".jpg", ".jpeg", ".png", ".heic", ".webp", ".gif", ".tif", ".tiff",
                               ".cr2", ".nef", ".arw", ".dng"}
FILMATI_CASA = {".mp4", ".mov", ".avi", ".3gp"}
IMMAGINI = (".jpg", ".jpeg", ".png")

ESTENSIONI = {"musica": AUDIO - {".m4b"}, "audiolibri": AUDIO, "libri": LIBRI, "fumetti": FUMETTI,
              "foto": FOTO | FILMATI_CASA}


@dataclass
class Elemento:
    file: Path
    tipo: str
    titolo: str = ""
    autore: str = ""                               # artista o autore
    album: str = ""                                # album o serie
    anno: str = ""
    numero: float | None = None                    # traccia, o numero del volume/capitolo
    disco: int = 1
    volume: bool = False                           # fumetti: True = volume, False = numero/capitolo


def elenco(cartella, tipo, sottocartelle=True) -> list[Path]:
    est = ESTENSIONI[tipo]
    it = tutti(cartella, sottocartelle)
    return sorted(p for p in it if p.suffix.lower() in est and p.is_file() and not p.name.startswith("."))


def _tag(p: Path) -> dict:
    try:
        import mutagen
        f = mutagen.File(p, easy=True)
        if not f or not f.tags:
            return {}
        return {k: str((f.tags.get(k) or [""])[0]).strip()
                for k in ("artist", "albumartist", "album", "title", "date", "tracknumber", "discnumber")}
    except Exception:                              # file audio rotto: mutagen alza di tutto
        return {}


def _intero(s) -> int | None:
    m = re.match(r"\s*(\d+)", str(s or ""))
    return int(m.group(1)) if m else None


def _da_nome(nome: str) -> tuple[str, str]:
    """'Autore - Titolo' -> (autore, titolo)."""
    if " - " in nome:
        a, t = nome.split(" - ", 1)
        return media.pulisci_titolo(a), media.pulisci_titolo(t)
    return "", media.pulisci_titolo(nome)


def _comicinfo(p: Path) -> dict:
    if p.suffix.lower() != ".cbz":
        return {}
    try:
        with zipfile.ZipFile(p) as z:
            nome = next((n for n in z.namelist() if n.lower() == "comicinfo.xml"), None)
            if not nome or z.getinfo(nome).file_size > 1_000_000:
                return {}
            testo = z.read(nome).decode("utf-8-sig", "replace")
        if "<!DOCTYPE" in testo or "<!ENTITY" in testo:
            return {}
        r = ElementTree.fromstring(testo.strip())
    except (OSError, zipfile.BadZipFile, ElementTree.ParseError, RuntimeError):
        return {}
    return {k: (r.findtext(k) or "").strip() for k in ("Series", "Number", "Volume", "Title", "Year", "Writer")}


NUMERO_FUMETTO = re.compile(r"(?:\b(vol|volume|v|tomo)\.?\s*(\d{1,4})\b)|(?:(?:\b(?:ch|cap|c)\.?\s*|#)(\d{1,4}(?:\.\d)?))|"
                            r"(?:[ _-](\d{1,4}(?:\.\d)?)$)", re.I)


def _fumetto(p: Path) -> Elemento:
    e = Elemento(p, "fumetti")
    nome = p.stem.replace("_", " ")
    a = re.search(r"\(((?:19|20)\d\d)\)", nome)
    e.anno = a.group(1) if a else ""
    nome = re.sub(r"\([^)]*\)|\[[^\]]*\]", " ", nome)
    nome = re.sub(r"\s+", " ", nome).strip()
    m = NUMERO_FUMETTO.search(nome)
    if m:
        e.volume = bool(m.group(1))
        e.numero = float(m.group(2) or m.group(3) or m.group(4))
        e.album = nome[:m.start()].strip(" -.")
    else:
        e.album = nome
    if not e.album:                                # "v01.cbz": la serie e' la cartella
        e.album = p.parent.name
    ci = _comicinfo(p)
    if ci.get("Series"):
        e.album, e.titolo, e.autore = ci["Series"], ci.get("Title", ""), ci.get("Writer", "")
        e.anno = ci.get("Year") or e.anno
        for campo, vol in (("Number", False), ("Volume", True)):
            if re.fullmatch(r"\d+(\.\d+)?", ci.get(campo, "")):
                e.numero, e.volume = float(ci[campo]), vol
                break
    return e


def leggi(file, tipo: str, radice=None) -> Elemento:
    p = Path(file)
    e = Elemento(p, tipo, titolo=p.stem)
    if tipo == "musica":
        t = _tag(p)
        e.autore = t.get("albumartist") or t.get("artist") or ""
        e.album, e.titolo = t.get("album", ""), t.get("title") or p.stem
        e.anno = t.get("date", "")[:4]
        e.numero, e.disco = _intero(t.get("tracknumber")), _intero(t.get("discnumber")) or 1
    elif tipo == "audiolibri":
        t = _tag(p)
        sua = radice is not None and p.parent != Path(radice)      # il libro ha una cartella sua
        autore, titolo = _da_nome(p.parent.name if sua else p.stem)
        e.autore = t.get("albumartist") or t.get("artist") or autore
        if sua and not e.autore and p.parent.parent != Path(radice):
            e.autore = p.parent.parent.name        # gia' in Autore/Titolo
        e.album = t.get("album") or titolo
        e.anno = t.get("date", "")[:4]
        e.numero = _intero(t.get("tracknumber"))
    elif tipo == "libri":
        m = _meta_epub(p) if p.suffix.lower() == ".epub" else _meta_pdf(p) if p.suffix.lower() == ".pdf" else {}
        opf = _opf(p.with_suffix(".opf"))
        autore, titolo = _da_nome(p.stem)
        e.titolo = opf.get("title") or m.get("titolo") or titolo
        e.autore = opf.get("creator") or m.get("autore") or autore
    elif tipo == "fumetti":
        return _fumetto(p)
    elif tipo == "foto":
        data = _exif_data(p) if p.suffix.lower() in FOTO else None
        quando = data or data_modifica(p)
        e.anno = quando.strftime("%Y-%m") if quando else ""
        e.titolo = "scatto" if data else T("data del file")
    return e


def _opf(f: Path) -> dict:
    try:
        if f.stat().st_size > 1_000_000:
            return {}
        testo = f.read_text(encoding="utf-8-sig", errors="replace")
        if "<!DOCTYPE" in testo or "<!ENTITY" in testo:
            return {}
        r = ElementTree.fromstring(testo.strip())
    except (OSError, ElementTree.ParseError):
        return {}
    return {k: next(((x.text or "").strip() for x in r.iter() if x.tag.endswith("}" + k)), "")
            for k in ("title", "creator")}


def _num(n: float, cifre: int) -> str:
    return str(int(n)).zfill(cifre) if n == int(n) else f"{int(n):0{cifre}d}.{round((n % 1) * 10)}"


def destinazione_di(e: Elemento, radice: Path, piu_dischi=False) -> tuple[Path | None, str]:
    """(destinazione, motivo se non si può)."""
    est = e.file.suffix.lower()
    if e.tipo == "foto":
        return radice / e.anno[:4] / e.anno / e.file.name, ""
    if e.tipo == "musica":
        if not e.autore or not e.album:
            return None, T("mancano i tag artista/album")
        album = nome_sicuro(e.album) + (f" ({e.anno})" if e.anno.isdigit() else "")
        numero = "" if e.numero is None else (f"{e.disco}-" if piu_dischi else "") + f"{int(e.numero):02d} - "
        return radice / nome_sicuro(e.autore) / album / (numero + nome_sicuro(e.titolo) + est), ""
    if e.tipo == "audiolibri":
        if not e.autore or not e.album:
            return None, T("autore o titolo sconosciuti")
        return radice / nome_sicuro(e.autore) / nome_sicuro(e.album) / e.file.name, ""
    if e.tipo == "libri":
        if not e.autore or not e.titolo:
            return None, T("autore o titolo sconosciuti")
        t, a = nome_sicuro(e.titolo), nome_sicuro(e.autore)
        return radice / a / t / f"{t} - {a}{est}", ""
    serie = nome_sicuro(e.album)
    if e.numero is None:
        return radice / serie / (serie + est), ""
    sigla = f"v{_num(e.numero, 2)}" if e.volume else f"#{_num(e.numero, 3)}"
    return radice / serie / f"{serie} {sigla}{est}", ""


def piano_riordino(sorgente, tipo, destinazione=None, annulla_evento=None, avanzamento=None) -> list[Spostamento]:
    s = Path(sorgente)
    d = Path(destinazione) if destinazione else s
    lista = elenco(s, tipo)
    letti = []
    for n, p in enumerate(lista):
        if annulla_evento is not None and annulla_evento.is_set():
            return []
        letti.append(leggi(p, tipo, s))
        if avanzamento:
            avanzamento(n + 1, len(lista))
    dischi = {(e.autore, e.album) for e in letti if e.disco > 1}
    piano, presi, per_cartella = [], set(), defaultdict(set)
    for e in letti:
        a, motivo = destinazione_di(e, d, (e.autore, e.album) in dischi)
        if a is None:
            piano.append(Spostamento(e.file, e.file, tipo, nota=motivo))
            per_cartella[e.file.parent].add(None)
            continue
        per_cartella[e.file.parent].add(a.parent)
        extra = [] if tipo == "foto" else [(f, a.with_name(a.stem + r)) for f, r in accompagnatori(e.file)
                                           if f.suffix.lower() not in ESTENSIONI[tipo]]
        piano.append(Spostamento(e.file, a, tipo, extra))
    # copertina e metadati della cartella seguono solo se tutta la cartella va nello stesso posto
    if tipo in ("musica", "audiolibri", "libri"):
        for cartella, mete in per_cartella.items():
            if cartella == s or len(mete) != 1 or None in mete:
                continue
            meta = next(iter(mete))
            primo = next(x for x in piano if x.da.parent == cartella)
            gia = {x for x, _ in primo.extra}
            for f in sorted(cartella.iterdir()):
                if f.is_file() and f.stem.lower() in ("cover", "folder", "poster", "metadata", "album", "desc") \
                        and f not in gia and f.suffix.lower() in IMMAGINI + (".opf", ".nfo", ".txt"):
                    primo.extra.append((f, meta / f.name))
    out = []
    for x in piano:
        mosse = [(x.da, x.a)] + x.extra
        if not x.nota:
            if all(da == a for da, a in mosse):
                continue
            for da, a in mosse:
                chiave = str(a).lower()
                if chiave in presi or (a.exists() and str(da).lower() != chiave):
                    x.nota = T("destinazione già occupata")
                presi.add(chiave)
        out.append(x)
    return out


def _copertina(cartella: Path) -> bool:
    return any((cartella / (n + e)).exists() for n in ("cover", "folder", "poster") for e in IMMAGINI)


def controllo(cartella, tipo, annulla_evento=None, avanzamento=None) -> list[tuple[str, str]]:
    lista = elenco(cartella, tipo)
    out, uguali, serie, cartelle = [], defaultdict(list), defaultdict(set), set()
    for n, p in enumerate(lista):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        e = leggi(p, tipo, cartella)
        if avanzamento:
            avanzamento(n + 1, len(lista))
        if tipo == "foto":
            if e.titolo != "scatto":
                out.append((str(p), T("senza data di scatto: uso quella del file")))
            continue
        if tipo == "musica":
            if not e.autore or not e.album or e.numero is None:
                out.append((str(p), T("tag incompleti (artista, album o traccia)")))
            else:
                serie[(e.autore, e.album, e.disco)].add(int(e.numero))
                uguali[(e.autore.casefold(), e.album.casefold(), e.disco, e.numero, e.titolo.casefold())].append(p)
        elif tipo == "fumetti":
            if p.suffix.lower() == ".cbz" and not _comicinfo(p):
                out.append((str(p), T("manca ComicInfo.xml")))
            if e.numero is not None:
                serie[(e.album, "volume" if e.volume else "numero")].add(int(e.numero))
                uguali[(e.album.casefold(), e.volume, e.numero)].append(p)
        elif tipo == "libri":
            uguali[(e.titolo.casefold(), e.autore.casefold(), p.suffix.lower())].append(p)
            manca = ([] if e.autore else ["autore"])
            if not p.with_suffix(".opf").exists() and not (p.parent / "metadata.opf").exists():
                manca.append("metadati .opf")
            if not _copertina(p.parent) and not any(p.with_suffix(x).exists() for x in IMMAGINI):
                manca.append("copertina")
            if manca:
                out.append((str(p), "manca: " + ", ".join(manca)))
        if tipo in ("musica", "audiolibri"):
            cartelle.add(p.parent)
    for c in sorted(cartelle):
        manca = [] if _copertina(c) else ["copertina"]
        if tipo == "audiolibri" and not (c / "metadata.opf").exists():
            manca.append("metadata.opf")
        if manca:
            out.append((str(c), "manca: " + ", ".join(manca)))
    for chiave, numeri in sorted(serie.items(), key=str):
        salti = sorted(set(range(1, max(numeri) + 1)) - numeri)
        if salti:
            testo = ", ".join(map(str, salti[:30])) + (" ..." if len(salti) > 30 else "")
            out.append((" - ".join(map(str, chiave)), "mancano: " + testo))
    for files in uguali.values():
        if len(files) > 1:
            out.append((" | ".join(map(str, files)), T("stesso contenuto due volte")))
    return out


def info_tecniche(file, tipo) -> str:
    p = Path(file)
    try:
        if tipo in ("musica", "audiolibri"):
            import mutagen
            i = getattr(mutagen.File(p), "info", None)
            if not i:
                return T("non leggibile")
            m, s = divmod(int(i.length), 60)
            parti = [f"{m // 60}h {m % 60:02d}m" if m >= 60 else f"{m}:{s:02d}", p.suffix[1:].upper()]
            if getattr(i, "bitrate", 0):
                parti.append(f"{i.bitrate // 1000} kb/s")
            if getattr(i, "sample_rate", 0):
                parti.append(f"{i.sample_rate / 1000:g} kHz")
            if getattr(i, "bits_per_sample", 0):
                parti.append(f"{i.bits_per_sample} bit")
            return ", ".join(parti)
        if tipo == "fumetti":
            if p.suffix.lower() != ".cbz":
                return p.suffix[1:].upper()
            with zipfile.ZipFile(p) as z:
                return f"{sum(n.lower().endswith(IMMAGINI + ('.webp',)) for n in z.namelist())} pagine"
        if tipo == "libri":
            if p.suffix.lower() == ".pdf":
                from .pdf_cbz import pagine
                n = pagine(p)
                return T("PDF, {0} pagine").format(n) if n else T("PDF non leggibile")
            return p.suffix[1:].upper()
        from PIL import Image
        with Image.open(p) as im:
            return f"{im.width}x{im.height} {im.format}"
    except Exception as e:                         # file rotto o formato non leggibile
        return T("non leggibile ({0})").format(type(e).__name__)
