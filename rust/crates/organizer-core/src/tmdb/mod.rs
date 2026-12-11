// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Dati e locandine da TMDB con la chiave dell'utente (mai dentro il programma).
//! Escono solo titolo e anno cercati. Scrive .nfo (formato Kodi/Emby/Jellyfin) e immagini,
//! senza sovrascrivere quelli già presenti. La chiave non compare mai nei messaggi d'errore.
//! This product uses the TMDB API but is not endorsed or certified by TMDB.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use regex::Regex;
use serde_json::Value;

use crate::base::{Errore, Esito, con_suffisso, nome, radice};
use crate::lingua::{t, tf};
use crate::media::{Info, Tipo, cartella_stagione, nome_sicuro};
use crate::rete::{self, ErroreRete, Richiesta};
use crate::sicuro;

#[cfg(test)]
mod prove;

pub const API: &str = "https://api.themoviedb.org/3";
pub const IMMAGINI: &str = "https://image.tmdb.org/t/p/original";
const TETTO: usize = 25 * 1024 * 1024;

static PERCORSO_IMMAGINE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^/[A-Za-z0-9_-]+\.(?:jpg|png)$").ok());
static CHIAVE: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new(r"^(?:[0-9a-fA-F]{32}|[A-Za-z0-9._-]{100,600})$").ok());
static SEMPLICE: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"\(\d{4}\)|[^a-z0-9]").ok());

fn scarica(richiesta: Richiesta) -> Esito<Vec<u8>> {
    match rete::scarica(&richiesta.tetto(TETTO)) {
        Ok(d) => Ok(d),
        Err(ErroreRete::Http(401)) => Err(Errore::valore(t("chiave TMDB non valida"))),
        Err(ErroreRete::Http(404)) => Err(Errore::valore(t("non trovato su TMDB"))),
        Err(ErroreRete::Http(429)) => Err(Errore::valore(t("troppe richieste: aspetta un minuto"))),
        Err(ErroreRete::Http(codice)) => Err(Errore::valore(tf("TMDB ha risposto {0}", &[&codice]))),
        Err(ErroreRete::TroppoGrande) => Err(Errore::valore(t("risposta troppo grande"))),
        Err(_) => Err(Errore::valore(t("TMDB non raggiungibile: controlla la connessione"))),
    }
}

/// Un risultato della ricerca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidato {
    pub id: i64,
    pub titolo: String,
    pub anno: String,
}

/// Il collegamento a TMDB con la chiave dell'utente (v3 di 32 cifre o token v4).
pub struct Tmdb {
    chiave: String,
    pub lingua: String,
    cache: Mutex<HashMap<String, Value>>,
}

impl std::fmt::Debug for Tmdb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tmdb").field("lingua", &self.lingua).finish_non_exhaustive() // mai la chiave
    }
}

fn testo(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").to_string()
}

impl Tmdb {
    pub fn nuovo(chiave: &str, lingua: &str) -> Esito<Tmdb> {
        let chiave = chiave.trim();
        if !CHIAVE.as_ref().is_some_and(|r| r.is_match(chiave)) {
            return Err(Errore::valore(t("Scrivi la tua chiave TMDB (gratuita: themoviedb.org, Impostazioni, API).")));
        }
        Ok(Tmdb { chiave: chiave.to_string(), lingua: lingua.to_string(), cache: Mutex::new(HashMap::new()) })
    }

