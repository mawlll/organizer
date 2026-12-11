// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! FFmpeg gestito da Organizer (come fa Waves): stato, ultima build, installazione verificata,
//! aggiornamenti, rimozione.
//!
//! - Windows e Linux: le build GPL di BtbN/FFmpeg-Builds (GitHub). Si legge l'ultima release
//!   dall'API di GitHub, si sceglie il ramo stabile piu' recente (`ffmpeg-nX.Y-...`) per questo
//!   sistema, si scarica a flusso con un tetto, si controlla lo SHA-256 col file
//!   `checksums.sha256` della stessa release (e con quello che GitHub da' per il file, se c'e'),
//!   e si estraggono SOLO `ffmpeg` e `ffprobe` nella cartella dei dati di Organizer.
//! - Mac: Homebrew (`brew install/upgrade/uninstall ffmpeg`), che Organizer usa gia'.
//! - Un ffmpeg gia' presente nel sistema si usa cosi' com'e' (stato «di sistema»).
//!
//! Collaudi: rete finta (`rete.scarica`), comandi finti (`processo.*`), sistema forzato.

use std::fs;
use std::io::{self, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::base::Ferma;
use crate::rete::{self, ErroreRete, Richiesta};
use crate::{ambiente, impostazioni, pacchetti_linux, processo, t, tf};

/// Da dove vengono le build gestite su Windows e Linux.
pub const FONTE: &str = "BtbN/FFmpeg-Builds";
pub const FONTE_URL: &str = "https://github.com/BtbN/FFmpeg-Builds";
pub const FONTE_LICENZA: &str = "GPL";
pub const API: &str = "https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest";
/// Solo i file di questa release si scaricano (mai un indirizzo preso a caso dalla risposta).
pub const PREFISSO_DOWNLOAD: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/";
/// Tetto dell'archivio scaricato (le build GPL statiche sono 80-200 MB).
pub const TETTO_ARCHIVIO: usize = 600 * 1024 * 1024;
/// Tetto di un programma estratto.
pub const TETTO_PROGRAMMA: u64 = 400 * 1024 * 1024;
/// Stesso ramo (8.0): una build nuova si propone solo se e' piu' recente di questi giorni
/// (BtbN rifa' le build ogni giorno: niente avviso quotidiano).
pub const GIORNI_STESSO_RAMO: i64 = 7;
/// Secondi fra un controllo automatico e l'altro.
pub const OGNI: u64 = 24 * 3600;
const FILE_STATO: &str = "stato.json";
/// Impostazione: true se l'ffmpeg di Homebrew l'ha installato Organizer.
const CHIAVE_BREW: &str = "ffmpeg_brew_da_organizer";

#[allow(clippy::unwrap_used)] // espressioni fisse, provate dai collaudi
static NOME_BUILD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\Affmpeg-n([0-9]{1,3})\.([0-9]{1,3})(?:\.[0-9]{1,3})?-[A-Za-z0-9.+-]*?-(win64|winarm64|linux64|linuxarm64)-gpl-[0-9]{1,3}\.[0-9]{1,3}\.(zip|tar\.xz)\z")
        .unwrap()
});
#[allow(clippy::unwrap_used)]
static SHA_OK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[0-9a-f]{64}\z").unwrap());
#[allow(clippy::unwrap_used)]
static DATA_OK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\A[0-9]{4}-[0-9]{2}-[0-9]{2}\z").unwrap());

/// Una build trovata nella release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Build {
    /// ramo stabile, es. «8.0»
    pub ramo: String,
    pub nome_file: String,
    pub url: String,
    pub sha256: String,
    /// giorno della build (AAAA-MM-GG)
    pub data: String,
    pub byte: u64,
}

/// La build installata da Organizer (il suo `stato.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installata {
    pub ramo: String,
    pub data: String,
    pub sha256: String,
    pub nome_file: String,
}

