// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Tag dei file audio (mp3, m4a/m4b, flac, ogg, opus, wv, mpc: libreria lofty), copertine
//! incorporate ([`crate::copertina`]) e metadati di PDF ed EPUB ([`crate::documenti`]).
//!
//! Regole: prima l'anteprima, si scrivono solo i campi che cambiano, ogni file e' riletto dopo il
//! salvataggio (se non torna, l'originale resta com'era: si lavora su una copia accanto, che
//! prende il suo posto solo alla fine), e ogni modifica va nel registro: si puo' annullare, a
//! patto che il file non sia stato cambiato nel frattempo.
//!
//! Differenze dalla versione Python: i file .tta non ci sono piu' (lofty non li legge); nei
//! file .wv e .mpc i campi hanno i nomi APE standard (Title, Artist, Album Artist, Year, Track,
//! Disc...); una data come «2021.5.3» si scrive «2021-05-03» (il formato che ID3 sa tenere).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use lofty::TextEncoding;
use lofty::ape::{ApeItem, ApeTag};
use lofty::config::{ParseOptions, ParsingMode, WriteOptions};
use lofty::file::{AudioFile, FileType};
use lofty::flac::FlacFile;
use lofty::id3::v2::{CommentFrame, Frame, FrameId, Id3v2Tag, TextInformationFrame, TimestampFrame};
use lofty::mp4::{Atom, AtomData, AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::musepack::MpcFile;
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OggPictureStorage, OpusFile, SpeexFile, VorbisFile};
use lofty::probe::Probe;
use lofty::tag::items::Timestamp;
use lofty::tag::{Accessor, ItemValue, TagExt};
use lofty::wavpack::WavPackFile;
use regex::Regex;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::base::{
    Avanzamento, Errore, Esito, Ferma, naturale, nome, nome_provvisorio, ordina_percorsi, radice, suffisso,
    suffisso_minuscolo, testo,
};
use crate::copertina::{self, Copertina};
use crate::documenti;
use crate::lingua::{t, tf};
use crate::sicuro::{adesso, cartella_dati, copia2, riscrivi, scrivi_nuovo, tutti};

#[cfg(test)]
mod prove;

/// I campi, nell'ordine in cui si mostrano.
pub const CAMPI: &[&str] =
    &["title", "artist", "albumartist", "album", "date", "tracknumber", "discnumber", "genre", "composer", "comment"];
/// Scritto in un campo = cancella quel tag (nella copertina: toglie la copertina).
pub const VUOTO: &str = "<vuoto>";
/// I file audio con i tag (minuscole, col punto); con PDF ed EPUB fanno [`estensioni`].
pub const ESTENSIONI_AUDIO: &[&str] = &[".mp3", ".m4a", ".m4b", ".flac", ".ogg", ".oga", ".opus", ".wv", ".mpc"];
const NUMERICI: &[&str] = &["tracknumber", "discnumber"];
/// Oltre questa lunghezza (in caratteri) un valore e' rifiutato.
pub const MASSIMO: usize = 500;

/// Tutti i file che passano da questo modulo: audio, PDF, EPUB.
pub fn estensioni() -> Vec<&'static str> {
    ESTENSIONI_AUDIO.iter().chain(documenti::ESTENSIONI).copied().collect()
}

/// Il nome del campo da mostrare («Titolo», «Artista»...).
pub fn etichetta(campo: &str) -> String {
    match campo {
        "title" => t("Titolo"),
        "artist" => t("Artista"),
        "albumartist" => t("Artista album"),
        "album" => t("Album"),
        "date" => t("Anno"),
        "tracknumber" => t("Traccia"),
        "discnumber" => t("Numero disco"),
        "genre" => t("Genere"),
        "composer" => t("Compositore"),
        "comment" => t("Commento"),
        altro => altro.to_string(),
    }
}

/// Caratteri che girano il testo o lo spezzano in modo invisibile: via da ogni valore.
fn vietato(c: char) -> bool {
    matches!(c as u32, 0x061C | 0x200E | 0x200F | 0x2028 | 0x2029 | 0xFEFF | 0x202A..=0x202E | 0x2066..=0x2069)
}

fn regex(testo: &str) -> Option<Regex> {
    Regex::new(testo).ok()
}

static NUMERO: LazyLock<Option<Regex>> = LazyLock::new(|| regex(r"\A[0-9]{1,4}(/[0-9]{1,4})?\z"));
static DATA: LazyLock<Option<Regex>> =
    LazyLock::new(|| regex(r"\A([0-9]{4})(?:[-./]([0-9]{1,2})(?:[-./]([0-9]{1,2}))?)?\z"));
static CAMPO_MODELLO: LazyLock<Option<Regex>> = LazyLock::new(|| regex(r"\{(\w+)\}"));

fn combacia(r: &LazyLock<Option<Regex>>, testo: &str) -> bool {
    r.as_ref().is_some_and(|r| r.is_match(testo))
}

