# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Dati e locandine da TMDB con la chiave dell'utente (mai dentro il programma).
Escono solo titolo e anno cercati. Scrive .nfo (formato Kodi/Emby/Jellyfin) e immagini,
senza sovrascrivere quelli già presenti. La chiave non compare mai nei messaggi d'errore.
This product uses the TMDB API but is not endorsed or certified by TMDB.
"""
import json
import re
import urllib.error
import urllib.parse
import urllib.request
import uuid
from pathlib import Path
from xml.etree import ElementTree as ET

from .media import CARTELLA_STAGIONE, Info, nome_sicuro
from .sicuro import rinomina_esclusiva
from .lingua import T

API = "https://api.themoviedb.org/3"
IMMAGINI = "https://image.tmdb.org/t/p/original"
PERCORSO_IMMAGINE = re.compile(r"^/[A-Za-z0-9_-]+\.(?:jpg|png)$")
TETTO = 25 * 1024 * 1024


def _scarica(richiesta) -> bytes:
    try:
        with urllib.request.urlopen(richiesta, timeout=30) as r:
            dati = r.read(TETTO + 1)
    except urllib.error.HTTPError as e:
        testi = {401: T("chiave TMDB non valida"), 404: T("non trovato su TMDB"), 429: T("troppe richieste: aspetta un minuto")}
        raise ValueError(testi.get(e.code, T("TMDB ha risposto {0}").format(e.code))) from None
    except (urllib.error.URLError, TimeoutError, OSError):
        raise ValueError(T("TMDB non raggiungibile: controlla la connessione")) from None
    if len(dati) > TETTO:
        raise ValueError(T("risposta troppo grande"))
    return dati


class Tmdb:
    def __init__(self, chiave: str, lingua="it-IT"):
        chiave = chiave.strip()
        if not re.fullmatch(r"[0-9a-fA-F]{32}|[A-Za-z0-9._-]{100,600}", chiave):
            raise ValueError(T("Scrivi la tua chiave TMDB (gratuita: themoviedb.org, Impostazioni, API)."))
        self.chiave, self.lingua = chiave, lingua
        self._cache = {}

    def chiedi(self, percorso: str, **parametri) -> dict:
        parametri = {k: v for k, v in parametri.items() if v not in (None, "")}
        parametri["language"] = self.lingua
        chiave_cache = (percorso, tuple(sorted(parametri.items())))
        if chiave_cache not in self._cache:
            intestazioni = {"Accept": "application/json", "User-Agent": "Organizer"}
            if len(self.chiave) == 32:
                parametri["api_key"] = self.chiave
            else:
                intestazioni["Authorization"] = "Bearer " + self.chiave
            url = f"{API}{percorso}?{urllib.parse.urlencode(parametri)}"
            self._cache[chiave_cache] = json.loads(_scarica(urllib.request.Request(url, headers=intestazioni)))
        return self._cache[chiave_cache]

    def cerca(self, i: Info) -> list[dict]:
        """Candidati [{id, titolo, anno}], il migliore per primo."""
        tipo = "movie" if i.tipo == "film" else "tv"
        anno = "year" if tipo == "movie" else "first_air_date_year"
        r = self.chiedi(f"/search/{tipo}", query=i.titolo, **{anno: i.anno}).get("results") or []
        if not r and i.anno:
            r = self.chiedi(f"/search/{tipo}", query=i.titolo).get("results") or []
        return [{"id": int(x["id"]), "titolo": x.get("title") or x.get("name") or "",
                 "anno": (x.get("release_date") or x.get("first_air_date") or "")[:4]} for x in r[:10]]

    def dettagli(self, tipo: str, ident: int) -> dict:
        t = "movie" if tipo == "film" else "tv"
        return self.chiedi(f"/{t}/{int(ident)}", append_to_response="credits,external_ids")

    def episodio(self, ident: int, stagione: int, numero: int) -> dict:
        eps = self.chiedi(f"/tv/{int(ident)}/season/{int(stagione)}").get("episodes") or []
        return next((e for e in eps if e.get("episode_number") == numero), {})

    def immagine(self, percorso: str | None, destinazione: Path) -> bool:
        if not percorso or not PERCORSO_IMMAGINE.match(percorso) or destinazione.exists():
            return False
        dati = _scarica(urllib.request.Request(IMMAGINI + percorso, headers={"User-Agent": "Organizer"}))
        return _scrivi(destinazione, dati)


def _scrivi(destinazione: Path, dati: bytes) -> bool:
    """Scrive un file nuovo; se esiste già non lo tocca."""
    tmp = destinazione.with_name(f".orgtmp_{uuid.uuid4().hex[:10]}")
    try:
        tmp.write_bytes(dati)
        rinomina_esclusiva(tmp, destinazione)
        return True
    except FileExistsError:
        return False
    finally:
        if tmp.exists():
            tmp.unlink()


def _xml(radice: str, campi: list, attori=()) -> bytes:
    pulito = lambda v: "".join(c for c in str(v) if c in "\n\t" or ord(c) >= 32)
    r = ET.Element(radice)
    for nome, valore in campi:
        if valore not in (None, "", 0) or nome in ("season",):
            ET.SubElement(r, nome).text = pulito(valore)
    for a in attori:
        e = ET.SubElement(r, "actor")
        ET.SubElement(e, "name").text = pulito(a.get("name") or "")
        ET.SubElement(e, "role").text = pulito(a.get("character") or "")
    ET.indent(r)
    return ET.tostring(r, encoding="utf-8", xml_declaration=True)


def _comuni(d: dict) -> list:
    campi = [("plot", d.get("overview")), ("rating", d.get("vote_average")), ("tmdbid", d.get("id")),
             ("imdbid", (d.get("external_ids") or {}).get("imdb_id") or d.get("imdb_id"))]
    campi += [("genre", g.get("name")) for g in d.get("genres") or []]
    return campi


def _attori(d: dict) -> list:
    return ((d.get("credits") or {}).get("cast") or [])[:15]


def cartella_serie(i: Info) -> Path | None:
    """La cartella della serie, solo se porta il suo nome: mai tvshow.nfo in un mucchio misto."""
    su = i.file.parent
    if CARTELLA_STAGIONE.match(su.name):
        su = su.parent
    semplice = lambda s: re.sub(r"\(\d{4}\)|[^a-z0-9]", "", s.casefold())
    return su if semplice(su.name) == semplice(nome_sicuro(i.titolo)) else None


def scarica_dati(api: Tmdb, i: Info, ident: int) -> list[str]:
    """Scrive nfo e immagini del video. Ritorna i nomi dei file nuovi."""
    nuovi = []

    def nfo(dest: Path, dati: bytes):
        if not dest.exists() and _scrivi(dest, dati):
            nuovi.append(dest.name)

    def immagine(percorso, dest: Path):
        if api.immagine(percorso, dest):
            nuovi.append(dest.name)

    d = api.dettagli(i.tipo, ident)
    v = i.file
    if i.tipo == "film":
        registi = [c.get("name") for c in (d.get("credits") or {}).get("crew") or [] if c.get("job") == "Director"]
        nfo(v.with_suffix(".nfo"), _xml("movie", [
            ("title", d.get("title")), ("originaltitle", d.get("original_title")),
            ("year", (d.get("release_date") or "")[:4]), ("premiered", d.get("release_date")),
            ("runtime", d.get("runtime")), *[("director", r) for r in registi], *_comuni(d)], _attori(d)))
        immagine(d.get("poster_path"), v.with_name(v.stem + "-poster.jpg"))
        immagine(d.get("backdrop_path"), v.with_name(v.stem + "-fanart.jpg"))
        return nuovi
    serie = cartella_serie(i)
    if serie:
        nfo(serie / "tvshow.nfo", _xml("tvshow", [
            ("title", d.get("name")), ("originaltitle", d.get("original_name")),
            ("year", (d.get("first_air_date") or "")[:4]), ("premiered", d.get("first_air_date")),
            *_comuni(d)], _attori(d)))
        immagine(d.get("poster_path"), serie / "poster.jpg")
        immagine(d.get("backdrop_path"), serie / "fanart.jpg")
    e = api.episodio(ident, i.stagione, i.episodio)
    if e:
        nfo(v.with_suffix(".nfo"), _xml("episodedetails", [
            ("title", e.get("name")), ("showtitle", d.get("name")), ("season", i.stagione),
            ("episode", i.episodio), ("aired", e.get("air_date")), ("plot", e.get("overview")),
            ("rating", e.get("vote_average"))]))
        immagine(e.get("still_path"), v.with_name(v.stem + "-thumb.jpg"))
    return nuovi
