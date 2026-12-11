// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! ab-av1 (github.com/alexheretic/ab-av1, licenza MIT): «Qualità automatica». Prova qualche
//! spezzone del video a vari CRF, li confronta con l'originale col VMAF (la misura di Netflix
//! di quanto un video somiglia all'originale) e sceglie il CRF piu' alto che resta sopra la
//! soglia: file piu' piccolo a parita' di qualita' vista.
//!
//! - Windows x86_64 e Linux x86_64: il file della release, versione fissata qui con la sua
//!   impronta SHA-256 (si aggiorna con Organizer, mai un file preso a caso), nella cartella dei
//!   dati di Organizer.
//! - Mac e gli altri: Homebrew (`brew install ab-av1`), se c'e'.
//! - Un ab-av1 gia' presente nel sistema si usa cosi' com'e'.
//!
//! ab-av1 chiama `ffmpeg` dal PATH: davanti al PATH si mette la cartella dell'ffmpeg scelto.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::base::Ferma;
use crate::rete::{self, Richiesta};
use crate::{ambiente, ffmpeg, impostazioni, pacchetti_linux, processo, t, tf};

pub const VERSIONE: &str = "0.12.0";
pub const FONTE: &str = "alexheretic/ab-av1";
pub const FONTE_URL: &str = "https://github.com/alexheretic/ab-av1";
pub const FONTE_LICENZA: &str = "MIT";
const PREFISSO: &str = "https://github.com/alexheretic/ab-av1/releases/download/v0.12.0/";
/// Tetto del file scaricato (ab-av1 e' 3-8 MB).
const TETTO: usize = 64 * 1024 * 1024;
/// Impostazione: true se l'ab-av1 di Homebrew l'ha installato Organizer.
const CHIAVE_BREW: &str = "abav1_brew_da_organizer";

/// Il file della release per questo computer: (nome, sha256, e' un .tar.zst).
pub fn pacchetto() -> Option<(&'static str, &'static str, bool)> {
    if let Some(finto) = crate::innesto!("ffmpeg.arch", &'static str) {
        return pacchetto_per(ambiente::sistema(), finto);
    }
    pacchetto_per(ambiente::sistema(), std::env::consts::ARCH)
}

fn pacchetto_per(sistema: ambiente::Sistema, arch: &str) -> Option<(&'static str, &'static str, bool)> {
    match (sistema, arch) {
        (ambiente::Sistema::Windows, "x86_64") => {
            Some(("ab-av1.exe", "773c2d9ab21e7cc2ac09d34059c52090ce47b2d31172c51f34bfea579a5cb6e7", false))
        }
        (ambiente::Sistema::Linux, "x86_64") => Some((
            "ab-av1-v0.12.0-x86_64-unknown-linux-musl.tar.zst",
            "166eaac62b1dc680279c9962cc789eb9b280480ae33314b9b009044b4c9f9f1d",
            true,
        )),
        _ => None,
    }
}

/// La cartella dell'ab-av1 gestito.
pub fn cartella() -> PathBuf {
    ambiente::cartella_dati().join("ab-av1")
}

fn nome_programma() -> &'static str {
    if ambiente::windows() { "ab-av1.exe" } else { "ab-av1" }
}

/// Lo stato di ab-av1 su questo computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stato {
    Mancante,
    /// installato da Organizer (file gestito o Homebrew messo da qui)
    Gestito(PathBuf),
    /// gia' presente nel sistema: si usa, non si toglie
    Sistema(PathBuf),
}

impl Stato {
    pub fn programma(&self) -> Option<&Path> {
        match self {
            Stato::Mancante => None,
            Stato::Gestito(p) | Stato::Sistema(p) => Some(p),
        }
    }
}

/// Dove sta ab-av1, se c'e'.
pub fn stato() -> Stato {
    let gestito = cartella().join(nome_programma());
    if gestito.is_file() {
        return Stato::Gestito(gestito);
    }
    if let Some(brew) = pacchetti_linux::brew()
        && let Some(dir) = Path::new(&brew).parent()
    {
        let p = dir.join("ab-av1");
        if p.is_file() {
            return if brew_da_organizer() { Stato::Gestito(p) } else { Stato::Sistema(p) };
        }
    }
    match processo::trova("ab-av1") {
        Some(p) => Stato::Sistema(p),
        None => Stato::Mancante,
    }
}

fn brew_da_organizer() -> bool {
    impostazioni::leggi().get(CHIAVE_BREW).and_then(Value::as_bool) == Some(true)
}