/// Lo stato di ffmpeg su questo computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stato {
    /// nessun ffmpeg
    Mancante,
    /// installato da Organizer (Windows, Linux)
    Gestito { versione: String, installata: Installata },
    /// installato con Homebrew (Mac)
    Brew { versione: String },
    /// quello gia' presente nel sistema
    Sistema { percorso: PathBuf, versione: String },
}

impl Stato {
    pub fn pronto(&self) -> bool {
        !matches!(self, Stato::Mancante)
    }
}

/// Esito di un controllo degli aggiornamenti.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Controllo {
    /// c'e' una versione nuova: la sua descrizione (es. «8.0 del 2026-12-10»)
    Nuova(String),
    Aggiornato,
}

// --- dove sta ------------------------------------------------------------------------------------

/// La cartella delle build gestite.
pub fn cartella() -> PathBuf {
    ambiente::cartella_dati().join("ffmpeg")
}

fn nome_programma(nome: &str) -> String {
    if ambiente::windows() { format!("{nome}.exe") } else { nome.to_string() }
}

/// La piattaforma delle build di BtbN per questo computer; `None` = niente build gestite (Mac,
/// o un processore che BtbN non fa).
pub fn piattaforma() -> Option<&'static str> {
    if let Some(finto) = crate::innesto!("ffmpeg.arch", &'static str) {
        return piattaforma_per(ambiente::sistema(), finto);
    }
    piattaforma_per(ambiente::sistema(), std::env::consts::ARCH)
}

fn piattaforma_per(sistema: ambiente::Sistema, arch: &str) -> Option<&'static str> {
    match (sistema, arch) {
        (ambiente::Sistema::Windows, "x86_64") => Some("win64"),
        (ambiente::Sistema::Windows, "aarch64") => Some("winarm64"),
        (ambiente::Sistema::Linux, "x86_64") => Some("linux64"),
        (ambiente::Sistema::Linux, "aarch64") => Some("linuxarm64"),
        _ => None,
    }
}

/// I programmi da usare: (ffmpeg, ffprobe se c'e'). Prima quelli gestiti, poi Homebrew, poi
/// quelli del sistema. `None` = ffmpeg non c'e'.
pub fn programmi() -> Option<(PathBuf, Option<PathBuf>)> {
    let c = cartella();
    let gestito = c.join(nome_programma("ffmpeg"));
    if gestito.is_file() && leggi_installata().is_some() {
        let probe = c.join(nome_programma("ffprobe"));
        return Some((gestito, probe.is_file().then_some(probe)));
    }
    if ambiente::mac()
        && let Some(brew) = pacchetti_linux::brew()
        && let Some(dir) = Path::new(&brew).parent()
    {
        // un'app aperta dal Finder ha un PATH corto: ffmpeg di Homebrew sta accanto a brew
        let f = dir.join("ffmpeg");
        if f.is_file() {
            let p = dir.join("ffprobe");
            return Some((f, p.is_file().then_some(p)));
        }
    }
    let f = processo::trova("ffmpeg")?;
    Some((f, processo::trova("ffprobe")))
}

// --- stato ---------------------------------------------------------------------------------------

/// La build gestita descritta in `stato.json`, se c'e' ed e' valida.
pub fn leggi_installata() -> Option<Installata> {
    let testo = fs::read(cartella().join(FILE_STATO)).ok()?;
    let v: Value = serde_json::from_slice(&testo).ok()?;
    let campo = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let i = Installata { ramo: campo("ramo")?, data: campo("data")?, sha256: campo("sha256")?, nome_file: campo("file")? };
    (ramo_valido(&i.ramo) && DATA_OK.is_match(&i.data) && SHA_OK.is_match(&i.sha256)).then_some(i)
}

fn ramo_valido(r: &str) -> bool {
    numeri_ramo(r).is_some()
}

