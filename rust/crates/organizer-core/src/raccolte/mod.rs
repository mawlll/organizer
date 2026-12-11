// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Raccolte diverse dal video: musica, audiolibri, libri, fumetti/manga, foto.
//! Strutture usate dai server liberi piu' diffusi (Jellyfin/Navidrome, Audiobookshelf, Calibre,
//! Komga/Kavita). Stesse regole dei video: anteprima, mai sovrascrivere, annullabile (il piano
//! si esegue con [`crate::media::esegui_riordino`]). I contenuti dei file non si toccano mai qui.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::tag::{ItemKey, Tag};
use regex::{Regex, RegexBuilder};

use crate::base::{Avanzamento, Ferma, nome, ordina_percorsi, radice, suffisso, suffisso_minuscolo, testo};
use crate::documenti;
use crate::lingua::{t, tf};
use crate::media::{Spostamento, accompagnatori, nome_sicuro, pulisci_titolo};
use crate::rinomina::{ESTENSIONI_FOTO, data_scatto};
use crate::sicuro::{data_modifica, tutti};

#[cfg(test)]
mod prove;

pub const AUDIO: &[&str] = &[".mp3", ".flac", ".m4a", ".m4b", ".aac", ".ogg", ".opus", ".wav", ".wma", ".aiff", ".ape"];
pub const LIBRI: &[&str] = &[".epub", ".pdf", ".mobi", ".azw3", ".azw", ".fb2", ".djvu"];
pub const FUMETTI: &[&str] = &[".cbz", ".cbr", ".cb7", ".cbt"];
const FOTO_ALTRE: &[&str] = &[".gif", ".cr2", ".nef", ".arw", ".dng"];
pub const FILMATI_CASA: &[&str] = &[".mp4", ".mov", ".avi", ".3gp"];
pub const IMMAGINI: &[&str] = &[".jpg", ".jpeg", ".png"];
/// I tipi di raccolta.
pub const TIPI: &[&str] = &["musica", "audiolibri", "libri", "fumetti", "foto"];
/// Oltre questa dimensione ComicInfo.xml e .opf non si leggono.
const TETTO_XML: u64 = 1_000_000;

fn foto(est: &str) -> bool {
    ESTENSIONI_FOTO.contains(&est) || FOTO_ALTRE.contains(&est)
}

/// Le estensioni di un tipo di raccolta (minuscole, col punto).
pub fn estensioni(tipo: &str) -> Vec<&'static str> {
    match tipo {
        "musica" => AUDIO.iter().copied().filter(|e| *e != ".m4b").collect(),
        "audiolibri" => AUDIO.to_vec(),
        "libri" => LIBRI.to_vec(),
        "fumetti" => FUMETTI.to_vec(),
        "foto" => ESTENSIONI_FOTO.iter().chain(FOTO_ALTRE).chain(FILMATI_CASA).copied().collect(),
        _ => Vec::new(),
    }
}

/// Quello che si sa di un file della raccolta.
#[derive(Debug, Clone, PartialEq)]
pub struct Elemento {
    pub file: PathBuf,
    pub tipo: String,
    pub titolo: String,
    /// artista o autore
    pub autore: String,
    /// album o serie
    pub album: String,
    pub anno: String,
    /// traccia, o numero del volume/capitolo
    pub numero: Option<f64>,
    pub disco: u32,
    /// fumetti: true = volume, false = numero/capitolo
    pub volume: bool,
    /// foto: la data viene dall'EXIF (scatto), non dal file
    pub scatto: bool,
}

impl Elemento {
    pub fn nuovo(file: &Path, tipo: &str) -> Self {
        Elemento {
            file: file.to_path_buf(),
            tipo: tipo.to_string(),
            titolo: String::new(),
            autore: String::new(),
            album: String::new(),
            anno: String::new(),
            numero: None,
            disco: 1,
            volume: false,
            scatto: false,
        }
    }
}

