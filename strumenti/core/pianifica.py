# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Pianificazione: controlli ricorrenti (Utilita' di pianificazione su Windows, timer systemd utente su
Linux, agente launchd su macOS). Il giro pianificato NON agisce mai: lancia il comando in anteprima e salva il risultato in
`anteprime/<id>.json`. Per agire si apre la finestra, si rifa' l'anteprima e si conferma. Per questo i
comandi accettati sono solo di lettura e qualunque opzione che agisce (--applica, --automatico,
--copia-in-*) e' rifiutata sia quando si salva sia quando si esegue."""
import contextlib
import io
import json
import os
import plistlib
import re
import shutil
import subprocess
import sys
import time
import uuid
from pathlib import Path

from .sicuro import cartella_dati
from .lingua import T

# comando -> sottocomandi ammessi (None = nessun sottocomando)
AMMESSI = {"duplicati": {"contenuto", "nome", "foto", "ebook", "confronto", "cartelle"}, "integrita": None,
           "analisi": None, "spazio": None, "confronta": None, "impronte": {"verifica"},
           "archivi": None, "immagini": None, "nomi": None}
VIETATE = {"--applica", "--automatico", "--copia-in-a", "--copia-in-b", "--solo", "--csv"}
ORA = re.compile(r"^([01]\d|2[0-3]):([0-5]\d)$")
ID_OK = re.compile(r"^[a-f0-9]{8}$")


def _file() -> Path:
    return cartella_dati() / "pianificazioni.json"


def carica() -> list[dict]:
    try:
        d = json.loads(_file().read_text(encoding="utf-8"))
        return [j for j in d if _voce_buona(j)] if isinstance(d, list) else []
    except (OSError, ValueError, RecursionError):
        return []


def _voce_buona(j) -> bool:
    """Una voce scritta a mano o rovinata (senza nome, ora o comando) non entra: chi la usa
    non deve inciampare in un campo che manca."""
    return (isinstance(j, dict) and bool(ID_OK.match(str(j.get("id", ""))))
            and isinstance(j.get("nome"), str)
            and isinstance(j.get("ora"), str) and bool(ORA.match(j["ora"]))
            and isinstance(j.get("comando"), list) and bool(j["comando"])
            and all(isinstance(x, str) for x in j["comando"]))


def _salva(jobs: list[dict]):
    f = _file()
    tmp = f.with_suffix(".tmp")
    tmp.write_text(json.dumps(jobs, ensure_ascii=False, indent=1), encoding="utf-8")
    os.replace(tmp, f)


def controlla_comando(cmd: list[str]):
    """Alza ValueError se il comando non e' di sola lettura o non e' ammesso."""
    if not cmd or not isinstance(cmd, list) or any(not isinstance(a, str) for a in cmd):
        raise ValueError(T("comando vuoto"))
    if cmd[0] not in AMMESSI:
        raise ValueError(T("comando non pianificabile: {0}").format(cmd[0]))
    ammessi = AMMESSI[cmd[0]]
    if ammessi is not None and (len(cmd) < 2 or cmd[1] not in ammessi):
        raise ValueError(T("serve uno fra: {0}").format(', '.join(sorted(ammessi))))
    for a in cmd:
        nome = a.split("=")[0]
        if a.startswith("--") and (nome in VIETATE or any(v.startswith(nome) for v in VIETATE)
                                   or nome.startswith("--json")):
            raise ValueError(T("la pianificazione non agisce da sola: {0} non è ammesso").format(a))


def avvio_exe() -> list[str]:
    """Come lanciare questo programma: l'exe, o python + lo script."""
    if getattr(sys, "frozen", False):
        # dentro un AppImage sys.executable sta in una cartella montata che sparisce alla chiusura:
        # il file da lanciare domani e' l'AppImage stesso (lo dice la variabile APPIMAGE)
        immagine = os.environ.get("APPIMAGE", "")
        if immagine and os.path.isfile(immagine):
            return [immagine]
        return [sys.executable]
    return [sys.executable, str(Path(__file__).resolve().parent.parent / "organizer_file.pyw")]


# --- registrazione nel sistema (separata: i collaudi non toccano mai il sistema vero) --------

