# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Compila Organizer in un solo exe: rilascio/Organizer-<VERSIONE>.exe (+ .sha256).
Prima i collaudi, due volte di fila: se non sono verdi non compila.
ORGANIZER_FORME=file,cartella compila anche la forma «a cartella» in rilascio/cartella/Organizer/
(programma + librerie accanto): e' quella che finisce nell'installatore Windows e nell'AppImage.
macOS: sempre e solo rilascio/mac/Organizer.app (forma a cartella); il .dmg lo fa mac/crea_dmg.sh.
ORGANIZER_ICNS = icona .icns dell'app (la prepara mac/crea_dmg.sh da linux/icona.png).
Avvio: .venv\\Scripts\\python.exe build.py
"""
import hashlib
import os
import re
import subprocess
import sys
from pathlib import Path

QUI = Path(__file__).resolve().parent
RADICE = QUI.parent
RILASCIO = Path(os.environ.get("ORGANIZER_RILASCIO") or RADICE / "rilascio")
WINDOWS = os.name == "nt"
MAC = sys.platform == "darwin"


def versione() -> str:
    m = re.search(r'^VERSIONE = "(\d+)\.(\d+)\.(\d+)"', (QUI / "organizer_file.pyw").read_text(encoding="utf-8"), re.M)
    if not m:
        sys.exit("VERSIONE non trovata in organizer_file.pyw")
    return ".".join(m.groups())


def scrivi_risorsa_versione(v: str) -> Path:
    n = ", ".join(v.split(".")) + ", 0"
    f = QUI / "build" / "versione.txt"
    f.parent.mkdir(exist_ok=True)
    f.write_text(f"""VSVersionInfo(
  ffi=FixedFileInfo(filevers=({n}), prodvers=({n}), mask=0x3f, flags=0x0, OS=0x40004, fileType=0x1, subtype=0x0, date=(0, 0)),
  kids=[StringFileInfo([StringTable('041004B0', [
    StringStruct('FileDescription', 'Organizer - programmi e strumenti file'),
    StringStruct('FileVersion', '{v}'),
    StringStruct('ProductName', 'Organizer'),
    StringStruct('ProductVersion', '{v}'),
    StringStruct('OriginalFilename', 'Organizer-{v}.exe')])]),
    VarFileInfo([VarStruct('Translation', [0x0410, 1200])])]
)
""", encoding="utf-8")
    return f


def allinea_ps1(v: str) -> None:
    """La riga $versione di organizer.ps1 segue VERSIONE (byte intatti: BOM e a-capo restano)."""
    f = QUI.parent / "organizer.ps1"
    b = f.read_bytes()
    nuovo = re.sub(rb"^\$versione = '[^']*'", f"$versione = '{v}'".encode(), b, count=1, flags=re.M)
    if nuovo == b and f"$versione = '{v}'".encode() not in b:
        sys.exit("riga $versione non trovata in organizer.ps1")
    if nuovo != b:
        f.write_bytes(nuovo)


# Librerie che restano al sistema: la fontconfig di Ubuntu 22.04 dentro il binario non capisce la
# configurazione dei sistemi piu' nuovi (Arch: centinaia di "Fontconfig error"). Ogni desktop le ha.
DAL_SISTEMA = ("libfontconfig", "libfreetype")


def compila_linux(cmd: list, lavoro: Path, nome: str) -> None:
    """Spec da PyInstaller, tolte le librerie DAL_SISTEMA, poi compilazione dallo spec."""
    spec_opz, resto, args = [], [], cmd[3:]        # cmd = [python, -m, PyInstaller, ...]
    i = 0
    while i < len(args):
        a = args[i]
        if a == "--noconfirm":                     # opzioni della sola compilazione, non dello spec
            resto.append(a)
            i += 1
        elif a in ("--distpath", "--workpath", "--log-level"):
            resto += [a, args[i + 1]]
            i += 2
        else:
            spec_opz.append(a)
            i += 1
    subprocess.run([sys.executable, "-m", "PyInstaller.utils.cliutils.makespec", *spec_opz,
                    str(QUI / "organizer_file.pyw")], check=True, cwd=QUI)
    spec = lavoro / f"{nome}.spec"
    testo = spec.read_text(encoding="utf-8")
    filtro = (f"a.binaries = [b for b in a.binaries if not b[0].split('/')[-1].startswith({DAL_SISTEMA!r})]"
              + chr(10) + "pyz = PYZ(")
    if "pyz = PYZ(" not in testo:
        sys.exit("spec di PyInstaller inatteso: manca 'pyz = PYZ('")
    spec.write_text(testo.replace("pyz = PYZ(", filtro, 1), encoding="utf-8")
    subprocess.run([sys.executable, "-m", "PyInstaller", *resto, str(spec)], check=True, cwd=QUI)


def main():
    v = versione()
    allinea_ps1(v)
    # i collaudi leggono i testi in italiano e non vanno in rete, qualunque sia la lingua del sistema
    ambiente = dict(os.environ, ORGANIZER_LINGUA="it", ORGANIZER_SENZA_RETE="1")
    for giro in (1, 2):
        r = subprocess.run([sys.executable, "-m", "unittest", "discover", "-s", "tests"], cwd=QUI, env=ambiente)
        if r.returncode:
            sys.exit(f"collaudi rossi (giro {giro}): niente exe")
    # Windows: Organizer-<v>.exe; Linux (nel container di linux/build_linux.ps1): Organizer-<v>-linux-x86_64
    nome = f"Organizer-{v}" if WINDOWS else f"Organizer-{v}-linux-x86_64"
    lavoro = QUI / "build" if WINDOWS or MAC else Path("/tmp/organizer-build")
    dati = [RADICE / "programmi.json", RADICE / "programmi_linux.json", RADICE / "LICENSE"]
    if WINDOWS:
        dati.append(RADICE / "organizer.ps1")
    else:
        dati.append(RADICE / "linux" / "icona.png")
    forme = [f.strip() for f in os.environ.get("ORGANIZER_FORME", "file").split(",") if f.strip()]
    if MAC:
        forme = ["app"]                                   # sul Mac si distribuisce solo l'app (nel .dmg)
    if not forme or set(forme) - {"file", "cartella", "app"}:
        sys.exit("ORGANIZER_FORME: file, cartella o tutte e due separate da virgola")
    opzioni = []
    for f in dati:
        opzioni += ["--add-data", f"{f}{os.pathsep}."]
    sys.path.insert(0, str(QUI))
    from core import lingua
    for codice in lingua.LINGUE:                            # i cataloghi delle lingue, tutti o niente exe
        if codice == "it":
            continue
        catalogo = QUI / "lingue" / f"{codice}.json"
        if not catalogo.exists():
            sys.exit(f"manca il catalogo lingue/{codice}.json: niente exe")
        opzioni += ["--add-data", f"{catalogo}{os.pathsep}lingue"]
    opzioni += ["--hidden-import", "PIL._tkinter_finder"]       # ImageTk: senza, su Linux "PyImagingPhoto" non c'e'
    opzioni += ["--collect-all", "tkinterdnd2"]                 # trascinare una cartella: porta con se' tkdnd
    opzioni += ["--collect-all", "pillow_heif"]                 # foto HEIC degli iPhone (scheda Immagini)
    if WINDOWS:
        opzioni += ["--version-file", str(scrivi_risorsa_versione(v))]
    if MAC:
        opzioni += ["--osx-bundle-identifier", "space.multiutility.organizer"]
        if os.environ.get("ORGANIZER_ICNS"):
            opzioni += ["--icon", os.environ["ORGANIZER_ICNS"]]

    def compila(forma: str, nome_: str, dove: Path, lavoro_: Path) -> None:
        cmd = [sys.executable, "-m", "PyInstaller", "--noconfirm", forma, "--windowed", "--name", nome_,
               "--distpath", str(dove), "--workpath", str(lavoro_), "--specpath", str(lavoro_), "--log-level", "WARN",
               *opzioni]
        if WINDOWS or MAC:
            subprocess.run(cmd + [str(QUI / "organizer_file.pyw")], check=True, cwd=QUI)
        else:
            compila_linux(cmd, lavoro_, nome_)

    if "file" in forme:
        compila("--onefile", nome, RILASCIO, lavoro)
        exe = RILASCIO / (f"{nome}.exe" if WINDOWS else nome)
        h = hashlib.sha256(exe.read_bytes()).hexdigest()
        (RILASCIO / f"{exe.name}.sha256").write_text(f"{h}  {exe.name}\n", encoding="ascii")
        print(f"\n{exe}  {exe.stat().st_size / 1048576:.1f} MB\nSHA-256 {h}")
    if "app" in forme:
        compila("--onedir", "Organizer", RILASCIO / "mac", lavoro / "mac")
        print(f"\n{RILASCIO / 'mac' / 'Organizer.app'}  (versione {v})")
    if "cartella" in forme:
        # nome fisso «Organizer»: l'installatore e l'AppImage ci mettono la versione nel loro nome
        compila("--onedir", "Organizer", RILASCIO / "cartella", lavoro / "cartella")
        print(f"\n{RILASCIO / 'cartella' / 'Organizer'}  (forma a cartella, versione {v})")


if __name__ == "__main__":
    main()