/// I file di quel tipo, niente nascosti, in ordine.
pub fn elenco(cartella: &Path, tipo: &str, sottocartelle: bool) -> Vec<PathBuf> {
    let est = estensioni(tipo);
    let mut v: Vec<PathBuf> = tutti(cartella, sottocartelle, None)
        .filter(|p| est.contains(&suffisso_minuscolo(p).as_str()) && p.is_file() && !nome(p).starts_with('.'))
        // solo cloud: tag, ComicInfo e copertine si leggono dal file, e leggerlo lo scarica: fuori
        // dall'elenco (contato), cosi' non finisce nemmeno nel riordino con i campi vuoti
        .filter(|p| !crate::nuvola::da_saltare(p))
        .collect();
    ordina_percorsi(&mut v);
    v
}

/// I tag audio che servono (il primo valore di ognuno); file rotto = nessuno.
fn tag(p: &Path) -> BTreeMap<&'static str, String> {
    let mut out = BTreeMap::new();
    if crate::nuvola::da_saltare(p) {
        return out; // solo cloud: leggerlo lo scarica
    }
    let Ok(f) = lofty::read_from_path(p) else { return out };
    let Some(tag): Option<&Tag> = f.primary_tag().or_else(|| f.first_tag()) else { return out };
    let g = |k: ItemKey| tag.get_string(k).unwrap_or("").trim().to_string();
    let data = Some(g(ItemKey::RecordingDate)).filter(|s| !s.is_empty()).unwrap_or_else(|| g(ItemKey::Year));
    for (k, v) in [
        ("artist", g(ItemKey::TrackArtist)),
        ("albumartist", g(ItemKey::AlbumArtist)),
        ("album", g(ItemKey::AlbumTitle)),
        ("title", g(ItemKey::TrackTitle)),
        ("date", data),
        ("tracknumber", g(ItemKey::TrackNumber)),
        ("discnumber", g(ItemKey::DiscNumber)),
    ] {
        out.insert(k, v);
    }
    out
}

fn regex(testo: &str) -> Option<Regex> {
    Regex::new(testo).ok()
}

static INTERO: LazyLock<Option<Regex>> = LazyLock::new(|| regex(r"\A\s*(\d+)"));
static ANNO: LazyLock<Option<Regex>> = LazyLock::new(|| regex(r"\(((?:19|20)\d\d)\)"));
static PARENTESI: LazyLock<Option<Regex>> = LazyLock::new(|| regex(r"\([^)]*\)|\[[^\]]*\]"));
static SPAZI: LazyLock<Option<Regex>> = LazyLock::new(|| regex(r"\s+"));
static DECIMALE: LazyLock<Option<Regex>> = LazyLock::new(|| regex(r"\A\d+(\.\d+)?\z"));
static NUMERO_FUMETTO: LazyLock<Option<Regex>> = LazyLock::new(|| {
    RegexBuilder::new(concat!(
        r"(?:\b(vol|volume|v|tomo)\.?\s*(\d{1,4})\b)|(?:(?:\b(?:ch|cap|c)\.?\s*|#)(\d{1,4}(?:\.\d)?))|",
        r"(?:[ _-](\d{1,4}(?:\.\d)?)$)"
    ))
    .case_insensitive(true)
    .build()
    .ok()
});

fn intero(s: &str) -> Option<u32> {
    INTERO.as_ref()?.captures(s)?.get(1)?.as_str().parse().ok()
}

fn sostituisci(r: &LazyLock<Option<Regex>>, s: &str, con: &str) -> String {
    match r.as_ref() {
        Some(r) => r.replace_all(s, regex::NoExpand(con)).into_owned(),
        None => s.to_string(),
    }
}

/// «Autore - Titolo» -> (autore, titolo).
fn da_nome(nome: &str) -> (String, String) {
    match nome.split_once(" - ") {
        Some((a, t)) => (pulisci_titolo(a), pulisci_titolo(t)),
        None => (String::new(), pulisci_titolo(nome)),
    }
}

