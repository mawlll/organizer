// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi dei campi: valori salvati come in Python, firma, forme sbagliate ignorate.

use organizer_core::prova::Prova;
use serde_json::json;

use super::*;

fn campi() -> Campi {
    Campi::nuovi()
        .con_testo("cartella", "C:/x")
        .con_spunta("sotto", true)
        .con_scelta("criterio", &["piu_vecchio", "piu_recente"])
        .con_libera("formato", &["{n}", "{n}_{d}"], "{n}")
        .con_testo("chiave", "segreta")
        .con_testo("data", "11/12/2026")
        .non_ricordare(&["data"])
}

#[test]
fn valori_come_python() {
    let c = campi();
    let v = c.valori(false);
    assert_eq!(v["cartella"], "C:/x");
    assert_eq!(v["sotto"], true);
    assert_eq!(v["criterio"], 0); // menu chiuso: la posizione
    assert_eq!(v["formato"], "{n}"); // menu scrivibile: il testo
    assert!(!v.contains_key("chiave")); // la chiave TMDB ha il suo posto
    assert!(v.contains_key("data"));
    assert!(!c.valori(true).contains_key("data")); // nasce col valore del giorno
}

#[test]
fn metti_valori_e_forme_sbagliate() {
    let mut c = campi();
    let d = json!({"cartella": 5, "sotto": "si", "criterio": 1, "formato": "{d}", "data": "01/01/2000"});
    assert!(c.metti_valori(d.as_object().unwrap(), true));
    assert_eq!(c.testo("cartella"), "C:/x"); // numero al posto del testo: lasciato
    assert!(c.spunta("sotto")); // testo al posto di un bool: lasciato
    assert_eq!(c.scelta("criterio"), "piu_recente");
    assert_eq!(c.testo("formato"), "{d}");
    assert_eq!(c.testo("data"), "11/12/2026"); // ricordo: la data resta quella di oggi
    let d = json!({"criterio": 7});
    c.metti_valori(d.as_object().unwrap(), false);
    assert_eq!(c.indice("criterio"), 1); // fuori misura: lasciato
}

#[test]
fn firma_cambia_coi_campi_ma_non_con_la_chiave() {
    let mut c = campi();
    let prima = c.firma();
    c.metti_testo("chiave", "altra");
    assert_eq!(c.firma(), prima);
    c.metti_spunta("sotto", false);
    assert_ne!(c.firma(), prima);
}

#[test]
fn voci_nuove_tengono_la_scelta_se_c_e() {
    let mut c = campi();
    c.metti_indice("criterio", 1);
    c.metti_voci("criterio", &["percorso_corto", "piu_recente"]);
    assert_eq!(c.scelta("criterio"), "piu_recente");
    c.metti_voci("criterio", &["piu_grande"]);
    assert_eq!(c.scelta("criterio"), "piu_grande");
}

#[test]
fn estensioni_e_date() {
    let _p = Prova::nuova();
    assert_eq!(lista_est("pdf, epub;cbz  mobi"), ["pdf", "epub", "cbz", "mobi"]);
    let d = chrono::NaiveDate::from_ymd_opt(2026, 12, 11).unwrap();
    for s in ["11/12/2026", "2026-12-11", "11-12-2026", " 11/12/2026 "] {
        assert_eq!(data_it(s).unwrap(), d);
    }
    let e = data_it("32/12/2026").unwrap_err().to_string();
    assert!(e.contains("data non valida"), "{e}");
}
