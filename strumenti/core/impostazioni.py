# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Impostazioni salvate, in `impostazioni.json` nella cartella dei dati (lo stesso file di tema
e chiave TMDB). Tre livelli:
- generali: scelte che valgono per tutto il programma (lingua, avviso di versione, ricorda...);
- per sezione: preimpostazioni con un nome («foto delle vacanze») e gli ultimi valori usati;
- profili: una fotografia dei valori di TUTTE le sezioni, con un nome.
I valori sono solo testo, numeri interi e si'/no: quello che torna dal file si controlla."""
import json
import os

from .sicuro import cartella_dati
from .lingua import T

GENERALI = {"ricorda": True, "avviso_versione": True, "lingua": ""}
NOME_MAX, VOCI_MAX, TESTO_MAX = 40, 60, 2000


def _file():
    return cartella_dati() / "impostazioni.json"


def leggi() -> dict:
    try:
        d = json.loads(_file().read_text(encoding="utf-8"))
        return d if isinstance(d, dict) else {}
    except (OSError, ValueError, RecursionError):      # RecursionError: file rovinato con mille «[»
        return {}


def metti(chiave: str, valore):
    """Scrive una chiave lasciando stare le altre (tema, chiave TMDB). File rotto: se ne tiene
    una copia e si riparte; file occupato: si rilancia, mai sovrascrivere a caso."""
    f = _file()
    try:
        dati = json.loads(f.read_text(encoding="utf-8"))
    except FileNotFoundError:
        dati = {}
    except (ValueError, RecursionError):
        os.replace(f, f.with_suffix(".rotto"))
        dati = {}
    if not isinstance(dati, dict):
        dati = {}
    dati[chiave] = valore
    tmp = f.with_name(f"impostazioni.{os.getpid()}.tmp")     # mai un file scritto a meta'
    tmp.write_text(json.dumps(dati, ensure_ascii=False), encoding="utf-8")
    if os.name != "nt":
        tmp.chmod(0o600)                           # c'e' la chiave TMDB dell'utente
    os.replace(tmp, f)


def generale(chiave: str):
    v = leggi().get(chiave)
    return v if isinstance(v, type(GENERALI[chiave])) else GENERALI[chiave]


def metti_generale(chiave: str, valore):
    if chiave not in GENERALI or not isinstance(valore, type(GENERALI[chiave])):
        raise ValueError(T("impostazione sconosciuta: {0}").format(chiave))
    metti(chiave, valore)


def nome_valido(nome: str) -> str:
    n = " ".join(str(nome).split())
    if not n or len(n) > NOME_MAX or any(ord(c) < 32 for c in n):
        raise ValueError(T("Nome: da 1 a {0} caratteri.").format(NOME_MAX))
    return n


def valori_puliti(v) -> dict:
    """Solo {testo: testo | intero | si'/no}: il resto si scarta (file modificato a mano o rotto)."""
    if not isinstance(v, dict):
        return {}
    return {k: (x[:TESTO_MAX] if isinstance(x, str) else x) for k, x in v.items()
            if isinstance(k, str) and isinstance(x, (str, bool, int))}


def _gruppo(chiave: str) -> dict:
    g = leggi().get(chiave)
    return g if isinstance(g, dict) else {}


# --- per sezione -------------------------------------------------------------------------

def preimpostate(sezione: str) -> dict:
    """{nome: valori} della sezione, in ordine alfabetico."""
    g = _gruppo("preimpostate").get(sezione)
    if not isinstance(g, dict):
        return {}
    return {n: valori_puliti(v) for n, v in sorted(g.items(), key=lambda x: x[0].lower()) if isinstance(n, str)}


def salva_preimpostata(sezione: str, nome: str, valori: dict):
    nome = nome_valido(nome)
    tutte = _gruppo("preimpostate")
    della = tutte.get(sezione) if isinstance(tutte.get(sezione), dict) else {}
    if nome not in della and len(della) >= VOCI_MAX:
        raise ValueError(T("Troppe preimpostazioni in questa sezione (massimo {0}): togline una.").format(VOCI_MAX))
    della[nome] = valori_puliti(valori)
    tutte[sezione] = della
    metti("preimpostate", tutte)


def togli_preimpostata(sezione: str, nome: str):
    tutte = _gruppo("preimpostate")
    if isinstance(tutte.get(sezione), dict) and tutte[sezione].pop(nome, None) is not None:
        metti("preimpostate", tutte)


def ultime() -> dict:
    """{sezione: valori} dell'ultima chiusura."""
    return {s: valori_puliti(v) for s, v in _gruppo("ultime").items() if isinstance(s, str)}


def salva_ultime(tutte: dict):
    metti("ultime", {s: valori_puliti(v) for s, v in tutte.items()})


# --- profili: tutte le sezioni insieme -----------------------------------------------------

def profili() -> dict:
    """{nome: {sezione: valori}}."""
    out = {}
    for n, p in sorted(_gruppo("profili").items(), key=lambda x: x[0].lower()):
        if isinstance(n, str) and isinstance(p, dict):
            out[n] = {s: valori_puliti(v) for s, v in p.items() if isinstance(s, str)}
    return out


def salva_profilo(nome: str, tutte: dict):
    nome = nome_valido(nome)
    p = _gruppo("profili")
    if nome not in p and len(p) >= VOCI_MAX:
        raise ValueError(T("Troppi profili (massimo {0}): toglierne uno.").format(VOCI_MAX))
    p[nome] = {s: valori_puliti(v) for s, v in tutte.items()}
    metti("profili", p)


def togli_profilo(nome: str):
    p = _gruppo("profili")
    if p.pop(nome, None) is not None:
        metti("profili", p)
