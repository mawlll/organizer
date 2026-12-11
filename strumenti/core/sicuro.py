# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Operazioni sicure sui file: cestino (mai cancellazione definitiva), nomi liberi (mai
sovrascrivere), registro delle mosse per poterle annullare.
"""
import contextlib
import ctypes
import errno
import json
import os
import shutil
import stat
import sys
import threading
import time
import uuid
from ctypes import wintypes
from pathlib import Path
from .lingua import T

MAC = sys.platform == "darwin"
# file che il sistema crea da solo in ogni cartella: mai doppioni, mai differenze fra cartelle
DI_SISTEMA = {".ds_store", "thumbs.db", "desktop.ini", ".localized"}


def di_sistema(nome: str) -> bool:
    """True per i file di servizio di Finder ed Esplora risorse (.DS_Store, ._nome sui dischi
    non Apple, Thumbs.db, desktop.ini): non sono dati dell'utente."""
    return nome.lower() in DI_SISTEMA or nome.startswith("._")


CARATTERI_VIETATI = set('<>:"/\\|?*') | {chr(i) for i in range(32)}
NOMI_RISERVATI = {"CON", "PRN", "AUX", "NUL", *(f"COM{i}" for i in range(1, 10)),
                  *(f"LPT{i}" for i in range(1, 10))}


def cartella_dati() -> Path:
    if MAC:                                        # macOS: ~/Library/Application Support/organizer
        radice = str(Path.home() / "Library" / "Application Support")
    elif os.name == "nt":
        radice = os.environ.get("LOCALAPPDATA") or str(Path.home())
    else:                                          # Linux: ~/.local/share/organizer
        radice = os.environ.get("XDG_DATA_HOME") or str(Path.home() / ".local" / "share")
    base = os.environ.get("ORGANIZER_DATI") or os.path.join(radice, "organizer")
    p = Path(base)
    (p / "registro").mkdir(parents=True, exist_ok=True)
    return p


# --- nomi ------------------------------------------------------------------------

def problema_nome(nome: str) -> str | None:
    """None se il nome va bene su Windows, altrimenti il motivo."""
    if not nome or nome in (".", ".."):
        return T("nome vuoto")
    if any(c in CARATTERI_VIETATI for c in nome):
        return T("carattere non ammesso")
    if nome[-1] in " .":
        return T("finisce con spazio o punto")
    if nome.split(".")[0].upper().rstrip() in NOMI_RISERVATI:
        return T("nome riservato di Windows")
    if len(nome) > 240:
        return T("nome troppo lungo")
    return None


# --- camminare nelle cartelle senza uscirne --------------------------------------------

# nomi trovati (e saltati) che Windows non sa toccare: chi mostra il risultato li annuncia e svuota
NOMI_STORTI: set = set()


def nome_storto(nome: str) -> bool:
    """Su Windows un nome che finisce con punto o spazio (creato da Linux, WSL, rete) e' un altro
    file per scandir ma lo STESSO di quello senza punto per ogni altra funzione: cestinare
    `a.` mandava al Cestino `a`. Questi nomi non entrano mai nei piani."""
    return os.name == "nt" and bool(nome) and nome[-1] in " ."


def percorso_storto(p) -> bool:
    """Come nome_storto, ma guarda anche le cartelle sopra: Windows toglie il punto finale da
    OGNI pezzo del percorso, quindi `dir.\\x.txt` diventerebbe `dir\\x.txt`, un altro file."""
    pezzi = str(p).replace("/", "\\").split("\\")
    return any(nome_storto(x) for x in pezzi if x not in ("", ".", ".."))


def annuncia_storti() -> str:
    """Testo per l'utente sui nomi saltati dall'ultimo lavoro (vuoto se nessuno), e azzera."""
    n = len(NOMI_STORTI)
    NOMI_STORTI.clear()
    if not n:
        return ""
    if n == 1:
        return T("1 nome con punto o spazio in fondo saltato: Windows non lo gestisce. "
                 "Si sistema dalla sezione «Nomi problematici».")
    return T("{0} nomi con punto o spazio in fondo saltati: Windows non li gestisce. "
             "Si sistemano dalla sezione «Nomi problematici».").format(n)

_GIUNZIONE = 0xA0000003                            # IO_REPARSE_TAG_MOUNT_POINT (mklink /J, dischi montati)


