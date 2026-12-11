// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Dischi come sorgente (come HandBrake): DVD-Video (cartella `VIDEO_TS`, anche il disco
//! stesso) e Blu-ray (cartella `BDMV`). Un titolo del DVD sono i `VTS_NN_1..9.VOB` uniti
//! (`concat:` di ffmpeg); il menu (`VTS_NN_0.VOB`, `VIDEO_TS.VOB`) non conta. Del Blu-ray si
//! prendono i flussi `BDMV/STREAM/*.m2ts` non minuscoli (menu e loghi).
//!
//! Solo dischi SENZA protezione: Master Organizer non toglie CSS ne' AACS (aggirare le
//! protezioni non e' consentito). Un Blu-ray con la cartella `AACS` si rifiuta subito; un DVD
//! con CSS si riconosce solo quando ffmpeg non riesce a leggerlo, e l'errore lo dice.

use std::path::{Path, PathBuf};

use crate::t;

/// Sotto questa misura un .m2ts del Blu-ray e' un menu o un logo.
pub const M2TS_MINIMO: u64 = 20 * 1024 * 1024;

fn nome_maiuscolo(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_uppercase()).unwrap_or_default()
}

/// `VTS_NN_K.VOB` -> (NN, K).
fn vts(p: &Path) -> Option<(u32, u32)> {
    let n = nome_maiuscolo(p);
    let resto = n.strip_prefix("VTS_")?.strip_suffix(".VOB")?;
    let (a, b) = resto.split_once('_')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// True se `p` sta in una cartella `VIDEO_TS`.
pub fn in_dvd(p: &Path) -> bool {
    p.parent().is_some_and(|d| nome_maiuscolo(d) == "VIDEO_TS")
}

/// La cartella `BDMV` sopra `p`, se `p` e' un flusso di un Blu-ray (`BDMV/STREAM/x.m2ts`).
pub fn bdmv_di(p: &Path) -> Option<&Path> {
    let stream = p.parent()?;
    let bdmv = stream.parent()?;
    (nome_maiuscolo(stream) == "STREAM" && nome_maiuscolo(bdmv) == "BDMV").then_some(bdmv)
}

/// True se il Blu-ray di `p` e' protetto (cartella `AACS` accanto a `BDMV`, o dentro).
pub fn protetto(p: &Path) -> bool {
    let Some(bdmv) = bdmv_di(p) else { return false };
    let radice = bdmv.parent();
    [Some(bdmv), radice].into_iter().flatten().any(|d| {
        std::fs::read_dir(d)
            .into_iter()
            .flatten()
            .flatten()
            .any(|e| e.path().is_dir() && nome_maiuscolo(&e.path()) == "AACS")
    })
}

/// Dalla lista dei video trovati: un titolo per gruppo di VOB del DVD (rappresentato dal suo
/// `VTS_NN_1.VOB`), via i menu; via i flussi minuscoli del Blu-ray. Gli altri file restano.
pub fn raggruppa(lista: Vec<PathBuf>) -> Vec<PathBuf> {
    lista
        .into_iter()
        .filter(|p| {
            if in_dvd(p) {
                return matches!(vts(p), Some((_, 1)));
            }
            // le videocamere (PRIVATE/AVCHD/BDMV) fanno clip corte vere: quelle restano tutte
            if let Some(bdmv) = bdmv_di(p)
                && !bdmv.parent().is_some_and(|d| nome_maiuscolo(d) == "AVCHD")
            {
                return std::fs::metadata(p).map(|m| m.len()).unwrap_or(0) >= M2TS_MINIMO;
            }
            true
        })
        .collect()
}

/// Le parti di un titolo DVD (`VTS_NN_1.VOB`, `_2`, ... finche' ci sono); None se `p` non e'
/// il primo VOB di un titolo.
pub fn parti_dvd(p: &Path) -> Option<Vec<PathBuf>> {
    if !in_dvd(p) {
        return None;
    }
    let (nn, 1) = vts(p)? else { return None };
    let dir = p.parent()?;
    let mut parti = Vec::new();
    for k in 1..=9 {
        // il nome come sta sul disco (maiuscolo di solito, ma una copia puo' averlo minuscolo)
        let voluto = format!("VTS_{nn:02}_{k}.VOB");
        let trovato = std::fs::read_dir(dir)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .find(|q| nome_maiuscolo(q) == voluto);
        match trovato {
            Some(q) => parti.push(q),
            None => break,
        }
    }
    (!parti.is_empty()).then_some(parti)
}

/// L'ingresso per ffmpeg: il file, o `concat:a|b|c` per un titolo DVD in piu' parti.
pub fn ingresso(p: &Path) -> String {
    match parti_dvd(p) {
        Some(parti) if parti.len() > 1 => {
            let elenco: Vec<String> = parti.iter().map(|q| q.display().to_string()).collect();
            format!("concat:{}", elenco.join("|"))
        }
        _ => p.display().to_string(),
    }
}

/// Il nome del disco: la cartella sopra `VIDEO_TS`/`BDMV`, o «DVD»/«Blu-ray» per un disco
/// (radice dell'unita').
fn nome_disco(sopra: Option<&Path>, predefinito: &str) -> String {
    sopra
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| predefinito.to_string())
}

/// Il nome del file di arrivo (senza estensione): per un titolo «Film - titolo 01», per un
/// flusso del Blu-ray «Film - 00001», altrimenti il nome del file.
pub fn nome_uscita(p: &Path) -> String {
    if in_dvd(p)
        && let Some((nn, _)) = vts(p)
    {
        let disco = nome_disco(p.parent().and_then(Path::parent), "DVD");
        return format!("{disco} - {} {nn:02}", t("titolo"));
    }
    if let Some(bdmv) = bdmv_di(p) {
        let disco = nome_disco(bdmv.parent(), "Blu-ray");
        let flusso = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        return format!("{disco} - {flusso}");
    }
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "video".into())
}

/// True se `p` viene da un disco (titolo DVD o flusso Blu-ray).
pub fn da_disco(p: &Path) -> bool {
    in_dvd(p) || bdmv_di(p).is_some()
}

/// Dove va il file tolto da un disco, se non si sceglie una cartella: accanto alla cartella
/// del disco (`Film/VIDEO_TS` -> `Film/..`); per il disco vero (radice dell'unita', in sola
/// lettura) la cartella Video di casa.
pub fn cartella_arrivo(p: &Path) -> PathBuf {
    let radice = if in_dvd(p) { p.parent().and_then(Path::parent) } else { bdmv_di(p).and_then(Path::parent) };
    match radice.and_then(Path::parent) {
        Some(sopra) => sopra.to_path_buf(),
        None => crate::ambiente::casa().join("Videos"),
    }
}
