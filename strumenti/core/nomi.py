# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Nomi problematici: trova quello che Windows (o un disco condiviso con Windows) non sa usare
e che gli altri strumenti saltano: percorsi troppo lunghi, nomi che finiscono con punto o
spazio, caratteri non ammessi, nomi riservati (CON, NUL...), piu' file vuoti e collegamenti rotti.

Sistemare = rinominare (mai sopra un altro file; registro per annullare) o, per i file vuoti,
Cestino. Su Windows si lavora con i percorsi lunghi «\\\\?\\», gli unici che arrivano a questi nomi."""
import os
from pathlib import Path

from . import sicuro
from .lingua import T

LUNGO = 260                                         # MAX_PATH di Windows
PROBLEMI = {
    "lungo": T("percorso troppo lungo"),
    "fine": T("finisce con punto o spazio"),
    "carattere": T("carattere non ammesso su Windows"),
    "riservato": T("nome riservato di Windows"),
    "vuoto": T("file vuoto (0 byte)"),
    "rotto": T("collegamento che non porta a niente"),
}
RINOMINA = ("fine", "carattere", "riservato")       # problemi che si sistemano cambiando il nome


def _lungo(p: str) -> str:
    """Percorso che Windows legge alla lettera: niente limite di 260, niente punto finale tolto."""
    if os.name != "nt":
        return p
    p = os.path.abspath(p) if not p.startswith("\\\\?\\") else p
    if p.startswith("\\\\?\\"):
        return p
    if p.startswith("\\\\"):
        return "\\\\?\\UNC\\" + p[2:]
    return "\\\\?\\" + p


def _corto(p: str) -> str:
    if p.startswith("\\\\?\\UNC\\"):
        return "\\\\" + p[8:]
    return p[4:] if p.startswith("\\\\?\\") else p


def problema(nome: str) -> str | None:
    """Chiave di PROBLEMI per un nome, o None."""
    if nome and nome[-1] in " .":
        return "fine"
    if any(c in sicuro.CARATTERI_VIETATI for c in nome):
        return "carattere"
    if nome.split(".")[0].upper().rstrip() in sicuro.NOMI_RISERVATI:
        return "riservato"
    return None


def nome_sistemato(nome: str) -> str:
    """Il nome piu' vicino che Windows accetta."""
    n = "".join("_" if c in sicuro.CARATTERI_VIETATI else c for c in nome).rstrip(" .")
    if not n:
        n = T("senza nome")
    if n.split(".")[0].upper().rstrip() in sicuro.NOMI_RISERVATI:
        n = "_" + n
    return n


def cerca(cartella, sottocartelle=True, vuoti=True, annulla_evento=None, avanzamento=None) -> list[dict]:
    """[{"percorso", "nome", "problema", "cartella": bool, "nuovo": nome proposto o ""}].
    `percorso` e' gia' nella forma lunga su Windows. Non entra in collegamenti e giunzioni."""
    radice = _lungo(str(Path(cartella)))
    out, pila, visti = [], [radice], 0
    while pila:
        if annulla_evento is not None and annulla_evento.is_set():
            break
        d = pila.pop()
        try:
            voci = sorted(os.scandir(d), key=lambda v: v.name)
        except OSError:
            continue
        for v in voci:
            visti += 1
            if avanzamento and visti % 500 == 0:
                avanzamento(visti, 0)
            link = sicuro.collegamento(v.path)
            try:
                cartella_ = v.is_dir(follow_symlinks=False) and not link
            except OSError:
                cartella_ = False

            def voce(chiave, nuovo=""):
                out.append({"percorso": v.path, "nome": v.name, "problema": chiave,
                            "cartella": cartella_, "nuovo": nuovo})
            chiave = problema(v.name)
            if chiave:
                voce(chiave, nome_sistemato(v.name))
            if len(_corto(v.path)) >= LUNGO:
                voce("lungo")
            if link:
                if not os.path.exists(v.path):
                    voce("rotto")
                continue
            if cartella_:
                if sottocartelle:
                    pila.append(v.path)
            elif vuoti and not chiave:
                try:
                    if v.stat(follow_symlinks=False).st_size == 0:
                        voce("vuoto")
                except OSError:
                    pass
    return out


def _libero(cartella: str, nome: str, promessi: set) -> str:
    """Primo nome libero nella cartella: «x.txt», «x (2).txt»... (controllo sul percorso lungo)."""
    base, est = os.path.splitext(nome)
    cand, n = nome, 2
    while os.path.lexists(os.path.join(cartella, cand)) or os.path.join(cartella, cand).lower() in promessi:
        cand = f"{base} ({n}){est}"
        n += 1
    promessi.add(os.path.join(cartella, cand).lower())
    return cand


def sistema(voci, annulla_evento=None, avanzamento=None) -> dict:
    """Rinomina i nomi sbagliati e cestina i file vuoti scelti. Le cartelle si rinominano dal
    fondo, cosi' i percorsi delle voci dentro restano validi.
    {"rinominati": [(da, a)], "cestinati": n, "errori": [testo], "registro": percorso o None}."""
    rinominati, errori, cestinati, promessi = [], [], 0, set()
    ordinate = sorted(voci, key=lambda v: v["percorso"].count(os.sep), reverse=True)
    with sicuro.giro_cestino(T("nomi: file vuoti")):
        for i, v in enumerate(ordinate):
            if annulla_evento is not None and annulla_evento.is_set():
                break
            da = v["percorso"]
            try:
                if v["problema"] in RINOMINA:
                    cartella = os.path.dirname(da)
                    nuovo = nome_sistemato(v["nome"])
                    if nuovo == v["nome"]:
                        raise OSError(T("non so che nome dargli"))
                    a = os.path.join(cartella, _libero(cartella, nuovo, promessi))
                    if os.name == "nt":
                        os.rename(da, a)             # su Windows non sovrascrive mai
                    else:
                        sicuro.rinomina_esclusiva(da, a)
                    rinominati.append((_corto(da), _corto(a)))
                elif v["problema"] == "vuoto":
                    if os.path.getsize(da) != 0:
                        raise OSError(T("non e' piu' vuoto"))
                    sicuro.cestino(_corto(da))
                    cestinati += 1
                else:
                    raise OSError(T("questo problema non si sistema da qui"))
            except Exception as e:
                errori.append(f"{v['nome']}: {e}")
            if avanzamento:
                avanzamento(i + 1, len(ordinate))
    reg = None
    # nel registro solo i nomi che Windows sa riscrivere: uno che finiva con punto o spazio non
    # si puo' rimettere com'era (Windows lo toglierebbe di nuovo)
    annullabili = [(Path(a), Path(b)) for a, b in rinominati
                   if not (os.name == "nt" and sicuro.problema_nome(os.path.basename(a)))]
    if annullabili:
        try:
            # registro «rinomina»: (da, a) come li scrive la scheda Rinomina
            reg = sicuro.scrivi_registro("rinomina", annullabili, T("{0} nomi sistemati").format(len(annullabili)))
        except OSError as e:
            errori.append(T("rinominati, ma registro non scritto (annullamento non disponibile): {0}").format(e))
    return {"rinominati": rinominati, "cestinati": cestinati, "errori": errori,
            "registro": str(reg) if reg else None}
