# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Tag dei file audio (mp3, m4a/m4b, flac, ogg, opus, wv, mpc, tta: libreria mutagen), copertine
incorporate (copertina.py) e metadati di PDF ed EPUB (documenti.py).
Regole: prima l'anteprima, si scrivono solo i campi che cambiano, ogni file è riletto dopo il
salvataggio (se non torna, si rimettono i valori di prima), e ogni modifica va nel registro:
si può annullare, a patto che il file non sia stato cambiato nel frattempo."""
import hashlib
import json
import os
import re
import shutil
import time
import unicodedata
import uuid
from dataclasses import dataclass, field
from pathlib import Path

from . import copertina as cop
from . import documenti, sicuro
from .sicuro import tutti
from .lingua import T

CAMPI = {"title": T("Titolo"), "artist": T("Artista"), "albumartist": T("Artista album"), "album": T("Album"),
         "date": T("Anno"), "tracknumber": T("Traccia"), "discnumber": T("Disco"), "genre": T("Genere"),
         "composer": T("Compositore"), "comment": T("Commento")}
VUOTO = "<vuoto>"                                  # scritto in un campo = cancella quel tag
ESTENSIONI = {".mp3", ".m4a", ".m4b", ".flac", ".ogg", ".oga", ".opus", ".wv", ".mpc", ".tta"} | documenti.ESTENSIONI
CLASSI_OK = {"EasyMP3", "EasyMP4", "FLAC", "OggVorbis", "OggOpus", "OggFlac", "OggSpeex",
             "WavPack", "MusepackFile", "EasyTrueAudio"}
NUMERICI = ("tracknumber", "discnumber")
_VIETATI = {chr(c) for c in (0x061C, 0x200E, 0x200F, 0x2028, 0x2029, 0xFEFF,
                             *range(0x202A, 0x202F), *range(0x2066, 0x206A))}


def _registra_campi_mancanti():
    """EasyID3 non conosce 'comment' (solo il commento senza descrizione: gli altri COMM, come
    iTunNORM, non si toccano) ed EasyMP4 non conosce 'composer'."""
    from mutagen.easyid3 import EasyID3
    from mutagen.easymp4 import EasyMP4Tags
    from mutagen.id3 import COMM
    if "composer" not in EasyMP4Tags.Set:
        EasyMP4Tags.RegisterTextKey("composer", chr(0xA9) + "wrt")
    if "comment" in EasyID3.valid_keys:
        return

    def leggi_(id3, _k):
        return [t for f in id3.getall("COMM") if f.desc == "" for t in f.text]

    def scrivi_(id3, _k, valori):
        for f in [f for f in id3.getall("COMM") if f.desc == ""]:
            id3.pop(f.HashKey, None)
        id3.add(COMM(encoding=3, lang="eng", desc="", text=list(valori)))

    def togli_(id3, _k):
        for f in [f for f in id3.getall("COMM") if f.desc == ""]:
            id3.pop(f.HashKey, None)
    EasyID3.RegisterKey("comment", leggi_, scrivi_, togli_)


def _apri(p, crea=False):
    import mutagen
    _registra_campi_mancanti()
    f = mutagen.File(p, easy=True)
    if f is None or type(f).__name__ not in CLASSI_OK:
        raise ValueError(T("formato audio non supportato"))
    if f.tags is None and crea:
        f.add_tags()
    return f


def elenco(cartella, sottocartelle=True) -> list[Path]:
    it = tutti(cartella, sottocartelle)
    return sorted(p for p in it if p.suffix.lower() in ESTENSIONI and p.is_file() and not p.name.startswith("."))


def leggi(p) -> dict:
    """{campo: testo}: più valori uniti da '; '. Campo assente = ''."""
    if Path(p).suffix.lower() in documenti.ESTENSIONI:
        return {**dict.fromkeys(CAMPI, ""), **documenti.leggi(p)}
    f = _apri(p)
    out = {}
    for k in CAMPI:
        try:
            v = f.tags.get(k) if f.tags is not None else None
        except (KeyError, ValueError):
            v = None
        out[k] = "; ".join(str(x) for x in v).strip() if v else ""
    return out


@dataclass
class Modifica:
    file: Path
    prima: dict = field(default_factory=dict)      # tutti i campi, come letti
    cambi: dict = field(default_factory=dict)      # solo quelli che cambiano: campo -> testo o None (cancella)
    copertina: list | None = None                  # copertina nuova [(mime, byte)]; None = non toccare
    copertina_prima: list = field(default_factory=list)

    def descrizione(self) -> str:
        voci = [f"{CAMPI[k]}: {self.prima.get(k) or '-'} -> {v if v is not None else T('(cancellato)')}"
                for k, v in self.cambi.items()]
        if self.copertina is not None:
            voci.append(T("Copertina: {0} -> {1}").format(cop.descrivi(self.copertina_prima), cop.descrivi(self.copertina)))
        return "; ".join(voci)


def pulisci(campo: str, valore) -> str | None:
    """Testo pronto da scrivere, None = cancella il tag. ValueError se non è valido."""
    if str(valore).strip() == VUOTO:
        return None
    # via solo controlli (a-capo compresi) e caratteri che girano il testo: spazi speciali ed emoji restano
    v = "".join(c for c in str(valore) if c not in _VIETATI and unicodedata.category(c) not in ("Cc", "Cs")).strip()
    if len(v) > 500:
        raise ValueError(T("{0}: massimo 500 caratteri").format(CAMPI[campo]))
    if campo in NUMERICI and v:
        if not re.fullmatch(r"\d{1,4}(/\d{1,4})?", v):
            raise ValueError(T("{0}: serve un numero (3 oppure 3/12)").format(CAMPI[campo]))
        if v.isdigit():
            v = str(int(v))
    if campo == "date" and v and not re.fullmatch(r"\d{4}([-./]\d{1,2}){0,2}", v):
        raise ValueError(T("Anno: scrivi 2021 oppure 2021-05-03"))
    return v or None


def _modifica(p: Path, nuovi: dict, copertina: list | None = None) -> Modifica | None:
    prima = leggi(p)
    cambi = {k: v for k, v in nuovi.items() if (v or "") != prima.get(k, "")}
    if p.suffix.lower() in documenti.ESTENSIONI:
        estranei = [CAMPI[k] for k in cambi if k not in documenti.campi(p)]
        if estranei:
            raise ValueError(T("campo non previsto per {0}: {1}").format(p.suffix.lower(), ', '.join(estranei)))
    m = Modifica(p, prima, cambi)
    if copertina is not None:
        vecchia = cop.leggi(p)
        if cop.impronta(vecchia) != cop.impronta(copertina):
            m.copertina, m.copertina_prima = copertina, vecchia
    return m if cambi or m.copertina is not None else None


def piano_campi(files, valori: dict, immagine: str = "") -> tuple[list[Modifica], list[tuple[Path, str]]]:
    """Stessi valori su tutti i file. Campo vuoto = non toccare; '<vuoto>' = cancella.
    immagine: percorso di un jpg/png, '<vuoto>' per togliere la copertina, '' per lasciarla."""
    nuovi = {k: pulisci(k, v) for k, v in valori.items() if k in CAMPI and str(v).strip()}
    immagine = immagine.strip().strip('"')
    copertina = None if not immagine else [] if immagine == VUOTO else [cop.carica_immagine(immagine)]
    if not nuovi and copertina is None:
        raise ValueError(T("Scrivi almeno un campo o scegli una copertina."))
    return _piano(files, lambda p: nuovi, copertina)


def modello_regex(modello: str) -> re.Pattern:
    """'{artist} - {title}' -> regex sul nome del file senza estensione."""
    parti = re.split(r"\{(\w+)\}", modello)
    campi = parti[1::2]
    if not campi:
        raise ValueError(T("Il modello deve avere almeno un campo, per esempio {artist} - {title}"))
    if len(set(campi)) != len(campi):
        raise ValueError(T("Ogni campo può comparire una volta sola nel modello"))
    cattivi = [c for c in campi if c not in CAMPI]
    if cattivi:
        raise ValueError(T("Campi che non conosco: ") + ", ".join(cattivi) + T(". Validi: ") + ", ".join(CAMPI))
    rx = "".join(f"(?P<{p}>.+?)" if i % 2 else re.escape(p) for i, p in enumerate(parti))
    return re.compile(rx)


def piano_da_nome(files, modello: str):
    """Riempie i tag leggendoli dal nome del file."""
    rx = modello_regex(modello)

    def nuovi(p: Path) -> dict:
        m = rx.fullmatch(p.stem)
        if not m:
            raise ValueError(T("il nome non segue il modello"))
        return {k: pulisci(k, v) for k, v in m.groupdict().items()}
    return _piano(files, nuovi)


def _chiave_naturale(p: Path):
    return [int(t) if t.isdigit() else t.casefold() for t in re.split(r"(\d+)", p.name)]


def piano_numera(files, inizio: int = 1, con_totale: bool = False):
    """Traccia 1, 2, 3... per ogni cartella, in ordine di nome (naturale: 2 prima di 10)."""
    if not 0 <= inizio <= 9999:
        raise ValueError(T("Il primo numero va da 0 a 9999"))
    per_cartella: dict[Path, list[Path]] = {}
    for p in files:
        per_cartella.setdefault(Path(p).parent, []).append(Path(p))
    numeri = {}
    for gruppo in per_cartella.values():
        gruppo.sort(key=_chiave_naturale)
        for i, p in enumerate(gruppo):
            n = inizio + i
            numeri[p] = f"{n}/{inizio + len(gruppo) - 1}" if con_totale else str(n)
    for v in numeri.values():
        pulisci("tracknumber", v)                  # oltre 9999 non entra
    return _piano(files, lambda p: {"tracknumber": numeri[Path(p)]})


def _piano(files, nuovi_di, copertina=None):
    piano, problemi = [], []
    for p in files:
        p = Path(p)
        try:
            m = _modifica(p, nuovi_di(p), copertina)
            if m:
                piano.append(m)
        except Exception as e:                     # mutagen alza di tutto su file rotti
            problemi.append((p, str(e)))
    return piano, problemi


def _metti(p: Path, valori: dict):
    """Scrive nei tag audio di p. Valore: testo, lista di testi, o None (cancella)."""
    f = _apri(p, crea=True)
    for k, v in valori.items():
        if v is None:
            if f.tags is not None and k in f.tags:
                del f.tags[k]
        else:
            f.tags[k] = v if isinstance(v, list) else [v]
    cop.salva(f)


def _grezzi(p: Path, campi) -> dict:
    """I valori come stanno nel file (liste), per poterli rimettere identici."""
    f = _apri(p)
    out = {}
    for k in campi:
        try:
            v = f.tags.get(k) if f.tags is not None else None
        except (KeyError, ValueError):
            v = None
        out[k] = [str(x) for x in v] if v else None
    return out


def _testo(v) -> str:
    return "; ".join(v).strip() if isinstance(v, list) else v or ""


def _uguali(p: Path, attesi: dict) -> bool:
    ora = leggi(p)
    return all(_testo(v) == ora.get(k, "") for k, v in attesi.items())


def _accanto(p: Path) -> Path:
    return p.with_name(f".orgtmp_{uuid.uuid4().hex[:10]}{p.suffix}")


def _scrivibile(p: Path):
    if not os.access(p, os.W_OK):
        raise ValueError(T("file in sola lettura"))


def _audio(p: Path, valori: dict, copertina: list | None):
    """Modifica una copia accanto, la rilegge, e solo allora la mette al posto dell'originale in un
    colpo solo: se qualcosa va storto (disco pieno, programma chiuso) l'originale è intatto."""
    _scrivibile(p)
    tmp = _accanto(p)
    try:
        shutil.copy2(p, tmp)
        if valori:
            _metti(tmp, valori)
        if copertina is not None:
            cop.scrivi(tmp, copertina)
        if not _uguali(tmp, valori) or (
                copertina is not None and cop.impronta(cop.leggi(tmp)) != cop.impronta(copertina)):
            raise ValueError(T("verifica dopo il salvataggio non riuscita: file lasciato com'era"))
        os.replace(tmp, p)
    finally:
        tmp.unlink(missing_ok=True)