/// Installa ab-av1: il file della release verificato, o Homebrew dove non c'e'.
pub fn installa(ferma: &Ferma, av: &dyn Fn(u64, u64)) -> Result<(), String> {
    let Some((nome, sha, zst)) = pacchetto() else {
        let brew = pacchetti_linux::brew().ok_or_else(|| t("Serve Homebrew (brew.sh)."))?;
        // gia' messo da chi usa il computer: non diventa «nostro» (non si togliera' da qui)
        if pacchetti_linux::installato("ab-av1", "brew") {
            return Ok(());
        }
        let comando = [brew, "install".to_string(), "ab-av1".to_string()];
        let u = processo::esegui_a_righe(&comando, &|| ferma.richiesto(), &mut |_| {}).map_err(|e| {
            if e.kind() == io::ErrorKind::Interrupted { t("fermato dall'utente") } else { e.to_string() }
        })?;
        if !u.riuscito() {
            let ultima = u.err.lines().rev().find(|r| !r.trim().is_empty()).unwrap_or_default();
            return Err(tf("Homebrew: {0}", &[&ultima.chars().take(300).collect::<String>()]));
        }
        let _ = impostazioni::metti(CHIAVE_BREW, Value::from(true));
        return Ok(());
    };
    let r = Richiesta::get(&format!("{PREFISSO}{nome}"))
        .intestazione("User-Agent", &format!("Organizer/{}", crate::VERSIONE))
        .tempo(Duration::from_secs(60))
        .tetto(TETTO);
    let mut dati: Vec<u8> = Vec::new();
    rete::scarica_su(&r, &mut dati, &mut |fatti, totale| {
        av(fatti, totale.unwrap_or(0));
        !ferma.richiesto()
    })
    .map_err(|e| ffmpeg::testo_rete(&e))?;
    let calcolato = Sha256::digest(&dati).iter().map(|b| format!("{b:02x}")).collect::<String>();
    if calcolato != sha {
        return Err(t("il file scaricato non corrisponde all'impronta: non installato"));
    }
    let programma = if zst { dal_tar_zst(&dati)? } else { dati };
    let c = cartella();
    fs::create_dir_all(&c).map_err(|e| e.to_string())?;
    let nuovo = c.join(format!("{}.nuovo", nome_programma()));
    let finale = c.join(nome_programma());
    let scritto = fs::File::create(&nuovo)
        .and_then(|mut f| f.write_all(&programma).and_then(|()| f.flush()))
        .and_then(|()| {
            rendi_eseguibile(&nuovo);
            fs::rename(&nuovo, &finale)
        });
    if let Err(e) = scritto {
        let _ = fs::remove_file(&nuovo);
        return Err(e.to_string());
    }
    Ok(())
}

/// Dal .tar.zst solo il file `ab-av1` (in qualunque cartella dell'archivio), con un tetto.
pub fn dal_tar_zst(dati: &[u8]) -> Result<Vec<u8>, String> {
    let zst = ruzstd::decoding::StreamingDecoder::new(dati).map_err(|_| t("archivio non valido"))?;
    let mut a = tar::Archive::new(zst);
    for voce in a.entries().map_err(|_| t("archivio non valido"))? {
        let mut voce = voce.map_err(|_| t("archivio non valido"))?;
        if voce.header().entry_type() != tar::EntryType::Regular {
            continue;
        }
        let percorso = voce.path().map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default();
        if percorso.rsplit('/').next() != Some("ab-av1") {
            continue;
        }
        let mut fuori = Vec::new();
        let letti = (&mut voce).take(TETTO as u64 + 1).read_to_end(&mut fuori).map_err(|_| t("archivio non valido"))?;
        if letti > TETTO {
            return Err(t("archivio non valido"));
        }
        return Ok(fuori);
    }
    Err(t("l'archivio non contiene ab-av1"))
}

#[cfg(unix)]
fn rendi_eseguibile(p: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o755));
}

#[cfg(not(unix))]
fn rendi_eseguibile(_p: &Path) {}

/// Toglie l'ab-av1 installato da Organizer; quello del sistema non si tocca.
pub fn togli(ferma: &Ferma) -> Result<(), String> {
    let gestito = cartella().join(nome_programma());
    if gestito.exists() {
        fs::remove_file(&gestito).map_err(|e| tf("non riesco a togliere {0}: {1}", &[&gestito.display(), &e]))?;
        let _ = fs::remove_dir(cartella());
        return Ok(());
    }
    if brew_da_organizer()
        && let Some(brew) = pacchetti_linux::brew()
    {
        let comando = [brew, "uninstall".to_string(), "ab-av1".to_string()];
        let u = processo::esegui_a_righe(&comando, &|| ferma.richiesto(), &mut |_| {}).map_err(|e| e.to_string())?;
        if !u.riuscito() {
            return Err(t("Homebrew non è riuscito"));
        }
        let _ = impostazioni::metti(CHIAVE_BREW, Value::from(false));
        return Ok(());
    }
    Err(t("Questo ab-av1 non l'ha installato Master Organizer: non lo tocco."))
}

// --- la ricerca del CRF -----------------------------------------------------------------------------

/// Il VMAF minimo per qualita' (0 = alta, 2 = bassa).
pub fn vmaf_minimo(q: usize) -> &'static str {
    ["95", "93", "90"].get(q).copied().unwrap_or("93")
}