fn numeri_ramo(r: &str) -> Option<(u32, u32)> {
    let (a, b) = r.split_once('.')?;
    let ok = |s: &str| !s.is_empty() && s.len() <= 3 && s.bytes().all(|c| c.is_ascii_digit());
    if !ok(a) || !ok(b) {
        return None;
    }
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// La versione che dice `ffmpeg -version` (terza parola della prima riga), o vuoto.
pub fn versione_di(ffmpeg: &Path) -> String {
    let comando = [ffmpeg.display().to_string(), "-hide_banner".to_string(), "-version".to_string()];
    let Ok(u) = processo::esegui_con(&comando, &processo::Opzioni { attesa: Some(Duration::from_secs(15)), ..Default::default() })
    else {
        return String::new();
    };
    leggi_versione(&u.out)
}

/// `ffmpeg version n8.0.1-12-gabc Copyright ...` -> `n8.0.1-12-gabc`.
pub fn leggi_versione(uscita: &str) -> String {
    let prima = uscita.lines().next().unwrap_or_default();
    let mut parole = prima.split_whitespace();
    match (parole.next(), parole.next(), parole.next()) {
        (Some("ffmpeg"), Some("version"), Some(v)) => v.chars().filter(|c| !c.is_control()).take(60).collect(),
        _ => String::new(),
    }
}

/// Lo stato adesso (legge i file e chiede la versione al programma: qualche decimo di secondo).
pub fn stato() -> Stato {
    let c = cartella();
    let gestito = c.join(nome_programma("ffmpeg"));
    if let Some(i) = leggi_installata()
        && gestito.is_file()
    {
        return Stato::Gestito { versione: versione_di(&gestito), installata: i };
    }
    if ambiente::mac()
        && let Some(v) = versione_brew()
    {
        if brew_da_organizer() {
            return Stato::Brew { versione: v };
        }
        // l'ha messo chi usa il Mac: si usa, ma non si toglie da qui
        let percorso = programmi().map_or_else(|| PathBuf::from("ffmpeg"), |(p, _)| p);
        return Stato::Sistema { percorso, versione: v };
    }
    match processo::trova("ffmpeg") {
        Some(p) => {
            let versione = versione_di(&p);
            Stato::Sistema { percorso: p, versione }
        }
        None => Stato::Mancante,
    }
}

fn versione_brew() -> Option<String> {
    let brew = pacchetti_linux::brew()?;
    let comando = [brew, "list".to_string(), "--versions".to_string(), "ffmpeg".to_string()];
    let u = processo::esegui_con(&comando, &processo::Opzioni { attesa: Some(Duration::from_secs(60)), ..Default::default() })
        .ok()?;
    if !u.riuscito() {
        return None;
    }
    // «ffmpeg 8.0_1»
    let riga = u.out.lines().find(|r| r.starts_with("ffmpeg "))?;
    riga.split_whitespace().nth(1).map(|v| v.chars().take(40).collect())
}

// --- l'ultima build ------------------------------------------------------------------------------

/// Legge la release di BtbN e sceglie la build GPL del ramo stabile piu' recente per `piatt`.
/// Errore = testo per chi usa il programma.
pub fn ultima_build(piatt: &str) -> Result<Build, String> {
    let r = Richiesta::get(API)
        .intestazione("Accept", "application/vnd.github+json")
        .intestazione("User-Agent", &format!("Organizer/{}", crate::VERSIONE))
        .intestazione("X-GitHub-Api-Version", "2022-11-28")
        .tempo(Duration::from_secs(20))
        .tetto(4 * 1024 * 1024);
    let dati = rete::scarica(&r).map_err(|e| testo_rete(&e))?;
    let v: Value = serde_json::from_slice(&dati).map_err(|_| t("risposta di GitHub non valida"))?;
    let mut build = scegli_build(&v, piatt).ok_or_else(|| tf("nessuna build di FFmpeg per {0}", &[&piatt]))?;
    // lo SHA-256 dal file della release (e, se GitHub lo da', deve coincidere con il suo)
    let somme = v
        .get("assets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|a| a.get("name").and_then(Value::as_str) == Some("checksums.sha256"))
        .and_then(|a| a.get("browser_download_url").and_then(Value::as_str))
        .filter(|u| u.starts_with(PREFISSO_DOWNLOAD))
        .ok_or_else(|| t("la release non ha il file delle impronte"))?;
    let r = Richiesta::get(somme)
        .intestazione("User-Agent", &format!("Organizer/{}", crate::VERSIONE))
        .tempo(Duration::from_secs(20))
        .tetto(256 * 1024);
    let testo = rete::scarica(&r).map_err(|e| testo_rete(&e))?;
    let dal_file = impronta_da_somme(&String::from_utf8_lossy(&testo), &build.nome_file)
        .ok_or_else(|| t("impronta della build non trovata"))?;
    if !build.sha256.is_empty() && build.sha256 != dal_file {
        return Err(t("le impronte della build non coincidono"));
    }
    build.sha256 = dal_file;
    Ok(build)
}

/// Dalla risposta dell'API: la build `...-{piatt}-gpl-...` del ramo piu' alto. `sha256` e'
/// quello di GitHub («digest») se c'e', altrimenti vuoto.
pub fn scegli_build(release: &Value, piatt: &str) -> Option<Build> {
    let mut migliore: Option<((u32, u32), Build)> = None;
    for a in release.get("assets").and_then(Value::as_array).into_iter().flatten() {
        let Some(nome) = a.get("name").and_then(Value::as_str) else { continue };
        let Some(c) = NOME_BUILD.captures(nome) else { continue };
        if c.get(3).map(|m| m.as_str()) != Some(piatt) {
            continue;
        }
        let (Some(maggiore), Some(minore)) = (c.get(1), c.get(2)) else { continue };
        let (Ok(maggiore), Ok(minore)) = (maggiore.as_str().parse::<u32>(), minore.as_str().parse::<u32>()) else {
            continue;
        };
        let Some(url) = a.get("browser_download_url").and_then(Value::as_str) else { continue };
        if !url.starts_with(PREFISSO_DOWNLOAD) || !url.ends_with(&format!("/{nome}")) {
            continue;
        }
        let data: String = a
            .get("updated_at")
            .or_else(|| release.get("published_at"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .chars()
            .take(10)
            .collect();
        if !DATA_OK.is_match(&data) {
            continue;
        }
        let sha256 = a
            .get("digest")
            .and_then(Value::as_str)
            .and_then(|d| d.strip_prefix("sha256:"))
            .filter(|d| SHA_OK.is_match(d))
            .unwrap_or_default()
            .to_string();
        let b = Build {
            ramo: format!("{maggiore}.{minore}"),
            nome_file: nome.to_string(),
            url: url.to_string(),
            sha256,
            data,
            byte: a.get("size").and_then(Value::as_u64).unwrap_or(0),
        };
        if migliore.as_ref().is_none_or(|(chiave, _)| (maggiore, minore) > *chiave) {
            migliore = Some(((maggiore, minore), b));
        }
    }
    migliore.map(|(_, b)| b)
}

/// La riga `<sha256>  <nome>` (o `<sha256> *<nome>`) del file delle impronte.
pub fn impronta_da_somme(testo: &str, nome: &str) -> Option<String> {
    testo.lines().find_map(|r| {
        let (sha, resto) = r.trim().split_once(char::is_whitespace)?;
        let file = resto.trim().trim_start_matches('*');
        let sha = sha.to_ascii_lowercase();
        (file == nome && SHA_OK.is_match(&sha)).then_some(sha)
    })
}

/// Giorni dal 1970 di una data AAAA-MM-GG (calendario civile).
fn giorni(data: &str) -> Option<i64> {
    let mut p = data.split('-');
    let (y, m, d) = (p.next()?.parse::<i64>().ok()?, p.next()?.parse::<i64>().ok()?, p.next()?.parse::<i64>().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// True se `ultima` va proposta al posto della build installata: ramo piu' nuovo, o stesso
/// ramo con un'altra build piu' recente di almeno [`GIORNI_STESSO_RAMO`] giorni.
pub fn da_aggiornare(installata: &Installata, ultima: &Build) -> bool {
    let (Some(a), Some(b)) = (numeri_ramo(&installata.ramo), numeri_ramo(&ultima.ramo)) else {
        return false;
    };
    if b != a {
        return b > a;
    }
    if installata.sha256 == ultima.sha256 {
        return false;
    }
    match (giorni(&installata.data), giorni(&ultima.data)) {
        (Some(x), Some(y)) => y - x >= GIORNI_STESSO_RAMO,
        _ => false,
    }
}

/// Controlla se c'e' un ffmpeg piu' nuovo di quello gestito (Windows/Linux: BtbN; Mac:
/// Homebrew). Segna l'ora del controllo. Errore = testo («non ho potuto controllare»).
pub fn controlla() -> Result<Controllo, String> {
    let _ = impostazioni::metti("ffmpeg_ultimo_controllo", Value::from(adesso() as i64));
    if ambiente::mac() {
        return controlla_brew();
    }
    let piatt = piattaforma().ok_or_else(|| t("nessuna build di FFmpeg per questo computer"))?;
    let ultima = ultima_build(piatt)?;
    match leggi_installata() {
        Some(i) if !da_aggiornare(&i, &ultima) => Ok(Controllo::Aggiornato),
        _ => Ok(Controllo::Nuova(tf("{0} del {1}", &[&ultima.ramo, &ultima.data]))),
    }
}

fn controlla_brew() -> Result<Controllo, String> {
    let brew = pacchetti_linux::brew().ok_or_else(|| t("Serve Homebrew (brew.sh)."))?;
    let comando = [brew, "outdated".to_string(), "--verbose".to_string(), "ffmpeg".to_string()];
    let u = processo::esegui_con(&comando, &processo::Opzioni { attesa: Some(Duration::from_secs(120)), ..Default::default() })
        .map_err(|e| e.to_string())?;
    // «ffmpeg (8.0_1) < 8.0.1»; niente = aggiornato
    match u.out.lines().find(|r| r.starts_with("ffmpeg")) {
        Some(r) => Ok(Controllo::Nuova(r.rsplit(' ').next().unwrap_or_default().chars().take(40).collect())),
        None => Ok(Controllo::Aggiornato),
    }
}

fn adesso() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// True se e' ora del controllo automatico (uno al giorno, se acceso).
pub fn da_controllare() -> bool {
    let v = impostazioni::leggi();
    if v.get("ffmpeg_controllo_automatico").and_then(Value::as_bool) == Some(false) {
        return false;
    }
    let ora = adesso() as i64;
    match v.get("ffmpeg_ultimo_controllo").and_then(Value::as_i64) {
        Some(ultimo) => ultimo > ora || ora - ultimo >= OGNI as i64,
        None => true,
    }
}

// --- installare, aggiornare, togliere --------------------------------------------------------------

/// Testo di un errore di rete per chi usa il programma.
pub fn testo_rete(e: &ErroreRete) -> String {
    match e {
        ErroreRete::SenzaRete | ErroreRete::NonRaggiungibile => t("GitHub non raggiungibile: controlla la connessione"),
        ErroreRete::Http(c) => tf("GitHub ha risposto {0}", &[c]),
        ErroreRete::TroppoGrande => t("risposta troppo grande"),
        ErroreRete::IndirizzoNonValido => t("indirizzo non consentito"),
        ErroreRete::Fermato => t("fermato dall'utente"),
        ErroreRete::Scrittura => t("non riesco a scrivere il file scaricato"),
    }
}

/// Installa (o aggiorna) ffmpeg. Windows/Linux: ultima build di BtbN, verificata, nella cartella
/// dei dati; Mac: Homebrew. `av(fatti, totale)` in byte. Ok = descrizione di cosa e' installato.
pub fn installa(ferma: &Ferma, av: &dyn Fn(u64, u64)) -> Result<String, String> {
    if ambiente::mac() {
        let gia = versione_brew().is_some();
        brew(if gia { "upgrade" } else { "install" }, ferma)?;
        if !gia {
            // solo quello che installa Organizer si potra' togliere da qui
            let _ = impostazioni::metti(CHIAVE_BREW, Value::from(true));
        }
        return Ok(versione_brew().unwrap_or_default());
    }
    let piatt = piattaforma().ok_or_else(|| t("nessuna build di FFmpeg per questo computer"))?;
    let b = ultima_build(piatt)?;
    installa_build(&b, ferma, av)?;
    Ok(tf("{0} del {1}", &[&b.ramo, &b.data]))
}

/// Scarica `b`, controlla lo SHA-256, estrae ffmpeg e ffprobe e scrive `stato.json`. Il
/// vecchio resta finche' il nuovo non e' pronto; a meta' non resta niente di rotto.
pub fn installa_build(b: &Build, ferma: &Ferma, av: &dyn Fn(u64, u64)) -> Result<(), String> {
    if !b.url.starts_with(PREFISSO_DOWNLOAD) || !SHA_OK.is_match(&b.sha256) {
        return Err(t("build non valida"));
    }
    let c = cartella();
    fs::create_dir_all(&c).map_err(|e| e.to_string())?;
    let archivio = c.join(if b.nome_file.ends_with(".zip") { ".scaricando.zip" } else { ".scaricando.tar.xz" });
    let esito = scarica_e_verifica(b, &archivio, ferma, av).and_then(|()| {
        if ferma.richiesto() {
            return Err(t("fermato dall'utente"));
        }
        estrai(&archivio, &c, b.nome_file.ends_with(".zip"))
    });
    let _ = fs::remove_file(&archivio);
    esito?;
    let stato = json!({
        "ramo": b.ramo, "data": b.data, "sha256": b.sha256, "file": b.nome_file,
        "fonte": FONTE, "url": b.url,
    });
    let testo = serde_json::to_vec_pretty(&stato).map_err(|e| e.to_string())?;
    let provvisorio = c.join(".stato.json.nuovo");
    fs::write(&provvisorio, testo).and_then(|()| fs::rename(&provvisorio, c.join(FILE_STATO))).map_err(|e| e.to_string())
}

fn scarica_e_verifica(b: &Build, archivio: &Path, ferma: &Ferma, av: &dyn Fn(u64, u64)) -> Result<(), String> {
    let mut file = fs::File::create(archivio).map_err(|e| e.to_string())?;
    let mut h = Sha256::new();
    let r = Richiesta::get(&b.url)
        .intestazione("User-Agent", &format!("Organizer/{}", crate::VERSIONE))
        .tempo(Duration::from_secs(60))
        .tetto(TETTO_ARCHIVIO);
    let mut scrittore = Impronta { dentro: &mut file, h: &mut h };
    let totale_noto = b.byte;
    rete::scarica_su(&r, &mut scrittore, &mut |fatti, totale| {
        av(fatti, totale.unwrap_or(totale_noto));
        !ferma.richiesto()
    })
    .map_err(|e| testo_rete(&e))?;
    file.flush().map_err(|e| e.to_string())?;
    let calcolato = h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>();
    if calcolato != b.sha256 {
        return Err(t("il file scaricato non corrisponde all'impronta: non installato"));
    }
    Ok(())
}

/// Scrive e intanto calcola lo SHA-256.
struct Impronta<'a> {
    dentro: &'a mut fs::File,
    h: &'a mut Sha256,
}

impl Write for Impronta<'_> {
    fn write(&mut self, dati: &[u8]) -> io::Result<usize> {
        let n = self.dentro.write(dati)?;
        self.h.update(dati.get(..n).unwrap_or_default());
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.dentro.flush()
    }
}

/// Estrae solo `bin/ffmpeg` e `bin/ffprobe` (con `.exe` su Windows) in `dest`: prima come
/// `.nuovo`, poi al posto dei vecchi. Nessun altro nome dell'archivio arriva sul disco.
pub fn estrai(archivio: &Path, dest: &Path, zip: bool) -> Result<(), String> {
    let voluti = [nome_programma("ffmpeg"), nome_programma("ffprobe")];
    let pulisci = |suffisso: &str| {
        for n in &voluti {
            let _ = fs::remove_file(dest.join(format!("{n}{suffisso}")));
        }
    };
    let letti = fs::File::open(archivio).map_err(|e| e.to_string()).and_then(|f| {
        if zip {
            estrai_zip(f, dest, &voluti)
        } else {
            estrai_tar(lzma_rust2::XzReader::new(io::BufReader::new(f), true), dest, &voluti)
        }
    });
    // a meta' (disco pieno, archivio rotto) non restano `.nuovo` da 100 MB nella cartella
    let trovati = match letti {
        Ok(v) if v.iter().any(|n| *n == voluti[0]) => v,
        Ok(_) => {
            pulisci(".nuovo");
            return Err(t("l'archivio non contiene ffmpeg"));
        }
        Err(e) => {
            pulisci(".nuovo");
            return Err(e);
        }
    };
    // Al posto dei vecchi tutti insieme o nessuno: mai un ffmpeg nuovo con un ffprobe vecchio.
    // Il vecchio si sposta (Windows rinomina anche un eseguibile in uso, non lo cancella).
    let mut messi: Vec<&String> = Vec::new();
    let mut spostati: Vec<&String> = Vec::new();
    let mut errore = None;
    for n in &trovati {
        let (nuovo, finale, vecchio) =
            (dest.join(format!("{n}.nuovo")), dest.join(n), dest.join(format!("{n}.vecchio")));
        let _ = fs::remove_file(&vecchio);
        if finale.exists() {
            if let Err(e) = fs::rename(&finale, &vecchio) {
                errore = Some(tf("non riesco a togliere {0}: {1}", &[&finale.display(), &e]));
                break;
            }
            spostati.push(n);
        }
        if let Err(e) = fs::rename(&nuovo, &finale) {
            errore = Some(e.to_string());
            break;
        }
        messi.push(n);
    }
    if let Some(e) = errore {
        // indietro, solo su quello che si e' mosso qui: via i nuovi, i vecchi al loro posto
        for n in &messi {
            let _ = fs::remove_file(dest.join(n));
        }
        for n in &spostati {
            let _ = fs::rename(dest.join(format!("{n}.vecchio")), dest.join(n));
        }
        pulisci(".nuovo");
        return Err(e);
    }
    pulisci(".vecchio");
    for n in messi {
        rendi_eseguibile(&dest.join(n));
    }
    Ok(())
}

/// Il nome dell'eseguibile voluto se `percorso` (nell'archivio) e' `.../bin/<voluto>`.
fn voluto<'a>(percorso: &str, voluti: &'a [String]) -> Option<&'a String> {
    let percorso = percorso.replace('\\', "/");
    let mut pezzi = percorso.rsplit('/');
    let nome = pezzi.next()?;
    if pezzi.next()? != "bin" {
        return None;
    }
    voluti.iter().find(|v| v.as_str() == nome)
}

pub fn estrai_zip<R: Read + Seek>(lettore: R, dest: &Path, voluti: &[String]) -> Result<Vec<String>, String> {
    let mut z = zip::ZipArchive::new(lettore).map_err(|_| t("archivio non valido"))?;
    let mut trovati = Vec::new();
    for i in 0..z.len() {
        let mut voce = z.by_index(i).map_err(|_| t("archivio non valido"))?;
        if !voce.is_file() {
            continue;
        }
        let percorso = voce.name().map(|n| n.into_owned()).unwrap_or_default();
        let Some(nome) = voluto(&percorso, voluti) else { continue };
        if trovati.contains(nome) {
            continue;
        }
        copia_limitata(&mut voce, &dest.join(format!("{nome}.nuovo")))?;
        trovati.push(nome.clone());
    }
    Ok(trovati)
}

pub fn estrai_tar<R: Read>(lettore: R, dest: &Path, voluti: &[String]) -> Result<Vec<String>, String> {
    let mut a = tar::Archive::new(lettore);
    let mut trovati = Vec::new();
    for voce in a.entries().map_err(|_| t("archivio non valido"))? {
        let mut voce = voce.map_err(|_| t("archivio non valido"))?;
        if voce.header().entry_type() != tar::EntryType::Regular {
            continue;
        }
        let percorso = voce.path().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        let Some(nome) = voluto(&percorso, voluti) else { continue };
        if trovati.contains(nome) {
            continue;
        }
        copia_limitata(&mut voce, &dest.join(format!("{nome}.nuovo")))?;
        trovati.push(nome.clone());
    }
    Ok(trovati)
}

fn copia_limitata<R: Read>(sorgente: &mut R, verso: &Path) -> Result<(), String> {
    let mut f = fs::File::create(verso).map_err(|e| e.to_string())?;
    let copiati = io::copy(&mut sorgente.take(TETTO_PROGRAMMA + 1), &mut f).map_err(|e| e.to_string())?;
    if copiati > TETTO_PROGRAMMA {
        drop(f);
        let _ = fs::remove_file(verso);
        return Err(t("archivio non valido"));
    }
    Ok(())
}

#[cfg(unix)]
fn rendi_eseguibile(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o755));
}

