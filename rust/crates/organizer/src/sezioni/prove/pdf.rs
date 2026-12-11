// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione PDF e fumetti, con la finestra vera.

use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

#[test]
fn cartelle_in_cbz() {
    let p = Prova::nuova();
    p.file("Fumetto/001.jpg", "a");
    p.file("Fumetto/002.jpg", "b");
    std::fs::create_dir_all(p.d.join("vuota")).unwrap();
    let mut h = banco::apri("Pdf");
    let s = banco::sezione::<Pdf>(&mut h);
    s.campi.metti_testo("cartella", &p.d.display().to_string());
    s.campi.metti_indice("modo", 1);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Pdf>(&mut h);
    assert_eq!(s.tab.len(), 1); // la cartella vuota non si propone
    assert_eq!(s.tab.righe[0].valori[1], t("cartella"));
    assert_eq!(banco::stato(&mut h), tf("{0} cartelle.", &[&1]));
    premi(&mut h, &t("Esegui gli spuntati"));
    banco::si(&mut h);
    aspetta(&mut h);
    assert!(p.d.join("Fumetto.cbz").is_file());
    assert!(p.d.join("Fumetto/001.jpg").is_file()); // senza «Cestino» la cartella resta
    let s = banco::sezione::<Pdf>(&mut h);
    assert!(s.tab.righe[0].valori[1].starts_with("Fumetto.cbz ("));
    assert!(!s.tab.righe[0].attivo);
    assert_eq!(banco::stato(&mut h), tf("Fatto: {0} elementi.", &[&1]));
}

#[test]
fn modo_cambiato_e_ghostscript_mancante() {
    let p = Prova::nuova();
    p.file("a.pdf", "%PDF-1.4 finto");
    let mut h = banco::apri("Pdf");
    let s = banco::sezione::<Pdf>(&mut h);
    s.gs = None;
    s.campi.metti_testo("cartella", &p.d.display().to_string());
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    assert_eq!(banco::stato(&mut h), tf("{0} PDF.", &[&1]));
    premi(&mut h, &t("Esegui gli spuntati"));
    assert_eq!(banco::messaggio(&mut h).unwrap(), t("Serve Ghostscript: winget install ArtifexSoftware.GhostScript"));
    banco::ok(&mut h);
    // cambio di modo: l'anteprima vecchia sparisce
    banco::usa::<Pdf, _>(&mut h, |s, f| {
        s.campi.metti_indice("modo", 1);
        s.cambio_modo(f);
    });
    assert!(banco::sezione::<Pdf>(&mut h).tab.is_empty());
    assert_eq!(banco::stato(&mut h), t("Modo cambiato: rifai l'anteprima."));
}
