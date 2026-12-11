// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Pulizia, con la finestra vera.

use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

#[test]
fn tieni_solo_poi_cestina() {
    let p = Prova::nuova();
    p.file("a.pdf", "a");
    p.file("b.txt", "b");
    p.file("s/c.jpg", "c");
    let mut h = banco::apri("Pulizia");
    let s = banco::sezione::<Pulizia>(&mut h);
    s.campi.metti_testo("cartella", &p.d.display().to_string());
    s.campi.metti_testo("est", "pdf");
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Pulizia>(&mut h);
    assert_eq!(s.tab.len(), 2);
    assert_eq!(s.tab.spuntati(), 2);
    assert_eq!(banco::stato(&mut h), tf("{0} elementi da mandare al Cestino.", &[&2]));
    premi(&mut h, &t("Cestina gli spuntati"));
    banco::si(&mut h);
    aspetta(&mut h);
    aspetta(&mut h);
    assert!(p.d.join("a.pdf").exists());
    assert!(!p.d.join("b.txt").exists() && !p.d.join("s/c.jpg").exists());
    assert!(banco::sezione::<Pulizia>(&mut h).tab.is_empty());
}

#[test]
fn date_sbagliate_e_cartelle_vuote() {
    let p = Prova::nuova();
    std::fs::create_dir_all(p.d.join("vuota/dentro")).unwrap();
    p.file("piena/x.txt", "x");
    let mut h = banco::apri("Pulizia");
    let s = banco::sezione::<Pulizia>(&mut h);
    s.campi.metti_testo("cartella", &p.d.display().to_string());
    s.campi.metti_indice("modo", 1);
    s.campi.metti_testo("da", "31/02/2026");
    premi(&mut h, &t("Anteprima"));
    assert!(banco::messaggio(&mut h).is_some());
    banco::ok(&mut h);
    let s = banco::sezione::<Pulizia>(&mut h);
    s.campi.metti_indice("modo", 2);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Pulizia>(&mut h);
    assert_eq!(s.tab.len(), 1);
    assert!(s.tab.righe[0].ogg.ends_with("vuota"));
    assert_eq!(s.tab.righe[0].valori[1], ""); // cartella: senza dimensione
}

#[test]
fn la_data_finale_non_si_ricorda_alla_chiusura() {
    let _p = Prova::nuova();
    let s = Pulizia::default();
    let ricordo = s.valori(true);
    assert!(ricordo.get("a").is_none());
    assert!(s.valori(false).get("a").is_some());
}
