// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Sposta e smista, con la finestra vera.

use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

#[test]
fn raccoglie_con_nome_gia_preso_e_sposta() {
    let p = Prova::nuova();
    p.file("da/a.pdf", "a");
    p.file("da/s/b.pdf", "b");
    p.file("da/c.txt", "c");
    p.file("a/a.pdf", "gia' qui");
    let mut h = banco::apri("Sposta");
    let s = banco::sezione::<Sposta>(&mut h);
    s.campi.metti_testo("sorg", &p.d.join("da").display().to_string());
    s.campi.metti_testo("est", "pdf");
    s.campi.metti_spunta("vuote", true);
    premi(&mut h, &t("Anteprima"));
    assert!(banco::messaggio(&mut h).unwrap_or_default().contains(&t("Scegli la cartella di destinazione.")));
    banco::ok(&mut h);
    banco::sezione::<Sposta>(&mut h).campi.metti_testo("dest", &p.d.join("a").display().to_string());
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Sposta>(&mut h);
    assert_eq!(s.tab.len(), 2);
    let a = s.tab.righe.iter().find(|r| r.valori[0] == "a.pdf").unwrap();
    assert_eq!(a.tag, Tag::Problema); // nome gia' preso: diventera' «a (2).pdf»
    assert!(a.valori[1].ends_with("a (2).pdf"));
    assert_eq!(s.tab.spuntati(), 2);
    premi(&mut h, &t("Esegui gli spuntati"));
    banco::si(&mut h);
    aspetta(&mut h); // spostamento e anteprima rifatta (lo stato finale e' il suo, come in Python)
    aspetta(&mut h);
    assert!(p.d.join("a/a (2).pdf").is_file());
    assert!(p.d.join("a/b.pdf").is_file());
    assert!(p.d.join("da/c.txt").is_file());
    assert!(!p.d.join("da/s").exists()); // rimasta vuota: tolta
}

#[test]
fn smista_per_estensione_e_copia() {
    let p = Prova::nuova();
    p.file("da/x.epub", "x");
    let mut h = banco::apri("Sposta");
    let s = banco::sezione::<Sposta>(&mut h);
    s.campi.metti_testo("sorg", &p.d.join("da").display().to_string());
    s.campi.metti_testo("dest", &p.d.join("a").display().to_string());
    s.campi.metti_indice("modo", 2);
    s.campi.metti_spunta("copia", true);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    premi(&mut h, &t("Esegui gli spuntati"));
    banco::si(&mut h);
    aspetta(&mut h);
    aspetta(&mut h);
    assert!(p.d.join("a/EPUB/x.epub").is_file());
    assert!(p.d.join("da/x.epub").is_file());
    assert_eq!(banco::stato(&mut h).trim_end(), tf("{0} file. In rosso: nome già preso, avranno ' (2)'.", &[&1]));
}
