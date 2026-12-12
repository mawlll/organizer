// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Pulizia (ex pulisci.py, eliminapdfdata.py): tutto finisce nel CESTINO, mai cancellato.
//! - tieni_solo: tutto quello che non ha le estensioni indicate;
//! - per_data: file modificati fra due date (estremi compresi);
//! - cartelle vuote.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use chrono::NaiveDate;

use crate::base::{Avanzamento, Ferma, ordina_percorsi, suffisso_minuscolo, testo};
use crate::sicuro::{cammina, cestino, data_modifica, giro_cestino, tutti};
use crate::{Errore, Esito, t, tf};

/// Le estensioni minuscole e con il punto («pdf», «.PDF» = «.pdf»); le vuote si saltano.
pub fn est<S: AsRef<str>>(estensioni: &[S]) -> HashSet<String> {
    estensioni
        .iter()
        .map(AsRef::as_ref)
        .filter(|e| !e.is_empty())
        .map(|e| if e.starts_with('.') { e.to_lowercase() } else { format!(".{}", e.to_lowercase()) })
        .collect()
}

/// Tutti i file che NON hanno una delle estensioni da tenere.
pub fn piano_tieni_solo<S: AsRef<str>>(
    cartella: &Path,
    estensioni_da_tenere: &[S],
    sottocartelle: bool,
) -> Esito<Vec<PathBuf>> {
    let tieni = est(estensioni_da_tenere);
    if tieni.is_empty() {
        return Err(Errore::valore(t("indica almeno un'estensione da tenere")));
    }
    let mut out: Vec<PathBuf> = tutti(cartella, sottocartelle, None)
        .filter(|p| p.is_file() && !tieni.contains(&suffisso_minuscolo(p)))
        .collect();
    ordina_percorsi(&mut out);
    Ok(out)
}

/// I file modificati fra `da` e `a` (estremi compresi), solo con le estensioni date se ce ne sono.
pub fn piano_per_data<S: AsRef<str>>(
    cartella: &Path,
    da: NaiveDate,
    a: NaiveDate,
    estensioni: &[S],
    sottocartelle: bool,
) -> Esito<Vec<PathBuf>> {
    if da > a {
        return Err(Errore::valore(t("la data iniziale viene dopo quella finale")));
    }
    let e = est(estensioni);
    let mut out = Vec::new();
    for p in tutti(cartella, sottocartelle, None) {
        if p.is_file() && (e.is_empty() || e.contains(&suffisso_minuscolo(&p))) {
            // None = data impossibile: mai nel piano
            if let Some(g) = data_modifica(&p)
                && da <= g.date()
                && g.date() <= a
            {
                out.push(p);
            }
        }
    }
    ordina_percorsi(&mut out);
    Ok(out)
}

/// Cartelle senza file (anche con dentro solo altre cartelle vuote). Una sola voce per ramo
/// vuoto (la più esterna).
pub fn piano_cartelle_vuote(cartella: &Path) -> Vec<PathBuf> {
    let mut vuote: HashSet<PathBuf> = HashSet::new();
    let mut errori: Vec<String> = Vec::new();
    let passi: Vec<_> = cammina(cartella, true, Some(&mut errori)).collect();
    for passo in passi {
        let r = passo.cartella;
        if r == cartella {
            continue;
        }
        let radice = testo(&r);
        if passo.file.is_empty()
            && passo.collegamenti.is_empty()
            && passo.cartelle.iter().all(|d| vuote.contains(&r.join(d)))
            && !errori.iter().any(|e| e.starts_with(&radice))
        {
            vuote.insert(r);
        }
    }
    let mut out: Vec<PathBuf> =
        vuote.iter().filter(|v| v.parent().is_none_or(|sopra| !vuote.contains(sopra))).cloned().collect();
    ordina_percorsi(&mut out);
    out
}

/// Una cartella è vuota anche se contiene solo altre cartelle vuote (un ramo vuoto va al Cestino
/// intero). Un file, un collegamento o una cartella illeggibile la riempiono.
fn ha_contenuto(p: &Path) -> bool {
    let mut errori = Vec::new();
    for passo in cammina(p, false, Some(&mut errori)) {
        if !passo.file.is_empty() || !passo.collegamenti.is_empty() {
            return true;
        }
    }
    !errori.is_empty()
}