/// Il comando di `ab-av1 crf-search`. Campioni temporanei in `temp` (mai accanto all'originale),
/// niente cache, risposta in JSON una riga per evento.
#[allow(clippy::too_many_arguments)]
pub fn comando(
    abav1: &Path,
    entrata: &Path,
    codificatore: &str,
    preset: &str,
    filtro: &str,
    q: usize,
    massimo: Option<u8>,
    temp: &Path,
) -> Vec<String> {
    [
        abav1.display().to_string(),
        "crf-search".to_string(),
        "-i".to_string(),
        entrata.display().to_string(),
        "-e".to_string(),
        codificatore.to_string(),
        "--preset".to_string(),
        preset.to_string(),
        "--pix-format".to_string(),
        "yuv420p".to_string(),
        "--vfilter".to_string(),
        filtro.to_string(),
        "--min-vmaf".to_string(),
        vmaf_minimo(q).to_string(),
        "--cache".to_string(),
        "false".to_string(),
        "--temp-dir".to_string(),
        temp.display().to_string(),
        "--stdout-format".to_string(),
        "json".to_string(),
    ]
    .into_iter()
    // dimensione massima: il file compresso non supera questa percentuale dell'originale (un
    // po' di margine: ab-av1 misura spezzoni, il file intero puo' uscire appena piu' grande)
    .chain(massimo.map(|m| ["--max-encoded-percent".to_string(), m.saturating_sub(2).max(1).to_string()]).into_iter().flatten())
    // VP9 e SVT-AV1 hanno il CRF intero: si cerca a passi di 1, come si usera'
    .chain(
        matches!(codificatore, "libvpx-vp9" | "libsvtav1")
            .then(|| ["--crf-increment".to_string(), "1".to_string()])
            .into_iter()
            .flatten(),
    )
    .collect()
}

/// Dalla riga JSON `crf-search-done` il CRF trovato.
pub fn leggi_crf(riga: &str) -> Option<f32> {
    let v: Value = serde_json::from_str(riga.trim()).ok()?;
    if v.get("type").and_then(Value::as_str) != Some("crf-search-done") {
        return None;
    }
    let crf = v.get("crf").and_then(Value::as_f64)? as f32;
    (crf.is_finite() && (0.0..=70.0).contains(&crf)).then_some(crf)
}

/// Il CRF per ffmpeg secondo il codificatore: libvpx-vp9 e SVT-AV1 vogliono un intero.
pub fn crf_per(codificatore: &str, crf: f32) -> String {
    if matches!(codificatore, "libvpx-vp9" | "libsvtav1") { format!("{}", crf.round() as i64) } else { testo_crf(crf) }
}

/// Il CRF scritto per ffmpeg: intero se lo e', altrimenti un decimale.
pub fn testo_crf(crf: f32) -> String {
    if (crf - crf.round()).abs() < 0.05 { format!("{}", crf.round() as i64) } else { format!("{crf:.1}") }
}

/// Cerca il CRF. Ok(None) = non trovato (si usa quello solito); Err solo se fermato.
/// `massimo`: dimensione massima in percento dell'originale (None = il solito 80 di ab-av1).
/// `campione()` a ogni spezzone provato.
#[allow(clippy::too_many_arguments)]
pub fn cerca_crf(
    abav1: &Path,
    ffmpeg: &Path,
    entrata: &Path,
    codificatore: &str,
    preset: &str,
    filtro: &str,
    q: usize,
    massimo: Option<u8>,
    ferma: &Ferma,
    campione: &dyn Fn(),
) -> Result<Option<f32>, String> {
    // un nome nuovo per ogni ricerca: due giri insieme non si cancellano i campioni a vicenda
    let temp = crate::base::nome_provvisorio(&std::env::temp_dir(), "-abav1");
    let _ = fs::create_dir_all(&temp);
    // ab-av1 cerca ffmpeg nel PATH: prima quello scelto da Organizer
    let mut path = ffmpeg.parent().map(|d| d.as_os_str().to_os_string()).unwrap_or_default();
    if let Some(vecchio) = ambiente::variabile("PATH") {
        path.push(if ambiente::windows() { ";" } else { ":" });
        path.push(vecchio);
    }
    let ambiente = vec![("PATH".to_string(), Some(path.to_string_lossy().into_owned()))];
    let mut trovato = None;
    let esito = processo::esegui_a_righe_con(
        &comando(abav1, entrata, codificatore, preset, filtro, q, massimo, &temp),
        &ambiente,
        &|| ferma.richiesto(),
        &mut |riga| {
            if riga.contains("sample-encode-done") {
                campione();
            }
            if let Some(c) = leggi_crf(riga) {
                trovato = Some(c);
            }
        },
    );
    let _ = fs::remove_dir_all(&temp);
    match esito {
        Err(e) if e.kind() == io::ErrorKind::Interrupted => Err(t("fermato dall'utente")),
        Ok(u) if u.riuscito() => Ok(trovato),
        _ => Ok(None),
    }
}

#[cfg(test)]
pub(crate) fn pacchetto_per_prova() -> bool {
    pacchetto_per(ambiente::Sistema::Windows, "x86_64").is_some_and(|(n, _, z)| n == "ab-av1.exe" && !z)
        && pacchetto_per(ambiente::Sistema::Linux, "x86_64").is_some_and(|(_, _, z)| z)
        && pacchetto_per(ambiente::Sistema::Mac, "aarch64").is_none()
        && pacchetto_per(ambiente::Sistema::Linux, "aarch64").is_none()
}
