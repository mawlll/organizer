// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Media, con la finestra vera. Niente rete: TMDB solo con la chiave
//! vuota (rifiutata prima di chiamare), gli abbinamenti con candidati finti.

use std::sync::Arc;

use organizer_core::processo;
use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

fn apri(p: &Prova) -> banco::Finestra {
    let mut h = banco::apri("Media");
    banco::sezione::<Media>(&mut h).campi.metti_testo("cartella", &p.d.display().to_string());
    h
}

#[test]
fn riordina_un_film_e_si_annulla_dal_registro() {
    let p = Prova::nuova();
    p.file("scaricati/Matrix.1999.1080p.mkv", "v");
    let mut h = apri(&p);
    premi(&mut h, &t("Esegui gli spuntati"));
    assert_eq!(banco::messaggio(&mut h).unwrap(), t("Prima l'anteprima."));
    banco::ok(&mut h);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Media>(&mut h);
    assert_eq!(s.tab.len(), 1);
    let dove = s.tab.righe[0].valori[1].clone();
    assert!(dove.contains("Matrix (1999)"), "{dove}");
    assert_eq!(banco::stato(&mut h), tf("{0} da spostare, {1} da sistemare.", &[&1, &0]));
    premi(&mut h, &t("Esegui gli spuntati"));
    banco::si(&mut h);
    aspetta(&mut h);
    assert!(std::path::Path::new(&dove).is_file());
    assert!(!p.d.join("scaricati/Matrix.1999.1080p.mkv").exists());
    assert_eq!(banco::stato(&mut h), tf("Spostati {0} file. Annullabile dal Registro.", &[&1]));
    assert!(banco::sezione::<Media>(&mut h).fatta.is_none());
}

#[test]
fn info_tecniche_e_azioni_solo_da_guardare() {
    let p = Prova::nuova();
    p.innesta("processo.trova", Arc::new(|_: &str| None) as processo::TrovaFinto);
    p.file("vecchio.avi", "RIFF finto");
    let mut h = apri(&p);
    banco::sezione::<Media>(&mut h).campi.metti_indice("azione", 3);
    premi(&mut h, &t("Anteprima"));
    aspetta(&mut h);
    let s = banco::sezione::<Media>(&mut h);
    assert_eq!(s.tab.len(), 1);
    assert!(s.tab.righe[0].bloccato);
    assert!(s.tab.righe[0].valori[2].starts_with(&t("non leggibile ({0})").replace("{0})", "")));
    premi(&mut h, &t("Esegui gli spuntati"));
    assert_eq!(banco::messaggio(&mut h).unwrap(), t("Questa azione mostra soltanto: non c'è niente da eseguire."));
}

#[test]
fn cambio_di_tipo_svuota_e_cambia_la_nota() {
    let p = Prova::nuova();
    let mut h = apri(&p);
    let s = banco::sezione::<Media>(&mut h);
    assert!(s.nota().starts_with(&t("Struttura da server multimediale").replace('.', "")));
    s.campi.metti_indice("azione", 1);
    s.campi.metti_indice("tipo", 1);
    assert!(s.nota().starts_with(&t("MusicBrainz e Cover Art Archive: album.nfo e cover.jpg.")));
    // le foto non hanno dati online
    s.campi.metti_indice("tipo", 5);
    premi(&mut h, &t("Anteprima"));
    assert_eq!(banco::messaggio(&mut h).unwrap(), t("Per le foto non ci sono dati da internet."));
    banco::ok(&mut h);
    // TMDB senza chiave: rifiutato prima di chiamare internet
    let s = banco::sezione::<Media>(&mut h);
    s.campi.metti_indice("tipo", 0);
    s.campi.metti_testo("chiave", "");
    premi(&mut h, &t("Anteprima"));
    assert!(banco::messaggio(&mut h).is_some());
    assert!(banco::sezione::<Media>(&mut h).fatta.is_none());
}

#[test]
fn abbinamento_scelto_a_mano() {
    let p = Prova::nuova();
    let f = p.file("Alien.1979.mkv", "v");
    let mut h = apri(&p);
    let s = banco::sezione::<Media>(&mut h);
    let cand = |id, titolo: &str, anno: &str| tmdb::Candidato { id, titolo: titolo.into(), anno: anno.into() };
    let r = Online {
        e: Unita::Video(media::info_con_nfo(&f)),
        solo: false,
        candidati: Candidati::Tmdb(vec![cand(1, "Aliens", "1986"), cand(2, "Alien", "1979")]),
        scelto: Some(0),
        sicura: false,
    };
    s.riga_online(0, &r);
    s.online = vec![r];
    s.fatta = Some((0, 1, p.d.clone()));
    let riga = &s.tab.righe[0];
    assert_eq!((riga.valori[1].as_str(), riga.valori[2].clone()), ("Aliens (1986)", t("da controllare")));
    assert!(!riga.attivo && riga.tag == Tag::Problema);
    // senza riga scelta: lo dice
    premi(&mut h, &t("Cambia abbinamento"));
    assert!(banco::messaggio(&mut h).is_some());
    banco::ok(&mut h);
    let s = banco::sezione::<Media>(&mut h);
    s.tab.seleziona(0);
    premi(&mut h, &t("Cambia abbinamento"));
    let s = banco::sezione::<Media>(&mut h);
    assert_eq!(s.scegli, Some((0, None)));
    s.usa_candidato(0, 1);
    let riga = &s.tab.righe[0];
    assert_eq!((riga.valori[1].as_str(), riga.valori[2].clone()), ("Alien (1979)", t("scelto a mano")));
    assert!(riga.attivo && riga.tag == Tag::Nessuno);
    assert!(s.online[0].sicura && s.online[0].scelto == Some(1));
    assert!(s.scegli.is_none());
}

#[test]
fn unita_per_cartella_come_python() {
    let p = Prova::nuova();
    p.file("Serie A/Vol 1.cbz", "x");
    p.file("Serie A/Vol 2.cbz", "x");
    p.file("misti/Uno.cbz", "x");
    p.file("misti/Altro.cbz", "x");
    let u = unita("fumetti", &p.d);
    assert_eq!(u.len(), 4);
    for (e, solo) in &u {
        let sotto = e.file().parent().unwrap().file_name().unwrap().to_string_lossy().into_owned();
        // nella cartella di una serie sola i dati vanno anche alla cartella
        assert_eq!(*solo, sotto == "Serie A", "{sotto}");
    }
}