/// I campi di ComicInfo.xml di un .cbz (vuoto se manca, e' troppo grande o non si legge).
pub fn comicinfo(p: &Path) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if suffisso_minuscolo(p) != ".cbz" {
        return out;
    }
    let leggi = || -> Option<Vec<u8>> {
        crate::nuvola::permetti_lettura(p).ok()?; // solo cloud: leggerlo lo scarica
        let mut z = zip::ZipArchive::new(fs::File::open(p).ok()?).ok()?;
        let nome = z.file_names().flatten().find(|n| n.to_lowercase() == "comicinfo.xml")?.to_string();
        let voce = z.by_name(&nome).ok()?;
        if voce.size() > TETTO_XML {
            return None;
        }
        let mut dati = Vec::new();
        voce.take(TETTO_XML + 1).read_to_end(&mut dati).ok()?;
        Some(dati)
    };
    let Some(dati) = leggi() else { return out };
    let testo = String::from_utf8_lossy(dati.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&dati)).trim().to_string();
    if testo.contains("<!DOCTYPE") || testo.contains("<!ENTITY") {
        return out;
    }
    let Ok(albero) = documenti::xml::Albero::nuovo(&testo) else { return out };
    let figli = albero.get(0).map(|r| r.figli.clone()).unwrap_or_default();
    for k in ["Series", "Number", "Volume", "Title", "Year", "Writer"] {
        let v = figli
            .iter()
            .filter_map(|&i| albero.get(i))
            .find(|el| el.locale == k)
            .map(|el| el.testo_diretto.trim().to_string())
            .unwrap_or_default();
        out.insert(k.to_string(), v);
    }
    out
}

fn fumetto(p: &Path) -> Elemento {
    let mut e = Elemento::nuovo(p, "fumetti");
    let nome_file = radice(p).replace('_', " ");
    e.anno = ANNO
        .as_ref()
        .and_then(|r| r.captures(&nome_file))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();
    let n = sostituisci(&PARENTESI, &nome_file, " ");
    let n = sostituisci(&SPAZI, &n, " ").trim().to_string();
    match NUMERO_FUMETTO.as_ref().and_then(|r| r.captures(&n)) {
        Some(c) => {
            e.volume = c.get(1).is_some();
            e.numero = c.get(2).or_else(|| c.get(3)).or_else(|| c.get(4)).and_then(|m| m.as_str().parse().ok());
            let inizio = c.get(0).map_or(0, |m| m.start());
            e.album = n[..inizio].trim_matches([' ', '-', '.']).to_string();
        }
        None => e.album = n,
    }
    if e.album.is_empty() {
        // «v01.cbz»: la serie e' la cartella
        e.album = p.parent().map(nome).unwrap_or_default();
    }
    let ci = comicinfo(p);
    let campo = |k: &str| ci.get(k).cloned().unwrap_or_default();
    if !campo("Series").is_empty() {
        (e.album, e.titolo, e.autore) = (campo("Series"), campo("Title"), campo("Writer"));
        if !campo("Year").is_empty() {
            e.anno = campo("Year");
        }
        for (k, vol) in [("Number", false), ("Volume", true)] {
            let v = campo(k);
            if DECIMALE.as_ref().is_some_and(|r| r.is_match(&v)) {
                e.numero = v.parse().ok();
                e.volume = vol;
                break;
            }
        }
    }
    e
}

/// Titolo e autore da un .opf accanto al libro (Calibre).
fn opf(f: &Path) -> BTreeMap<&'static str, String> {
    let mut out = BTreeMap::new();
    let leggi = || -> Option<documenti::xml::Albero> {
        if fs::metadata(f).ok()?.len() > TETTO_XML {
            return None;
        }
        crate::nuvola::permetti_lettura(f).ok()?; // solo cloud: leggerlo lo scarica
        let dati = fs::read(f).ok()?;
        let testo = String::from_utf8_lossy(dati.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&dati)).trim().to_string();
        if testo.contains("<!DOCTYPE") || testo.contains("<!ENTITY") {
            return None;
        }
        documenti::xml::Albero::nuovo(&testo).ok()
    };
    let Some(albero) = leggi() else { return out };
    for k in ["title", "creator"] {
        // il primo elemento con quel nome in uno spazio dei nomi, anche se vuoto
        if let Some(el) = albero.elementi.iter().find(|el| el.locale == k && el.ns.is_some()) {
            out.insert(k, el.testo_diretto.trim().to_string());
        }
    }
    out
}

