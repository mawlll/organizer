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
    // il comando suggerito dipende dal sistema: qui quello di Windows, su ogni macchina. Dopo
    // l'apertura: i caratteri restano quelli del sistema vero (niente glifi mancanti)
    p.sistema(organizer_core::ambiente::Sistema::Windows);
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

#[test]
fn installa_ghostscript_con_homebrew_e_lo_trova_dopo() {
    use organizer_core::ambiente::Sistema;
    use organizer_core::processo::{RigheFinto, TrovaFinto, Uscita};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};

    let p = Prova::nuova();
    p.sistema(Sistema::Mac);
    p.innesta("pacchetti_linux.brew", Some("/opt/homebrew/bin/brew".to_string()));
    let gs = p.file("bin/gs", "");
    let installato = Arc::new(AtomicBool::new(false));
    let (i, g) = (installato.clone(), gs.clone());
    p.innesta("processo.trova", Arc::new(move |n: &str| (n == "gs" && i.load(Ordering::SeqCst)).then(|| g.clone())) as TrovaFinto);
    let visti = Arc::new(Mutex::new(Vec::new()));
    let (v, i) = (visti.clone(), installato.clone());
    p.innesta(
        "processo.righe",
        Arc::new(move |c: &[String]| {
            v.lock().unwrap().push(c.to_vec());
            i.store(true, Ordering::SeqCst);
            Ok((vec![], Uscita { codice: Some(0), ..Default::default() }))
        }) as RigheFinto,
    );
    let mut h = banco::apri("Pdf");
    banco::sezione::<Pdf>(&mut h).gs = None; // su Windows un Ghostscript vero potrebbe esserci
    aspetta(&mut h);
    premi(&mut h, &t("Installa Ghostscript"));
    // prima chiede, mostrando il comando
    let m = banco::messaggio(&mut h).unwrap();
    assert!(m.contains("/opt/homebrew/bin/brew install ghostscript"), "{m}");
    assert!(visti.lock().unwrap().is_empty());
    banco::si(&mut h);
    aspetta(&mut h);
    assert_eq!(visti.lock().unwrap()[0], ["/opt/homebrew/bin/brew", "install", "ghostscript"]);
    assert_eq!(banco::sezione::<Pdf>(&mut h).gs.as_deref(), Some(gs.as_path()));
    // a lavoro finito la barra non dice piu' «Installazione di Ghostscript...»
    assert_eq!(banco::stato(&mut h), t("Pronto"));
    banco::ok(&mut h);
    // ora che c'e' il pulsante diventa «Aggiorna»
    premi(&mut h, &t("Aggiorna Ghostscript"));
    assert!(banco::messaggio(&mut h).unwrap().contains("brew upgrade ghostscript"));
}

#[test]
fn senza_homebrew_il_pulsante_dice_dove_prenderlo() {
    use organizer_core::ambiente::Sistema;
    let p = Prova::nuova();
    p.sistema(Sistema::Mac);
    p.innesta("pacchetti_linux.brew", None::<String>);
    p.innesta("processo.trova", std::sync::Arc::new(|_: &str| None) as organizer_core::processo::TrovaFinto);
    let mut h = banco::apri("Pdf");
    banco::sezione::<Pdf>(&mut h).gs = None;
    aspetta(&mut h);
    premi(&mut h, &t("Installa Ghostscript"));
    assert!(banco::messaggio(&mut h).unwrap().contains("brew.sh"));
}