def _sha(p: Path) -> str:
    h = hashlib.sha256()                           # non file_digest: Ubuntu 22.04 ha Python 3.10
    with open(p, "rb") as f:
        for pezzo in iter(lambda: f.read(1 << 20), b""):
            h.update(pezzo)
    return h.hexdigest()


def _originali() -> Path:
    c = sicuro.cartella_dati() / "registro" / "originali"
    c.mkdir(parents=True, exist_ok=True)
    return c


def _documento(p: Path, valori: dict) -> dict:
    """PDF/EPUB: copia dell'originale intero nel registro (l'annullamento rimette quella, byte per
    byte), poi la versione nuova prende il posto in un colpo solo."""
    _scrivibile(p)
    prima = _sha(p)
    conservato = _originali() / (prima + p.suffix.lower())
    if not conservato.exists() or _sha(conservato) != prima:
        shutil.copyfile(p, conservato)
        if _sha(conservato) != prima:
            raise ValueError(T("non riesco a conservare l'originale: file lasciato com'era"))
    tmp = _accanto(p)
    try:
        documenti.prepara(p, tmp, valori)
        dopo = _sha(tmp)
        os.replace(tmp, p)
    finally:
        tmp.unlink(missing_ok=True)
    return {"originale": prima, "sha_dopo": dopo}