/// Manda al Cestino i percorsi, in un giro solo (un registro). Ritorna (fatti, errori).
/// Una cartella che nel frattempo non è più vuota si salta.
pub fn al_cestino(
    percorsi: &[PathBuf],
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
    descrizione: Option<&str>,
) -> (usize, Vec<String>) {
    let descrizione = descrizione.map(str::to_string).unwrap_or_else(|| t("Pulizia"));
    giro_cestino(&descrizione, || {
        let mut fatti = 0usize;
        let mut errori = Vec::new();
        let totale = percorsi.len();
        for (i, p) in percorsi.iter().enumerate() {
            if ferma.is_some_and(Ferma::richiesto) {
                break;
            }
            if p.is_dir() && ha_contenuto(p) {
                // ricontrollo prima del cestino
                errori.push(tf("saltata, non è più vuota: {0}", &[&testo(p)]));
            } else {
                match cestino(p, true) {
                    Ok(()) => fatti += 1,
                    Err(e) => errori.push(format!("{}: {e}", testo(p))),
                }
            }
            if let Some(a) = avanzamento {
                a(i + 1, totale);
            }
        }
        (fatti, errori)
    })
}

/// Cancella per sempre i percorsi: NON passa dal Cestino e non si può annullare (solo su richiesta
/// esplicita dell'utente, dopo una domanda chiara). Ritorna (fatti, errori).
/// - un file o un collegamento si toglie da solo (un collegamento mai seguito: sparisce lui, non
///   quello a cui punta);
/// - una cartella si toglie solo se è vuota (anche di sole cartelle vuote): se nel frattempo ha un
///   file si salta, come per il Cestino;
/// - un file di sola lettura perde l'attributo e si riprova una volta.
pub fn elimina_per_sempre(
    percorsi: &[PathBuf],
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
) -> (usize, Vec<String>) {
    let mut fatti = 0usize;
    let mut errori = Vec::new();
    let totale = percorsi.len();
    for (i, p) in percorsi.iter().enumerate() {
        if ferma.is_some_and(Ferma::richiesto) {
            break;
        }
        match std::fs::symlink_metadata(p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {} // già sparito: niente da fare
            Err(e) => errori.push(format!("{}: {e}", testo(p))),
            Ok(m) if m.is_dir() => {
                if ha_contenuto(p) {
                    errori.push(tf("saltata, non è più vuota: {0}", &[&testo(p)]));
                } else {
                    match togli_cartella_vuota(p) {
                        Ok(()) => fatti += 1,
                        Err(e) => errori.push(format!("{}: {e}", testo(p))),
                    }
                }
            }
            Ok(_) => match togli_file(p) {
                Ok(()) => fatti += 1,
                Err(e) => errori.push(format!("{}: {e}", testo(p))),
            },
        }
        if let Some(a) = avanzamento {
            a(i + 1, totale);
        }
    }
    (fatti, errori)
}

/// Toglie una cartella vuota e le sue sottocartelle vuote, dal basso, con `remove_dir`: se nel
/// frattempo e' comparso un file, `remove_dir` fallisce da solo e il file resta (mai `remove_dir_all`).
fn togli_cartella_vuota(p: &Path) -> std::io::Result<()> {
    for voce in std::fs::read_dir(p)? {
        let voce = voce?;
        if voce.file_type()?.is_dir() {
            togli_cartella_vuota(&voce.path())?;
        }
    }
    std::fs::remove_dir(p)
}

/// `remove_file`; su Windows, se il file e' di sola lettura, si toglie l'attributo e si riprova.
/// Su Mac e Linux no: li' cancellare dipende dalla cartella, e togliere la sola lettura renderebbe
/// il file scrivibile da tutti. Mai su un collegamento (cambierebbe il file a cui punta).
pub(crate) fn togli_file(p: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(p) {
        #[cfg(windows)]
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let m = std::fs::symlink_metadata(p)?;
            let mut permessi = m.permissions();
            if m.file_type().is_symlink() || !permessi.readonly() {
                return Err(e);
            }
            #[allow(clippy::permissions_set_readonly_false)]
            permessi.set_readonly(false);
            std::fs::set_permissions(p, permessi)?;
            std::fs::remove_file(p)
        }
        altro => altro,
    }
}

#[cfg(test)]
mod prove;
