// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Registro, con la finestra vera: annullare una rinomina, rimettere
//! a posto solo alcuni file di un giro nel Cestino (Cestino finto della prova).

use std::path::Path;
use std::sync::{Arc, Mutex};

use organizer_core::processo::ApriFinto;
use organizer_core::prova::Prova;
use organizer_core::pulizia;

use super::*;
use crate::banco::{self, aspetta, premi};

#[test]
fn annulla_una_rinomina() {
    let p = Prova::nuova();
    let a = p.file("x/prima.txt", "a");
    let b = a.with_file_name("dopo.txt");
    std::fs::rename(&a, &b).unwrap();
    sicuro::scrivi_registro("rinomina", &[(a.clone(), b.clone())], "prova").unwrap();
    let mut h = banco::apri("Registro");
    let s = banco::sezione::<Registro>(&mut h);
    assert_eq!(s.tab.len(), 1);
    assert_eq!(s.tab.righe[0].valori[1], t("rinomina"));
    assert_eq!(s.tab.righe[0].valori[3], tf("{0} mosse", &[&1]));
    premi(&mut h, &t("Annulla il selezionato"));
    assert!(banco::messaggio(&mut h).unwrap().contains(&t("Seleziona una riga sola.")));
    banco::ok(&mut h);
    banco::sezione::<Registro>(&mut h).tab.seleziona(0);
    premi(&mut h, &t("Annulla il selezionato"));
    banco::si(&mut h);
    aspetta(&mut h);
    assert!(a.is_file() && !b.exists());
    assert_eq!(banco::stato(&mut h).trim_end(), tf("Rimessi a posto {0} file.", &[&1]));
    let s = banco::sezione::<Registro>(&mut h);
    assert_eq!(s.tab.righe[0].valori[3], t("annullato"));
    assert_eq!(s.tab.righe[0].tag, Tag::Spento);
    // un giro che non e' «cestino» non si apre a pezzi
    s.tab.seleziona(0);
    premi(&mut h, &t("File del giro nel Cestino..."));
    assert!(
        banco::messaggio(&mut h)
            .unwrap()
            .contains(&t("Serve solo per i giri «cestino»: gli altri si annullano per intero."))
    );
    banco::ok(&mut h);
}

#[test]
fn rimette_solo_i_file_scelti_del_cestino() {
    let p = Prova::nuova();
    let uno = p.file("c/uno.txt", "1");
    let due = p.file("c/due.txt", "22");
    let (n, err) = pulizia::al_cestino(&[uno.clone(), due.clone()], None, None, None);
    assert_eq!((n, err.len()), (2, 0));
    assert!(!uno.exists() && !due.exists());
    let mut h = banco::apri("Registro");
    let s = banco::sezione::<Registro>(&mut h);
    assert_eq!(s.tab.righe[0].valori[3], tf("{0} nel Cestino", &[&2]));
    s.tab.seleziona(0);
    premi(&mut h, &t("File del giro nel Cestino..."));
    let s = banco::sezione::<Registro>(&mut h);
    let g = s.giro.as_mut().unwrap();
    assert_eq!(g.tab.len(), 2);
    let i = g.tab.righe.iter().position(|r| Path::new(&r.valori[0]) == uno).unwrap();
    g.tab.seleziona(i);
    premi(&mut h, &t("Rimetti i selezionati dov'erano"));
    aspetta(&mut h);
    assert!(uno.is_file());
    assert!(!due.exists());
    assert!(banco::sezione::<Registro>(&mut h).giro.is_none());
    assert_eq!(banco::stato(&mut h).trim_end(), tf("Rimessi a posto {0} file.", &[&1]));
}

#[test]
fn apre_la_cartella_del_registro_col_sistema() {
    let p = Prova::nuova();
    let aperti = Arc::new(Mutex::new(Vec::new()));
    let v = aperti.clone();
    p.innesta(
        "processo.apri",
        Arc::new(move |c: &Path| {
            v.lock().unwrap().push(c.to_path_buf());
            Ok(())
        }) as ApriFinto,
    );
    let mut h = banco::apri("Registro");
    premi(&mut h, &t("Apri cartella registro"));
    let cartella = ambiente::cartella_dati().join("registro");
    assert_eq!(*aperti.lock().unwrap(), vec![cartella.clone()]);
    assert!(cartella.is_dir());
}
