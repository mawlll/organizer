# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Testi del sito nelle altre lingue: un file lingue/<codice>.json per lingua.

Italiano e inglese restano scritti in genera.py e legale.py; le altre lingue sono traduzioni
dell'inglese con la stessa forma. Il file di una lingua si usa solo se passa `controlla`.

    python lingue_sito.py esporta           scrive lingue/_it.json e lingue/_en.json (da tradurre)
    python lingue_sito.py controlla [cod]   controlla le traduzioni presenti
"""
import json
import re
import sys
from pathlib import Path

QUI = Path(__file__).resolve().parent
CARTELLA = QUI / "lingue"

# codice (cartella del sito e file) -> (nome nella lingua stessa, valore dell'attributo lang)
LINGUE = {
    "it": ("Italiano", "it"), "en": ("English", "en"), "fr": ("Français", "fr"), "de": ("Deutsch", "de"),
    "es": ("Español", "es"), "pt": ("Português", "pt"), "nl": ("Nederlands", "nl"), "pl": ("Polski", "pl"),
    "ro": ("Română", "ro"), "cs": ("Čeština", "cs"), "sk": ("Slovenčina", "sk"), "hu": ("Magyar", "hu"),
    "sv": ("Svenska", "sv"), "da": ("Dansk", "da"), "no": ("Norsk", "nb"), "fi": ("Suomi", "fi"),
    "el": ("Ελληνικά", "el"), "bg": ("Български", "bg"), "hr": ("Hrvatski", "hr"), "sr": ("Српски", "sr-Cyrl"),
    "sl": ("Slovenščina", "sl"), "lt": ("Lietuvių", "lt"), "lv": ("Latviešu", "lv"), "et": ("Eesti", "et"),
    "ru": ("Русский", "ru"), "uk": ("Українська", "uk"), "zh": ("简体中文", "zh-Hans"),
}
PUNTO_DECIMALE = {"en", "zh"}          # le altre scrivono 61,4 MB

# chiavi di genera.T che non sono testo da tradurre
TECNICHE = ("dir", "casa", "peso_fmt")
# nei testi legali il nome e il contatto del titolare restano segnaposto: li mette genera.py
SEGNA_TITOLARE, SEGNA_CONTATTO = "[[TITOLARE]]", "[[CONTATTO]]"

_SEGNAPOSTO = re.compile(r"\{[a-z]\}|\[\[[A-Z]+\]\]")
_TAG = re.compile(r"<[^<>]*>")
_ENTITA = re.compile(r"&[a-zA-Z#0-9]+;")
_NOME_TAG = re.compile(r"<\s*(/?)\s*([a-zA-Z0-9]+)")
_TAG_VUOTI = {"br", "img", "hr", "wbr"}


def _annidati(testo) -> bool:
    """True se ogni tag aperto si chiude, nell'ordine giusto: «</em>x<em>» ha gli stessi tag di
    «<em>x</em>» ma rompe la pagina."""
    pila = []
    for t in _TAG.findall(testo):
        m = _NOME_TAG.match(t)
        if not m:
            return False
        nome = m.group(2).lower()
        if nome in _TAG_VUOTI or t[:-1].rstrip().endswith("/"):
            continue
        if m.group(1):
            if not pila or pila.pop() != nome:
                return False
        else:
            pila.append(nome)
    return not pila
# caratteri di controllo e di direzione del testo: mai in una traduzione
_VIETATI = re.compile("[" + "".join(
    f"{chr(a)}-{chr(b)}" for a, b in ((0x00, 0x1f), (0x7f, 0x9f), (0x200b, 0x200f), (0x2028, 0x202e),
                                      (0x2066, 0x2069))) + chr(0x061c) + chr(0xfeff) + "]")


def _liste(x):
    """Tuple -> liste, come le rilegge json."""
    if isinstance(x, dict):
        return {k: _liste(v) for k, v in x.items()}
    if isinstance(x, (list, tuple)):
        return [_liste(v) for v in x]
    return x


def raccogli(genera, legale, lingua):
    """Tutti i testi di una lingua scritta nel codice (it, en), nella forma dei file."""
    def segna(x):
        if isinstance(x, str):
            return x.replace(legale.TITOLARE, SEGNA_TITOLARE).replace(legale.CONTATTO, SEGNA_CONTATTO)
        return [segna(v) for v in x]
    return {
        "pagina": _liste({k: v for k, v in genera.T[lingua].items() if k not in TECNICHE}),
        "novita": {v[0]: list(genera.NOVITA[lingua][v[0]]) for v in genera.VERSIONI},
        "legale": {
            "privacy_titolo": legale.NOMI[lingua]["privacy"][1],
            "note_titolo": legale.NOMI[lingua]["note"][1],
            "avviso_piede": legale.AVVISO_PIEDE[lingua],
            "aggiornato": legale.ETICHETTA_AGGIORNATO[lingua],
            "fa_fede": legale.FA_FEDE["en"],
            "privacy": segna(_liste(legale.PRIVACY[lingua])),
            "note": segna(_liste(legale.NOTE[lingua])),
        },
    }


def _confronta(rif, tr, dove, errori):
    if isinstance(rif, dict):
        if not isinstance(tr, dict) or set(tr) != set(rif):
            errori.append(f"{dove}: chiavi diverse dal riferimento")
            return
        for k in rif:
            _confronta(rif[k], tr[k], f"{dove}.{k}", errori)
    elif isinstance(rif, list):
        if not isinstance(tr, list) or len(tr) != len(rif):
            errori.append(f"{dove}: elenco di lunghezza diversa dal riferimento")
            return
        for i, (a, b) in enumerate(zip(rif, tr)):
            _confronta(a, b, f"{dove}[{i}]", errori)
    else:
        if not isinstance(tr, str):
            errori.append(f"{dove}: non è un testo")
        elif not tr.strip():
            errori.append(f"{dove}: vuoto")
        elif tr != tr.strip() and rif == rif.strip():
            errori.append(f"{dove}: spazi in testa o in coda")
        elif _VIETATI.search(tr):
            errori.append(f"{dove}: caratteri di controllo o di direzione")
        elif sorted(_SEGNAPOSTO.findall(tr)) != sorted(_SEGNAPOSTO.findall(rif)):
            errori.append(f"{dove}: segnaposto diversi ({sorted(_SEGNAPOSTO.findall(rif))})")
        elif sorted(_TAG.findall(tr)) != sorted(_TAG.findall(rif)):
            errori.append(f"{dove}: tag HTML diversi dal riferimento")
        elif _annidati(rif) and not _annidati(tr):
            errori.append(f"{dove}: tag HTML chiusi nell'ordine sbagliato")
        elif "<" in _TAG.sub("", tr) or ">" in _TAG.sub("", tr):
            errori.append(f"{dove}: «<» o «>» fuori da un tag")
        # «&amp;» e' una «e» scritta come simbolo («Privacy &amp; Security»): una lingua puo' scriverla a parole
        elif (sorted(e for e in _ENTITA.findall(tr) if e != "&amp;") != sorted(e for e in _ENTITA.findall(rif) if e != "&amp;")
              or "&" in _ENTITA.sub("", tr)):
            errori.append(f"{dove}: «&» o entità diverse dal riferimento")
        elif _SEGNAPOSTO.sub("", tr).count("{") or _SEGNAPOSTO.sub("", tr).count("}"):
            errori.append(f"{dove}: graffe fuori da un segnaposto")


def controlla(rif, tr):
    """Errori certi di una traduzione rispetto al riferimento inglese ([] = si può usare)."""
    errori = []
    _confronta(rif, tr, "", errori)
    return errori


def leggi(codice):
    f = CARTELLA / f"{codice}.json"
    # utf-8-sig: un file salvato col BOM da un editor di Windows si legge lo stesso.
    # File rovinato: ValueError (o RecursionError), chi chiama salta la lingua
    return json.loads(f.read_text(encoding="utf-8-sig")) if f.exists() else None


def _scrivi(nome, dati):
    CARTELLA.mkdir(exist_ok=True)
    (CARTELLA / nome).write_text(json.dumps(dati, ensure_ascii=False, indent=1) + "\n", encoding="utf-8",
                                 newline="\n")


if __name__ == "__main__":
    import genera
    import legale
    cosa = sys.argv[1] if len(sys.argv) > 1 else ""
    if cosa == "esporta":
        for lingua in ("it", "en"):
            _scrivi(f"_{lingua}.json", raccogli(genera, legale, lingua))
            print("scritto", f"lingue/_{lingua}.json")
    elif cosa == "controlla":
        rif = raccogli(genera, legale, "en")
        male = 0
        for codice in sys.argv[2:] or [c for c in LINGUE if c not in ("it", "en")]:
            try:
                tr = leggi(codice)
            except (OSError, ValueError, RecursionError) as e:
                print(f"{codice}: non si legge ({type(e).__name__})")
                male += 1
                continue
            if tr is None:
                print(f"{codice}: manca")
                male += 1
                continue
            errori = controlla(rif, tr)
            male += bool(errori)
            print(f"{codice}: " + ("ok" if not errori else f"{len(errori)} errori"))
            for e in errori[:20]:
                print("   ", e)
        sys.exit(1 if male else 0)
    else:
        print(__doc__)
        sys.exit(2)
