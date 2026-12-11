# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Rinomina in blocco: regole applicate in ordine fisso, anteprima, esecuzione a due fasi
con registro per annullare.

Ordine delle regole: modello -> trova/sostituisci -> pulizia -> maiuscole ->
prefisso/suffisso -> numerazione -> estensione.

Campi del modello: {nome} {ext} {cartella} {n} {data:%Y-%m-%d} (data di scatto EXIF,
altrimenti data di modifica) {mdata:%Y-%m-%d} (data di modifica) {artista} {titolo}
{album} {traccia} {anno} (tag audio) {autore} {titolo} (epub e pdf).
"""
import re
import unicodedata
import zipfile
from dataclasses import dataclass, field
from datetime import datetime
from pathlib import Path
from xml.etree import ElementTree

from . import documenti
from .sicuro import data_modifica, problema_nome, scrivi_registro, sposta_a_due_fasi, tutti
from .lingua import T

CAMPO = re.compile(r"\{(\w+)(?::([^{}]*))?\}")
ESTENSIONI_FOTO = {".jpg", ".jpeg", ".tif", ".tiff", ".heic", ".png", ".webp"}
ESTENSIONI_AUDIO = {".mp3", ".flac", ".m4a", ".m4b", ".ogg", ".opus", ".wma", ".aac", ".wav"}


@dataclass
class Regole:
    modello: str = "{nome}"
    trova: str = ""
    sostituisci: str = ""
    regex: bool = False
    maiuscole_trova: bool = False          # True = distingue maiuscole nella ricerca
    togli_accenti: bool = False
    spazi_puliti: bool = False             # spazi doppi e ai bordi
    trattini_bassi: str = ""               # "" | "a_spazi" | "a_trattini_bassi"
    togli_caratteri: str = ""              # caratteri da togliere, es. "#[]"
    caso: str = ""                         # "" | "minuscole" | "maiuscole" | "iniziali" | "frase"
    prefisso: str = ""
    suffisso: str = ""
    numera: str = ""                       # "" | "prefisso" | "suffisso"
    numera_da: int = 1
    numera_passo: int = 1
    numera_cifre: int = 3
    numera_separatore: str = " "
    numera_per_cartella: bool = False
    estensione: str = ""                   # "" = invariata, "minuscola", o nuova (".txt")


@dataclass
class Voce:
    vecchio: Path
    nuovo: str
    problema: str | None = None
    attivo: bool = True
    info: dict = field(default_factory=dict)

    @property
    def cambia(self) -> bool:
        return self.nuovo != self.vecchio.name


def _mtime(p: Path) -> datetime:
    d = data_modifica(p)
    if d is None:
        raise ValueError(T("{0}: data del file impossibile, rinominalo senza {{data}}").format(p.name))
    return d


def elenca(cartella, sottocartelle=False, estensioni=None, ordine="nome") -> list[Path]:
    base = Path(cartella)
    it = tutti(base, sottocartelle)
    est = {e.lower() if e.startswith(".") else "." + e.lower() for e in (estensioni or []) if e}
    files = [p for p in it if p.is_file() and not p.name.startswith(".orgtmp_")
             and (not est or p.suffix.lower() in est)]
    chiavi = {"nome": lambda p: (str(p.parent).lower(), _naturale(p.name)),
              "data": lambda p: (str(p.parent).lower(), p.stat().st_mtime, _naturale(p.name)),
              "dimensione": lambda p: (str(p.parent).lower(), p.stat().st_size, _naturale(p.name))}
    return sorted(files, key=chiavi.get(ordine, chiavi["nome"]))


def _naturale(s):
    return [int(t) if t.isdigit() else t.lower() for t in re.split(r"(\d+)", s)]


# --- metadati ----------------------------------------------------------------------

def _exif_data(p: Path):
    try:
        from PIL import Image
        with Image.open(p) as im:
            ex = im.getexif()
            v = ex.get_ifd(0x8769).get(36867) or ex.get(306)       # DateTimeOriginal, DateTime
        return datetime.strptime(str(v).strip()[:19], "%Y:%m:%d %H:%M:%S") if v else None
    except Exception:
        return None


def _tag_audio(p: Path) -> dict:
    try:
        import mutagen
        f = mutagen.File(p, easy=True)
        if not f or not f.tags:
            return {}
        g = lambda k: (f.tags.get(k) or [""])[0]
        traccia = str(g("tracknumber")).split("/")[0]
        return {"artista": g("artist") or g("albumartist"), "titolo": g("title"),
                "album": g("album"), "traccia": traccia, "anno": str(g("date"))[:4]}
    except Exception:
        return {}


def _meta_epub(p: Path) -> dict:
    def sicuro_xml(z, nome):                       # tetto di dimensione, niente DOCTYPE/ENTITY
        dati = documenti._voce(z, nome)
        documenti._xml(dati)
        return ElementTree.fromstring(dati)
    try:
        with zipfile.ZipFile(p) as z:
            cont = sicuro_xml(z, "META-INF/container.xml")
            opf = next(e.get("full-path") for e in cont.iter() if e.tag.endswith("rootfile"))
            radice = sicuro_xml(z, opf)
        trova = lambda nome: next((e.text or "").strip() for e in radice.iter()
                                  if e.tag.endswith("}" + nome) and (e.text or "").strip())
        out = {}
        for k, n in (("titolo", "title"), ("autore", "creator")):
            try:
                out[k] = trova(n)
            except StopIteration:
                pass
        return out
    except Exception:
        return {}


def _meta_pdf(p: Path) -> dict:
    try:
        from pypdf import PdfReader
        m = PdfReader(p).metadata or {}
        return {"titolo": (m.get("/Title") or "").strip(), "autore": (m.get("/Author") or "").strip()}
    except Exception:
        return {}


def metadati(p: Path, servono: set) -> dict:
    est = p.suffix.lower()
    out = {}
    if servono & {"artista", "titolo", "album", "traccia", "anno"} and est in ESTENSIONI_AUDIO:
        out.update(_tag_audio(p))
    if servono & {"titolo", "autore"}:
        if est == ".epub":
            out.update(_meta_epub(p))
        elif est == ".pdf":
            out.update(_meta_pdf(p))
    if "data" in servono:
        out["data"] = (_exif_data(p) if est in ESTENSIONI_FOTO else None) or _mtime(p)
    if "mdata" in servono:
        out["mdata"] = _mtime(p)
    return out


# --- regole -----------------------------------------------------------------------

def _riempi(modello: str, p: Path, n_testo: str, meta: dict) -> tuple[str, list]:
    mancanti = []

    def campo(m):
        k, fmt = m.group(1), m.group(2)
        if k == "nome":
            return p.stem
        if k == "ext":
            return p.suffix.lstrip(".")
        if k == "cartella":
            return p.parent.name
        if k == "n":
            return n_testo
        v = meta.get(k)
        if v in (None, ""):
            mancanti.append(k)
            return ""
        if isinstance(v, datetime):
            return v.strftime(fmt or "%Y-%m-%d")
        if k == "traccia" and fmt and fmt.isdigit() and str(v).isdigit():
            return str(v).zfill(int(fmt))
        return str(v).replace("/", "-").replace("\\", "-").replace(":", " -")

    return CAMPO.sub(campo, modello), mancanti


def _caso(s: str, caso: str) -> str:
    if caso == "minuscole":
        return s.lower()
    if caso == "maiuscole":
        return s.upper()
    if caso == "iniziali":
        return re.sub(r"[^\W_]+", lambda m: m.group(0)[:1].upper() + m.group(0)[1:].lower(), s)
    if caso == "frase":
        s = s.lower()
        return s[:1].upper() + s[1:]
    return s


def _numero(r: Regole, i: int) -> str:
    return str(r.numera_da + i * r.numera_passo).zfill(max(1, r.numera_cifre))


def nuovo_nome(p: Path, r: Regole, i: int, meta: dict | None = None) -> tuple[str, str | None]:
    """Ritorna (nuovo nome, problema). i = posizione per la numerazione (da 0)."""
    meta = meta or {}
    n_testo = _numero(r, i)
    stem, mancanti = _riempi(r.modello or "{nome}", p, n_testo, meta)
    if r.trova:
        if r.regex:
            try:
                flag = 0 if r.maiuscole_trova else re.IGNORECASE
                stem = re.sub(r.trova, r.sostituisci, stem, flags=flag)
            except re.error as e:
                return p.name, T("regex non valida: {0}").format(e)
        elif r.maiuscole_trova:
            stem = stem.replace(r.trova, r.sostituisci)
        else:
            stem = re.sub(re.escape(r.trova), lambda _m: r.sostituisci, stem, flags=re.IGNORECASE)
    if r.togli_accenti:
        stem = "".join(c for c in unicodedata.normalize("NFKD", stem) if not unicodedata.combining(c))
    if r.togli_caratteri:
        stem = "".join(c for c in stem if c not in r.togli_caratteri)
    if r.trattini_bassi == "a_spazi":
        stem = stem.replace("_", " ")
    elif r.trattini_bassi == "a_trattini_bassi":
        stem = stem.replace(" ", "_")
    if r.spazi_puliti:
        stem = re.sub(r"\s+", " ", stem).strip()
    stem = _caso(stem, r.caso)
    stem = f"{r.prefisso}{stem}{r.suffisso}"
    if r.numera == "prefisso":
        stem = f"{n_testo}{r.numera_separatore}{stem}"
    elif r.numera == "suffisso":
        stem = f"{stem}{r.numera_separatore}{n_testo}"
    est = p.suffix
    if r.estensione == "minuscola":
        est = est.lower()
    elif r.estensione:
        est = r.estensione if r.estensione.startswith(".") else "." + r.estensione
        est = "" if est == "." else est
    nome = stem + est
    if mancanti:
        return nome, "manca: " + ", ".join(sorted(set(mancanti)))
    return nome, problema_nome(nome) if nome != p.name else None


def anteprima(files: list[Path], r: Regole, annulla_evento=None, avanzamento=None) -> list[Voce]:
    servono = {m.group(1) for m in CAMPO.finditer(r.modello or "")}
    voci, contatori = [], {}
    for k, p in enumerate(files):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        chiave = str(p.parent).lower() if r.numera_per_cartella else ""
        i = contatori.get(chiave, 0)
        contatori[chiave] = i + 1
        meta = metadati(p, servono) if servono - {"nome", "ext", "cartella", "n"} else {}
        nome, prob = nuovo_nome(p, r, i, meta)
        voci.append(Voce(p, nome, prob))
        if avanzamento:
            avanzamento(k + 1, len(files))
    _segna_conflitti(voci)
    return voci


def _segna_conflitti(voci: list[Voce]):
    """Due file con lo stesso nome finale, o nome finale già preso da un file che non
    cambia: conflitto (Windows non distingue maiuscole)."""
    finali, liberati = {}, set()
    for v in voci:
        if v.cambia and not v.problema:
            liberati.add(str(v.vecchio).lower())
    for v in voci:
        if v.problema or not v.cambia:
            continue
        dest = v.vecchio.with_name(v.nuovo)
        chiave = str(dest).lower()
        if chiave in finali:
            v.problema = T("stesso nome di un altro file")
            finali[chiave].problema = finali[chiave].problema or T("stesso nome di un altro file")
            continue
        finali[chiave] = v
        if dest.exists() and chiave not in liberati and chiave != str(v.vecchio).lower():
            v.problema = T("esiste già un file con questo nome")
    for v in voci:
        v.attivo = v.cambia and not v.problema


def esegui(voci: list[Voce], annulla_evento=None, avanzamento=None) -> tuple[int, str | None]:
    mosse = [(v.vecchio, v.vecchio.with_name(v.nuovo)) for v in voci
             if v.attivo and v.cambia and not v.problema]
    if not mosse:
        return 0, None
    fatte = sposta_a_due_fasi(mosse, annulla_evento, avanzamento)
    reg = scrivi_registro("rinomina", fatte, T("{0} file in {1}").format(len(fatte), mosse[0][0].parent))
    return len(fatte), str(reg) if reg else None