    /// GET su TMDB; le risposte restano in memoria per questa sessione.
    pub fn chiedi(&self, percorso: &str, parametri: &[(&str, String)]) -> Esito<Value> {
        let mut coppie: Vec<(&str, String)> = parametri.iter().filter(|(_, v)| !v.is_empty()).cloned().collect();
        coppie.push(("language", self.lingua.clone()));
        let mut ordinate = coppie.clone();
        ordinate.sort();
        let chiave_cache = format!("{percorso}?{ordinate:?}");
        if let Ok(c) = self.cache.lock()
            && let Some(v) = c.get(&chiave_cache)
        {
            return Ok(v.clone());
        }
        let mut richiesta =
            Richiesta::get("").intestazione("Accept", "application/json").intestazione("User-Agent", "Organizer");
        if self.chiave.len() == 32 {
            coppie.push(("api_key", self.chiave.clone()));
        } else {
            richiesta = richiesta.intestazione("Authorization", &format!("Bearer {}", self.chiave));
        }
        let pezzi: Vec<(&str, &str)> = coppie.iter().map(|(k, v)| (*k, v.as_str())).collect();
        richiesta.url = format!("{API}{percorso}?{}", rete::codifica_query(&pezzi));
        let dati = scarica(richiesta)?;
        let valore: Value =
            serde_json::from_slice(&dati).map_err(|_| Errore::valore(tf("TMDB ha risposto {0}", &[&"JSON"])))?;
        if let Ok(mut c) = self.cache.lock() {
            c.insert(chiave_cache, valore.clone());
        }
        Ok(valore)
    }

    /// Candidati, il migliore per primo.
    pub fn cerca(&self, i: &Info) -> Esito<Vec<Candidato>> {
        let (tipo, anno) = match i.tipo {
            Tipo::Film => ("movie", "year"),
            Tipo::Serie => ("tv", "first_air_date_year"),
        };
        let percorso = format!("/search/{tipo}");
        let risultati = |v: Value| v.get("results").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut r = risultati(self.chiedi(&percorso, &[("query", i.titolo.clone()), (anno, i.anno.clone())])?);
        if r.is_empty() && !i.anno.is_empty() {
            r = risultati(self.chiedi(&percorso, &[("query", i.titolo.clone())])?);
        }
        Ok(r.iter()
            .take(10)
            .filter_map(|x| {
                let id = x.get("id").and_then(Value::as_i64)?;
                let titolo =
                    [x.get("title"), x.get("name")].into_iter().map(testo).find(|s| !s.is_empty()).unwrap_or_default();
                let data = [x.get("release_date"), x.get("first_air_date")]
                    .into_iter()
                    .map(testo)
                    .find(|s| !s.is_empty())
                    .unwrap_or_default();
                Some(Candidato { id, titolo, anno: data.chars().take(4).collect() })
            })
            .collect())
    }

    pub fn dettagli(&self, tipo: Tipo, ident: i64) -> Esito<Value> {
        let t = if tipo == Tipo::Film { "movie" } else { "tv" };
        self.chiedi(&format!("/{t}/{ident}"), &[("append_to_response", "credits,external_ids".to_string())])
    }

    pub fn episodio(&self, ident: i64, stagione: u32, numero: u32) -> Esito<Value> {
        let s = self.chiedi(&format!("/tv/{ident}/season/{stagione}"), &[])?;
        let eps = s.get("episodes").and_then(Value::as_array).cloned().unwrap_or_default();
        Ok(eps
            .into_iter()
            .find(|e| e.get("episode_number").and_then(Value::as_u64) == Some(u64::from(numero)))
            .unwrap_or(Value::Null))
    }

    /// Scarica l'immagine in `destinazione` se il percorso è sano e il file non c'è già.
    pub fn immagine(&self, percorso: Option<&str>, destinazione: &Path) -> Esito<bool> {
        let Some(p) = percorso.filter(|p| PERCORSO_IMMAGINE.as_ref().is_some_and(|r| r.is_match(p))) else {
            return Ok(false);
        };
        if destinazione.exists() {
            return Ok(false);
        }
        let dati = scarica(Richiesta::get(&format!("{IMMAGINI}{p}")).intestazione("User-Agent", "Organizer"))?;
        scrivi(destinazione, &dati)
    }
}

/// Scrive un file nuovo; se esiste già non lo tocca (false).
fn scrivi(destinazione: &Path, dati: &[u8]) -> Esito<bool> {
    let su = destinazione.parent().filter(|c| !c.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let tmp = crate::base::nome_provvisorio(su, "");
    let esito = (|| -> io::Result<bool> {
        let mut f = File::options().write(true).create_new(true).open(&tmp)?;
        f.write_all(dati)?;
        f.sync_all()?;
        drop(f);
        match sicuro::rinomina_esclusiva(&tmp, destinazione) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(e),
        }
    })();
    if fs::symlink_metadata(&tmp).is_ok() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(esito?)
}

