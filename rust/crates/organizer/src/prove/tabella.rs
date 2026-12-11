// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi dell'elenco dell'anteprima: spunte, righe bloccate, opzioni cambiate, CSV.

use organizer_core::prova::Prova;

use super::*;
use crate::tema::Tema;

fn finestra() -> Finestra {
    Finestra::new(egui::Context::default(), Tema::Chiaro)
}

fn firma(x: &str) -> Firma {
    vec![("x".to_string(), x.to_string())]
}

fn piena(f: &Finestra) -> Tabella<u32> {
    let mut tab = Tabella::new(&["nome", "dimensione"], &[200.0, 80.0]);
    tab.svuota(f, firma("a"));
    tab.aggiungi(1, vec!["uno".into(), "1 KB".into()], Come::default());
    tab.aggiungi(2, vec!["due".into(), "2 KB".into()], Come::spenta().tag(Tag::Spento));
    tab.aggiungi(3, vec!["tre".into(), "3 KB".into()], Come::default().bloccato(true).tag(Tag::Tieni));
    tab
}

#[test]
fn spunte_e_bloccate() {
    let _p = Prova::nuova();
    let mut f = finestra();
    let mut tab = piena(&f);
    assert_eq!(tab.conteggio(), "1 spuntati su 3");
    tab.inverti(1);
    tab.inverti(2); // bloccata: mai spuntata
    assert_eq!(tab.scelti(&mut f, &firma("a")), [&1, &2]);
    tab.tutti(false);
    assert!(tab.scelti(&mut f, &firma("a")).is_empty());
    tab.tutti(true);
    assert_eq!(tab.indici_scelti(&mut f, &firma("a")), [0, 1]);
    assert!(f.dialogo().is_none());
}

#[test]
fn opzioni_cambiate_dopo_l_anteprima() {
    let _p = Prova::nuova();
    let mut f = finestra();
    let tab = piena(&f);
    assert!(tab.scelti(&mut f, &firma("b")).is_empty());
    assert!(f.dialogo().unwrap().testo.contains("rifalla"));
    // elenco vuoto: niente da dire
    let mut vuota: Tabella<u32> = Tabella::new(&["nome"], &[100.0]);
    vuota.svuota(&f, firma("a"));
    f.rispondi(true);
    assert!(vuota.scelti(&mut f, &firma("b")).is_empty());
    assert!(f.dialogo().is_none());
}

#[test]
fn esporta_csv() {
    let p = Prova::nuova();
    let mut f = finestra();
    let tab = piena(&f);
    let file = p.t.join("elenco.csv");
    p.innesta("finestra.salva_file", Some(file.clone()));
    tab.esporta_csv(&mut f);
    let testo = std::fs::read_to_string(&file).unwrap();
    assert!(testo.trim_start_matches('\u{feff}').starts_with("nome;dimensione"), "{testo}");
    assert!(testo.contains("due"));
    assert!(f.testo_stato().contains("3 righe esportate"));
    // vuota: un avviso, nessun file
    let mut vuota: Tabella<u32> = Tabella::new(&["nome"], &[100.0]);
    vuota.svuota(&f, firma("a"));
    vuota.esporta_csv(&mut f);
    assert!(f.dialogo().unwrap().testo.contains("vuoto"));
}