fn primo_non_vuoto(v: &[&str]) -> String {
    v.iter().find(|s| !s.is_empty()).map(|s| s.to_string()).unwrap_or_default()
}

/// Quello che si capisce del file. `radice`: la cartella della raccolta (per gli audiolibri: un
/// libro con una cartella sua prende il nome da quella).
pub fn leggi(file: &Path, tipo: &str, radice_raccolta: Option<&Path>) -> Elemento {
    let p = file;
    let mut e = Elemento::nuovo(p, tipo);
    e.titolo = radice(p);
    let sopra = p.parent().unwrap_or(Path::new(""));
    match tipo {
        "musica" => {
            let t = tag(p);
            let g = |k: &str| t.get(k).cloned().unwrap_or_default();
            e.autore = primo_non_vuoto(&[&g("albumartist"), &g("artist")]);
            e.album = g("album");
            e.titolo = primo_non_vuoto(&[&g("title"), &radice(p)]);
            e.anno = g("date").chars().take(4).collect();
            e.numero = intero(&g("tracknumber")).map(f64::from);
            e.disco = intero(&g("discnumber")).filter(|d| *d > 0).unwrap_or(1);
        }
        "audiolibri" => {
            let t = tag(p);
            let g = |k: &str| t.get(k).cloned().unwrap_or_default();
            let sua = radice_raccolta.is_some_and(|r| sopra != r); // il libro ha una cartella sua
            let (autore, titolo) = da_nome(&if sua { nome(sopra) } else { radice(p) });
            e.autore = primo_non_vuoto(&[&g("albumartist"), &g("artist"), &autore]);
            let nonno = sopra.parent().unwrap_or(Path::new(""));
            if sua && e.autore.is_empty() && radice_raccolta.is_some_and(|r| nonno != r) {
                e.autore = nome(nonno); // gia' in Autore/Titolo
            }
            e.album = primo_non_vuoto(&[&g("album"), &titolo]);
            e.anno = g("date").chars().take(4).collect();
            e.numero = intero(&g("tracknumber")).map(f64::from);
        }
        "libri" => {
            let m = if documenti::gestito(p) { documenti::leggi(p).unwrap_or_default() } else { BTreeMap::new() };
            let o = opf(&p.with_extension("opf"));
            let (autore, titolo) = da_nome(&radice(p));
            let g = |k: &str| m.get(k).map(|s| s.trim().to_string()).unwrap_or_default();
            let go = |k: &str| o.get(k).cloned().unwrap_or_default();
            e.titolo = primo_non_vuoto(&[&go("title"), &g("title"), &titolo]);
            e.autore = primo_non_vuoto(&[&go("creator"), &g("artist"), &autore]);
        }
        "fumetti" => return fumetto(p),
        "foto" => {
            let data = if foto(&suffisso_minuscolo(p)) { data_scatto(p) } else { None };
            let quando = data.or_else(|| data_modifica(p));
            e.anno = quando.map(|d| d.format("%Y-%m").to_string()).unwrap_or_default();
            e.scatto = data.is_some();
            e.titolo = if e.scatto { "scatto".to_string() } else { t("data del file") };
        }
        _ => {}
    }
    e
}

/// 2 -> «02»; 2.5 -> «02.5».
fn num(n: f64, cifre: usize) -> String {
    let intera = n.trunc() as i64;
    if n == n.trunc() {
        format!("{intera:0cifre$}")
    } else {
        format!("{intera:0cifre$}.{}", ((n % 1.0) * 10.0).round() as i64)
    }
}