def _ripristina_documento(p: Path, voce: dict):
    prima = voce["originale"]
    if not re.fullmatch(r"[0-9a-f]{64}", prima):
        raise ValueError(T("registro non valido"))
    if _sha(p) != voce["sha_dopo"]:
        raise ValueError(T("file cambiato dopo la modifica: non tocco"))
    conservato = _originali() / (prima + p.suffix.lower())
    if not conservato.exists() or _sha(conservato) != prima:
        raise ValueError(T("originale conservato mancante o rovinato"))
    _scrivibile(p)
    tmp = _accanto(p)
    try:
        shutil.copyfile(conservato, tmp)
        os.replace(tmp, p)
    finally:
        tmp.unlink(missing_ok=True)


def applica(piano: list[Modifica], annulla_evento=None, avanzamento=None):
    """Scrive e rilegge ogni file. Ritorna (fatti, errori, file_registro)."""
    fatti, errori, voci, registro = 0, [], [], None
    try:
        for i, m in enumerate(piano):
            if annulla_evento is not None and annulla_evento.is_set():
                break
            try:
                con_copertina = m.copertina is not None
                if leggi(m.file) != m.prima or (
                        con_copertina and cop.impronta(cop.leggi(m.file)) != cop.impronta(m.copertina_prima)):
                    raise ValueError(T("cambiato dopo l'anteprima: rifai l'anteprima"))
                voce = {"file": str(m.file), "dopo": dict(m.cambi)}
                if m.file.suffix.lower() in documenti.ESTENSIONI:
                    voce.update(_documento(m.file, m.cambi))
                else:
                    voce["prima"] = _grezzi(m.file, m.cambi)
                    if con_copertina:              # le immagini di prima al sicuro PRIMA di scrivere
                        voce["copertina"] = {"prima": [[mime, _conserva(d)] for mime, d in m.copertina_prima],
                                             "dopo": cop.impronta(m.copertina)}
                    _audio(m.file, m.cambi, m.copertina)
                voci.append(voce)
                fatti += 1
                if fatti % 10 == 1:                # programma chiuso a meta': i file gia' scritti restano annullabili
                    registro = _registro(voci, registro)
            except Exception as e:
                errori.append(f"{m.file.name}: {e}")
            if avanzamento:
                avanzamento(i + 1, len(piano))
    finally:
        registro = _registro(voci, registro)
    return fatti, errori, registro


