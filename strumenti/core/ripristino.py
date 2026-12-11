# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Ripristino dal Cestino di quello che Organizer ci ha mandato (registro «cestino»).
Si rimette il file DOVE ERA, mai sopra un file che c'e' gia'. Windows: legge i metadati del
Cestino ($I = percorso originale, $R = il file) e rimette $R a posto. Linux: Cestino XDG
(info/*.trashinfo). macOS: il posto annotato quando il file e' andato nel Cestino del Finder,
altrimenti ~/.Trash/<nome>. Prova (ORGANIZER_CESTINO_PROVA): la cartella di prova."""
import os
import struct
import sys
from pathlib import Path
from urllib.parse import unquote

from .sicuro import rinomina_esclusiva, sposta_file
from .lingua import T


def _minuscolo(p) -> str:
    return os.path.normcase(os.path.abspath(str(p)))


def _windows(orig: Path, byte: int, quando=None):
    """(file nel Cestino, file di metadati) o None."""
    radice = Path(orig.drive + os.sep) / "$Recycle.Bin"
    cand = []
    try:
        sid_dirs = [d for d in radice.iterdir() if d.is_dir()]
    except OSError:
        return None
    for d in sid_dirs:
        try:
            nomi = [f for f in os.listdir(d) if f.upper().startswith("$I")]
        except OSError:
            continue                                   # Cestino di un altro utente: niente permesso
        for n in nomi:
            fi = d / n
            try:
                b = fi.read_bytes()
                ver = struct.unpack("<q", b[:8])[0]
                dim = struct.unpack("<q", b[8:16])[0]
                if ver == 2:
                    k = struct.unpack("<i", b[24:28])[0]
                    nome = b[28:28 + 2 * k].decode("utf-16-le")
                else:
                    nome = b[24:24 + 520].decode("utf-16-le")
                nome = nome.split("\0")[0]
            except (OSError, struct.error, UnicodeDecodeError):
                continue
            if _minuscolo(nome) != _minuscolo(orig):
                continue
            fr = d / ("$R" + n[2:])
            if not os.path.lexists(fr):
                continue
            if byte >= 0 and not fr.is_dir() and dim != byte:
                continue
            cand.append((fi.stat().st_mtime, fr, fi))
    if not cand:
        return None
    return _piu_vicina(cand, quando)


def _linux(orig: Path, quando=None):
    cestini = []
    base = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local" / "share") / "Trash"
    cestini.append((base, None))
    top = orig
    while not os.path.ismount(top) and top.parent != top:
        top = top.parent
    cestini.append((top / f".Trash-{os.getuid()}", top))
    cand = []
    for c, topdir in cestini:
        info = c / "info"
        if not info.is_dir():
            continue
        for fi in info.glob("*.trashinfo"):
            try:
                riga = next((r for r in fi.read_text(encoding="utf-8").splitlines() if r.startswith("Path=")), "")
            except OSError:
                continue
            percorso = Path(unquote(riga[5:]))
            if topdir is not None and not percorso.is_absolute():
                percorso = topdir / percorso
            fr = c / "files" / fi.name[:-len(".trashinfo")]
            if _minuscolo(percorso) == _minuscolo(orig) and os.path.lexists(fr):
                cand.append((fi.stat().st_mtime, fr, fi))
    if not cand:
        return None
    return _piu_vicina(cand, quando)


def _mac(orig: Path, dove: str):
    """Il Finder non tiene metadati leggibili: vale il posto annotato al momento del cestino
    (solo se sta davvero dentro un Cestino), poi ~/.Trash con lo stesso nome."""
    if dove:
        d = Path(dove)
        if os.path.lexists(d) and any(x.name in (".Trash", ".Trashes") for x in d.parents):
            return d, None
    d = Path.home() / ".Trash" / orig.name
    return (d, None) if os.path.lexists(d) else None


def _piu_vicina(cand, quando):
    """Stesso percorso cestinato piu' volte: la voce messa nel Cestino piu' vicino all'ora del
    nostro giro (registri vecchi senza ora: la piu' recente)."""
    if quando is None:
        _, fr, fi = max(cand)
    else:
        _, fr, fi = min(cand, key=lambda c: abs(c[0] - quando))
    return fr, fi


def _trova(orig: Path, byte: int, dove: str, quando=None):
    prova = os.environ.get("ORGANIZER_CESTINO_PROVA")
    if prova:
        d = Path(dove) if dove else None
        return (d, None) if d is not None and os.path.lexists(d) and Path(prova) in d.parents else None
    if os.name == "nt":
        return _windows(orig, byte, quando)
    return _mac(orig, dove) if sys.platform == "darwin" else _linux(orig, quando)


def ripristina(voci) -> tuple[list, list[str]]:
    """voci = [[percorso, byte, e_cartella, dove], ...]. Ritorna (rimesse, problemi)."""
    rimesse, problemi = [], []
    for v in voci:
        orig, byte, dove = Path(v[0]), int(v[1]), (v[3] if len(v) > 3 else "")
        quando = v[4] if len(v) > 4 and isinstance(v[4], (int, float)) else None
        try:
            if os.path.lexists(orig):
                problemi.append(T("posto occupato: {0}").format(orig))
                continue
            t = _trova(orig, byte, dove, quando)
            if t is None:
                problemi.append(T("non è più nel Cestino (svuotato o già rimesso): {0}").format(orig))
                continue
            fr, fi = t
            orig.parent.mkdir(parents=True, exist_ok=True)
            try:
                rinomina_esclusiva(fr, orig)             # stesso disco: un colpo solo, mai sopra (anche Linux)
            except FileExistsError:
                raise
            except OSError:
                sposta_file(fr, orig)
            if fi is not None and not os.path.lexists(fr):
                try:
                    os.unlink(fi)                        # metadati del Cestino: la voce non c'e' piu'
                except OSError:
                    pass
            rimesse.append(v)
        except OSError as e:
            problemi.append(f"{orig}: {e}")
    return rimesse, problemi
