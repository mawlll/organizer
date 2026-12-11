// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Ebook: lo stesso libro in formati diversi (x.epub, x.mobi, x.azw, x.pdf). Si tiene il formato
//! preferito, gli altri vanno al Cestino. Mai tenere un file rotto: il formato preferito vale
//! solo se il file è integro (`integrita`); se nessuno è integro il gruppo non si propone.
//! Due file dello stesso formato non sono «copie»: restano fuori (modo Duplicati «nome»).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::base::{Avanzamento, Errore, Esito, Ferma, radice, suffisso_minuscolo};
use crate::duplicati::{Gruppi, Gruppo, Modo, NOME_COPIA, minuscolo, scegli_massimo};
use crate::lingua::t;
use crate::sicuro::tutti;

#[cfg(test)]
mod prove;

pub const PREFERITI: &[&str] = &["epub", "azw3", "mobi", "azw", "pdf", "fb2"];

static NON_PAROLA: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"[\W_]+").ok());

/// Nome senza estensione, senza «(1)» e «_compressed», senza accenti né punteggiatura.
pub fn titolo(p: &Path) -> String {
    let nome = crate::base::nome(p);
    let base = NOME_COPIA
        .as_ref()
        .and_then(|r| r.captures(&nome))
        .and_then(|m| m.get(1).map(|x| x.as_str().to_string()))
        .unwrap_or_else(|| radice(p));
    // come casefold(): minuscole, e la ß tedesca diventa «ss»
    let s: String =
        base.nfkd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase().replace('\u{df}', "ss");
    match NON_PAROLA.as_ref() {
        Some(r) => r.replace_all(&s, " ").trim().to_string(),
        None => s.trim().to_string(),
    }
}

fn estensioni<S: AsRef<str>>(formati: &[S]) -> Vec<String> {
    formati
        .iter()
        .map(|f| f.as_ref().trim().trim_start_matches('.').to_lowercase())
        .filter(|f| !f.is_empty())
        .map(|f| format!(".{f}"))
        .collect()
}

/// Gruppi dello stesso libro in formati diversi. `formati` = ordine di preferenza (il primo
/// vince; vuoto = [`PREFERITI`]). `stessa_cartella`: solo file nella stessa cartella; spento,
/// anche fra cartelle diverse (più rischioso: edizioni diverse).
pub fn per_titolo<S: AsRef<str>>(
    cartella: &Path,
    sottocartelle: bool,
    formati: &[S],
    stessa_cartella: bool,
    a_fondo: bool,
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
) -> Esito<Vec<Gruppo>> {
    let ordine = if formati.is_empty() { estensioni(PREFERITI) } else { estensioni(formati) };
    if ordine.is_empty() {
        return Err(Errore::valore(t("indica almeno un formato")));
    }
    let mut per: Gruppi<(String, String), PathBuf> = Gruppi::nuovo();
    for p in tutti(cartella, sottocartelle, None) {
        if !p.is_file() || !ordine.contains(&suffisso_minuscolo(&p)) {
            continue;
        }
        let tit = titolo(&p);
        if tit.is_empty() {
            continue;
        }
        let dove = if stessa_cartella { p.parent().map(minuscolo).unwrap_or_default() } else { String::new() };
        per.metti((dove, tit), p);
    }
    let candidati: Vec<((String, String), Vec<PathBuf>)> = per
        .voci
        .into_iter()
        .filter(|(_, el)| el.iter().map(|p| suffisso_minuscolo(p)).collect::<std::collections::HashSet<_>>().len() >= 2)
        .collect();
    let quanti = candidati.len();
    let mut gruppi = Vec::new();
    for (n, ((_, nome), el)) in candidati.into_iter().enumerate() {
        if ferma.is_some_and(Ferma::richiesto) {
            break;
        }
        let Ok(dim) =
            el.iter().map(|p| Ok((p.clone(), fs::metadata(p)?.len()))).collect::<std::io::Result<HashMap<_, _>>>()
        else {
            continue;
        };
        if el.iter().any(|p| crate::integrita::illeggibile(p)) {
            continue; // di un file che non si apre non si sa niente: gruppo saltato
        }
        let rotti: HashMap<PathBuf, String> =
            el.iter().filter_map(|p| crate::integrita::controlla(p, a_fondo).map(|m| (p.clone(), m))).collect();
        let mut tieni = None;
        for ext in &ordine {
            let buoni: Vec<&PathBuf> =
                el.iter().filter(|p| suffisso_minuscolo(p) == *ext && !rotti.contains_key(*p)).collect();
            if !buoni.is_empty() {
                tieni = scegli_massimo(buoni, |p| {
                    (dim.get(*p).copied().unwrap_or(0), -(crate::base::nome(p).chars().count() as i64))
                })
                .cloned();
                break;
            }
        }
        let Some(tieni) = tieni else {
            continue; // nessun file integro: niente da proporre
        };
        let mut elementi = el.clone();
        elementi.sort_by_key(|p| (*p != tieni, minuscolo(p)));
        let est_tieni = suffisso_minuscolo(&tieni);
        let mut g = Gruppo::nuovo(nome, elementi, tieni.clone(), dim, Modo::Ebook);
        // altro file dello stesso formato di quello tenuto: non e' un formato in piu', non si tocca
        g.diversi = el.iter().filter(|p| **p != tieni && suffisso_minuscolo(p) == est_tieni).cloned().collect();
        g.note = rotti.into_iter().map(|(p, m)| (p, format!("rotto: {m}"))).collect();
        gruppi.push(g);
        if let Some(av) = avanzamento {
            av(n + 1, quanti);
        }
    }
    gruppi.sort_by(|a, b| a.chiave.cmp(&b.chiave));
    Ok(gruppi)
}
