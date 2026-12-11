# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Film e serie (funzioni da gestore di raccolte): riconosce titolo/anno/episodio dal nome,
riordina nella struttura di Emby/Jellyfin/Plex/Kodi, controlla cosa manca, legge le
informazioni tecniche (MediaInfo). Stesse regole del resto: anteprima, mai sovrascrivere,
spostamenti annullabili. La parte online (TMDB, .nfo, locandine) è in core/tmdb.py.
"""
import csv
import os
import re
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from xml.etree import ElementTree

from .sicuro import CARATTERI_VIETATI, NOMI_RISERVATI, scrivi_registro, sposta_a_due_fasi, stesso_disco, tutti
from .lingua import T

VIDEO = {".mkv", ".mp4", ".avi", ".m4v", ".mov", ".wmv", ".mpg", ".mpeg", ".ts", ".m2ts", ".webm"}
SOTTOTITOLI = {".srt", ".ass", ".ssa", ".sub", ".idx", ".vtt"}
SCARTI = re.compile(r"\b(?:sample|trailer)\b", re.I)
EPISODIO = re.compile(r"\bs(\d{1,2})[ ._-]*e(\d{1,3})(?:[ ._-]*e(\d{1,3}))?\b|\b(\d{1,2})x(\d{2,3})\b", re.I)
ANNO = re.compile(r"(?<!\d)(19\d\d|20\d\d)(?!\d)")
RUMORE = re.compile(r"\b(2160p|1080p|1080i|720p|576p|480p|4k|uhd|bluray|blu-ray|bdrip|brrip|web-?dl|webrip|hdtv|"
                    r"dvdrip|dvd|hdr10|hdr|x26[45]|h26[45]|hevc|xvid|divx|aac|ac3|dts|ddp?5|ita|eng|multi|"
                    r"sub|remux|repack|proper|extended|unrated)\b", re.I)
CARTELLA_STAGIONE = re.compile(r"^(?:season|stagione|serie|s)[ ._-]*\d{1,2}$|^specials?$|^speciali$", re.I)


@dataclass
class Info:
    file: Path
    tipo: str                                      # film | serie
    titolo: str
    anno: str = ""
    stagione: int = 0
    episodio: int = 0
    episodio2: int = 0
    titolo_episodio: str = ""


def pulisci_titolo(s: str) -> str:
    s = re.sub(r"\[[^\]]*\]|\{[^}]*\}", " ", s)
    s = re.sub(r"[._]+", " ", s)
    m = RUMORE.search(s)
    if m and s[:m.start()].strip():
        s = s[:m.start()]
    return re.sub(r"\s+", " ", s).strip(" -([")


def nome_sicuro(s: str) -> str:
    """Nome di file/cartella valido anche per titoli presi da internet: niente separatori,
    niente '..', niente nomi riservati."""
    s = s.replace(":", " -").replace("/", "-").replace("\\", "-")
    s = "".join(c for c in s if c not in CARATTERI_VIETATI and ord(c) >= 32)
    s = re.sub(r"\s+", " ", s).strip(" .")[:150].strip(" .")
    if not s:
        return T("Senza titolo")
    return s + "_" if s.split(".")[0].upper() in NOMI_RISERVATI else s


def analizza(file) -> Info:
    p = Path(file)
    nome = p.stem
    m = EPISODIO.search(nome.replace("_", " "))
    if m:
        st, ep = (m.group(1), m.group(2)) if m.group(1) is not None else (m.group(4), m.group(5))
        titolo = pulisci_titolo(nome[:m.start()])
        if not titolo:                             # "S01E02.mkv": il nome della serie e' nella cartella
            su = p.parent
            if CARTELLA_STAGIONE.match(su.name):
                su = su.parent
            titolo = pulisci_titolo(su.name)
        anno = ""
        a = re.search(r"[ (\[]((?:19|20)\d\d)[)\]]?$", titolo)
        if a:
            anno, titolo = a.group(1), titolo[:a.start()].strip(" -(")
        coda = nome[m.end():].strip(" ._-")
        te = "" if RUMORE.match(coda) else pulisci_titolo(coda)
        return Info(p, "serie", titolo, anno, int(st), int(ep), int(m.group(3) or 0), te)
    # film: l'anno e' l'ultimo numero plausibile che non sia l'inizio del titolo ("1917 (2019)")
    anni = [a for a in ANNO.finditer(nome) if a.start() > 0]
    if anni:
        a = anni[-1]
        return Info(p, "film", pulisci_titolo(nome[:a.start()]), a.group(1))
    return Info(p, "film", pulisci_titolo(nome))


def _leggi_nfo(f: Path) -> dict:
    """title/year da un .nfo già presente (nostro o di un altro gestore)."""
    try:
        if f.stat().st_size > 1_000_000:
            return {}
        testo = f.read_text(encoding="utf-8-sig", errors="replace")
        if "<!DOCTYPE" in testo or "<!ENTITY" in testo:
            return {}
        r = ElementTree.fromstring(testo.strip())
    except (OSError, ElementTree.ParseError):
        return {}
    return {k: (r.findtext(k) or "").strip() for k in ("title", "year", "showtitle")}


def info_con_nfo(file) -> Info:
    """Come analizza(), ma i titoli scritti nel .nfo accanto al video vincono sul nome."""
    i = analizza(file)
    n = _leggi_nfo(i.file.with_suffix(".nfo"))
    if i.tipo == "film":
        if n.get("title"):
            i.titolo, i.anno = n["title"], n.get("year") or i.anno
    else:
        i.titolo_episodio = n.get("title") or i.titolo_episodio
        i.titolo = n.get("showtitle") or i.titolo
    return i


def video(cartella, sottocartelle=True) -> list[Path]:
    it = tutti(cartella, sottocartelle)
    return sorted(p for p in it if p.suffix.lower() in VIDEO and p.is_file()
                  and not p.name.startswith(".") and not SCARTI.search(p.stem.replace(".", " ").replace("-", " ")))


def accompagnatori(v: Path) -> list[tuple[Path, str]]:
    """File che seguono il video (sottotitoli, nfo, immagini): (file, parte dopo il nome)."""
    base, out = v.stem.lower(), []
    for f in v.parent.iterdir():
        n = f.name.lower()
        if f == v or not f.is_file() or f.suffix.lower() in VIDEO or not n.startswith(base):
            continue
        resto = f.name[len(v.stem):]
        if resto[:1] in (".", "-"):
            # "Film.cd2.srt" appartiene a Film.cd2.mkv, non a Film.mkv
            if any(o != v and o.suffix.lower() in VIDEO and len(o.stem) > len(base)
                   and n.startswith(o.stem.lower()) for o in v.parent.iterdir()):
                continue
            out.append((f, resto))
    return sorted(out)


# --- riordino -----------------------------------------------------------------------

@dataclass
class Spostamento:
    da: Path
    a: Path
    tipo: str
    extra: list = field(default_factory=list)      # [(da, a)] accompagnatori
    nota: str = ""


def destinazione_di(i: Info, radice: Path) -> Path | None:
    est = i.file.suffix.lower()
    if not i.titolo:
        return None
    titolo = nome_sicuro(i.titolo)
    con_anno = f"{titolo} ({i.anno})" if i.anno.isdigit() else titolo
    if i.tipo == "film":
        return radice / con_anno / (con_anno + est)
    sigla = f"S{i.stagione:02d}E{i.episodio:02d}" + (f"-E{i.episodio2:02d}" if i.episodio2 else "")
    nome = f"{titolo} - {sigla}"
    if i.titolo_episodio:
        nome += " - " + nome_sicuro(i.titolo_episodio)
    return radice / con_anno / f"Season {i.stagione:02d}" / (nome + est)


def piano_riordino(sorgente, destinazione=None, annulla_evento=None, avanzamento=None) -> list[Spostamento]:
    s = Path(sorgente)
    d = Path(destinazione) if destinazione else s
    lista = video(s)
    piano, presi = [], set()
    for n, v in enumerate(lista):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        i = info_con_nfo(v)
        a = destinazione_di(i, d)
        if avanzamento:
            avanzamento(n + 1, len(lista))
        if a is None:
            piano.append(Spostamento(v, v, i.tipo, nota=T("titolo non riconosciuto")))
            continue
        extra = [(f, a.with_name(a.stem + resto)) for f, resto in accompagnatori(v)]
        mosse = [(v, a)] + extra
        if all(x == y for x, y in mosse):
            continue                               # gia' a posto
        nota = ""
        for x, y in mosse:
            chiave = str(y).lower()
            if chiave in presi or (y.exists() and str(x).lower() != chiave):
                nota = T("destinazione già occupata")
            presi.add(chiave)
        piano.append(Spostamento(v, a, i.tipo, extra, nota))
    return piano


def esegui_riordino(piano: list[Spostamento], annulla_evento=None, avanzamento=None) -> int:
    """Tutto o niente, con registro. Ritorna i file spostati (video + accompagnatori)."""
    mosse = [m for s in piano if not s.nota for m in [(s.da, s.a)] + s.extra if m[0] != m[1]]
    if not mosse:
        return 0
    for da, a in mosse:
        if not stesso_disco(da, a):
            raise ValueError(T("La destinazione deve stare sullo stesso disco dei file."))
    fatte = sposta_a_due_fasi(mosse, annulla_evento, avanzamento)
    scrivi_registro("film_serie", fatte, T("{0} file di film e serie riordinati").format(len(fatte)))
    return len(fatte)


# --- controllo libreria ------------------------------------------------------------------

IMMAGINI = (".jpg", ".jpeg", ".png")


def ha_locandina(v: Path, quanti_video: int) -> bool:
    nomi = [v.stem + "-poster"]
    if quanti_video == 1:
        nomi += ["poster", "folder", "cover"]
    return any((v.parent / (n + e)).exists() for n in nomi for e in IMMAGINI)


def controllo(cartella, annulla_evento=None, avanzamento=None) -> list[tuple[str, str]]:
    """[(cosa, problema)]: nfo, locandina, sottotitoli mancanti, episodi saltati, doppioni."""
    lista = video(cartella)
    per_cartella = defaultdict(int)
    for v in lista:
        per_cartella[v.parent] += 1
    out, uguali, episodi = [], defaultdict(list), defaultdict(set)
    for n, v in enumerate(lista):
        if annulla_evento is not None and annulla_evento.is_set():
            break
        i = info_con_nfo(v)
        manca = []
        if not v.with_suffix(".nfo").exists():
            manca.append("nfo")
        # per gli episodi la locandina sta nella cartella della serie, non accanto al video
        if i.tipo == "film" and not ha_locandina(v, per_cartella[v.parent]):
            manca.append("locandina")
        if not any(f.suffix.lower() in SOTTOTITOLI for f, _ in accompagnatori(v)):
            manca.append(T("sottotitoli esterni"))
        if manca:
            out.append((str(v), "manca: " + ", ".join(manca)))
        titolo = i.titolo.casefold()
        if i.tipo == "film":
            uguali[(titolo, i.anno)].append(v)
        else:
            for e in range(i.episodio, max(i.episodio, i.episodio2) + 1):
                uguali[(titolo, i.stagione, e)].append(v)
                episodi[(i.titolo, i.stagione)].add(e)
        if avanzamento:
            avanzamento(n + 1, len(lista))
    for (serie, stagione), eps in sorted(episodi.items()):
        salti = sorted(set(range(1, max(eps) + 1)) - eps)
        if salti and stagione:
            out.append((f"{serie}, stagione {stagione}", T("episodi mancanti: ") + ", ".join(map(str, salti))))
    for chiave, files in uguali.items():
        if chiave[0] and len(files) > 1:
            out.append((" | ".join(str(f) for f in files), T("stesso film o episodio due volte")))
    return out


# --- informazioni tecniche ---------------------------------------------------------------

def info_tecniche(file) -> dict:
    from pymediainfo import MediaInfo
    d = {"durata": "", "risoluzione": "", "video": "", "audio": "", "sottotitoli": ""}
    audio, sub = [], []
    for t in MediaInfo.parse(str(file)).tracks:
        if t.track_type == "General" and t.duration:
            minuti = int(float(t.duration) // 60000)
            d["durata"] = f"{minuti // 60}h {minuti % 60:02d}m"
        elif t.track_type == "Video" and not d["video"]:
            d["risoluzione"] = f"{t.width}x{t.height}" if t.width else ""
            d["video"] = t.format or ""
        elif t.track_type == "Audio":
            canali = f" {t.channel_s}ch" if t.channel_s else ""
            audio.append(f"{t.language or '?'} {t.format or ''}{canali}".strip())
        elif t.track_type == "Text":
            sub.append(t.language or "?")
    d["audio"], d["sottotitoli"] = ", ".join(audio), ", ".join(sub)
    return d


def esporta_csv(righe, intestazione, destinazione):
    # un nome di file che inizia con = + - @ verrebbe eseguito come formula dal foglio di calcolo
    def innocua(x):
        s = str(x)
        return "'" + s if s[:1] in ("=", "+", "-", "@", "\t") else s
    with open(destinazione, "w", newline="", encoding="utf-8-sig") as f:
        w = csv.writer(f, delimiter=";")
        w.writerow(intestazione)
        w.writerows([[innocua(x) for x in r] for r in righe])
    return os.fspath(destinazione)
