// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Tag, con la finestra vera.

use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

/// Un mp3 minimo senza tag (12 frame da 128 kbps), come nei collaudi del nucleo.
fn mp3(p: &Prova, nome: &str) -> PathBuf {
    let mut dati = Vec::new();
    for _ in 0..12 {
        dati.extend_from_slice(b"\xff\xfb\x90\x00");
        dati.extend_from_slice(&[0u8; 413]);
    }
    p.file_byte(nome, &dati)
}

#[test]
fn leggi_anteprima_scrivi() {
    let p = Prova::nuova();
    let uno = mp3(&p, "01 - Uno.mp3");
    let due = mp3(&p, "02 - Due.mp3");
    p.file("rotto.flac", "non sono un flac");
    let mut h = banco::apri("Tag");
    banco::sezione::<TagSezione>(&mut h).campi.metti_testo("cartella", &p.d.display().to_string());
    // anteprima senza elenco: lo dice
    premi(&mut h, &t("Esegui gli spuntati"));
    assert_eq!(banco::messaggio(&mut h).unwrap(), t("Fai prima l'anteprima."));
    banco::ok(&mut h);
    premi(&mut h, &t("Leggi la cartella"));
    aspetta(&mut h);
    let s = banco::sezione::<TagSezione>(&mut h);
    assert_eq!(s.tab.len(), 3);
    let rotto = s.tab.righe.iter().find(|r| r.valori[0] == "rotto.flac").unwrap();
    assert!(rotto.bloccato && rotto.tag == Colore::Problema);
    assert_eq!(s.tab.spuntati(), 2);
    // i campi si scrivono DOPO aver letto: l'elenco resta valido
    s.campi.metti_testo("album", "Raccolta");
    s.campi.metti_testo("artist", "Qualcuno");
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<TagSezione>(&mut h);
    assert_eq!(s.tab.len(), 2);
    assert!(s.tab.righe.iter().all(|r| matches!(r.ogg, Ogg::Modifica(_))));
    assert_eq!(banco::stato(&mut h), tf("{0} file da cambiare, {1} già a posto, {2} con problemi.", &[&2, &0, &0]));
    // campo cambiato dopo l'anteprima: si rifiuta
    banco::sezione::<TagSezione>(&mut h).campi.metti_testo("album", "Altra");
    premi(&mut h, &t("Esegui gli spuntati"));
    assert_eq!(
        banco::messaggio(&mut h).unwrap(),
        t("Hai cambiato i campi o l'operazione dopo l'anteprima: rifalla prima di eseguire.")
    );
    banco::ok(&mut h);
    // rifatta sugli stessi file
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    premi(&mut h, &t("Esegui gli spuntati"));
    banco::si(&mut h);
    aspetta(&mut h);
    for f in [&uno, &due] {
        let letti = tag::leggi(f).unwrap();
        assert_eq!((letti["album"].as_str(), letti["artist"].as_str()), ("Altra", "Qualcuno"));
    }
    // dopo la scrittura si rilegge la cartella
    let s = banco::sezione::<TagSezione>(&mut h);
    assert_eq!(s.fase, Some(Fase::Elenco));
    let i = s.tab.righe.iter().position(|r| r.valori[0] == "01 - Uno.mp3").unwrap();
    assert_eq!(s.tab.righe[i].valori[3], "Altra");
    // carica il selezionato nei campi
    s.campi.metti_testo("album", "");
    s.tab.seleziona(i);
    premi(&mut h, &t("Carica il selezionato nei campi"));
    assert_eq!(banco::sezione::<TagSezione>(&mut h).campi.testo("album"), "Altra");
}

#[test]
fn numera_e_numero_sbagliato() {
    let p = Prova::nuova();
    let uno = mp3(&p, "a.mp3");
    mp3(&p, "b.mp3");
    let mut h = banco::apri("Tag");
    banco::sezione::<TagSezione>(&mut h).campi.metti_testo("cartella", &p.d.display().to_string());
    premi(&mut h, &t("Leggi la cartella"));
    aspetta(&mut h);
    let s = banco::sezione::<TagSezione>(&mut h);
    s.campi.metti_indice("operazione", 2);
    s.campi.metti_testo("inizio", "x");
    premi(&mut h, &t("Anteprima"));
    assert_eq!(banco::messaggio(&mut h).unwrap(), t("Il primo numero va da 0 a 9999."));
    banco::ok(&mut h);
    let s = banco::sezione::<TagSezione>(&mut h);
    s.campi.metti_testo("inizio", "5");
    s.campi.metti_spunta("totale", true);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    premi(&mut h, &t("Esegui gli spuntati"));
    banco::si(&mut h);
    aspetta(&mut h);
    assert_eq!(tag::leggi(&uno).unwrap()["tracknumber"], "5/6");
}

#[test]
fn cartella_cambiata_dopo_l_anteprima() {
    let p = Prova::nuova();
    mp3(&p, "a.mp3");
    let mut h = banco::apri("Tag");
    banco::sezione::<TagSezione>(&mut h).campi.metti_testo("cartella", &p.d.display().to_string());
    premi(&mut h, &t("Leggi la cartella"));
    aspetta(&mut h);
    banco::sezione::<TagSezione>(&mut h).campi.metti_testo("title", "T");
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    banco::sezione::<TagSezione>(&mut h).campi.metti_spunta("sotto", false);
    premi(&mut h, &t("Anteprima"));
    assert_eq!(banco::messaggio(&mut h).unwrap(), t("Premi 'Leggi la cartella' e spunta i file da cambiare."));
    let s = banco::sezione::<TagSezione>(&mut h);
    assert!(s.tab.is_empty() && s.fase.is_none());
}