def collegamento(p) -> bool:
    """True per collegamenti simbolici e giunzioni NTFS: portano altrove (fuori dalla cartella
    scelta, o dentro se stessa all'infinito) e lo stesso file sembrerebbe un suo doppione.
    I file di OneDrive "solo online" hanno anche loro un reparse point ma non sono collegamenti."""
    try:
        st = os.lstat(p)
    except OSError:
        return False
    return stat.S_ISLNK(st.st_mode) or getattr(st, "st_reparse_tag", 0) == _GIUNZIONE


def tutti(radice, sottocartelle=True, errori: list | None = None):
    """Come rglob("*") (o iterdir) ma senza mai entrare in collegamenti e giunzioni, che non
    vengono nemmeno restituiti. Cartelle illeggibili: annotate in `errori` se data."""
    pila = [Path(radice)]
    while pila:
        d = pila.pop()
        try:
            voci = sorted(os.scandir(d), key=lambda v: v.name)
        except OSError:
            if errori is not None:
                errori.append(str(d))
            continue
        for v in voci:
            p = Path(v.path)
            if nome_storto(v.name):
                NOMI_STORTI.add(v.path)
                if errori is not None:
                    errori.append(v.path)
                continue
            if collegamento(p):
                continue
            yield p
            if sottocartelle and v.is_dir(follow_symlinks=False):
                pila.append(p)


def cammina(radice, dal_fondo=False, errori: list | None = None):
    """Come os.walk ma senza entrare in collegamenti e giunzioni: (cartella, sottocartelle,
    file, collegamenti). I collegamenti si contano a parte: una cartella che ne contiene
    uno non e' vuota. Cartelle illeggibili annotate in `errori`."""
    out = []

    def errore(e):
        if errori is not None:
            errori.append(getattr(e, "filename", None) or str(e))

    for root, dirs, files in os.walk(radice, topdown=True, onerror=errore):
        storti = [n for n in dirs + files if nome_storto(n)]
        NOMI_STORTI.update(os.path.join(root, n) for n in storti)
        # contati come collegamenti: mai toccati, e la cartella che li contiene non e' vuota
        link = [d for d in dirs if collegamento(os.path.join(root, d))] + \
               [f for f in files if collegamento(os.path.join(root, f))] + storti
        dirs[:] = [d for d in dirs if d not in link]
        files = [f for f in files if f not in link]
        if dal_fondo:
            out.append((root, list(dirs), files, link))
        else:
            yield root, dirs, files, link
    if dal_fondo:
        yield from reversed(out)


def data_modifica(p):
    """Data di modifica, o None se il file ne ha una impossibile (archivi: anno 1601)."""
    from datetime import datetime
    try:
        return datetime.fromtimestamp(os.stat(p).st_mtime)
    except (OSError, OverflowError, ValueError):
        return None


def nome_libero(dest: Path, occupati: set | None = None) -> Path:
    """Primo nome libero: 'x.pdf', poi 'x (2).pdf', 'x (3).pdf'...
    `occupati` = percorsi già promessi nello stesso piano (minuscoli)."""
    occupati = occupati if occupati is not None else set()
    cand, n = dest, 2
    # lexists: anche un collegamento rotto occupa il nome (exists() lo darebbe per libero)
    while os.path.lexists(cand) or str(cand).lower() in occupati:
        cand = dest.with_name(f"{dest.stem} ({n}){dest.suffix}")
        n += 1
    occupati.add(str(cand).lower())
    return cand


# --- cestino ---------------------------------------------------------------------

class _SHFILEOPSTRUCTW(ctypes.Structure):
    _fields_ = [("hwnd", wintypes.HWND), ("wFunc", wintypes.UINT),
                ("pFrom", wintypes.LPCWSTR), ("pTo", wintypes.LPCWSTR),
                ("fFlags", ctypes.c_uint16), ("fAnyOperationsAborted", wintypes.BOOL),
                ("hNameMappings", ctypes.c_void_p), ("lpszProgressTitle", wintypes.LPCWSTR)]


def senza_cestino(percorso) -> bool:
    """True se il file sta su un disco dove Windows non ha il Cestino (rete, chiavette,
    schede): li' "cestinare" vorrebbe dire cancellare per sempre."""
    if os.name != "nt":
        return False                               # su Linux send2trash si rifiuta da solo
    radice = ctypes.create_unicode_buffer(32768)
    k = ctypes.windll.kernel32
    if not k.GetVolumePathNameW(os.path.abspath(percorso), radice, len(radice)):
        return True                                # non si sa: meglio non cancellare
    if k.GetDriveTypeW(radice.value) != 3:         # 3 = DRIVE_FIXED
        return True
    return _cestino_spento_o_piccolo(percorso, radice.value)


