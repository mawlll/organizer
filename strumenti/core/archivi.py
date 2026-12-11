# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Archivi in blocco: estrae ogni archivio in una cartella col suo nome, oppure chiude ogni
cartella in uno zip. zip e tar con la libreria standard; 7z e rar con 7-Zip, se installato.

Un archivio e' un file scritto da altri, quindi:
- prima si controlla (integrita', nomi, peso dichiarato), poi si estrae;
- nessun file esce dalla cartella di destinazione (percorsi assoluti, «..», collegamenti: rifiutati
  o saltati);
- il peso estratto ha un tetto: lo spazio libero del disco e quello che l'archivio dichiara;
- si estrae in una cartella provvisoria, che prende il nome vero solo a lavoro finito;
- l'originale va nel Cestino solo se richiesto e solo se tutto e' riuscito."""
import lzma
import os
import shutil
import subprocess
import tarfile
import uuid
import zipfile
import zlib
from pathlib import Path, PurePosixPath

from . import sicuro
from .sicuro import cammina, tutti
from .lingua import T

ZIP = (".zip", ".cbz")
TAR = (".tar", ".tar.gz", ".tgz", ".tar.bz2", ".tbz2", ".tar.xz", ".txz")
SETTE = (".7z", ".rar", ".cbr")
BLOCCO = 1024 * 1024
MARGINE = 200 * 1024 * 1024                        # spazio che resta libero sul disco dopo l'estrazione
SENZA_FINESTRA = 0x08000000 if os.name == "nt" else 0
NOMI_WINDOWS = os.name == "nt"                     # su Linux «a:b» e' un nome valido, su Windows no


class ArchivioRifiutato(OSError):
    """L'archivio non si estrae: rovinato, con password, pericoloso o troppo grande."""


def sette_zip() -> str | None:
    """Percorso di 7-Zip (7z, 7zz, 7za) se c'e'."""
    for nome in ("7z", "7zz", "7za"):
        p = shutil.which(nome)
        if p:
            return p
    if os.name == "nt":
        for var in ("ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"):
            base = os.environ.get(var)
            if base and (Path(base) / "7-Zip" / "7z.exe").is_file():
                return str(Path(base) / "7-Zip" / "7z.exe")
    return None


def tipo(p: Path) -> str | None:
    """"zip", "tar", "7z" oppure None se non e' un archivio che conosciamo."""
    n = p.name.lower()
    if n.endswith(ZIP):
        return "zip"
    if n.endswith(TAR):
        return "tar"
    if n.endswith(SETTE):
        return "7z"
    return None


def nome_cartella(p: Path) -> str:
    """Il nome dell'archivio senza estensione: «foto.tar.gz» = «foto»."""
    n = p.name
    for e in sorted(ZIP + TAR + SETTE, key=len, reverse=True):
        if n.lower().endswith(e):
            return n[:-len(e)] or n
    return p.stem


def trova(cartella, sottocartelle=True) -> list[Path]:
    return sorted(p for p in tutti(Path(cartella), sottocartelle) if tipo(p))


def _parti(nome: str) -> tuple[str, ...]:
    """Le parti di un percorso dentro l'archivio; alza se porta fuori dalla destinazione o se
    Windows non accetta il nome."""
    pulito = nome.replace("\\", "/")
    if not pulito.strip("/") or pulito.startswith("/") or (len(pulito) > 1 and pulito[1] == ":"):
        raise ArchivioRifiutato(T("percorso non ammesso nell'archivio: {0!r}").format(nome))
    parti = tuple(x for x in PurePosixPath(pulito).parts if x not in ("", "."))
    for x in parti:
        if x == "..":
            raise ArchivioRifiutato(T("percorso che esce dalla cartella: {0!r}").format(nome))
        motivo = sicuro.problema_nome(x) if NOMI_WINDOWS else (T("carattere non ammesso") if chr(0) in x else None)
        if motivo:
            raise ArchivioRifiutato(T("nome non valido nell'archivio ({0}): {1!r}").format(motivo, nome))
    if not parti:
        raise ArchivioRifiutato(T("percorso non ammesso nell'archivio: {0!r}").format(nome))
    return parti


def _tetto(dichiarato: int, cartella: Path) -> int:
    """Byte che l'estrazione puo' scrivere: quanto dichiara l'archivio, se il disco li regge."""
    libero = shutil.disk_usage(cartella).free
    if dichiarato + MARGINE > libero:
        raise ArchivioRifiutato(T("non c'e' spazio: servono {0} MB, liberi {1} MB").format(dichiarato // BLOCCO, libero // BLOCCO))
    return dichiarato


def _sette(args, timeout=None):
    exe = sette_zip()
    if not exe:
        raise ArchivioRifiutato(T("serve 7-Zip (winget install 7zip.7zip)"))
    # stdin chiuso: un archivio con password non resta ad aspettare la tastiera
    return subprocess.run([exe, *args], capture_output=True, text=True, errors="replace",
                          stdin=subprocess.DEVNULL, timeout=timeout, creationflags=SENZA_FINESTRA)


def _elenco_sette(p: Path) -> list[tuple[str, int, bool]]:
    r = _sette(["l", "-slt", "-ba", "-sccUTF-8", "--", str(p)], timeout=600)
    if r.returncode != 0:
        raise ArchivioRifiutato(T("non si legge: rovinato o con password"))
    voci, nome, peso, cartella = [], None, 0, False

    def chiudi():
        if nome is not None:
            voci.append((nome, peso, cartella))
    for riga in r.stdout.splitlines():
        chiave, _, valore = riga.partition(" = ")
        if chiave == "Path":
            chiudi()
            nome, peso, cartella = valore, 0, False
        elif chiave == "Size" and valore.isdigit():
            peso = int(valore)
        elif chiave in ("Folder", "Attributes") and (valore == "+" or valore.startswith("D")):
            cartella = True
    chiudi()
    return voci


def controlla(p) -> dict:
    """{"tipo", "file", "byte"} dell'archivio; alza ArchivioRifiutato se non si puo' estrarre.
    Non scrive niente."""
    p = Path(p)
    t = tipo(p)
    try:
        if t == "zip":
            with zipfile.ZipFile(p) as z:
                voci = [i for i in z.infolist() if not i.is_dir()]
                if any(i.flag_bits & 0x1 for i in voci):
                    raise ArchivioRifiutato(T("archivio con password"))
                for i in voci:
                    _parti(i.filename)
                rotto = z.testzip()
                if rotto:
                    raise ArchivioRifiutato(T("rovinato: {0}").format(rotto))
                return {"tipo": t, "file": len(voci), "byte": sum(i.file_size for i in voci)}
        if t == "tar":
            n = peso = 0
            with tarfile.open(p) as tf:
                for m in tf:
                    if m.isreg():
                        _parti(m.name)
                        n, peso = n + 1, peso + m.size
            return {"tipo": t, "file": n, "byte": peso}
        if t == "7z":
            voci = [v for v in _elenco_sette(p) if not v[2]]
            for nome, _peso, _c in voci:
                _parti(nome)
            if _sette(["t", "-y", "-bso0", "-bsp0", "--", str(p)]).returncode != 0:
                raise ArchivioRifiutato(T("rovinato o con password"))
            return {"tipo": t, "file": len(voci), "byte": sum(v[1] for v in voci)}
    except ArchivioRifiutato:
        raise
    except (zipfile.BadZipFile, tarfile.TarError, EOFError, NotImplementedError, RuntimeError,
            subprocess.TimeoutExpired, ValueError, zlib.error, lzma.LZMAError) as e:
        raise ArchivioRifiutato(T("rovinato o non leggibile: {0}").format(e)) from e
    raise ArchivioRifiutato(T("non e' un archivio che so aprire"))


def _scrivi(sorgente, dest: Path, resto: list, annulla_evento):
    """Copia un file dell'archivio; `resto[0]` = byte ancora permessi (un archivio puo' mentire
    sul peso: si conta quello che esce davvero)."""
    dest.parent.mkdir(parents=True, exist_ok=True)
    with open(dest, "xb") as f:                    # x = mai sopra un file che c'e' gia'
        while True:
            if annulla_evento is not None and annulla_evento.is_set():
                raise InterruptedError
            pezzo = sorgente.read(BLOCCO)
            if not pezzo:
                break
            resto[0] -= len(pezzo)
            if resto[0] < 0:
                raise ArchivioRifiutato(T("l'archivio contiene piu' dati di quanti ne dichiara"))
            f.write(pezzo)


def _dentro(radice: Path, parti) -> Path:
    dest = radice.joinpath(*parti)
    if os.path.commonpath([os.path.abspath(radice), os.path.abspath(dest)]) != os.path.abspath(radice):
        raise ArchivioRifiutato(T("percorso che esce dalla cartella: {0}").format('/'.join(parti)))
    return dest


def _togli_albero(c: Path):
    """Toglie una cartella provvisoria creata da noi (mai file dell'utente)."""
    def riprova(funzione, percorso, _e):
        os.chmod(percorso, 0o700)
        funzione(percorso)
    shutil.rmtree(c, onerror=riprova)


def estrai(p, annulla_evento=None) -> tuple[Path, int]:
    """Estrae `p` in una cartella nuova accanto, col suo nome («foto.zip» = «foto», poi «foto (2)»).
    Ritorna (cartella, file estratti). Collegamenti e voci speciali dentro l'archivio: saltati."""
    p = Path(p)
    info = controlla(p)
    resto = [_tetto(info["byte"], p.parent)]
    tmp = p.parent / f".orgtmp_{uuid.uuid4().hex[:10]}"
    tmp.mkdir()
    n = 0
    try:
        if info["tipo"] == "zip":
            with zipfile.ZipFile(p) as z:
                for i in z.infolist():
                    if i.is_dir() or (i.external_attr >> 16) & 0o170000 == 0o120000:   # cartella o link
                        continue
                    with z.open(i) as sorgente:
                        _scrivi(sorgente, _dentro(tmp, _parti(i.filename)), resto, annulla_evento)
                    n += 1
        elif info["tipo"] == "tar":
            with tarfile.open(p) as tf:
                for m in tf:
                    if not m.isreg():                # cartelle (create quando servono), link, dispositivi
                        continue
                    sorgente = tf.extractfile(m)
                    if sorgente is None:
                        continue
                    with sorgente:
                        _scrivi(sorgente, _dentro(tmp, _parti(m.name)), resto, annulla_evento)
                    n += 1
        else:
            r = _sette(["x", "-y", "-bso0", "-bsp0", f"-o{tmp}", "--", str(p)])
            if r.returncode != 0:
                raise ArchivioRifiutato(T("estrazione non riuscita: rovinato o con password"))
            n = _ripulisci_sette(tmp, resto)
        if annulla_evento is not None and annulla_evento.is_set():
            raise InterruptedError
        while True:
            finale = sicuro.nome_libero(p.parent / nome_cartella(p))
            try:
                sicuro.rinomina_esclusiva(tmp, finale)
                return finale, n
            except FileExistsError:
                continue
    finally:
        if tmp.exists():
            _togli_albero(tmp)


def _ripulisci_sette(tmp: Path, resto: list) -> int:
    """Dopo 7-Zip: via i collegamenti (potrebbero puntare fuori), conta file e peso veri."""
    n = 0
    for root, dirs, files in os.walk(tmp):
        for nome in list(dirs) + files:
            q = os.path.join(root, nome)
            if sicuro.collegamento(q):
                if nome in dirs:
                    dirs.remove(nome)
                try:
                    os.unlink(q)
                except OSError:
                    os.rmdir(q)                      # giunzione di Windows
            elif nome in files:
                n += 1
                resto[0] -= os.path.getsize(q)
    if resto[0] < 0:
        raise ArchivioRifiutato(T("l'archivio contiene piu' dati di quanti ne dichiara"))
    return n


def comprimi(cartella, annulla_evento=None) -> tuple[Path, int]:
    """Chiude una cartella in «nome.zip» accanto (mai sopra uno zip che c'e' gia'), poi lo rilegge
    per controllo. Ritorna (zip, file dentro). Collegamenti: non seguiti e non inclusi."""
    c = Path(cartella)
    if not c.is_dir() or sicuro.collegamento(c):
        raise OSError(T("non e' una cartella: {0}").format(c))
    saltati = []
    tmp = c.parent / f".orgtmp_{uuid.uuid4().hex[:10]}.zip"
    n = 0
    try:
        # strict_timestamps=False: un file con la data prima del 1980 entra lo stesso (data 1980)
        with zipfile.ZipFile(tmp, "x", zipfile.ZIP_DEFLATED, allowZip64=True, strict_timestamps=False) as z:
            for root, dirs, files, link in cammina(c, errori=saltati):
                if link:
                    saltati.extend(link)
                rel = Path(root).relative_to(c)
                if not files and not dirs and not link and Path(root) != c:
                    z.writestr(rel.as_posix() + "/", "")       # cartella vuota: resta nell'archivio
                for f in files:
                    if annulla_evento is not None and annulla_evento.is_set():
                        raise InterruptedError
                    z.write(Path(root) / f, (rel / f).as_posix())
                    n += 1
        if saltati:
            raise OSError(T("{0} elementi non letti o collegamenti: archivio non completo, non creato").format(len(saltati)))
        with zipfile.ZipFile(tmp) as z:
            if z.testzip() or sum(1 for i in z.infolist() if not i.is_dir()) != n:
                raise OSError(T("lo zip appena scritto non supera il controllo"))
        while True:
            finale = sicuro.nome_libero(c.parent / (c.name + ".zip"))
            try:
                sicuro.rinomina_esclusiva(tmp, finale)
                return finale, n
            except FileExistsError:
                continue
    finally:
        if tmp.exists():
            sicuro._togli_nostro(tmp)


def esegui(voci, modo="estrai", cestina=False, annulla_evento=None, avanzamento=None) -> dict:
    """voci = archivi (modo «estrai») o cartelle (modo «comprimi»). {"fatti": [(origine, risultato,
    file)], "errori": [testo], "cestinati": n}. L'originale va nel Cestino solo se `cestina` e solo
    dopo un risultato riuscito."""
    fatti, errori, cestinati = [], [], 0
    with sicuro.giro_cestino(T("archivi: comprimi") if modo == "comprimi" else T("archivi: estrai")):
        for i, p in enumerate(voci):
            if annulla_evento is not None and annulla_evento.is_set():
                break
            p = Path(p)
            try:
                risultato, n = (estrai if modo == "estrai" else comprimi)(p, annulla_evento)
            except InterruptedError:
                break
            except Exception as e:
                errori.append(f"{p.name}: {e}")
            else:
                fatti.append((p, risultato, n))
                if cestina:
                    try:
                        sicuro.cestino(p)
                        cestinati += 1
                    except Exception as e:
                        errori.append(T("{0}: fatto, ma l'originale non e' andato nel Cestino: {1}").format(p.name, e))
            if avanzamento:
                avanzamento(i + 1, len(voci))
    return {"fatti": fatti, "errori": errori, "cestinati": cestinati}