/// (destinazione, motivo se non si puo').
pub fn destinazione_di(e: &Elemento, radice_libreria: &Path, piu_dischi: bool) -> (Option<PathBuf>, String) {
    let est = suffisso_minuscolo(&e.file);
    let r = radice_libreria;
    match e.tipo.as_str() {
        "foto" => {
            let anno: String = e.anno.chars().take(4).collect();
            let mut a = r.to_path_buf();
            if !anno.is_empty() {
                a = a.join(anno).join(&e.anno);
            }
            (Some(a.join(nome(&e.file))), String::new())
        }
        "musica" => {
            if e.autore.is_empty() || e.album.is_empty() {
                return (None, t("mancano i tag artista/album"));
            }
            let anno = if !e.anno.is_empty() && e.anno.chars().all(|c| c.is_ascii_digit()) {
                format!(" ({})", e.anno)
            } else {
                String::new()
            };
            let album = nome_sicuro(&e.album) + &anno;
            let numero = match e.numero {
                None => String::new(),
                Some(n) => {
                    format!("{}{:02} - ", if piu_dischi { format!("{}-", e.disco) } else { String::new() }, n as i64)
                }
            };
            let file = format!("{numero}{}{est}", nome_sicuro(&e.titolo));
            (Some(r.join(nome_sicuro(&e.autore)).join(album).join(file)), String::new())
        }
        "audiolibri" => {
            if e.autore.is_empty() || e.album.is_empty() {
                return (None, t("autore o titolo sconosciuti"));
            }
            (Some(r.join(nome_sicuro(&e.autore)).join(nome_sicuro(&e.album)).join(nome(&e.file))), String::new())
        }
        "libri" => {
            if e.autore.is_empty() || e.titolo.is_empty() {
                return (None, t("autore o titolo sconosciuti"));
            }
            let (ti, au) = (nome_sicuro(&e.titolo), nome_sicuro(&e.autore));
            (Some(r.join(&au).join(&ti).join(format!("{ti} - {au}{est}"))), String::new())
        }
        _ => {
            let serie = nome_sicuro(&e.album);
            let file = match e.numero {
                None => format!("{serie}{est}"),
                Some(n) if e.volume => format!("{serie} v{}{est}", num(n, 2)),
                Some(n) => format!("{serie} #{}{est}", num(n, 3)),
            };
            (Some(r.join(&serie).join(file)), String::new())
        }
    }
}