def _cestino_spento_o_piccolo(percorso, radice) -> bool:
    """Impostazioni del Cestino di quel disco (solo lettura): spento, o troppo piccolo per
    quello che si vuole cestinare."""
    import winreg
    volume = ctypes.create_unicode_buffer(80)
    if not ctypes.windll.kernel32.GetVolumeNameForVolumeMountPointW(radice, volume, len(volume)):
        return False                               # disco "subst" e simili: resta l'avviso di Windows
    guid = volume.value[volume.value.find("{"):volume.value.rfind("}") + 1]
    base = r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume" + "\\"
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, base + guid) as chiave:
            valori = dict(winreg.EnumValue(chiave, i)[:2] for i in range(winreg.QueryInfoKey(chiave)[1]))
    except OSError:
        return False                               # mai cambiate: Cestino acceso
    if valori.get("NukeOnDelete"):
        return True
    p = Path(percorso)
    byte = sum(f.stat().st_size for f in tutti(p) if f.is_file()) if p.is_dir() else p.stat().st_size
    return "MaxCapacity" in valori and byte > valori["MaxCapacity"] * 1024 * 1024


def _cestino_windows(percorso: str):
    if len(percorso) >= 259:                       # la funzione di Windows vuole il nome corto
        corto = ctypes.create_unicode_buffer(32768)
        lungo = ("\\\\?\\UNC" + percorso[1:]) if percorso.startswith("\\\\") else "\\\\?\\" + percorso
        if ctypes.windll.kernel32.GetShortPathNameW(lungo, corto, len(corto)):
            percorso = corto.value.replace("\\\\?\\UNC", "\\", 1).removeprefix("\\\\?\\")
        if len(percorso) >= 259:
            raise OSError(T("percorso troppo lungo per il Cestino"))
    op = _SHFILEOPSTRUCTW()
    op.wFunc = 3                                   # FO_DELETE
    op.pFrom = percorso + "\0\0"
    # ALLOWUNDO|NOCONFIRMATION|SILENT|NOERRORUI|WANTNUKEWARNING: l'ultimo fa chiedere a Windows
    # se il file finirebbe cancellato per sempre (Cestino spento, file troppo grande)
    op.fFlags = 0x40 | 0x10 | 0x04 | 0x400 | 0x4000
    r = ctypes.windll.shell32.SHFileOperationW(ctypes.byref(op))
    if r != 0 or op.fAnyOperationsAborted:
        raise OSError(T("cestino rifiutato (codice {0})").format(r))


_giro = threading.local()


@contextlib.contextmanager
def giro_cestino(descrizione=""):
    """Tutto cio' che nel blocco va al Cestino finisce in UN registro «cestino»: dalla scheda
    Registro lo si rimette dove era. Blocchi annidati = un giro solo."""
    esterno = getattr(_giro, "voci", None) is not None
    if not esterno:
        _giro.voci = []
    try:
        yield
    finally:
        if not esterno:
            voci, _giro.voci = _giro.voci, None
            if voci:
                try:
                    scrivi_registro_cestino(voci, descrizione)
                except OSError:
                    pass                                 # il registro e' una comodita': i file sono gia' al sicuro


def scrivi_registro_cestino(voci: list, descrizione: str = "") -> Path:
    f = cartella_dati() / "registro" / f"{time.strftime('%Y%m%d_%H%M%S')}_cestino_{uuid.uuid4().hex[:6]}.json"
    f.write_text(json.dumps({"quando": time.strftime("%Y-%m-%d %H:%M:%S"), "tipo": "cestino",
                             "descrizione": descrizione or T("{0} elementi").format(len(voci)), "annullato": False,
                             "voci": voci}, ensure_ascii=False, indent=1), encoding="utf-8")
    return f


def cestino(percorso, ripristinabile=True) -> None:
    """Sposta file o cartella nel Cestino. Mai os.remove sui file dell'utente.
    ORGANIZER_CESTINO_PROVA=<cartella>: i collaudi spostano li' invece che nel Cestino vero.
    ripristinabile=False: non va nel registro (il file e' stato sostituito sullo stesso percorso)."""
    p = Path(percorso)
    if percorso_storto(percorso):
        raise OSError(T("nome con punto o spazio in fondo, Windows lo confonderebbe con un altro: {0}").format(p))
    if not p.exists():
        raise FileNotFoundError(str(p))
    registra = ripristinabile and getattr(_giro, "voci", None) is not None
    try:
        voce = [os.path.abspath(p), -1 if p.is_dir() else p.stat().st_size, p.is_dir(), ""] if registra else None
    except OSError:
        voce = None
    _cestino(p, voce)
    if voce is not None:
        voce.append(time.time())                   # ora del cestino: al ripristino si sceglie la voce giusta
        _giro.voci.append(voce)


