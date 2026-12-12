// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Rapporto spazio: quanto pesa ogni sottocartella (primo livello) e i file più grandi, più un
//! treemap (rettangoli proporzionali) per vederlo. Solo lettura: non cancella niente.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::analisi::tieni_grandi;
use crate::base::{Avanzamento, Ferma};
use crate::sicuro::cammina;
use crate::t;

/// Il risultato di [`cartelle`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spazio {
    /// (nome della sottocartella o «(file qui)», byte, file), dalla più pesante
    pub voci: Vec<(String, u64, usize)>,
    pub byte: u64,
    pub file: usize,
    /// (byte, file), dal più grande
    pub grandi: Vec<(u64, PathBuf)>,
}

/// I file direttamente nella radice sono la voce «(file qui)».
pub fn cartelle(radice: &Path, ferma: Option<&Ferma>, avanzamento: Avanzamento, quanti_grandi: usize) -> Spazio {
    let qui = t("(file qui)");
    let mut ordine: Vec<String> = Vec::new();
    let mut peso: HashMap<String, (u64, usize)> = HashMap::new();
    let mut grandi: Vec<(u64, PathBuf)> = Vec::new();
    let mut n = 0usize;
    for passo in cammina(radice, false, None) {
        if ferma.is_some_and(Ferma::richiesto) {
            break;
        }
        let nome = passo
            .cartella
            .strip_prefix(radice)
            .ok()
            .and_then(|rel| rel.components().next())
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_else(|| qui.clone());
        for f in &passo.file {
            let p = passo.cartella.join(f);
            let Ok(m) = std::fs::metadata(&p) else { continue };
            let s = m.len();
            let voce = peso.entry(nome.clone()).or_insert_with(|| {
                ordine.push(nome.clone());
                (0, 0)
            });
            voce.0 += s;
            voce.1 += 1;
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
    let mut voci: Vec<(String, u64, usize)> =
        ordine.into_iter().filter_map(|k| peso.get(&k).map(|(b, q)| (k.clone(), *b, *q))).collect();
    voci.sort_by_key(|v| std::cmp::Reverse(v.1));
    tieni_grandi(&mut grandi, quanti_grandi);
    Spazio { byte: voci.iter().map(|v| v.1).sum(), file: n, voci, grandi }
}

/// Un rettangolo del treemap: posizione, misure e indice del peso che rappresenta.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rettangolo {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub indice: usize,
}

fn peggiore(riga: &[(usize, f64)], lato: f64) -> f64 {
    let s: f64 = riga.iter().map(|(_, a)| a).sum();
    riga.iter().map(|(_, a)| f64::max(lato * lato * a / (s * s), s * s / (lato * lato * a))).fold(f64::MIN, f64::max)
}

/// Treemap «squarified». `pesi` = numeri > 0 in ordine decrescente (gli altri si saltano).
/// I rettangoli riempiono `larghezza` x `altezza` senza sovrapporsi.
pub fn treemap(pesi: &[f64], larghezza: f64, altezza: f64) -> Vec<Rettangolo> {
    let voci: Vec<(usize, f64)> = pesi.iter().copied().enumerate().filter(|(_, w)| *w > 0.0 && w.is_finite()).collect();
    let totale: f64 = voci.iter().map(|(_, w)| w).sum();
    if voci.is_empty() || larghezza <= 0.0 || altezza <= 0.0 || totale <= 0.0 || !totale.is_finite() {
        return Vec::new();
    }
    let scala = larghezza * altezza / totale;
    let scalate: Vec<(usize, f64)> = voci.iter().map(|(i, w)| (*i, w * scala)).collect();
    let mut aree: &[(usize, f64)] = &scalate;
    let mut out = Vec::with_capacity(scalate.len());
    let (mut x, mut y, mut w, mut h) = (0.0f64, 0.0f64, larghezza, altezza);
    while !aree.is_empty() {
        let lato = w.min(h);
        let mut k = 1usize;
        while k < aree.len() && peggiore(&aree[..=k], lato) <= peggiore(&aree[..k], lato) {
            k += 1;
        }
        let (riga, resto) = aree.split_at(k);
        aree = resto;
        let s: f64 = riga.iter().map(|(_, a)| a).sum();
        if w >= h {
            // colonna a sinistra
            let cw = s / h;
            let mut yy = y;
            for (i, a) in riga {
                out.push(Rettangolo { x, y: yy, w: cw, h: a / cw, indice: *i });
                yy += a / cw;
            }
            x += cw;
            w -= cw;
        } else {
            // riga in alto
            let rh = s / w;
            let mut xx = x;
            for (i, a) in riga {
                out.push(Rettangolo { x: xx, y, w: a / rh, h: rh, indice: *i });
                xx += a / rh;
            }
            y += rh;
            h -= rh;
        }
    }
    out
}

pub mod disco;

#[cfg(test)]
mod prove;