#[cfg(not(unix))]
fn rendi_eseguibile(_p: &Path) {}

/// Toglie ffmpeg gestito (Mac: `brew uninstall ffmpeg`). Quello del sistema non si tocca mai.
pub fn togli(ferma: &Ferma) -> Result<(), String> {
    if ambiente::mac() {
        // l'ffmpeg di Homebrew messo da chi usa il Mac non e' nostro: mai `brew uninstall`
        if !brew_da_organizer() {
            return Err(t("Questo FFmpeg non l'ha installato Master Organizer: non lo tocco."));
        }
        brew("uninstall", ferma)?;
        let _ = impostazioni::metti(CHIAVE_BREW, Value::from(false));
        return Ok(());
    }
    let c = cartella();
    // prima i programmi, per ultimo lo stato: se ffmpeg.exe e' in uso resta «gestito» e si riprova
    for n in [nome_programma("ffmpeg"), nome_programma("ffprobe")] {
        for p in [c.join(&n), c.join(format!("{n}.vecchio"))] {
            if p.exists() {
                fs::remove_file(&p).map_err(|e| tf("non riesco a togliere {0}: {1}", &[&p.display(), &e]))?;
            }
        }
    }
    let _ = fs::remove_file(c.join(FILE_STATO));
    let _ = fs::remove_dir(&c); // solo se vuota
    Ok(())
}

/// Sul Mac: true se l'ffmpeg di Homebrew l'ha installato Organizer (non c'era gia').
fn brew_da_organizer() -> bool {
    impostazioni::leggi().get(CHIAVE_BREW).and_then(Value::as_bool) == Some(true)
}

fn brew(azione: &str, ferma: &Ferma) -> Result<(), String> {
    let brew = pacchetti_linux::brew().ok_or_else(|| t("Serve Homebrew (brew.sh)."))?;
    let comando = [brew, azione.to_string(), "ffmpeg".to_string()];
    let u = processo::esegui_a_righe(&comando, &|| ferma.richiesto(), &mut |_| {}).map_err(|e| {
        if e.kind() == io::ErrorKind::Interrupted { t("fermato dall'utente") } else { e.to_string() }
    })?;
    if u.riuscito() {
        Ok(())
    } else {
        let ultima = u.err.lines().rev().find(|r| !r.trim().is_empty()).unwrap_or_default();
        Err(tf("Homebrew: {0}", &[&ultima.chars().take(300).collect::<String>()]))
    }
}

#[cfg(test)]
mod prove;