def _immagini() -> Path:
    c = sicuro.cartella_dati() / "registro" / "copertine"
    c.mkdir(parents=True, exist_ok=True)
    return c


def _conserva(dati: bytes) -> str:
    nome = hashlib.sha256(dati).hexdigest()
    f = _immagini() / nome
    if not f.exists() or f.stat().st_size != len(dati):
        f.write_bytes(dati)
    return nome


def _riprendi(voci: list) -> list:
    """[[mime, impronta], ...] dal registro -> [(mime, byte)], controllando che siano quelle."""
    out = []
    for mime, nome in voci:
        if not re.fullmatch(r"[0-9a-f]{64}", nome):
            raise ValueError(T("registro non valido"))
        dati = (_immagini() / nome).read_bytes()
        if hashlib.sha256(dati).hexdigest() != nome:
            raise ValueError(T("copertina conservata rovinata"))
        out.append((mime, dati))
    return out


def _registro(voci: list, f: Path | None = None) -> Path | None:
    """Scrive (o riscrive, se f e' dato) il registro del giro, con un rename: mai mezzo file."""
    if not voci:
        return f
    cartella = sicuro.cartella_dati() / "registro"
    cartella.mkdir(parents=True, exist_ok=True)
    f = f or cartella / f"{time.strftime('%Y%m%d_%H%M%S')}_tag_{uuid.uuid4().hex[:6]}.json"
    tmp = f.with_suffix(".tmp")
    tmp.write_text(json.dumps({"quando": time.strftime("%Y-%m-%d %H:%M:%S"), "tipo": "tag",
                             "descrizione": T("tag di {0} file").format(len(voci)), "annullato": False,
                             "mosse": [], "tag": voci}, ensure_ascii=False, indent=1), encoding="utf-8")
    os.replace(tmp, f)
    return f


def annulla(file_registro, d: dict) -> tuple[int, list[str]]:
    """Rimette i tag di prima. Un file cambiato dopo la modifica non si tocca."""
    f = Path(file_registro)
    rimaste, problemi, rimessi = [], [], 0
    for v in d.get("tag", []):
        p = Path(v["file"])
        try:
            if not p.exists():
                raise ValueError(T("file sparito"))
            if "originale" in v:
                _ripristina_documento(p, v)
            else:
                immagine = v.get("copertina")
                if not _uguali(p, v["dopo"]) or (immagine and cop.impronta(cop.leggi(p)) != immagine["dopo"]):
                    raise ValueError(T("tag cambiati dopo la modifica: non tocco"))
                _audio(p, v["prima"], _riprendi(immagine["prima"]) if immagine else None)
            rimessi += 1
        except Exception as e:
            problemi.append(f"{p.name}: {e}")
            rimaste.append(v)
    d["tag"] = rimaste
    d["annullato"] = not rimaste
    d["problemi_annullamento"] = problemi
    f.write_text(json.dumps(d, ensure_ascii=False, indent=1), encoding="utf-8")
    return rimessi, problemi