def _cestino(p: Path, voce) -> None:
    if senza_cestino(p):
        raise OSError(T("qui il Cestino non c'è (rete, chiavetta, Cestino spento o troppo piccolo): non cancello niente"))
    prova = os.environ.get("ORGANIZER_CESTINO_PROVA")
    if prova:
        Path(prova).mkdir(parents=True, exist_ok=True)
        dove = nome_libero(Path(prova) / p.name)
        shutil.move(str(p), str(dove))
        if voce is not None:
            voce[3] = str(dove)
        return
    if os.name == "nt":
        # abspath e non resolve(): un collegamento va al Cestino lui, non il file a cui punta
        _cestino_windows(os.path.abspath(p))
        return
    if MAC and _cestino_mac(os.path.abspath(p), voce):
        return
    try:
        from send2trash import send2trash
    except ImportError:
        raise OSError(T("cestino non disponibile: manca send2trash"))
    send2trash(str(p))


def _cestino_mac(percorso: str, voce) -> bool:
    """macOS: Cestino del Finder (NSFileManager). Si annota dove e' finito il file, cosi' il
    ripristino lo rimette a posto anche se il Finder l'ha rinominato. False = Foundation non
    c'e' (si passa a send2trash)."""
    try:
        from Foundation import NSFileManager, NSURL
    except ImportError:
        return False
    ok, dove, errore = NSFileManager.defaultManager().trashItemAtURL_resultingItemURL_error_(
        NSURL.fileURLWithPath_(percorso), None, None)
    if not ok:
        raise OSError(T("cestino rifiutato (codice {0})").format(errore.code() if errore is not None else "?"))
    if voce is not None and dove is not None:
        voce[3] = str(dove.path())
    return True


# --- spostamenti con registro ----------------------------------------------------

def rinomina_esclusiva(da, a) -> None:
    """Rinomina che non sovrascrive MAI: se `a` esiste alza FileExistsError.
    Windows: os.rename lo rifiuta da solo. Linux/macOS: os.rename sovrascriverebbe, quindi
    link + unlink (il link fallisce se `a` esiste); su dischi senza link (FAT/exFAT) controllo
    e rename."""
    da, a = Path(da), Path(a)
    if os.name == "nt":
        os.rename(da, a)
        return
    if da.is_dir():
        if a.exists():
            raise FileExistsError(str(a))
        os.rename(da, a)
        return
    try:
        os.link(da, a, follow_symlinks=False)
    except FileExistsError:
        raise
    except OSError:
        if os.path.lexists(a):
            raise FileExistsError(str(a))
        os.rename(da, a)
        return
    os.unlink(da)


def metti_senza_sovrascrivere(tmp, dest) -> Path:
    """Porta un file temporaneo al primo nome libero a partire da `dest`; ritorna il nome usato."""
    occupati = set()
    while True:
        finale = nome_libero(Path(dest), occupati)
        try:
            rinomina_esclusiva(tmp, finale)
            return finale
        except FileExistsError:
            continue                               # comparso nel frattempo: nome successivo


def sposta_file(da, a, copia=False) -> None:
    """Sposta (o copia) un file senza sovrascrivere e senza lasciare mezzi file: fra dischi
    diversi si copia in un temporaneo accanto alla destinazione, che prende il nome vero solo
    a copia finita; l'originale si toglie per ultimo."""
    da, a = Path(da), Path(a)
    if percorso_storto(da) or percorso_storto(a):
        raise OSError(T("nome con punto o spazio in fondo, Windows lo confonderebbe con un altro: {0}").format(da))
    if a.exists():
        raise FileExistsError(T("esiste già: {0}").format(a))
    if not copia and stesso_disco(da, a):
        try:
            rinomina_esclusiva(da, a)
            return
        except OSError as e:
            if e.errno != errno.EXDEV:
                raise
    if da.is_symlink():                            # si sposta il collegamento, non il bersaglio
        os.symlink(os.readlink(da), a)
    else:
        tmp = a.with_name(f".orgtmp_{uuid.uuid4().hex[:10]}{a.suffix}")
        try:
            shutil.copy2(da, tmp)
            _sul_disco(tmp)                        # prima di togliere l'originale
            if tmp.stat().st_size != da.stat().st_size:
                raise OSError(T("copia incompleta"))
            rinomina_esclusiva(tmp, a)
        finally:
            if tmp.exists():
                _togli_nostro(tmp)
    if copia:
        return
    modo = None
    try:
        if os.name == "nt":                        # solo Windows rifiuta di cancellare un «sola lettura»
            m = stat.S_IMODE(os.lstat(da).st_mode)
            if not m & stat.S_IWRITE:
                os.chmod(da, m | stat.S_IWRITE)
                modo = m
        os.unlink(da)
    except OSError:
        if modo is not None:                       # non cancellato: torna in sola lettura com'era
            try:
                os.chmod(da, modo)
            except OSError:
                pass
        _togli_nostro(a)                           # l'originale resta: niente doppioni
        raise