/// Il piano del riordino (da eseguire con [`crate::media::esegui_riordino`]). `destinazione`
/// `None` = la cartella stessa. Fermato a meta' = piano vuoto.
pub fn piano_riordino(
    sorgente: &Path,
    tipo: &str,
    destinazione: Option<&Path>,
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
) -> Vec<Spostamento> {
    let s = sorgente;
    let d = destinazione.unwrap_or(s);
    let lista = elenco(s, tipo, true);
    let mut letti = Vec::new();
    for (n, p) in lista.iter().enumerate() {
        if ferma.is_some_and(Ferma::richiesto) {
            return Vec::new();
        }
        letti.push(leggi(p, tipo, Some(s)));
        if let Some(av) = avanzamento {
            av(n + 1, lista.len());
        }
    }
    let dischi: HashSet<(String, String)> =
        letti.iter().filter(|e| e.disco > 1).map(|e| (e.autore.clone(), e.album.clone())).collect();
    let est = estensioni(tipo);
    let mut piano: Vec<Spostamento> = Vec::new();
    let mut per_cartella: Vec<(PathBuf, BTreeSet<Option<PathBuf>>)> = Vec::new();
    let mut annota = |cartella: &Path, meta: Option<PathBuf>| match per_cartella.iter_mut().find(|(c, _)| c == cartella)
    {
        Some((_, m)) => {
            m.insert(meta);
        }
        None => per_cartella.push((cartella.to_path_buf(), BTreeSet::from([meta]))),
    };
    for e in &letti {
        let sopra = e.file.parent().unwrap_or(Path::new("")).to_path_buf();
        let (a, motivo) = destinazione_di(e, d, dischi.contains(&(e.autore.clone(), e.album.clone())));
        let Some(a) = a else {
            piano.push(Spostamento {
                da: e.file.clone(),
                a: e.file.clone(),
                tipo: tipo.to_string(),
                extra: Vec::new(),
                nota: motivo,
            });
            annota(&sopra, None);
            continue;
        };
        annota(&sopra, a.parent().map(Path::to_path_buf));
        let extra: Vec<(PathBuf, PathBuf)> = if tipo == "foto" {
            Vec::new()
        } else {
            accompagnatori(&e.file)
                .into_iter()
                .filter(|(f, _)| !est.contains(&suffisso_minuscolo(f).as_str()))
                .map(|(f, resto)| {
                    let dest = a.with_file_name(format!("{}{resto}", radice(&a)));
                    (f, dest)
                })
                .collect()
        };
        piano.push(Spostamento { da: e.file.clone(), a, tipo: tipo.to_string(), extra, nota: String::new() });
    }
    // copertina e metadati della cartella seguono solo se tutta la cartella va nello stesso posto
    if ["musica", "audiolibri", "libri"].contains(&tipo) {
        for (cartella, mete) in &per_cartella {
            let mut mete_iter = mete.iter();
            let (Some(Some(meta)), None) = (mete_iter.next(), mete_iter.next()) else { continue };
            if cartella == s {
                continue;
            }
            let Some(primo) = piano.iter_mut().find(|x| x.da.parent() == Some(cartella.as_path())) else { continue };
            let gia: HashSet<PathBuf> = primo.extra.iter().map(|(x, _)| x.clone()).collect();
            let mut vicini: Vec<PathBuf> =
                fs::read_dir(cartella).map(|r| r.flatten().map(|v| v.path()).collect()).unwrap_or_default();
            ordina_percorsi(&mut vicini);
            for f in vicini {
                let r = radice(&f).to_lowercase();
                let e = suffisso_minuscolo(&f);
                if f.is_file()
                    && ["cover", "folder", "poster", "metadata", "album", "desc"].contains(&r.as_str())
                    && !gia.contains(&f)
                    && (IMMAGINI.contains(&e.as_str()) || [".opf", ".nfo", ".txt"].contains(&e.as_str()))
                {
                    let dest = meta.join(nome(&f));
                    primo.extra.push((f, dest));
                }
            }
        }
    }
    let mut presi: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for mut x in piano {
        let mosse: Vec<(PathBuf, PathBuf)> =
            std::iter::once((x.da.clone(), x.a.clone())).chain(x.extra.iter().cloned()).collect();
        if x.nota.is_empty() {
            if mosse.iter().all(|(da, a)| da == a) {
                continue;
            }
            for (da, a) in &mosse {
                let chiave = testo(a).to_lowercase();
                if presi.contains(&chiave) || (a.exists() && testo(da).to_lowercase() != chiave) {
                    x.nota = t("destinazione già occupata");
                }
                presi.insert(chiave);
            }
        }
        out.push(x);
    }
    out
}

pub(crate) fn ha_copertina(cartella: &Path) -> bool {
    ["cover", "folder", "poster"].iter().any(|n| IMMAGINI.iter().any(|e| cartella.join(format!("{n}{e}")).exists()))
}

/// Gruppi in ordine di arrivo.
struct Gruppi<V> {
    voci: Vec<(String, V)>,
}

impl<V: Default> Gruppi<V> {
    fn new() -> Self {
        Gruppi { voci: Vec::new() }
    }

    fn di(&mut self, chiave: String) -> &mut V {
        let i = match self.voci.iter().position(|(k, _)| *k == chiave) {
            Some(i) => i,
            None => {
                self.voci.push((chiave, V::default()));
                self.voci.len() - 1
            }
        };
        &mut self.voci[i].1
    }
}