/// Testo pronto da scrivere; `None` = cancella il tag. Errore se il valore non e' valido.
pub fn pulisci(campo: &str, valore: &str) -> Esito<Option<String>> {
    if valore.trim() == VUOTO {
        return Ok(None);
    }
    // via solo controlli (a-capo compresi) e caratteri che girano il testo: spazi speciali ed emoji restano
    let v: String = valore.chars().filter(|c| !vietato(*c) && !c.is_control()).collect();
    let mut v = v.trim().to_string();
    if v.chars().count() > MASSIMO {
        return Err(Errore::valore(tf("{0}: massimo 500 caratteri", &[&etichetta(campo)])));
    }
    if NUMERICI.contains(&campo) && !v.is_empty() {
        if !combacia(&NUMERO, &v) {
            return Err(Errore::valore(tf("{0}: serve un numero (3 oppure 3/12)", &[&etichetta(campo)])));
        }
        if let Ok(n) = v.parse::<u32>() {
            v = n.to_string(); // «03» = «3»
        }
    }
    if campo == "date" && !v.is_empty() {
        v = data(&v).ok_or_else(|| Errore::valore(t("Anno: scrivi 2021 oppure 2021-05-03")))?;
    }
    Ok((!v.is_empty()).then_some(v))
}

/// «2021», «2021-5», «2021.05.03» -> «2021», «2021-05», «2021-05-03»; `None` se non e' una data.
fn data(v: &str) -> Option<String> {
    let c = DATA.as_ref()?.captures(v)?;
    let anno = c.get(1)?.as_str();
    let mut out = anno.to_string();
    if let Some(m) = c.get(2) {
        let mese: u32 = m.as_str().parse().ok()?;
        if !(1..=12).contains(&mese) {
            return None;
        }
        out.push_str(&format!("-{mese:02}"));
    }
    if let Some(g) = c.get(3) {
        let giorno: u32 = g.as_str().parse().ok()?;
        if !(1..=31).contains(&giorno) {
            return None;
        }
        out.push_str(&format!("-{giorno:02}"));
    }
    Some(out)
}

// --- lettura e scrittura dei tag audio --------------------------------------------------------

/// Le famiglie di tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Famiglia {
    Id3,
    Mp4,
    Flac,
    Ogg(FileType),
    Ape(FileType),
}

/// I tag di un file, come stanno.
enum Nativo {
    Id3(Id3v2Tag),
    Mp4(Ilst),
    Vorbis(VorbisComments),
    Ape(ApeTag),
}

fn errore_lofty(e: impl std::fmt::Display) -> Errore {
    Errore::valore(e.to_string())
}

fn non_supportato() -> Errore {
    Errore::valore(t("formato audio non supportato"))
}

/// Il formato vero del file (non l'estensione).
fn famiglia(p: &Path) -> Esito<Famiglia> {
    fs::metadata(p)?;
    crate::nuvola::permetti_lettura(p)?; // solo cloud: leggerlo lo scarica
    // file che manca = errore di sistema
    let tipo = Probe::open(p).map_err(errore_lofty)?.guess_file_type()?.file_type().ok_or_else(non_supportato)?;
    match tipo {
        FileType::Mpeg => Ok(Famiglia::Id3),
        FileType::Mp4 => Ok(Famiglia::Mp4),
        FileType::Flac => Ok(Famiglia::Flac),
        FileType::Vorbis | FileType::Opus | FileType::Speex => Ok(Famiglia::Ogg(tipo)),
        FileType::WavPack | FileType::Mpc => Ok(Famiglia::Ape(tipo)),
        _ => Err(non_supportato()),
    }
}

fn leggi_nativo(p: &Path, fam: Famiglia) -> Esito<Nativo> {
    let o = ParseOptions::new().parsing_mode(ParsingMode::BestAttempt);
    let mut f = File::open(p)?;
    Ok(match fam {
        Famiglia::Id3 => {
            Nativo::Id3(MpegFile::read_from(&mut f, o).map_err(errore_lofty)?.id3v2().cloned().unwrap_or_default())
        }
        Famiglia::Mp4 => {
            Nativo::Mp4(Mp4File::read_from(&mut f, o).map_err(errore_lofty)?.ilst().cloned().unwrap_or_default())
        }
        Famiglia::Flac => {
            let ff = FlacFile::read_from(&mut f, o).map_err(errore_lofty)?;
            let mut vc = ff.vorbis_comments().cloned().unwrap_or_default();
            // le immagini dei blocchi PICTURE: chi salva i commenti riscrive anche quelle
            for (pic, info) in OggPictureStorage::pictures(&ff).iter().cloned() {
                vc.insert_picture(pic, Some(info)).map_err(errore_lofty)?;
            }
            Nativo::Vorbis(vc)
        }
        Famiglia::Ogg(FileType::Opus) => {
            Nativo::Vorbis(OpusFile::read_from(&mut f, o).map_err(errore_lofty)?.vorbis_comments().clone())
        }
        Famiglia::Ogg(FileType::Speex) => {
            Nativo::Vorbis(SpeexFile::read_from(&mut f, o).map_err(errore_lofty)?.vorbis_comments().clone())
        }
        Famiglia::Ogg(_) => {
            Nativo::Vorbis(VorbisFile::read_from(&mut f, o).map_err(errore_lofty)?.vorbis_comments().clone())
        }
        Famiglia::Ape(FileType::WavPack) => {
            Nativo::Ape(WavPackFile::read_from(&mut f, o).map_err(errore_lofty)?.ape().cloned().unwrap_or_default())
        }
        Famiglia::Ape(_) => {
            Nativo::Ape(MpcFile::read_from(&mut f, o).map_err(errore_lofty)?.ape().cloned().unwrap_or_default())
        }
    })
}

