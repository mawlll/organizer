// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Impronte, con la finestra vera.

use std::fs;

use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

#[test]
fn crea_poi_verifica_rovinato_mancante_nuovo() {
    let p = Prova::nuova();
    p.file("a.txt", "aaaa");
    p.file("b.txt", "bbbb");
    let mut h = banco::apri("Impronte");
    banco::sezione::<Impronte>(&mut h).campi.metti_testo("cartella", &p.d.display().to_string());
    premi(&mut h, &t("Crea o aggiorna le impronte"));
    aspetta(&mut h);
    assert_eq!(banco::stato(&mut h), tf("Impronte di {0} file salvate ({1} lette ora, {2} tolte).", &[&2, &2, &0]));
    // contenuto cambiato con stessa dimensione e stessa data: guasto del disco
    let a = p.d.join("a.txt");
    let data = fs::metadata(&a).unwrap().modified().unwrap();
    fs::write(&a, "zzzz").unwrap();
    fs::File::options().write(true).open(&a).unwrap().set_modified(data).unwrap();
    fs::remove_file(p.d.join("b.txt")).unwrap();
    p.file("c.txt", "nuovo");
    premi(&mut h, &t("Verifica"));
    aspetta(&mut h);
    let s = banco::sezione::<Impronte>(&mut h);
    let righe: Vec<(String, String, Tag, bool)> =
        s.tab.righe.iter().map(|r| (r.valori[0].clone(), r.valori[1].clone(), r.tag, r.bloccato)).collect();
    assert_eq!(
        righe,
        vec![
            ("a.txt".into(), t("ROVINATO: contenuto cambiato da solo"), Tag::Problema, true),
            ("b.txt".into(), t("manca"), Tag::Spento, true),
            ("c.txt".into(), t("nuovo, senza impronta"), Tag::Nessuno, true),
        ]
    );
    assert_eq!(s.tab.spuntati(), 0);
    assert_eq!(
        banco::stato(&mut h),
        tf("{0} controllati: {1} rovinati, {2} modificati, {3} mancanti, {4} nuovi.", &[&1, &1, &0, &1, &1])
    );
}

#[test]
fn verifica_senza_impronte_dice_perche() {
    let p = Prova::nuova();
    p.file("a.txt", "a");
    let mut h = banco::apri("Impronte");
    banco::sezione::<Impronte>(&mut h).campi.metti_testo("cartella", &p.d.display().to_string());
    premi(&mut h, &t("Verifica"));
    aspetta(&mut h);
    assert!(banco::messaggio(&mut h).unwrap_or_default().contains(&t("qui non ci sono impronte: creale prima")));
    assert!(banco::sezione::<Impronte>(&mut h).tab.is_empty());
}