/// I problemi della raccolta: (dove, cosa). Fermato a meta' = quelli trovati fin li'.
pub fn controllo(
    cartella: &Path,
    tipo: &str,
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
) -> Vec<(String, String)> {
    let lista = elenco(cartella, tipo, true);
    let mut out: Vec<(String, String)> = Vec::new();
    let mut uguali: Gruppi<Vec<PathBuf>> = Gruppi::new();
    let mut serie: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
    let mut cartelle: BTreeSet<PathBuf> = BTreeSet::new();
    for (n, p) in lista.iter().enumerate() {
        if ferma.is_some_and(Ferma::richiesto) {
            break;
        }
        let e = leggi(p, tipo, Some(cartella));
        if let Some(av) = avanzamento {
            av(n + 1, lista.len());
        }
        match tipo {
            "foto" => {
                if !e.scatto {
                    out.push((testo(p), t("senza data di scatto: uso quella del file")));
                }
                continue;
            }
            "musica" => match e.numero {
                Some(num) if !e.autore.is_empty() && !e.album.is_empty() => {
                    serie.entry(format!("{} - {} - {}", e.autore, e.album, e.disco)).or_default().insert(num as i64);
                    let chiave = [
                        e.autore.to_lowercase(),
                        e.album.to_lowercase(),
                        e.disco.to_string(),
                        num.to_string(),
                        e.titolo.to_lowercase(),
                    ];
                    uguali.di(chiave.join("\u{1f}")).push(p.clone());
                }
                _ => out.push((testo(p), t("tag incompleti (artista, album o traccia)"))),
            },
            "fumetti" => {
                if suffisso_minuscolo(p) == ".cbz" && comicinfo(p).is_empty() {
                    out.push((testo(p), t("manca ComicInfo.xml")));
                }
                if let Some(num) = e.numero {
                    let quale = if e.volume { "volume" } else { "numero" };
                    serie.entry(format!("{} - {quale}", e.album)).or_default().insert(num as i64);
                    let chiave = [e.album.to_lowercase(), e.volume.to_string(), num.to_string()];
                    uguali.di(chiave.join("\u{1f}")).push(p.clone());
                }
            }
            "libri" => {
                let chiave = [e.titolo.to_lowercase(), e.autore.to_lowercase(), suffisso_minuscolo(p)];
                uguali.di(chiave.join("\u{1f}")).push(p.clone());
                let mut manca: Vec<&str> = if e.autore.is_empty() { vec!["autore"] } else { Vec::new() };
                let sopra = p.parent().unwrap_or(Path::new(""));
                if !p.with_extension("opf").exists() && !sopra.join("metadata.opf").exists() {
                    manca.push("metadati .opf");
                }
                if !ha_copertina(sopra) && !IMMAGINI.iter().any(|x| p.with_extension(&x[1..]).exists()) {
                    manca.push("copertina");
                }
                if !manca.is_empty() {
                    out.push((testo(p), format!("manca: {}", manca.join(", "))));
                }
            }
            _ => {}
        }
        if tipo == "musica" || tipo == "audiolibri" {
            cartelle.insert(p.parent().unwrap_or(Path::new("")).to_path_buf());
        }
    }
    for c in &cartelle {
        let mut manca: Vec<&str> = if ha_copertina(c) { Vec::new() } else { vec!["copertina"] };
        if tipo == "audiolibri" && !c.join("metadata.opf").exists() {
            manca.push("metadata.opf");
        }
        if !manca.is_empty() {
            out.push((testo(c), format!("manca: {}", manca.join(", "))));
        }
    }
    for (chiave, numeri) in &serie {
        let massimo = numeri.iter().max().copied().unwrap_or(0);
        let salti: Vec<i64> = (1..=massimo).filter(|n| !numeri.contains(n)).collect();
        if !salti.is_empty() {
            let mut testo_salti = salti.iter().take(30).map(i64::to_string).collect::<Vec<_>>().join(", ");
            if salti.len() > 30 {
                testo_salti.push_str(" ...");
            }
            out.push((chiave.clone(), format!("mancano: {testo_salti}")));
        }
    }
    for (_, files) in uguali.voci {
        if files.len() > 1 {
            out.push((files.iter().map(|f| testo(f)).collect::<Vec<_>>().join(" | "), t("stesso contenuto due volte")));
        }
    }
    out
}

