# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""PDF (ex comprimipdf.py, pdfc.py) e fumetti (ex folder2cbz.py).
- comprimi: Ghostscript; il risultato si tiene SOLO se più piccolo. Modo 'affianca' =
  'x_compressed.pdf' accanto; modo 'sostituisci' = originale nel cestino, compresso al suo posto.
- cbz: ogni sottocartella diventa '<nome>.cbz'; la cartella va nel cestino solo se chiesto
  e solo dopo aver verificato l'archivio.
"""
import glob
import shutil
import subprocess
import uuid
import zipfile
from pathlib import Path

from .sicuro import cammina, cestino, collegamento, metti_senza_sovrascrivere, nome_libero, tutti
from .lingua import T

QUALITA = {"schermo (72 dpi)": "screen", "ebook (150 dpi)": "ebook",
           "stampa (300 dpi)": "printer", "prestampa": "prepress"}


def trova_ghostscript() -> str | None:
    for nome in ("gswin64c", "gswin32c", "gs"):
        p = shutil.which(nome)
        if p:
            return p
    cand = sorted(glob.glob(T("C:\\Program Files*\\gs\\gs*\\bin\\gswin*c.exe")), reverse=True)
    return cand[0] if cand else None


def piano_pdf(cartella, sottocartelle=True) -> list[Path]:
    it = tutti(cartella, sottocartelle)
    return sorted(p for p in it if p.suffix.lower() == ".pdf" and p.is_file() and "_compressed" not in p.stem.lower())


def pagine(p: Path) -> int | None:
    """Pagine del PDF, None se pypdf non lo legge (rotto, cifrato, pypdf assente)."""
    try:
        import logging
        from pypdf import PdfReader
        logging.getLogger("pypdf").setLevel(logging.CRITICAL)      # PDF rotto = None, non rumore
        return len(PdfReader(str(p)).pages)
    except Exception:                              # pypdf alza di tutto sui PDF rotti
        return None


def comprimi_uno(gs: str, p: Path, qualita="ebook", modo="affianca", timeout=900) -> tuple[str, int, int]:
    """Ritorna (esito, peso_prima, peso_dopo). Il compresso si tiene solo se più piccolo,
    leggibile e con lo stesso numero di pagine."""
    p = Path(p)
    if not p.is_file() or p.suffix.lower() != ".pdf":
        raise ValueError(T("non è un PDF: {0}").format(p))
    prima = p.stat().st_size
    tmp = p.with_name(f".orgtmp_{uuid.uuid4().hex[:10]}.pdf")
    cmd = [gs, "-sDEVICE=pdfwrite", "-dCompatibilityLevel=1.5", f"-dPDFSETTINGS=/{qualita}",
           "-dNOPAUSE", "-dQUIET", "-dBATCH", "-dSAFER", f"-sOutputFile={str(tmp).replace('%', '%%')}", str(p)]
    try:
        subprocess.run(cmd, check=True, timeout=timeout, capture_output=True,
                       creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        dopo = tmp.stat().st_size if tmp.exists() else 0
        if dopo == 0 or dopo >= prima:
            return T("non conviene (resta l'originale)"), prima, dopo
        n_dopo, n_prima = pagine(tmp), pagine(p)
        if not n_dopo or (n_prima is not None and n_dopo != n_prima):
            return T("risultato non valido ({0} pagine su {1}): resta l'originale").format(n_dopo, n_prima), prima, 0
        if modo == "sostituisci":
            cestino(p, ripristinabile=False)           # il nuovo file prende il suo posto
            metti_senza_sovrascrivere(tmp, p)
        else:
            metti_senza_sovrascrivere(tmp, p.with_name(f"{p.stem}_compressed.pdf"))
        return T("compresso"), prima, dopo
    except subprocess.TimeoutExpired:
        return T("troppo lento, saltato"), prima, 0
    except subprocess.CalledProcessError as e:
        return Avviso(T("errore Ghostscript: {0}").format((e.stderr or b'').decode(errors='replace')[:120].strip())), prima, 0
    finally:
        if tmp.exists():
            tmp.unlink()                               # solo il nostro file temporaneo


# --- CBZ -----------------------------------------------------------------------------

def piano_cbz(cartella) -> list[Path]:
    return sorted(d for d in Path(cartella).iterdir()
                  if d.is_dir() and not collegamento(d) and any(f.is_file() for f in tutti(d)))


def _stato_cartella(c: Path):
    out = []
    for f in tutti(c):
        st = f.stat()
        out.append((str(f.relative_to(c)), f.is_file(), st.st_size if f.is_file() else 0, st.st_mtime_ns))
    return sorted(out)


class Avviso(str):
    """Esito da mostrare in evidenza. E' il tipo a dirlo, non le parole: il testo e' tradotto."""


def crea_cbz(cartella: Path, cestina_cartella=False) -> tuple[str, Path | None]:
    cartella = Path(cartella)
    if not cartella.is_dir():
        raise ValueError(T("non è una cartella: {0}").format(cartella))
    prima = _stato_cartella(cartella)
    dest = nome_libero(cartella.with_suffix(".cbz") if not cartella.suffix else
                       cartella.parent / (cartella.name + ".cbz"))
    saltati = []
    files = sorted((f for f in tutti(cartella, errori=saltati) if f.is_file()),
                   key=lambda f: str(f.relative_to(cartella)).lower())
    for _root, _dirs, _files, link in cammina(cartella):
        saltati.extend(link)                       # collegamenti: `tutti` li scarta senza dirlo
    if saltati:                                    # come archivi.comprimi: mai un archivio a meta'
        raise OSError(T("{0} elementi non letti o collegamenti: archivio non completo, non creato").format(len(saltati)))
    tmp = dest.with_name(f".orgtmp_{uuid.uuid4().hex[:10]}.cbz")
    try:
        # immagini gia' compresse; strict_timestamps=False: una pagina con la data prima del 1980 entra lo stesso
        with zipfile.ZipFile(tmp, "w", zipfile.ZIP_STORED, strict_timestamps=False) as z:
            for f in files:
                z.write(f, str(f.relative_to(cartella)))
        with zipfile.ZipFile(tmp) as z:
            if z.testzip() is not None or len(z.namelist()) != len(files):
                raise OSError(T("archivio non verificato"))
        dest = metti_senza_sovrascrivere(tmp, dest)
    finally:
        if tmp.exists():
            tmp.unlink()
    if cestina_cartella:
        if _stato_cartella(cartella) != prima:     # cambiata mentre si archiviava
            return Avviso(T("{0} file, cartella NON al Cestino: cambiata durante l'archivio").format(len(files))), dest
        cestino(cartella)
    return T("{0} file").format(len(files)), dest