def _sul_disco(p: Path):
    """fsync anche di una copia in sola lettura (copy2 le ha dato il modo dell'originale)."""
    modo = stat.S_IMODE(os.stat(p).st_mode)
    os.chmod(p, modo | stat.S_IWRITE)
    try:
        with open(p, "rb+") as f:
            os.fsync(f.fileno())
    finally:
        os.chmod(p, modo)


def _togli_nostro(p: Path):
    """Cancella una copia fatta da noi (copy2 le ha dato anche il "sola lettura")."""
    if not p.is_symlink():
        os.chmod(p, stat.S_IWRITE | stat.S_IREAD)
    os.unlink(p)


def scrivi_registro(tipo: str, mosse: list, descrizione: str = "") -> Path | None:
    """mosse = [(da, a), ...] già eseguite. Serve per l'annullamento."""
    if not mosse:
        return None
    f = cartella_dati() / "registro" / f"{time.strftime('%Y%m%d_%H%M%S')}_{tipo}_{uuid.uuid4().hex[:6]}.json"
    f.write_text(json.dumps({"quando": time.strftime("%Y-%m-%d %H:%M:%S"), "tipo": tipo,
                             "descrizione": descrizione, "annullato": False,
                             "mosse": [[str(a), str(b)] for a, b in mosse]},
                            ensure_ascii=False, indent=1), encoding="utf-8")
    return f


def elenco_registri() -> list[dict]:
    out = []
    for f in sorted((cartella_dati() / "registro").glob("*.json"), reverse=True):
        try:
            d = json.loads(f.read_text(encoding="utf-8"))
            d["file"] = str(f)
            out.append(d)
        except (OSError, ValueError):
            continue
    return out


def stesso_disco(a, b) -> bool:
    """True se `b` (anche non ancora esistente) sta sullo stesso disco di `a`: li' basta rinominare."""
    try:
        su = Path(b)
        while not su.exists() and su.parent != su:
            su = su.parent
        return os.stat(a, follow_symlinks=False).st_dev == os.stat(su).st_dev
    except OSError:
        return False


class RipristinoIncompleto(OSError):
    """Un'operazione è fallita e non tutti i file sono tornati al loro nome: quelli rimasti
    sono in un registro di recupero, annullabile dalla scheda Registro."""


def sposta_a_due_fasi(mosse: list[tuple[Path, Path]], annulla_evento=None, avanzamento=None):
    """Esegue (da, a) passando da nomi temporanei: scambi (a->b, b->a) e cambi di sole
    maiuscole funzionano. Se qualcosa fallisce torna tutto com'era e rilancia l'errore; se
    anche il ritorno fallisce per qualche file, scrive un registro di recupero e alza
    RipristinoIncompleto. Ritorna le mosse fatte."""
    temporanei, fatti = [], []                     # (da, tmp, a)
    try:
        for i, (da, a) in enumerate(mosse):
            if annulla_evento is not None and annulla_evento.is_set():
                raise InterruptedError(T("fermato dall'utente"))
            tmp = da.with_name(f".orgtmp_{uuid.uuid4().hex[:10]}{da.suffix}")
            rinomina_esclusiva(da, tmp)
            temporanei.append((da, tmp, a))
            if avanzamento:
                avanzamento(i + 1, len(mosse) * 2)
        for j, (da, tmp, a) in enumerate(temporanei):
            a.parent.mkdir(parents=True, exist_ok=True)
            rinomina_esclusiva(tmp, a)
            fatti.append((da, tmp, a))
            if avanzamento:
                avanzamento(len(mosse) + j + 1, len(mosse) * 2)
        return [(da, a) for da, _, a in temporanei]
    except BaseException as errore:
        rimasti = []                               # (dove si trova ora, nome originale)
        for da, tmp, a in reversed(fatti):
            try:
                rinomina_esclusiva(a, tmp)
            except OSError:
                rimasti.append((a, da))
        fatti_set = {t for _, t, _ in fatti}
        for da, tmp, _ in reversed(temporanei):
            if tmp in fatti_set and any(r[1] == da for r in rimasti):
                continue
            try:
                rinomina_esclusiva(tmp, da)
            except OSError:
                rimasti.append((tmp, da))
        if rimasti:
            reg = scrivi_registro("recupero", [(orig, ora) for ora, orig in rimasti],
                                  T("{0} file da rimettere a posto dopo un errore").format(len(rimasti)))
            raise RipristinoIncompleto(
                T("{0}. {1} file non sono tornati al loro nome: annullabili dalla scheda Registro (recupero). {2}").format(errore, len(rimasti), reg)) from errore
        raise


