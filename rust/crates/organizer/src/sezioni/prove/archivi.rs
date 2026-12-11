// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Archivi, con la finestra vera.

use organizer_core::prova::Prova;

use egui_kittest::kittest::Queryable as _;

use super::*;
use crate::banco::{self, aspetta, premi};

#[test]
fn comprime_le_cartelle_poi_le_estrae() {
    let p = Prova::nuova();
    p.file("libro/1.txt", "uno");
    p.file("libro/sotto/2.txt", "due");
    std::fs::create_dir_all(p.d.join("vuota")).unwrap();
    let mut h = banco::apri("Archivi");
    let s = banco::sezione::<Archivi>(&mut h);
    s.campi.metti_testo("cartella", &p.d.display().to_string());
    s.campi.metti_indice("modo", 1);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Archivi>(&mut h);
    let valori: Vec<Vec<String>> = s.tab.righe.iter().map(|r| r.valori.clone()).collect();
    assert_eq!(valori[0], vec!["libro".to_string(), t("cartella"), "2".into(), String::new(), t("pronto")]);
    assert_eq!(valori[1][4], t("vuota: saltata"));
    assert!(s.tab.righe[0].attivo && !s.tab.righe[1].attivo && s.tab.righe[1].bloccato);
    assert_eq!(banco::stato(&mut h), tf("{0} pronti, {1} da non toccare.", &[&1, &1]));
    premi(&mut h, &t("Esegui sugli spuntati"));
    // una cartella sola: al singolare
    assert!(banco::messaggio(&mut h).unwrap().starts_with(&t("Chiudere la cartella in uno zip accanto?")));
    banco::si(&mut h);
    aspetta(&mut h);
    aspetta(&mut h);
    assert!(p.d.join("libro.zip").is_file());
    assert!(p.d.join("libro/1.txt").is_file()); // senza «Cestino» l'originale resta
    // l'anteprima rifatta dopo «Esegui» non cancella l'esito dalla barra
    let stato = banco::stato(&mut h);
    assert!(stato.starts_with(&tf("Archivi: {0} fatti, {1} originali nel Cestino.", &[&1, &0])), "{stato}");
    // ora l'altro modo trova lo zip appena fatto
    let s = banco::sezione::<Archivi>(&mut h);
    s.campi.metti_indice("modo", 0);
    s.campi.metti_spunta("sotto", false);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Archivi>(&mut h);
    assert_eq!(s.tab.len(), 1);
    assert_eq!(s.tab.righe[0].valori[..3], ["libro.zip".to_string(), "zip".into(), "2".into()]);
}

#[test]
fn archivio_rotto_resta_bloccato() {
    let p = Prova::nuova();
    p.file("rotto.zip", "non sono uno zip");
    let righe = anteprima_di(&p.d, true, true, None, &|_, _| {});
    assert_eq!(righe.len(), 1);
    assert_eq!(righe[0].1, "zip");
    assert!(!righe[0].4.is_empty());
    let mut h = banco::apri("Archivi");
    banco::sezione::<Archivi>(&mut h).campi.metti_testo("cartella", &p.d.display().to_string());
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Archivi>(&mut h);
    assert!(s.tab.righe[0].bloccato && s.tab.righe[0].tag == Tag::Problema);
    // niente spuntato: «Esegui» non chiede niente
    premi(&mut h, &t("Esegui sugli spuntati"));
    assert!(p.d.join("rotto.zip").exists());
}

#[test]
fn il_pulsante_di_7zip_chiede_il_comando_del_gestore() {
    use organizer_core::ambiente::Sistema;
    let p = Prova::nuova();
    p.sistema(Sistema::Mac);
    p.innesta("pacchetti_linux.brew", Some("/opt/homebrew/bin/brew".to_string()));
    let mut h = banco::apri("Archivi");
    banco::sezione::<Archivi>(&mut h).sette = false;
    aspetta(&mut h);
    premi(&mut h, &t("Installa 7-Zip"));
    let m = banco::messaggio(&mut h).unwrap();
    assert!(m.contains("/opt/homebrew/bin/brew install sevenzip"), "{m}");
}

#[test]
fn il_pulsante_di_winrar_usa_winget() {
    use organizer_core::ambiente::Sistema;
    let p = Prova::nuova();
    p.sistema(Sistema::Windows);
    let mut h = banco::apri("Archivi");
    banco::sezione::<Archivi>(&mut h).rar = false;
    aspetta(&mut h);
    premi(&mut h, &t("Installa WinRAR"));
    let m = banco::messaggio(&mut h).unwrap();
    assert!(m.contains("winget install -e --id RARLab.WinRAR"), "{m}");
}

#[test]
fn su_linux_niente_winrar_e_installazione_fallita_detta_una_volta() {
    use organizer_core::ambiente::Sistema;
    use organizer_core::processo::{RigheFinto, Uscita};
    use std::sync::Arc;
    let p = Prova::nuova();
    p.sistema(Sistema::Linux);
    p.innesta("pacchetti_linux.os_release", "ID=debian\nVERSION_ID=\"12\"\n".to_string());
    p.innesta("pacchetti_linux.root", true); // niente pkexec: il comando parte com'e'
    // nessun 7-Zip vero (sul Mac della CI c'e'): l'installazione finta deve risultare fallita
    p.innesta("processo.trova", Arc::new(|_: &str| None) as organizer_core::processo::TrovaFinto);
    p.innesta(
        "processo.righe",
        Arc::new(|_: &[String]| {
            let err = "Reading package lists...\nE: Package 'p7zip-full' has no installation candidate\n";
            Ok((vec![], Uscita { codice: Some(100), err: err.into(), ..Default::default() }))
        }) as RigheFinto,
    );
    let mut h = banco::apri("Archivi");
    banco::sezione::<Archivi>(&mut h).sette = false;
    aspetta(&mut h);
    // unrar su Debian sta in non-free: il pulsante non c'e'
    assert!(h.query_by_role_and_label(egui::Role::Button, &t("Installa WinRAR")).is_none());
    premi(&mut h, &t("Installa 7-Zip"));
    banco::si(&mut h);
    aspetta(&mut h);
    let m = banco::messaggio(&mut h).unwrap();
    assert_eq!(m, tf("Installazione non riuscita: {0}", &[&"E: Package 'p7zip-full' has no installation candidate"]));
    assert_eq!(banco::stato(&mut h), t("Pronto"));
}

#[test]
fn il_tipo_dei_rar_e_la_loro_estensione() {
    use std::path::Path;
    assert_eq!(etichetta(Path::new("film.RAR"), archivi::Tipo::Sette), "rar");
    assert_eq!(etichetta(Path::new("fumetto.cbr"), archivi::Tipo::Sette), "cbr");
    assert_eq!(etichetta(Path::new("a.zip"), archivi::Tipo::Zip), "zip");
}