/// `str(v)` di Python per i valori del JSON.
fn come_python(v: &Value) -> String {
    match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::Number(n) => match (n.as_i64(), n.as_u64(), n.as_f64()) {
            (Some(i), _, _) => i.to_string(),
            (_, Some(u), _) => u.to_string(),
            (_, _, Some(f)) if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e16 => format!("{f:.1}"),
            (_, _, Some(f)) => f.to_string(),
            _ => n.to_string(),
        },
        Value::String(s) => s.clone(),
        altro => altro.to_string(),
    }
}

/// Valori che Python considera «vuoti» (None, "", 0).
fn vuoto(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::Bool(b) => !b,
        _ => false,
    }
}

fn pulito(s: &str) -> String {
    let s: String = s.chars().filter(|&c| c == '\n' || c == '\t' || u32::from(c) >= 32).collect();
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

fn elemento(out: &mut String, rientro: &str, nome_tag: &str, testo_tag: &str) {
    if testo_tag.is_empty() {
        out.push_str(&format!("{rientro}<{nome_tag} />\n"));
    } else {
        out.push_str(&format!("{rientro}<{nome_tag}>{}</{nome_tag}>\n", pulito(testo_tag)));
    }
}

/// L'XML del .nfo come lo scrive ElementTree con `indent` e la dichiarazione.
fn xml(radice_tag: &str, campi: &[(&str, Value)], attori: &[Value]) -> Vec<u8> {
    let mut corpo = String::new();
    for (n, v) in campi {
        if !vuoto(v) || *n == "season" {
            elemento(&mut corpo, "  ", n, &come_python(v));
        }
    }
    for a in attori {
        corpo.push_str("  <actor>\n");
        elemento(&mut corpo, "    ", "name", &testo(a.get("name")));
        elemento(&mut corpo, "    ", "role", &testo(a.get("character")));
        corpo.push_str("  </actor>\n");
    }
    let mut out = String::from("<?xml version='1.0' encoding='utf-8'?>\n");
    if corpo.is_empty() {
        out.push_str(&format!("<{radice_tag} />"));
    } else {
        out.push_str(&format!("<{radice_tag}>\n{corpo}</{radice_tag}>"));
    }
    out.into_bytes()
}

fn comuni(d: &Value) -> Vec<(&'static str, Value)> {
    let imdb = [d.get("external_ids").and_then(|e| e.get("imdb_id")), d.get("imdb_id")]
        .into_iter()
        .flatten()
        .find(|v| !vuoto(v))
        .cloned()
        .unwrap_or(Value::Null);
    let mut campi = vec![
        ("plot", d.get("overview").cloned().unwrap_or(Value::Null)),
        ("rating", d.get("vote_average").cloned().unwrap_or(Value::Null)),
        ("tmdbid", d.get("id").cloned().unwrap_or(Value::Null)),
        ("imdbid", imdb),
    ];
    for g in d.get("genres").and_then(Value::as_array).into_iter().flatten() {
        campi.push(("genre", g.get("name").cloned().unwrap_or(Value::Null)));
    }
    campi
}

fn attori(d: &Value) -> Vec<Value> {
    d.get("credits")
        .and_then(|c| c.get("cast"))
        .and_then(Value::as_array)
        .map(|a| a.iter().take(15).cloned().collect())
        .unwrap_or_default()
}

fn campo(d: &Value, k: &str) -> Value {
    d.get(k).cloned().unwrap_or(Value::Null)
}

fn anno_di(d: &Value, k: &str) -> Value {
    Value::String(testo(d.get(k)).chars().take(4).collect())
}

fn semplice(s: &str) -> String {
    let s = s.to_lowercase();
    match SEMPLICE.as_ref() {
        Some(r) => r.replace_all(&s, "").into_owned(),
        None => s,
    }
}

/// La cartella della serie, solo se porta il suo nome: mai tvshow.nfo in un mucchio misto.
pub fn cartella_serie(i: &Info) -> Option<PathBuf> {
    let mut su = i.file.parent()?;
    if cartella_stagione(&nome(su)) {
        su = su.parent()?;
    }
    (semplice(&nome(su)) == semplice(&nome_sicuro(&i.titolo))).then(|| su.to_path_buf())
}

/// Scrive nfo e immagini del video. Ritorna i nomi dei file nuovi.
pub fn scarica_dati(api: &Tmdb, i: &Info, ident: i64) -> Esito<Vec<String>> {
    let mut nuovi: Vec<String> = Vec::new();
    let nfo = |dest: PathBuf, dati: Vec<u8>, nuovi: &mut Vec<String>| -> Esito<()> {
        if !dest.exists() && scrivi(&dest, &dati)? {
            nuovi.push(nome(&dest));
        }
        Ok(())
    };
    let immagine = |percorso: &Value, dest: PathBuf, nuovi: &mut Vec<String>| -> Esito<()> {
        if api.immagine(percorso.as_str(), &dest)? {
            nuovi.push(nome(&dest));
        }
        Ok(())
    };
    let d = api.dettagli(i.tipo, ident)?;
    let v = &i.file;
    let accanto = |coda: &str| v.with_file_name(format!("{}{coda}", radice(v)));
    if i.tipo == Tipo::Film {
        let mut campi = vec![
            ("title", campo(&d, "title")),
            ("originaltitle", campo(&d, "original_title")),
            ("year", anno_di(&d, "release_date")),
            ("premiered", campo(&d, "release_date")),
            ("runtime", campo(&d, "runtime")),
        ];
        let troupe =
            d.get("credits").and_then(|c| c.get("crew")).and_then(Value::as_array).cloned().unwrap_or_default();
        for c in troupe.iter().filter(|c| c.get("job").and_then(Value::as_str) == Some("Director")) {
            campi.push(("director", campo(c, "name")));
        }
        campi.extend(comuni(&d));
        nfo(con_suffisso(v, ".nfo"), xml("movie", &campi, &attori(&d)), &mut nuovi)?;
        immagine(&campo(&d, "poster_path"), accanto("-poster.jpg"), &mut nuovi)?;
        immagine(&campo(&d, "backdrop_path"), accanto("-fanart.jpg"), &mut nuovi)?;
        return Ok(nuovi);
    }
    if let Some(serie) = cartella_serie(i) {
        let mut campi = vec![
            ("title", campo(&d, "name")),
            ("originaltitle", campo(&d, "original_name")),
            ("year", anno_di(&d, "first_air_date")),
            ("premiered", campo(&d, "first_air_date")),
        ];
        campi.extend(comuni(&d));
        nfo(serie.join("tvshow.nfo"), xml("tvshow", &campi, &attori(&d)), &mut nuovi)?;
        immagine(&campo(&d, "poster_path"), serie.join("poster.jpg"), &mut nuovi)?;
        immagine(&campo(&d, "backdrop_path"), serie.join("fanart.jpg"), &mut nuovi)?;
    }
    let e = api.episodio(ident, i.stagione, i.episodio)?;
    if e.as_object().is_some_and(|o| !o.is_empty()) {
        let campi = vec![
            ("title", campo(&e, "name")),
            ("showtitle", campo(&d, "name")),
            ("season", Value::from(i.stagione)),
            ("episode", Value::from(i.episodio)),
            ("aired", campo(&e, "air_date")),
            ("plot", campo(&e, "overview")),
            ("rating", campo(&e, "vote_average")),
        ];
        nfo(con_suffisso(v, ".nfo"), xml("episodedetails", &campi, &[]), &mut nuovi)?;
        immagine(&campo(&e, "still_path"), accanto("-thumb.jpg"), &mut nuovi)?;
    }
    Ok(nuovi)
}