def annulla_cestino(f: Path, d: dict, indici=None) -> tuple[int, list[str]]:
    """Rimette dal Cestino i file del giro (tutti, o solo `indici`). Quelli non rimessi restano
    nel registro: si puo' riprovare. Ritorna (rimessi, problemi)."""
    from . import ripristino
    voci = d.get("voci", [])
    scelti = [v for i, v in enumerate(voci) if indici is None or i in set(indici)]
    rimesse, problemi = ripristino.ripristina(scelti)
    restano = [v for v in voci if not any(v is r for r in rimesse)]
    d["voci"] = restano
    d["annullato"] = not restano
    f.write_text(json.dumps(d, ensure_ascii=False, indent=1), encoding="utf-8")
    return len(rimesse), problemi


def annulla_registro(file_registro: str) -> tuple[int, list[str]]:
    """Riporta i file ai nomi/posti di prima. Un posto vecchio occupato da un file che lo
    stesso annullamento libera (scambi, catene) non è un problema. Quelli saltati restano nel
    registro: si può riprovare. Ritorna (rimessi, problemi)."""
    f = Path(file_registro)
    d = json.loads(f.read_text(encoding="utf-8"))
    if d.get("annullato"):
        return 0, [T("già annullato")]
    if d.get("tipo") == "tag":
        from . import tag
        return tag.annulla(f, d)
    if d.get("tipo") == "cestino":
        return annulla_cestino(f, d)
    mosse = [(Path(da), Path(a)) for da, a in d["mosse"]]
    # una mossa saltata NON libera il suo posto: si ricalcola finche' l'elenco non cambia piu',
    # altrimenti una catena con un anello rotto bloccava tutto l'annullamento
    bloccate: set = set()
    while True:
        liberati = {str(a).lower() for da, a in mosse if a.exists() and (da, a) not in bloccate}
        inverse, problemi, saltate = [], [], []
        for da, a in reversed(mosse):
            if not a.exists():
                problemi.append(T("sparito: {0}").format(a))
                saltate.append((da, a))
            elif da.exists() and str(da).lower() not in liberati and str(da).lower() != str(a).lower():
                problemi.append(T("posto occupato: {0}").format(da))
                saltate.append((da, a))
            else:
                inverse.append((a, da))
        if set(saltate) <= bloccate:
            break
        bloccate |= set(saltate)
    fatte = []
    insieme = bool(inverse) and all(stesso_disco(a, b) for a, b in inverse)
    if insieme:
        try:
            fatte = sposta_a_due_fasi(inverse)
        except RipristinoIncompleto:
            raise
        except OSError:
            # un file aperto altrove: le due fasi hanno rimesso tutto com'era. Si va una mossa
            # per volta, cosi' gli altri tornano a posto e quello bloccato resta nel registro
            insieme = False
    if not insieme:                                # una per volta, mai sopra
        for a, b in inverse:
            try:
                b.parent.mkdir(parents=True, exist_ok=True)
                if stesso_disco(a, b):
                    sposta_a_due_fasi([(a, b)])    # regge anche il cambio di sole maiuscole
                else:
                    sposta_file(a, b)
                fatte.append((a, b))
            except OSError as e:
                problemi.append(f"{a}: {e}")
                saltate.append((b, a))
    d["mosse"] = [[str(x), str(y)] for x, y in reversed(saltate)]
    d["annullato"] = not saltate
    d["problemi_annullamento"] = problemi
    f.write_text(json.dumps(d, ensure_ascii=False, indent=1), encoding="utf-8")
    return len(fatte), problemi
