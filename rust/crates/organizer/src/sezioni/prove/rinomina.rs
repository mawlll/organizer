// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Rinomina, con la finestra vera.

use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

#[test]
fn regole_dai_campi_come_python() {
    let _p = Prova::nuova();
    let mut s = Rinomina::default();
    let r = s.regole().unwrap();
    assert_eq!((r.modello.as_str(), r.caso.as_str(), r.numera.as_str(), r.estensione.as_str()), ("{nome}", "", "", ""));
    assert_eq!((r.numera_da, r.numera_passo, r.numera_cifre, r.numera_separatore.as_str()), (1, 1, 3, " "));
    s.campi.metti_testo("modello", "");
    s.campi.metti_indice("trattini", 2);
    s.campi.metti_indice("caso", 3);
    s.campi.metti_indice("numera", 1);
    s.campi.metti_testo("n_cifre", "-2");
    s.campi.metti_testo("ext", " .TXT ");
    let r = s.regole().unwrap();
    assert_eq!(r.modello, "{nome}");
    assert_eq!(
        (r.trattini_bassi.as_str(), r.caso.as_str(), r.numera.as_str()),
        ("a_trattini_bassi", "iniziali", "prefisso")
    );
    assert_eq!((r.numera_cifre, r.estensione.as_str()), (0, ".TXT"));
    s.campi.metti_testo("n_passo", "due");
    assert!(s.regole().is_none());
}

#[test]
fn anteprima_rinomina_e_rifa() {
    let p = Prova::nuova();
    p.file("Alfa Beta.txt", "a");
    p.file("gia_minuscolo.txt", "b");
    let mut h = banco::apri("Rinomina");
    let s = banco::sezione::<Rinomina>(&mut h);
    s.campi.metti_testo("cartella", &p.d.display().to_string());
    s.campi.metti_indice("caso", 1);
    s.campi.metti_indice("trattini", 2);
    // niente anteprima: lo dice
    premi(&mut h, &t("Rinomina gli spuntati"));
    assert_eq!(banco::messaggio(&mut h).unwrap(), t("Niente di spuntato: fai prima l'anteprima."));
    banco::ok(&mut h);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Rinomina>(&mut h);
    assert_eq!(s.tab.len(), 2);
    let alfa = s.tab.righe.iter().find(|r| r.valori[0] == "Alfa Beta.txt").unwrap();
    assert_eq!(alfa.valori[1], "alfa_beta.txt");
    assert!(alfa.attivo);
    let fermo = s.tab.righe.iter().find(|r| r.valori[0] == "gia_minuscolo.txt").unwrap();
    assert!(fermo.bloccato && fermo.tag == Tag::Spento);
    assert_eq!(fermo.valori[3], t("invariato"));
    assert_eq!(banco::stato(&mut h), tf("Anteprima: {0} file, {1} da rinominare.", &[&2, &1]));
    premi(&mut h, &t("Rinomina gli spuntati"));
    banco::si(&mut h);
    aspetta(&mut h);
    assert!(p.d.join("alfa_beta.txt").is_file());
    assert!(!p.d.join("Alfa Beta.txt").exists());
    // anteprima rifatta: ora niente da cambiare
    assert_eq!(banco::stato(&mut h), tf("Anteprima: {0} file, {1} da rinominare.", &[&2, &0]));
}