fn id(codice: &'static str) -> FrameId<'static> {
    FrameId::Valid(Cow::Borrowed(codice))
}

fn codice_id3(campo: &str) -> Option<&'static str> {
    Some(match campo {
        "title" => "TIT2",
        "artist" => "TPE1",
        "albumartist" => "TPE2",
        "album" => "TALB",
        "date" => "TDRC",
        "tracknumber" => "TRCK",
        "discnumber" => "TPOS",
        "genre" => "TCON",
        "composer" => "TCOM",
        _ => return None,
    })
}

fn atomo_mp4(campo: &str) -> Option<[u8; 4]> {
    Some(match campo {
        "title" => [0xA9, b'n', b'a', b'm'],
        "artist" => [0xA9, b'A', b'R', b'T'],
        "albumartist" => *b"aART",
        "album" => [0xA9, b'a', b'l', b'b'],
        "date" => [0xA9, b'd', b'a', b'y'],
        "genre" => [0xA9, b'g', b'e', b'n'],
        "composer" => [0xA9, b'w', b'r', b't'],
        "comment" => [0xA9, b'c', b'm', b't'],
        _ => return None,
    })
}

fn chiave_vorbis(campo: &str) -> String {
    campo.to_uppercase()
}

fn chiave_ape(campo: &str) -> &'static str {
    match campo {
        "title" => "Title",
        "artist" => "Artist",
        "albumartist" => "Album Artist",
        "album" => "Album",
        "date" => "Year",
        "tracknumber" => "Track",
        "discnumber" => "Disc",
        "genre" => "Genre",
        "composer" => "Composer",
        _ => "Comment",
    }
}

fn divisi(testo: &str) -> Vec<String> {
    testo.split('\0').map(str::to_string).collect()
}