fn formato_immagine(f: image::ImageFormat) -> String {
    match f {
        image::ImageFormat::Jpeg => "JPEG".into(),
        image::ImageFormat::Png => "PNG".into(),
        image::ImageFormat::Gif => "GIF".into(),
        image::ImageFormat::WebP => "WEBP".into(),
        image::ImageFormat::Tiff => "TIFF".into(),
        image::ImageFormat::Bmp => "BMP".into(),
        altro => format!("{altro:?}").to_uppercase(),
    }
}

/// Una riga di informazioni tecniche (durata e qualita' dell'audio, pagine, dimensioni).
pub fn info_tecniche(file: &Path, tipo: &str) -> String {
    let p = file;
    if crate::nuvola::da_saltare(p) {
        return String::new(); // solo cloud: leggerlo lo scarica
    }
    let est_maiuscola = suffisso(p).trim_start_matches('.').to_uppercase();
    let non_leggibile = |perche: &dyn std::fmt::Display| tf("non leggibile ({0})", &[perche]);
    match tipo {
        "musica" | "audiolibri" => {
            let f = match lofty::read_from_path(p) {
                Ok(f) => f,
                Err(e) => return non_leggibile(&e),
            };
            let i = f.properties();
            let secondi = i.duration().as_secs();
            let (m, s) = (secondi / 60, secondi % 60);
            let mut parti = vec![
                if m >= 60 { format!("{}h {:02}m", m / 60, m % 60) } else { format!("{m}:{s:02}") },
                est_maiuscola,
            ];
            if let Some(b) = i.audio_bitrate().filter(|b| *b > 0) {
                parti.push(format!("{b} kb/s"));
            }
            if let Some(sr) = i.sample_rate().filter(|s| *s > 0) {
                parti.push(format!("{} kHz", f64::from(sr) / 1000.0));
            }
            if let Some(bit) = i.bit_depth().filter(|b| *b > 0) {
                parti.push(format!("{bit} bit"));
            }
            parti.join(", ")
        }
        "fumetti" => {
            if suffisso_minuscolo(p) != ".cbz" {
                return est_maiuscola;
            }
            let z = match fs::File::open(p)
                .map_err(|e| e.to_string())
                .and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string()))
            {
                Ok(z) => z,
                Err(e) => return non_leggibile(&e),
            };
            let pagine = z
                .file_names()
                .flatten()
                .filter(|n| {
                    let n = n.to_lowercase();
                    IMMAGINI.iter().chain(&[".webp"]).any(|e| n.ends_with(e))
                })
                .count();
            format!("{pagine} pagine")
        }
        "libri" => {
            if suffisso_minuscolo(p) != ".pdf" {
                return est_maiuscola;
            }
            match crate::pdf_cbz::pagine(p).filter(|n| *n > 0) {
                Some(n) => tf("PDF, {0} pagine", &[&n]),
                None => t("PDF non leggibile"),
            }
        }
        _ => {
            let lettore = image::ImageReader::open(p).and_then(|r| r.with_guessed_format());
            let lettore = match lettore {
                Ok(r) => r,
                Err(e) => return non_leggibile(&e),
            };
            let Some(formato) = lettore.format() else { return non_leggibile(&"?") };
            match lettore.into_dimensions() {
                Ok((w, h)) => format!("{w}x{h} {}", formato_immagine(formato)),
                Err(e) => non_leggibile(&e),
            }
        }
    }
}