def comando_schtasks(job: dict, exe: list[str]) -> list[str]:
    """Windows. Task giornaliero alle HH:MM, nell'account dell'utente."""
    tr = " ".join(f'"{x}"' for x in exe) + f" giro {job['id']}"
    return ["schtasks", "/Create", "/TN", f"Organizer\\{job['id']}", "/TR", tr, "/SC", "DAILY",
            "/ST", job["ora"], "/F"]


def testo_unita_systemd(job: dict, exe: list[str]) -> tuple[str, str]:
    """Linux: (service, timer) di systemd utente."""
    # virgolette doppie con \ e " protetti: un apostrofo nel percorso (/home/dell'orto) non rompe l'unita'
    avvio = " ".join('"' + x.replace("\\", "\\\\").replace('"', '\\"') + '"' for x in exe)
    avvio = avvio.replace("%", "%%").replace("$", "$$") + f" giro {job['id']}"
    servizio = f"[Unit]\nDescription=Organizer: {job['id']}\n\n[Service]\nType=oneshot\nExecStart={avvio}\n"
    timer = (f"[Unit]\nDescription=Organizer: {job['id']}\n\n[Timer]\nOnCalendar=*-*-* {job['ora']}:00\n"
             "Persistent=true\n\n[Install]\nWantedBy=timers.target\n")
    return servizio, timer


def etichetta_launchd(job_id: str) -> str:
    return f"space.multiutility.organizer.{job_id}"


def testo_plist_launchd(job: dict, exe: list[str]) -> bytes:
    """macOS: agente launchd dell'utente, ogni giorno alle HH:MM. plistlib protegge i caratteri
    speciali dei percorsi; gli argomenti passano uno per uno, senza shell."""
    ora, minuti = (int(x) for x in job["ora"].split(":"))
    return plistlib.dumps({"Label": etichetta_launchd(job["id"]),
                           "ProgramArguments": [*exe, "giro", job["id"]],
                           "StartCalendarInterval": {"Hour": ora, "Minute": minuti},
                           "ProcessType": "Background"})


def _agenti_dir() -> Path:
    return Path.home() / "Library" / "LaunchAgents"


def _launchctl(*argomenti) -> subprocess.CompletedProcess:
    return subprocess.run(["launchctl", *argomenti], capture_output=True, text=True)


def _unita_dir() -> Path:
    return Path(os.environ.get("XDG_CONFIG_HOME") or Path.home() / ".config") / "systemd" / "user"


