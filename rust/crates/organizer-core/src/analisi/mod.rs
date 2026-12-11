// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Analisi di una cartella (dal vecchio file-manager): peso per estensione e file più grandi.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::base::{Avanzamento, Ferma, suffisso_minuscolo, testo};
use crate::sicuro::cammina;
use crate::{Esito, esporta, t};

/// `1536` = «1.5 KB». Byte interi, il resto con un decimale (come Python, punto decimale).
pub fn misura(byte: f64) -> String {
    let mut b = byte;
    for u in ["B", "KB", "MB", "GB", "TB"] {
        if b < 1024.0 || u == "TB" {
            return if u == "B" { format!("{b:.0} {u}") } else { format!("{b:.1} {u}") };
        }
        b /= 1024.0;
    }
    format!("{b:.1} TB")
}

/// Il risultato di [`analizza`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Analisi {
    pub file: usize,
    pub byte: u64,
    /// (estensione minuscola con il punto o «(nessuna)», quanti file, byte), dalla più pesante
    pub estensioni: Vec<(String, usize, u64)>,
    /// (byte, file), dal più grande
    pub grandi: Vec<(u64, PathBuf)>,
}

/// Tiene i `quanti` più grandi (ordine stabile: a parità vince chi è arrivato prima, come `sorted`).
pub(crate) fn tieni_grandi(grandi: &mut Vec<(u64, PathBuf)>, quanti: usize) {
    grandi.sort_by_key(|g| std::cmp::Reverse(g.0));
    grandi.truncate(quanti);
}

pub fn analizza(cartella: &Path, ferma: Option<&Ferma>, avanzamento: Avanzamento, quanti_grandi: usize) -> Analisi {
    let mut ordine: Vec<String> = Vec::new();
    let mut per_est: HashMap<String, (usize, u64)> = HashMap::new();
    let mut grandi: Vec<(u64, PathBuf)> = Vec::new();
    let mut n = 0usize;
    for passo in cammina(cartella, false, None) {
        if ferma.is_some_and(Ferma::richiesto) {
            break;
        }
        for f in &passo.file {
            let p = passo.cartella.join(f);
            let Ok(m) = std::fs::metadata(&p) else { continue };
            let s = m.len();
            let mut e = suffisso_minuscolo(&p);
            if e.is_empty() {
                e = "(nessuna)".to_string();
            }
            let voce = per_est.entry(e.clone()).or_insert_with(|| {
                ordine.push(e);
                (0, 0)
            });
            voce.0 += 1;
            voce.1 += s;
            grandi.push((s, p));
            n += 1;
        }
        if grandi.len() > quanti_grandi.saturating_mul(20) {
            tieni_grandi(&mut grandi, quanti_grandi);
        }
        if let Some(a) = avanzamento {
            a(n, 0);
        }
    }
    let mut estensioni: Vec<(String, usize, u64)> =
        ordine.into_iter().filter_map(|e| per_est.get(&e).map(|(c, s)| (e.clone(), *c, *s))).collect();
    estensioni.sort_by_key(|e| std::cmp::Reverse(e.2));
    tieni_grandi(&mut grandi, quanti_grandi);
    Analisi { file: n, byte: estensioni.iter().map(|e| e.2).sum(), estensioni, grandi }
}

/// CSV: le estensioni, una riga vuota, poi i file più grandi.
pub fn esporta_csv(risultato: &Analisi, file_csv: &Path) -> Esito<usize> {
    let mut righe: Vec<Vec<String>> =
        risultato.estensioni.iter().map(|(e, c, s)| vec![e.clone(), c.to_string(), s.to_string()]).collect();
    righe.push(Vec::new());
    righe.push(vec![t("file più grandi"), "byte".to_string()]);
    righe.extend(risultato.grandi.iter().map(|(s, p)| vec![testo(p), s.to_string()]));
    esporta::scrivi_csv(file_csv, &["estensione", "file", "byte"], righe)
}

#[cfg(test)]
mod prove;
