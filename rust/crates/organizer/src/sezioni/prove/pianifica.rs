// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Pianifica, con la finestra vera. La registrazione nel sistema e'
//! finta: niente Utilità di pianificazione, systemd o launchd veri.

use std::sync::{Arc, Mutex};

use organizer_core::pianifica::{CreaFinto, TogliFinto};
use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

fn finto(p: &Prova) -> Arc<Mutex<Vec<String>>> {
    let visti = Arc::new(Mutex::new(Vec::new()));
    let v = visti.clone();
    p.innesta(
        "pianifica.crea",
        Arc::new(move |j: &Job| {
            v.lock().unwrap().push(format!("crea {}", j.id));
            Ok(())
        }) as CreaFinto,
    );
    let v = visti.clone();
    p.innesta("pianifica.togli", Arc::new(move |id: &str| v.lock().unwrap().push(format!("togli {id}"))) as TogliFinto);
    visti
}

#[test]
fn aggiunge_esegue_mostra_e_toglie() {
    let p = Prova::nuova();
    let visti = finto(&p);
    p.file("foto/a.txt", "aaaa");
    let mut h = banco::apri("Pianifica");
    let s = banco::sezione::<Pianifica>(&mut h);
    assert!(s.tab.is_empty());
    s.campi.metti_indice("tipo", 3); // peso delle cartelle
    s.campi.metti_testo("cartella", &p.d.join("foto").display().to_string());
    s.campi.metti_testo("ora", " 04:30 ");
    premi(&mut h, &t("Aggiungi"));
    let s = banco::sezione::<Pianifica>(&mut h);
    assert_eq!(s.tab.len(), 1);
    let r = &s.tab.righe[0];
    assert_eq!(r.valori[0], "peso delle cartelle: foto");
    assert!(r.valori[1].starts_with("spazio "));
    assert_eq!(r.valori[2], "04:30");
    assert_eq!(r.valori[3], t("mai eseguita"));
    assert!(r.bloccato);
    let id = r.ogg.id.clone();
    assert_eq!(*visti.lock().unwrap(), vec![format!("crea {id}")]);
    assert_eq!(
        banco::stato(&mut h).trim_end(),
        tf("Pianificata: {0} alle {1}.", &[&"peso delle cartelle: foto", &"04:30"])
    );

    // senza una riga scelta
    premi(&mut h, &t("Vedi l'ultimo risultato"));
    assert!(banco::messaggio(&mut h).unwrap().contains(&t("Seleziona una riga sola.")));
    banco::ok(&mut h);
    banco::sezione::<Pianifica>(&mut h).tab.seleziona(0);
    premi(&mut h, &t("Vedi l'ultimo risultato"));
    assert!(banco::messaggio(&mut h).unwrap().contains(&t("Non è ancora stata eseguita.")));
    banco::ok(&mut h);

    banco::sezione::<Pianifica>(&mut h).tab.seleziona(0);
    premi(&mut h, &t("Esegui ora"));
    aspetta(&mut h);
    let s = banco::sezione::<Pianifica>(&mut h);
    assert_ne!(s.tab.righe[0].valori[3], t("mai eseguita"));
    s.tab.seleziona(0);
    premi(&mut h, &t("Vedi l'ultimo risultato"));
    let s = banco::sezione::<Pianifica>(&mut h);
    let v = s.vista.as_ref().unwrap();
    assert_eq!(v.titolo, "peso delle cartelle: foto");
    assert!(v.testo.contains("foto"), "{}", v.testo);

    s.vista = None; // la finestra del risultato coprirebbe i pulsanti
    s.tab.seleziona(0);
    premi(&mut h, &t("Togli"));
    banco::si(&mut h);
    assert!(banco::sezione::<Pianifica>(&mut h).tab.is_empty());
    assert_eq!(visti.lock().unwrap().last().unwrap(), &format!("togli {id}"));
}

#[test]
fn ora_sbagliata_non_registra_niente() {
    let p = Prova::nuova();
    let visti = finto(&p);
    p.file("x/a.txt", "a");
    let mut h = banco::apri("Pianifica");
    let s = banco::sezione::<Pianifica>(&mut h);
    s.campi.metti_testo("cartella", &p.d.join("x").display().to_string());
    s.campi.metti_testo("ora", "25:00");
    premi(&mut h, &t("Aggiungi"));
    assert!(banco::messaggio(&mut h).is_some());
    banco::ok(&mut h);
    assert!(banco::sezione::<Pianifica>(&mut h).tab.is_empty());
    assert!(visti.lock().unwrap().is_empty());
}