def _sistema_crea(job: dict):
    exe = avvio_exe()
    if sys.platform == "darwin":
        d = _agenti_dir()
        d.mkdir(parents=True, exist_ok=True)
        f = d / (etichetta_launchd(job["id"]) + ".plist")
        f.write_bytes(testo_plist_launchd(job, exe))
        r = _launchctl("bootstrap", f"gui/{os.getuid()}", str(f))
        if r.returncode != 0:
            f.unlink(missing_ok=True)
            raise OSError(T("launchd: ") + (r.stderr or r.stdout or str(r.returncode)).strip())
        return
    if os.name == "nt":
        r = subprocess.run(comando_schtasks(job, exe), capture_output=True, text=True,
                           creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        if r.returncode != 0:
            raise OSError(T("Utilità di pianificazione: ") + (r.stderr or r.stdout or str(r.returncode)).strip())
        return
    if not shutil.which("systemctl"):
        raise OSError(T("systemd non c'è su questo sistema: pianifica con cron lanciando «organizer giro ") + job["id"] + "»")
    servizio, timer = testo_unita_systemd(job, exe)
    d = _unita_dir()
    d.mkdir(parents=True, exist_ok=True)
    (d / f"organizer-{job['id']}.service").write_text(servizio, encoding="utf-8")
    (d / f"organizer-{job['id']}.timer").write_text(timer, encoding="utf-8")
    for cmd in (["systemctl", "--user", "daemon-reload"],
                ["systemctl", "--user", "enable", "--now", f"organizer-{job['id']}.timer"]):
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode != 0:
            raise OSError(T("systemd: ") + (r.stderr or r.stdout or str(r.returncode)).strip())


def _sistema_togli(job_id: str):
    if sys.platform == "darwin":
        _launchctl("bootout", f"gui/{os.getuid()}/{etichetta_launchd(job_id)}")
        (_agenti_dir() / (etichetta_launchd(job_id) + ".plist")).unlink(missing_ok=True)
        return
    if os.name == "nt":
        subprocess.run(["schtasks", "/Delete", "/TN", f"Organizer\\{job_id}", "/F"], capture_output=True,
                       creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        return
    if shutil.which("systemctl"):
        subprocess.run(["systemctl", "--user", "disable", "--now", f"organizer-{job_id}.timer"], capture_output=True)
    for est in ("service", "timer"):
        try:
            (_unita_dir() / f"organizer-{job_id}.{est}").unlink()
        except OSError:
            pass
    if shutil.which("systemctl"):
        subprocess.run(["systemctl", "--user", "daemon-reload"], capture_output=True)


# --- elenco ----------------------------------------------------------------------------

def aggiungi(nome: str, ora: str, cmd: list[str]) -> dict:
    controlla_comando(cmd)
    if not ORA.match(ora or ""):
        raise ValueError(T("l'ora è nella forma HH:MM (24 ore)"))
    job = {"id": uuid.uuid4().hex[:8], "nome": (nome or " ".join(cmd))[:80].strip(), "ora": ora, "comando": cmd}
    _sistema_crea(job)                                # prima il sistema: se fallisce, niente a meta'
    _salva(carica() + [job])
    return job


def togli(job_id: str) -> bool:
    if not ID_OK.match(job_id or ""):
        raise ValueError(T("identificativo non valido"))
    jobs = carica()
    resto = [j for j in jobs if j["id"] != job_id]
    _sistema_togli(job_id)
    _salva(resto)
    try:
        (_anteprime() / f"{job_id}.json").unlink()
    except OSError:
        pass
    return len(resto) != len(jobs)


def _anteprime() -> Path:
    d = cartella_dati() / "anteprime"
    d.mkdir(parents=True, exist_ok=True)
    return d


def ultimo(job_id: str) -> dict | None:
    if not ID_OK.match(job_id or ""):
        return None
    try:
        return json.loads((_anteprime() / f"{job_id}.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None


def giro(job_id: str, esegui_cli=None) -> dict:
    """Esegue UNA volta il comando salvato, solo in anteprima, e ne salva il risultato."""
    job = next((j for j in carica() if j["id"] == job_id), None)
    if job is None:
        raise ValueError(T("pianificazione sconosciuta: {0}").format(job_id))
    controlla_comando(job["comando"])                # riletto dal disco: ricontrollato
    if esegui_cli is None:
        from . import cli
        esegui_cli = cli.main
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        codice = esegui_cli(["--json"] + list(job["comando"]))
    try:
        risultato = json.loads(out.getvalue())
    except ValueError:
        risultato = {"testo": out.getvalue()[-4000:]}
    d = {"id": job_id, "nome": job["nome"], "quando": time.strftime("%Y-%m-%d %H:%M:%S"),
         "codice": codice, "errori": err.getvalue()[-2000:], "risultato": risultato}
    f = _anteprime() / f"{job_id}.json"
    tmp = f.with_suffix(".tmp")
    tmp.write_text(json.dumps(d, ensure_ascii=False, indent=1), encoding="utf-8")
    os.replace(tmp, f)
    return d


def riassunto(d: dict | None) -> str:
    """Una riga leggibile dell'ultimo giro."""
    if not d:
        return T("mai eseguita")
    r = d.get("risultato", {})
    if "gruppi_n" in r:
        parte = T("{0} gruppi, {1} byte da liberare").format(r['gruppi_n'], r.get('byte_da_liberare', 0))
    elif "rovinati" in r:
        parte = T("{0} controllati, {1} rovinati, {2} mancanti").format(
            r.get('controllati', 0), len(r['rovinati']), len(r.get('mancanti', [])))
    elif "rotti" in r:
        parte = T("{0} file rotti").format(len(r['rotti']))
    elif "byte" in r:
        parte = T("{0} file, {1} byte").format(r.get('file', 0), r['byte'])
    elif "uguali" in r:
        parte = T("{0} uguali, {1} solo in A, {2} solo in B").format(r['uguali'], len(r.get('solo_a', [])), len(r.get('solo_b', [])))
    else:
        parte = T("fatto")
    return f"{d['quando']}: {parte}" + ("" if d.get("codice") == 0 else f" (codice {d.get('codice')})")