/// I valori di un campo, come stanno nel file (vuoto = campo assente).
fn valori(n: &Nativo, campo: &str) -> Vec<String> {
    match n {
        Nativo::Id3(tag) => match campo {
            "comment" => tag.comments().flat_map(|c| divisi(&c.content)).collect(),
            "genre" => tag.genres().map(|g| g.map(str::to_string).collect()).unwrap_or_default(),
            "date" => match tag.get(&id("TDRC")) {
                Some(Frame::Timestamp(f)) => vec![f.timestamp.to_string()],
                Some(Frame::Text(f)) => divisi(&f.value),
                _ => Vec::new(),
            },
            _ => codice_id3(campo)
                .and_then(|c| tag.get_texts(&id(c)).map(|v| v.map(str::to_string).collect()))
                .unwrap_or_default(),
        },
        Nativo::Mp4(ilst) => {
            let coppia = |n: Option<u32>, tot: Option<u32>| match (n, tot.filter(|t| *t > 0)) {
                (Some(n), Some(tot)) => vec![format!("{n}/{tot}")],
                (Some(n), None) => vec![n.to_string()],
                _ => Vec::new(),
            };
            match campo {
                "tracknumber" => coppia(ilst.track(), ilst.track_total()),
                "discnumber" => coppia(ilst.disk(), ilst.disk_total()),
                _ => atomo_mp4(campo)
                    .and_then(|a| ilst.get(&AtomIdent::Fourcc(a)))
                    .map(|a| {
                        a.data()
                            .filter_map(|d| match d {
                                AtomData::UTF8(s) | AtomData::UTF16(s) => Some(s.clone()),
                                _ => None,
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
            }
        }
        Nativo::Vorbis(vc) => vc.get_all(&chiave_vorbis(campo)).map(str::to_string).collect(),
        Nativo::Ape(ape) => ape
            .get(chiave_ape(campo))
            .and_then(|i| i.text_values().map(|v| v.map(str::to_string).collect()))
            .unwrap_or_default(),
    }
}

/// Mette (o toglie, con `None`) un campo nei tag letti.
fn imposta(n: &mut Nativo, campo: &str, v: Option<&[String]>) -> Esito<()> {
    let v = v.filter(|v| !v.is_empty());
    match n {
        Nativo::Id3(tag) => {
            if campo == "comment" {
                tag.retain(|f| !matches!(f, Frame::Comment(c) if c.description.is_empty()));
                if let Some(v) = v {
                    let c = CommentFrame::new(TextEncoding::UTF8, *b"eng", "", v.join("\0"));
                    tag.insert(Frame::Comment(c));
                }
                return Ok(());
            }
            let Some(codice) = codice_id3(campo) else { return Ok(()) };
            tag.remove(&id(codice)).for_each(drop);
            let Some(v) = v else { return Ok(()) };
            let data = (campo == "date").then(|| v[0].parse::<Timestamp>().ok()).flatten();
            let frame = match data {
                Some(ts) => Frame::Timestamp(TimestampFrame::new(id(codice), TextEncoding::UTF8, ts)),
                None => Frame::Text(TextInformationFrame::new(id(codice), TextEncoding::UTF8, v.join("\0"))),
            };
            tag.insert(frame);
        }
        Nativo::Mp4(ilst) => match campo {
            "tracknumber" | "discnumber" => {
                let traccia = campo == "tracknumber";
                let Some(v) = v else {
                    if traccia {
                        ilst.remove_track()
                    } else {
                        ilst.remove_disk()
                    }
                    return Ok(());
                };
                let (n, tot) = v[0].split_once('/').map_or((v[0].as_str(), None), |(a, b)| (a, Some(b)));
                let numero = |s: &str| s.trim().parse::<u32>().ok().filter(|n| *n <= u32::from(u16::MAX));
                let n = numero(n)
                    .ok_or_else(|| Errore::valore(tf("{0}: serve un numero (3 oppure 3/12)", &[&etichetta(campo)])))?;
                let tot = tot.and_then(numero);
                match (traccia, tot) {
                    (true, Some(tot)) => {
                        ilst.set_track(n);
                        ilst.set_track_total(tot);
                    }
                    (true, None) => {
                        ilst.set_track(n);
                        ilst.remove_track_total();
                    }
                    (false, Some(tot)) => {
                        ilst.set_disk(n);
                        ilst.set_disk_total(tot);
                    }
                    (false, None) => {
                        ilst.set_disk(n);
                        ilst.remove_disk_total();
                    }
                }
            }
            _ => {
                let Some(a) = atomo_mp4(campo) else { return Ok(()) };
                let ident = AtomIdent::Fourcc(a);
                ilst.remove(&ident).for_each(drop);
                if let Some(v) = v
                    && let Some(atomo) = Atom::from_collection(ident, v.iter().cloned().map(AtomData::UTF8).collect())
                {
                    ilst.insert(atomo);
                }
            }
        },
        Nativo::Vorbis(vc) => {
            let k = chiave_vorbis(campo);
            // insert toglie la chiave in ogni forma (title, Title, TITLE), remove solo quella esatta
            vc.insert(k.clone(), v.map(|v| v[0].clone()).unwrap_or_default());
            match v {
                Some(v) => v[1..].iter().for_each(|x| vc.push(k.clone(), x.clone())),
                None => vc.remove(&k).for_each(drop),
            }
        }
        Nativo::Ape(ape) => {
            let k = chiave_ape(campo);
            ape.remove(k);
            if let Some(v) = v {
                ape.insert(ApeItem::new(k.to_string(), ItemValue::Text(v.join("\0"))).map_err(errore_lofty)?);
            }
        }
    }
    Ok(())
}

fn salva(n: &Nativo, p: &Path) -> Esito<()> {
    match n {
        Nativo::Id3(tag) => tag.save_to_path(p, copertina::opzioni_scrittura(Some(tag))),
        Nativo::Mp4(ilst) => ilst.save_to_path(p, WriteOptions::default()),
        Nativo::Vorbis(vc) => vc.save_to_path(p, WriteOptions::default()),
        Nativo::Ape(ape) => ape.save_to_path(p, WriteOptions::default()),
    }
    .map_err(errore_lofty)
}

/// I valori di un campo: `None` = cancella; per ogni campo la lista dei valori.
pub type Grezzi = Vec<(String, Option<Vec<String>>)>;

/// Scrive nei tag audio di `p` (il `_metti` di Python). Si usa su una copia, mai sull'originale.
fn metti(p: &Path, valori: &Grezzi) -> Esito<()> {
    let fam = famiglia(p)?;
    match fam {
        Famiglia::Flac => copertina::controlla_integro(p, None)?,
        Famiglia::Ogg(tipo) => copertina::controlla_integro(p, Some(tipo))?,
        _ => {}
    }
    let mut n = leggi_nativo(p, fam)?;
    for (k, v) in valori {
        imposta(&mut n, k, v.as_deref())?;
    }
    salva(&n, p)
}

/// I valori come stanno nel file (liste), per poterli rimettere identici.
fn grezzi(p: &Path, campi: &[&str]) -> Esito<Grezzi> {
    let n = leggi_nativo(p, famiglia(p)?)?;
    Ok(campi
        .iter()
        .map(|k| {
            let v = valori(&n, k);
            (k.to_string(), (!v.is_empty()).then_some(v))
        })
        .collect())
}

// --- lettura e piano ---------------------------------------------------------------------------

/// I file da mostrare: audio, PDF ed EPUB, niente nascosti, in ordine.
pub fn elenco(cartella: &Path, sottocartelle: bool) -> Vec<PathBuf> {
    let est = estensioni();
    let mut v: Vec<PathBuf> = tutti(cartella, sottocartelle, None)
        .filter(|p| est.contains(&suffisso_minuscolo(p).as_str()) && p.is_file() && !nome(p).starts_with('.'))
        // solo cloud: leggerne i tag lo scarica, quindi fuori dall'elenco (e contato)
        .filter(|p| !crate::nuvola::da_saltare(p))
        .collect();
    ordina_percorsi(&mut v);
    v
}

/// {campo: testo}: piu' valori uniti da «; ». Campo assente = «».
pub fn leggi(p: &Path) -> Esito<BTreeMap<String, String>> {
    crate::nuvola::permetti_lettura(p)?;
    let mut out: BTreeMap<String, String> = CAMPI.iter().map(|k| (k.to_string(), String::new())).collect();
    if documenti::gestito(p) {
        out.extend(documenti::leggi(p)?);
        return Ok(out);
    }
    let n = leggi_nativo(p, famiglia(p)?)?;
    for k in CAMPI {
        out.insert(k.to_string(), valori(&n, k).join("; ").trim().to_string());
    }
    Ok(out)
}

/// Una modifica in anteprima.
#[derive(Debug, Clone, PartialEq)]
pub struct Modifica {
    pub file: PathBuf,
    /// tutti i campi, come letti
    pub prima: BTreeMap<String, String>,
    /// solo quelli che cambiano: campo -> testo, o `None` (cancella)
    pub cambi: Vec<(String, Option<String>)>,
    /// copertina nuova; `None` = non toccare
    pub copertina: Option<Copertina>,
    pub copertina_prima: Copertina,
}

impl Modifica {
    /// «Titolo: vecchio -> nuovo; ...» per l'anteprima.
    pub fn descrizione(&self) -> String {
        let mut voci: Vec<String> = self
            .cambi
            .iter()
            .map(|(k, v)| {
                let prima = self.prima.get(k).filter(|s| !s.is_empty()).map_or("-", String::as_str);
                let dopo = v.clone().unwrap_or_else(|| t("(cancellato)"));
                format!("{}: {prima} -> {dopo}", etichetta(k))
            })
            .collect();
        if let Some(c) = &self.copertina {
            voci.push(tf(
                "Copertina: {0} -> {1}",
                &[&copertina::descrivi(&self.copertina_prima), &copertina::descrivi(c)],
            ));
        }
        voci.join("; ")
    }
}

/// I valori nuovi di un file: campo -> testo o `None`.
pub type Nuovi = Vec<(String, Option<String>)>;
/// Il piano e i file che non si possono toccare (con il perche').
pub type Piano = (Vec<Modifica>, Vec<(PathBuf, String)>);

fn modifica(p: &Path, nuovi: Nuovi, cop: Option<&Copertina>) -> Esito<Option<Modifica>> {
    let prima = leggi(p)?;
    let cambi: Nuovi = nuovi
        .into_iter()
        .filter(|(k, v)| v.as_deref().unwrap_or("") != prima.get(k).map_or("", String::as_str))
        .collect();
    if documenti::gestito(p) {
        let previsti = documenti::campi(p);
        let estranei: Vec<String> =
            cambi.iter().filter(|(k, _)| !previsti.iter().any(|(c, _)| c == k)).map(|(k, _)| etichetta(k)).collect();
        if !estranei.is_empty() {
            return Err(Errore::valore(tf(
                "campo non previsto per {0}: {1}",
                &[&suffisso_minuscolo(p), &estranei.join(", ")],
            )));
        }
    }
    let mut m = Modifica { file: p.to_path_buf(), prima, cambi, copertina: None, copertina_prima: Vec::new() };
    if let Some(c) = cop {
        let vecchia = copertina::leggi(p)?;
        if copertina::impronta(&vecchia) != copertina::impronta(c) {
            m.copertina = Some(c.clone());
            m.copertina_prima = vecchia;
        }
    }
    Ok((!m.cambi.is_empty() || m.copertina.is_some()).then_some(m))
}

fn piano<F>(files: &[PathBuf], nuovi_di: F, cop: Option<&Copertina>) -> Piano
where
    F: Fn(&Path) -> Esito<Nuovi>,
{
    let mut piano = Vec::new();
    let mut problemi = Vec::new();
    for p in files {
        match nuovi_di(p).and_then(|n| modifica(p, n, cop)) {
            Ok(Some(m)) => piano.push(m),
            Ok(None) => {}
            Err(e) => problemi.push((p.clone(), e.to_string())),
        }
    }
    (piano, problemi)
}

/// Stessi valori su tutti i file. Campo vuoto = non toccare; «<vuoto>» = cancella.
/// `immagine`: percorso di un jpg/png, «<vuoto>» per togliere la copertina, «» per lasciarla.
pub fn piano_campi<K: AsRef<str>, V: AsRef<str>>(files: &[PathBuf], valori: &[(K, V)], immagine: &str) -> Esito<Piano> {
    let mut nuovi: Nuovi = Vec::new();
    for (k, v) in valori {
        let (k, v) = (k.as_ref(), v.as_ref());
        if CAMPI.contains(&k) && !v.trim().is_empty() {
            nuovi.push((k.to_string(), pulisci(k, v)?));
        }
    }
    let immagine = immagine.trim().trim_matches('"');
    let cop: Option<Copertina> = match immagine {
        "" => None,
        VUOTO => Some(Vec::new()),
        _ => Some(vec![copertina::carica_immagine(Path::new(immagine))?]),
    };
    if nuovi.is_empty() && cop.is_none() {
        return Err(Errore::valore(t("Scrivi almeno un campo o scegli una copertina.")));
    }
    Ok(piano(files, |_| Ok(nuovi.clone()), cop.as_ref()))
}

/// «{artist} - {title}» -> regex sul nome del file senza estensione, e i campi in ordine.
pub fn modello_regex(modello: &str) -> Esito<(Regex, Vec<String>)> {
    let Some(r) = CAMPO_MODELLO.as_ref() else { return Err(Errore::esecuzione("regex")) };
    let mut campi: Vec<String> = Vec::new();
    let mut rx = String::from(r"\A(?:");
    let mut ultimo = 0;
    for c in r.captures_iter(modello) {
        let (Some(tutto), Some(campo)) = (c.get(0), c.get(1)) else { continue };
        rx.push_str(&regex::escape(&modello[ultimo..tutto.start()]));
        rx.push_str(&format!("(?P<{}>.+?)", campo.as_str()));
        campi.push(campo.as_str().to_string());
        ultimo = tutto.end();
    }
    rx.push_str(&regex::escape(&modello[ultimo..]));
    rx.push_str(r")\z");
    if campi.is_empty() {
        return Err(Errore::valore(t("Il modello deve avere almeno un campo, per esempio {artist} - {title}")));
    }
    let mut visti = campi.clone();
    visti.sort();
    visti.dedup();
    if visti.len() != campi.len() {
        return Err(Errore::valore(t("Ogni campo può comparire una volta sola nel modello")));
    }
    let cattivi: Vec<&str> = campi.iter().map(String::as_str).filter(|c| !CAMPI.contains(c)).collect();
    if !cattivi.is_empty() {
        return Err(Errore::valore(format!(
            "{}{}{}{}",
            t("Campi che non conosco: "),
            cattivi.join(", "),
            t(". Validi: "),
            CAMPI.join(", ")
        )));
    }
    let rx = Regex::new(&rx).map_err(|e| Errore::valore(e.to_string()))?;
    Ok((rx, campi))
}

/// Riempie i tag leggendoli dal nome del file.
pub fn piano_da_nome(files: &[PathBuf], modello: &str) -> Esito<Piano> {
    let (rx, campi) = modello_regex(modello)?;
    Ok(piano(
        files,
        |p| {
            let stem = radice(p);
            let c = rx.captures(&stem).ok_or_else(|| Errore::valore(t("il nome non segue il modello")))?;
            let mut nuovi = Nuovi::new();
            for k in &campi {
                let v = c.name(k).map_or("", |m| m.as_str());
                nuovi.push((k.clone(), pulisci(k, v)?));
            }
            Ok(nuovi)
        },
        None,
    ))
}

/// Traccia 1, 2, 3... per ogni cartella, in ordine di nome (naturale: 2 prima di 10).
pub fn piano_numera(files: &[PathBuf], inizio: u32, con_totale: bool) -> Esito<Piano> {
    if inizio > 9999 {
        return Err(Errore::valore(t("Il primo numero va da 0 a 9999")));
    }
    let mut per_cartella: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
    for p in files {
        let sopra = p.parent().map(Path::to_path_buf).unwrap_or_default();
        match per_cartella.iter_mut().find(|(c, _)| *c == sopra) {
            Some((_, g)) => g.push(p.clone()),
            None => per_cartella.push((sopra, vec![p.clone()])),
        }
    }
    let mut numeri: HashMap<PathBuf, String> = HashMap::new();
    for (_, gruppo) in &mut per_cartella {
        gruppo.sort_by_cached_key(|p| naturale(&nome(p)));
        let ultimo = inizio as usize + gruppo.len() - 1;
        for (i, p) in gruppo.iter().enumerate() {
            let n = inizio as usize + i;
            numeri.insert(p.clone(), if con_totale { format!("{n}/{ultimo}") } else { n.to_string() });
        }
    }
    for v in numeri.values() {
        pulisci("tracknumber", v)?; // oltre 9999 non entra
    }
    Ok(piano(files, |p| Ok(vec![("tracknumber".to_string(), numeri.get(p).cloned())]), None))
}

// --- scrittura ---------------------------------------------------------------------------------

/// `copertina::scrivi` finta nei collaudi: il testo dell'errore da dare.
pub type ScriviFinta = String;

fn scrivi_copertina(p: &Path, c: &Copertina) -> Esito<()> {
    if let Some(e) = crate::innesto!("tag.scrivi_copertina", ScriviFinta) {
        return Err(io::Error::other(e).into());
    }
    copertina::scrivi(p, c)
}

/// `os.replace`: il temporaneo prende il posto del file.
fn sostituisci(tmp: &Path, p: &Path) -> io::Result<()> {
    if let Some(e) = crate::innesto!("tag.sostituisci", String) {
        return Err(io::Error::other(e));
    }
    fs::rename(tmp, p)
}

fn testo_di(v: Option<&[String]>) -> String {
    v.map(|v| v.join("; ").trim().to_string()).unwrap_or_default()
}

fn uguali(p: &Path, attesi: &Grezzi) -> Esito<bool> {
    if let Some(finto) = crate::innesto!("tag.uguali", bool) {
        return Ok(finto);
    }
    let ora = leggi(p)?;
    Ok(attesi.iter().all(|(k, v)| testo_di(v.as_deref()) == ora.get(k).map_or("", String::as_str)))
}

fn accanto(p: &Path) -> PathBuf {
    nome_provvisorio(p.parent().unwrap_or(Path::new("")), &suffisso(p))
}

fn scrivibile(p: &Path) -> Esito<()> {
    if fs::metadata(p)?.permissions().readonly() {
        return Err(Errore::valore(t("file in sola lettura")));
    }
    Ok(())
}

/// Modifica una copia accanto, la rilegge, e solo allora la mette al posto dell'originale in un
/// colpo solo: se qualcosa va storto (disco pieno, programma chiuso) l'originale e' intatto.
fn audio(p: &Path, valori: &Grezzi, cop: Option<&Copertina>) -> Esito<()> {
    scrivibile(p)?;
    let tmp = accanto(p);
    let esito = (|| -> Esito<()> {
        copia2(p, &tmp)?;
        if !valori.is_empty() {
            metti(&tmp, valori)?;
        }
        if let Some(c) = cop {
            scrivi_copertina(&tmp, c)?;
        }
        let mut buono = uguali(&tmp, valori)?;
        if let Some(c) = cop
            && buono
        {
            buono = copertina::impronta(&copertina::leggi(&tmp)?) == copertina::impronta(c);
        }
        if !buono {
            return Err(Errore::valore(t("verifica dopo il salvataggio non riuscita: file lasciato com'era")));
        }
        Ok(sostituisci(&tmp, p)?)
    })();
    let _ = fs::remove_file(&tmp); // gia' andato al suo posto, o da buttare
    esito
}

fn esadecimale(dati: &[u8]) -> String {
    dati.iter().map(|b| format!("{b:02x}")).collect()
}

fn sha(p: &Path) -> io::Result<String> {
    let mut h = Sha256::new();
    let mut f = File::open(p)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(esadecimale(&h.finalize()))
}

fn cartella_registro(sotto: &str) -> io::Result<PathBuf> {
    let c = cartella_dati().join("history").join(sotto);
    fs::create_dir_all(&c)?;
    Ok(c)
}

fn impronta_valida(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// PDF/EPUB: copia dell'originale intero nel registro (l'annullamento rimette quella, byte per
/// byte), poi la versione nuova prende il posto in un colpo solo. Ritorna (sha prima, sha dopo).
fn documento(p: &Path, valori: &Nuovi) -> Esito<(String, String)> {
    scrivibile(p)?;
    let prima = sha(p)?;
    let conservato = cartella_registro("originali")?.join(format!("{prima}{}", suffisso_minuscolo(p)));
    if !conservato.exists() || sha(&conservato)? != prima {
        fs::copy(p, &conservato)?;
        if sha(&conservato)? != prima {
            return Err(Errore::valore(t("non riesco a conservare l'originale: file lasciato com'era")));
        }
    }
    let tmp = accanto(p);
    let esito = (|| -> Esito<String> {
        documenti::prepara(p, &tmp, valori)?;
        let dopo = sha(&tmp)?;
        sostituisci(&tmp, p)?;
        Ok(dopo)
    })();
    let _ = fs::remove_file(&tmp);
    Ok((prima, esito?))
}

fn testo_voce<'a>(voce: &'a Map<String, Value>, chiave: &str) -> Esito<&'a str> {
    voce.get(chiave).and_then(Value::as_str).ok_or_else(|| Errore::valore(t("registro non valido")))
}

fn ripristina_documento(p: &Path, voce: &Map<String, Value>) -> Esito<()> {
    let prima = testo_voce(voce, "originale")?;
    if !impronta_valida(prima) {
        return Err(Errore::valore(t("registro non valido")));
    }
    if sha(p)? != testo_voce(voce, "sha_dopo")? {
        return Err(Errore::valore(t("file cambiato dopo la modifica: non tocco")));
    }
    let conservato = cartella_registro("originali")?.join(format!("{prima}{}", suffisso_minuscolo(p)));
    if !conservato.exists() || sha(&conservato)? != prima {
        return Err(Errore::valore(t("originale conservato mancante o rovinato")));
    }
    scrivibile(p)?;
    let tmp = accanto(p);
    let esito = fs::copy(&conservato, &tmp).and_then(|_| sostituisci(&tmp, p));
    let _ = fs::remove_file(&tmp);
    Ok(esito?)
}

/// Mette al sicuro un'immagine (nome = la sua impronta sha256).
fn conserva(dati: &[u8]) -> io::Result<String> {
    let nome = esadecimale(&Sha256::digest(dati));
    let f = cartella_registro("copertine")?.join(&nome);
    if !f.exists() || fs::metadata(&f)?.len() != dati.len() as u64 {
        fs::write(&f, dati)?;
    }
    Ok(nome)
}

/// [[mime, impronta], ...] dal registro -> la copertina, controllando che siano quelle.
fn riprendi(voci: &Value) -> Esito<Copertina> {
    let non_valido = || Errore::valore(t("registro non valido"));
    let mut out = Vec::new();
    for v in voci.as_array().ok_or_else(non_valido)? {
        let (Some(mime), Some(nome)) = (v.get(0).and_then(Value::as_str), v.get(1).and_then(Value::as_str)) else {
            return Err(non_valido());
        };
        if !impronta_valida(nome) {
            return Err(non_valido());
        }
        let dati = fs::read(cartella_registro("copertine")?.join(nome))?;
        if esadecimale(&Sha256::digest(&dati)) != nome {
            return Err(Errore::valore(t("copertina conservata rovinata")));
        }
        out.push((mime.to_string(), dati));
    }
    Ok(out)
}

/// Scrive (o riscrive, se `f` e' dato) il registro del giro: mai mezzo file.
fn registro(voci: &[Value], f: Option<PathBuf>) -> io::Result<Option<PathBuf>> {
    if voci.is_empty() {
        return Ok(f);
    }
    let d = json!({
        "quando": adesso("%Y-%m-%d %H:%M:%S"),
        "tipo": "tag",
        "descrizione": tf("tag di {0} file", &[&voci.len()]),
        "annullato": false,
        "mosse": [],
        "tag": voci,
    });
    match f {
        Some(f) => riscrivi(&f, &d).map(|()| Some(f)),
        None => scrivi_nuovo("tag", &d).map(Some),
    }
}

fn grezzi_json(v: &Grezzi) -> Value {
    Value::Object(v.iter().map(|(k, v)| (k.clone(), v.as_ref().map_or(Value::Null, |v| json!(v)))).collect())
}

fn una_modifica(m: &Modifica) -> Esito<Value> {
    let con_copertina = m.copertina.is_some();
    if leggi(&m.file)? != m.prima
        || (con_copertina
            && copertina::impronta(&copertina::leggi(&m.file)?) != copertina::impronta(&m.copertina_prima))
    {
        return Err(Errore::valore(t("cambiato dopo l'anteprima: rifai l'anteprima")));
    }
    let mut voce = Map::new();
    voce.insert("file".into(), json!(testo(&m.file)));
    let dopo: Map<String, Value> = m.cambi.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    voce.insert("dopo".into(), Value::Object(dopo));
    if documenti::gestito(&m.file) {
        let (prima, dopo) = documento(&m.file, &m.cambi)?;
        voce.insert("originale".into(), json!(prima));
        voce.insert("sha_dopo".into(), json!(dopo));
    } else {
        let campi: Vec<&str> = m.cambi.iter().map(|(k, _)| k.as_str()).collect();
        voce.insert("prima".into(), grezzi_json(&grezzi(&m.file, &campi)?));
        if let Some(c) = &m.copertina {
            // le immagini di prima al sicuro PRIMA di scrivere
            let mut prima = Vec::new();
            for (mime, d) in &m.copertina_prima {
                prima.push(json!([mime, conserva(d)?]));
            }
            voce.insert("copertina".into(), json!({"prima": prima, "dopo": copertina::impronta(c)}));
        }
        let valori: Grezzi = m.cambi.iter().map(|(k, v)| (k.clone(), v.clone().map(|s| vec![s]))).collect();
        audio(&m.file, &valori, m.copertina.as_ref())?;
    }
    Ok(Value::Object(voce))
}

/// Scrive e rilegge ogni file. Ritorna (fatti, errori, file del registro).
pub fn applica(
    piano: &[Modifica],
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
) -> Esito<(usize, Vec<String>, Option<PathBuf>)> {
    let (mut fatti, mut errori, mut voci, mut reg) = (0usize, Vec::new(), Vec::new(), None);
    for (i, m) in piano.iter().enumerate() {
        if ferma.is_some_and(Ferma::richiesto) {
            break;
        }
        match una_modifica(m) {
            Ok(voce) => {
                voci.push(voce);
                fatti += 1;
                if fatti % 10 == 1 {
                    // programma chiuso a meta': i file gia' scritti restano annullabili
                    if let Ok(r) = registro(&voci, reg.clone()) {
                        reg = r;
                    }
                }
            }
            Err(e) => errori.push(format!("{}: {e}", nome(&m.file))),
        }
        if let Some(av) = avanzamento {
            av(i + 1, piano.len());
        }
    }
    reg = registro(&voci, reg)?;
    Ok((fatti, errori, reg))
}

fn grezzi_da_json(v: Option<&Value>, liste: bool) -> Esito<Grezzi> {
    let non_valido = || Errore::valore(t("registro non valido"));
    let mut out = Grezzi::new();
    for (k, x) in v.and_then(Value::as_object).ok_or_else(non_valido)? {
        let valore = match x {
            Value::Null => None,
            Value::String(s) if !liste => Some(vec![s.clone()]),
            Value::Array(a) if liste => Some(
                a.iter().map(|s| s.as_str().map(str::to_string)).collect::<Option<Vec<_>>>().ok_or_else(non_valido)?,
            ),
            _ => return Err(non_valido()),
        };
        out.push((k.clone(), valore));
    }
    Ok(out)
}

fn annulla_voce(p: &Path, v: &Map<String, Value>) -> Esito<()> {
    if !p.exists() {
        return Err(Errore::valore(t("file sparito")));
    }
    if v.contains_key("originale") {
        return ripristina_documento(p, v);
    }
    let immagine = v.get("copertina").filter(|i| !i.is_null());
    let dopo = grezzi_da_json(v.get("dopo"), false)?;
    let cambiati = !uguali(p, &dopo)?
        || match immagine {
            Some(i) => {
                Some(copertina::impronta(&copertina::leggi(p)?).as_str()) != i.get("dopo").and_then(Value::as_str)
            }
            None => false,
        };
    if cambiati {
        return Err(Errore::valore(t("tag cambiati dopo la modifica: non tocco")));
    }
    let prima = grezzi_da_json(v.get("prima"), true)?;
    let cop = match immagine {
        Some(i) => Some(riprendi(i.get("prima").unwrap_or(&Value::Null))?),
        None => None,
    };
    audio(p, &prima, cop.as_ref())
}

/// Rimette i tag di prima. Un file cambiato dopo la modifica non si tocca.
pub fn annulla(file_registro: &Path, d: &Value) -> Esito<(usize, Vec<String>)> {
    let mut d = d.as_object().cloned().ok_or_else(|| Errore::valore(t("registro non valido")))?;
    let voci = d.get("tag").and_then(Value::as_array).cloned().unwrap_or_default();
    let (mut rimaste, mut problemi, mut rimessi) = (Vec::new(), Vec::new(), 0usize);
    for v in voci {
        let p = PathBuf::from(v.get("file").and_then(Value::as_str).unwrap_or_default());
        let esito = match v.as_object() {
            Some(o) => annulla_voce(&p, o),
            None => Err(Errore::valore(t("registro non valido"))),
        };
        match esito {
            Ok(()) => rimessi += 1,
            Err(e) => {
                problemi.push(format!("{}: {e}", nome(&p)));
                rimaste.push(v);
            }
        }
    }
    d.insert("annullato".into(), json!(rimaste.is_empty()));
    d.insert("tag".into(), Value::Array(rimaste));
    d.insert("problemi_annullamento".into(), json!(problemi));
    riscrivi(file_registro, &Value::Object(d))?;
    Ok((rimessi, problemi))
}
