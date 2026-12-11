# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Lingue dell'interfaccia. I testi nel codice sono in italiano: `T("testo")` li cerca nel
catalogo della lingua scelta (`lingue/<codice>.json`, {italiano: tradotto}); se manca prova
l'inglese, poi lascia l'italiano. Mai un errore per una traduzione che manca.

Scelta della lingua, in ordine: variabile ORGANIZER_LINGUA, impostazioni salvate, lingua del
sistema; una lingua che non abbiamo = inglese. Cambiare lingua vale dal prossimo avvio."""
import json
import locale
import os
import sys
from pathlib import Path

LINGUE = {
    "it": "Italiano", "en": "English", "fr": "Français", "de": "Deutsch", "es": "Español",
    "pt": "Português", "nl": "Nederlands", "pl": "Polski", "ro": "Română", "cs": "Čeština",
    "sk": "Slovenčina", "hu": "Magyar", "sv": "Svenska", "da": "Dansk", "no": "Norsk",
    "fi": "Suomi", "el": "Ελληνικά", "bg": "Български", "hr": "Hrvatski", "sr": "Српски",
    "sl": "Slovenščina", "lt": "Lietuvių", "lv": "Latviešu", "et": "Eesti", "ru": "Русский",
    "uk": "Українська", "zh": "简体中文",
}
PARENTI = {"nb": "no", "nn": "no"}                 # norvegese: due codici di sistema, un catalogo

attuale = "it"
registro: set | None = None                        # collaudi: se e' un insieme, T ci scrive ogni testo chiesto
_catalogo: dict = {}
_riserva: dict = {}


def cartella() -> Path:
    base = getattr(sys, "_MEIPASS", None)          # dentro l'exe i cataloghi stanno fra le risorse
    return (Path(base) if base else Path(__file__).resolve().parent.parent) / "lingue"


def _leggi(codice: str) -> dict:
    try:
        d = json.loads((cartella() / f"{codice}.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    if not isinstance(d, dict):
        return {}
    return {k: v for k, v in d.items() if isinstance(k, str) and isinstance(v, str) and v}


def codice_valido(testo) -> str | None:
    """«pt_BR», «zh-CN», «nb_NO.UTF-8» = pt, zh, no; None se non e' una lingua che abbiamo."""
    if not isinstance(testo, str):
        return None
    c = testo.strip().replace("-", "_").split("_")[0].split(".")[0].lower()
    c = PARENTI.get(c, c)
    return c if c in LINGUE else None


def da_apple(testo) -> str | None:
    """Uscita di `defaults read -g AppleLanguages` («(\n "it-IT",\n "en-US"\n)»): la prima
    lingua dell'elenco che abbiamo."""
    for r in (testo or "").splitlines():
        c = codice_valido(r.strip().strip(",").strip().strip('"'))
        if c:
            return c
    return None


def del_sistema() -> str | None:
    if sys.platform == "darwin":            # un'app aperta dal Finder non ha LANG: vale la lingua del Mac
        try:
            import subprocess
            c = da_apple(subprocess.run(["defaults", "read", "-g", "AppleLanguages"], capture_output=True,
                                        text=True, timeout=5).stdout)
            if c:
                return c
        except (OSError, subprocess.SubprocessError):
            pass
    if os.name == "nt":
        try:
            import ctypes
            return codice_valido(locale.windows_locale.get(ctypes.windll.kernel32.GetUserDefaultUILanguage()))
        except Exception:
            return None
    for var in ("LC_ALL", "LC_MESSAGES", "LANG"):
        c = codice_valido(os.environ.get(var))
        if c:
            return c
    return None


def scegli() -> str:
    c = codice_valido(os.environ.get("ORGANIZER_LINGUA"))
    if c:
        return c
    try:
        from . import impostazioni
        c = codice_valido(impostazioni.leggi().get("lingua"))
    except Exception:
        c = None
    return c or del_sistema() or "en"


def imposta(codice: str | None = None) -> str:
    """Carica il catalogo. Senza codice sceglie da ambiente, impostazioni, sistema."""
    global attuale, _catalogo, _riserva
    attuale = codice_valido(codice) or scegli()
    _catalogo = {} if attuale == "it" else _leggi(attuale)
    _riserva = {} if attuale in ("it", "en") else _leggi("en")
    return attuale


def T(testo: str) -> str:
    """Il testo nella lingua scelta. I segnaposto {0}, {1} restano dove li mette la traduzione."""
    if registro is not None:
        registro.add(testo)
    return _catalogo.get(testo) or _riserva.get(testo) or testo
