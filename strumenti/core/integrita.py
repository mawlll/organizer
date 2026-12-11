# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Controllo integrità: trova file troncati o rotti (PDF, EPUB, CBZ/ZIP, MOBI/AZW, immagini).
`controlla(p)` ritorna None se il file sembra a posto, altrimenti il motivo in italiano.
Controllo veloce (default): intestazione e coda del file, indice dell'archivio. Controllo a
fondo: legge tutto il file (CRC dell'archivio, immagine decodificata), molto più lento.
Un file che non si sa controllare (formato sconosciuto, PDF cifrato) NON è mai «rotto»."""
import logging
import re
import struct
import zipfile
from pathlib import Path

from .sicuro import tutti
from .lingua import T

# pypdf scrive i suoi avvisi sui file rotti ("EOF marker not found") su stderr: il motivo lo diamo
# noi, nel risultato; in un giro pianificato finivano fra gli "errori"
logging.getLogger("pypdf").setLevel(logging.CRITICAL)

PDF = {".pdf"}
ZIP = {".zip", ".cbz", ".epub"}
PALM = {".mobi", ".azw", ".azw3"}
IMMAGINI = {".jpg", ".jpeg", ".png", ".gif", ".bmp"}
ESTENSIONI = PDF | ZIP | PALM | IMMAGINI
_IMG_ZIP = (".jpg", ".jpeg", ".png", ".gif", ".bmp", ".webp", ".tif", ".tiff", ".avif", ".jxl", ".jp2", ".heic")


def _coda(p: Path, n: int) -> bytes:
    with open(p, "rb") as f:
        f.seek(0, 2)
        f.seek(max(0, f.tell() - n))
        return f.read()


def _testa(p: Path, n: int) -> bytes:
    with open(p, "rb") as f:
        return f.read(n)


_STARTXREF = re.compile(rb"startxref\s+(\d+)")
_OGGETTO = re.compile(rb"\d+\s+\d+\s+obj")


def _pdf_indice(p: Path, dimensione: int) -> str | None:
    """Veloce: legge solo testa e coda. L'indirizzo scritto dopo «startxref» deve portare a una
    tabella «xref» o a un oggetto: un PDF troncato ha la coda mancante o l'indirizzo nel vuoto."""
    coda = _coda(p, 2048)
    if b"%%EOF" not in coda:
        return T("troncato (manca la fine del PDF)")
    m = list(_STARTXREF.finditer(coda))
    if not m:
        return T("indice del PDF mancante (startxref)")
    off = int(m[-1].group(1))
    if off >= dimensione:
        return T("indice del PDF oltre la fine del file")
    with open(p, "rb") as f:
        f.seek(off)
        punto = f.read(40).lstrip()
    if not (punto.startswith(b"xref") or _OGGETTO.match(punto)):
        return T("indice del PDF rovinato")
    return None


def _pdf(p: Path, a_fondo: bool) -> str | None:
    if b"%PDF-" not in _testa(p, 1024):
        return T("non è un PDF (manca l'intestazione)")
    motivo = _pdf_indice(p, p.stat().st_size)
    if not motivo and not a_fondo:
        return None
    # pypdf legge TUTTO il file: solo a fondo, o per confermare un sospetto (molti PDF veri hanno
    # dati dopo l'ultimo %%EOF e pypdf li apre senza problemi: non sono rotti)
    try:
        from pypdf import PdfReader
        r = PdfReader(str(p), strict=False)
        if r.is_encrypted:
            return None                                # cifrato: non si sa, non è rotto
        n = len(r.pages)
        if n == 0:
            return motivo or T("PDF senza pagine")
    except ImportError:
        return None                                    # senza pypdf non si conferma: non e' rotto
    except Exception as e:                            # pypdf alza di tutto sui file rotti
        return motivo or T("PDF illeggibile: {0}").format(type(e).__name__)
    if a_fondo:
        try:                                           # font o contenuti insoliti: il PDF resta buono
            r.pages[0].extract_text()
            r.pages[n - 1].extract_text()
        except Exception:
            pass
    return None


def _zip(p: Path, a_fondo: bool) -> str | None:
    ext = p.suffix.lower()
    try:
        with zipfile.ZipFile(p) as z:
            nomi = z.namelist()
            if not nomi and ext in (".epub", ".cbz"):
                return T("archivio vuoto")
            if ext == ".epub":
                if "META-INF/container.xml" not in nomi:
                    return T("EPUB senza META-INF/container.xml")
                if "mimetype" in nomi and not z.read("mimetype").strip().startswith(b"application/epub"):
                    return T("EPUB con mimetype sbagliato")
            if ext == ".cbz" and not any(n.lower().endswith(_IMG_ZIP) for n in nomi):
                return T("fumetto senza immagini")
            if a_fondo:
                rotto = z.testzip()
                if rotto:
                    return T("dati rovinati in «{0}»").format(rotto)
    except zipfile.BadZipFile:
        return T("archivio rovinato o troncato")
    except (RuntimeError, NotImplementedError):
        return None                                    # cifrato, o compressione che non conosciamo
    except OSError:
        return None                                    # bloccato, permessi, OneDrive offline: non si sa
    except Exception as e:                            # OSError, zlib.error, LZMAError, EOFError...
        return T("archivio illeggibile: {0}").format(type(e).__name__)
    return None


def _palm(p: Path, a_fondo: bool) -> str | None:
    """PalmDB (MOBI, AZW, AZW3): intestazione e tabella dei record dentro il file."""
    dimensione = p.stat().st_size
    t = _testa(p, 78)
    if t[:3] == b"TPZ" or t[:4] == b"CONT":            # Topaz / KFX: contenitori diversi, non controllabili
        return None
    if len(t) < 78:
        return T("troppo corto per essere un libro")
    if t[60:68] not in (b"BOOKMOBI", b"TEXtREAd"):
        return T("non è un libro MOBI/AZW (intestazione sconosciuta)")
    n = struct.unpack(">H", t[76:78])[0]
    if n == 0:
        return T("nessun record")
    with open(p, "rb") as f:
        f.seek(78)
        tab = f.read(8 * n)
    if len(tab) < 8 * n:
        return T("troncato (tabella dei record incompleta)")
    prima = 78 + 8 * n
    ultimo = -1
    for i in range(n):
        off = struct.unpack(">I", tab[i * 8:i * 8 + 4])[0]
        if off >= dimensione:
            return T("troncato (il record {0} di {1} è oltre la fine del file)").format(i + 1, n)
        if off < prima or off < ultimo:
            return T("tabella dei record incoerente")
        ultimo = off
    return None


def _immagine(p: Path, a_fondo: bool) -> str | None:
    ext = p.suffix.lower()
    coda = _coda(p, 64)
    sospetto = ((ext in (".jpg", ".jpeg") and b"\xff\xd9" not in coda)
                or (ext == ".png" and b"IEND" not in coda))
    try:
        from PIL import Image
        with Image.open(p) as im:
            im.verify()
        if a_fondo or sospetto:
            # fine mancante: molte foto vere hanno dati dopo (motion photo, riempimento).
            # Rotta solo se non si decodifica davvero
            with Image.open(p) as im:
                im.load()
    except ImportError:
        return None
    except Image.DecompressionBombError:
        return None                                    # immagine enorme ma valida
    except Exception as e:
        if sospetto:
            return T("troncata (manca la fine)")
        return T("immagine illeggibile: {0}").format(type(e).__name__)
    return None


def controlla(p, a_fondo=False) -> str | None:
    p = Path(p)
    ext = p.suffix.lower()
    try:
        if p.stat().st_size == 0:
            return T("file vuoto")
        if ext in PDF:
            return _pdf(p, a_fondo)
        if ext in ZIP:
            return _zip(p, a_fondo)
        if ext in PALM:
            return _palm(p, a_fondo)
        if ext in IMMAGINI:
            return _immagine(p, a_fondo)
    except OSError:
        # bloccato da un altro programma, permessi, file di OneDrive non scaricato: non si sa
        # controllare, quindi NON e' rotto (mai al Cestino un file sano che oggi non si apre)
        return None
    return None


def illeggibile(p) -> bool:
    """True se il file oggi non si apre (bloccato da un altro programma, permessi, sparito).
    `controlla` in quel caso risponde None, cioe' «non rotto»: giusto per non cestinare un file
    sano, sbagliato per sceglierlo come copia buona da tenere. Chi sceglie chiede prima qui."""
    try:
        with open(p, "rb") as f:
            f.read(1)
        return False
    except OSError:
        return True


def controlla_tutti(cartella, sottocartelle=True, estensioni=None, a_fondo=False,
                    annulla_evento=None, avanzamento=None) -> list[tuple[Path, str]]:
    """Ritorna [(file, motivo)] dei soli file rotti. `estensioni` restringe, non allarga:
    solo i formati che sappiamo controllare."""
    est = {e.lower() if e.startswith(".") else "." + e.lower() for e in (estensioni or []) if e}
    ok = (est & ESTENSIONI) if est else ESTENSIONI
    lista = [p for p in tutti(cartella, sottocartelle) if p.is_file() and p.suffix.lower() in ok]
    rotti = []
    for i, p in enumerate(lista):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        motivo = controlla(p, a_fondo)
        if motivo:
            rotti.append((p, motivo))
        if avanzamento:
            avanzamento(i + 1, len(lista))
    return sorted(rotti, key=lambda x: str(x[0]).lower())
