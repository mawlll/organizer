# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Voce «Apri con Organizer» nel menu del tasto destro delle cartelle (solo Windows).
Scrive solo nel registro dell'utente (HKEY_CURRENT_USER), mai in quello del computer: niente
permessi da amministratore, e togliere la spunta cancella tutto quello che e' stato scritto."""
import os
from .lingua import T

BASE = r"Software\Classes"
VOCI = (r"Directory\shell\Organizer", r"Directory\Background\shell\Organizer")


def testo() -> str:
    """Nella lingua di adesso: letta quando serve, non all'importazione."""
    return T("Apri con Organizer")


def cartella_da_argomenti(argomenti) -> str | None:
    """La cartella passata da Esplora risorse dopo «apri», o None se non e' una cartella.
    Sulla radice di un disco «"%V"» arriva come `C:"`: la barra finale si e' mangiata la
    virgoletta. `C:` da solo sarebbe la cartella corrente di quel disco, non la radice."""
    c = " ".join(argomenti).strip().strip('"').strip()
    if len(c) == 2 and c[1] == ":" and c[0].isalpha():
        c += "\\"
    return c if c and os.path.isdir(c) else None


def disponibile() -> bool:
    return os.name == "nt"


def comando(avvio: list[str], segnaposto: str) -> str:
    """Riga di comando per il registro: ogni parte fra virgolette, la cartella come segnaposto."""
    for parte in avvio:
        if '"' in parte:
            raise ValueError(T("percorso del programma con virgolette"))
    return " ".join(f'"{p}"' for p in avvio) + f' apri "{segnaposto}"'


def attivo(base: str = BASE) -> bool:
    if not disponibile():
        return False
    import winreg
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, rf"{base}\{VOCI[0]}\command"):
            return True
    except OSError:
        return False


def metti(avvio: list[str], icona: str = "", base: str = BASE):
    """avvio = come lanciare il programma (l'exe, o python + script)."""
    import winreg
    for voce, segnaposto in zip(VOCI, ("%1", "%V")):
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, rf"{base}\{voce}") as k:
            winreg.SetValueEx(k, None, 0, winreg.REG_SZ, testo())
            if icona:
                winreg.SetValueEx(k, "Icon", 0, winreg.REG_SZ, icona)
        with winreg.CreateKey(winreg.HKEY_CURRENT_USER, rf"{base}\{voce}\command") as k:
            winreg.SetValueEx(k, None, 0, winreg.REG_SZ, comando(avvio, segnaposto))


def aggiorna_testo(base: str = BASE) -> bool:
    """Se la voce c'e' ed e' scritta in un'altra lingua, la riscrive. True se ha cambiato qualcosa."""
    if not attivo(base):
        return False
    import winreg
    cambiato = False
    for voce in VOCI:
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, rf"{base}\{voce}", 0,
                                winreg.KEY_READ | winreg.KEY_SET_VALUE) as k:
                if winreg.QueryValueEx(k, None)[0] != testo():
                    winreg.SetValueEx(k, None, 0, winreg.REG_SZ, testo())
                    cambiato = True
        except FileNotFoundError:
            pass
    return cambiato


def togli(base: str = BASE):
    import winreg
    for voce in VOCI:
        for chiave in (rf"{base}\{voce}\command", rf"{base}\{voce}"):
            try:
                winreg.DeleteKey(winreg.HKEY_CURRENT_USER, chiave)
            except FileNotFoundError:
                pass
