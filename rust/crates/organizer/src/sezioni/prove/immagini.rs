// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Immagini, con la finestra vera.

use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

fn png(p: &Prova, nome: &str, w: u32, h: u32) {
    let img = image::RgbImage::from_fn(w, h, |x, y| image::Rgb([(x * 5) as u8, (y * 7) as u8, 90]));
    img.save(p.d.join(nome)).unwrap();
}

#[test]
fn scelte_sbagliate_come_python() {
    let _p = Prova::nuova();
    let mut s = Immagini::default();
    assert_eq!(s.scelte().unwrap(), (None, 0, Dati::Tieni, false, 90));
    s.campi.metti_testo("lato", "12a");
    assert_eq!(s.scelte().unwrap_err(), t("Lato lungo: un numero di pixel, oppure vuoto."));
    s.campi.metti_testo("lato", "800");
    s.campi.metti_testo("qualita", "29");
    assert_eq!(s.scelte().unwrap_err(), t("Qualita': un numero fra 30 e 100."));
    s.campi.metti_testo("qualita", "-50");
    assert!(s.scelte().is_err());
    s.campi.metti_testo("qualita", "100");
    s.campi.metti_indice("formato", 3);
    s.campi.metti_indice("dati", 2);
    s.campi.metti_indice("risultato_", 1);
    assert_eq!(s.scelte().unwrap(), (Some(Formato::WebP), 800, Dati::Tutti, true, 100));
}

#[test]
fn converte_in_jpg_accanto_e_salta_le_rotte() {
    let p = Prova::nuova();
    png(&p, "foto.png", 40, 20);
    p.file("rotta.png", "non sono un png");
    let mut h = banco::apri("Immagini");
    let s = banco::sezione::<Immagini>(&mut h);
    s.campi.metti_testo("cartella", &p.d.display().to_string());
    s.campi.metti_indice("formato", 1);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Immagini>(&mut h);
    assert_eq!(s.tab.len(), 2);
    let buona = s.tab.righe.iter().find(|r| r.valori[0] == "foto.png").unwrap();
    assert_eq!(buona.valori[1], "40\u{d7}20");
    assert_eq!(buona.valori[2], "foto.jpg");
    assert!(buona.attivo);
    let rotta = s.tab.righe.iter().find(|r| r.valori[0] == "rotta.png").unwrap();
    assert!(rotta.bloccato && !rotta.attivo && rotta.tag == Tag::Spento);
    assert_eq!(banco::stato(&mut h), tf("{0} immagini da fare, {1} saltate.", &[&1, &1]));
    premi(&mut h, &t("Esegui sugli spuntati"));
    banco::si(&mut h);
    aspetta(&mut h);
    assert!(p.d.join("foto.jpg").is_file());
    assert!(p.d.join("foto.png").is_file()); // l'originale resta
    assert!(banco::sezione::<Immagini>(&mut h).tab.is_empty());
    assert!(banco::stato(&mut h).starts_with(&tf("Immagini: {0} fatte", &[&1]).replace(".", "")));
}
