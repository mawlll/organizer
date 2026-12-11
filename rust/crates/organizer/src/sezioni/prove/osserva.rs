// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi della sezione Osserva, con la finestra vera. L'ora dei controlli e' finta
//! (`adesso`): i file nuovi risultano «fermi» senza aspettare.

use organizer_core::prova::Prova;

use super::*;
use crate::banco::{self, aspetta, premi};

const ORA: f64 = 1.0e12;

fn prepara(p: &Prova, h: &mut banco::Finestra) {
    let s = banco::sezione::<Osserva>(h);
    s.campi.metti_testo("cartella", &p.d.join("in").display().to_string());
    s.campi.metti_testo("destinazione", &p.d.join("fuori").display().to_string());
    s.adesso = Some(ORA);
}

/// Due controlli: il primo vede il file nuovo, il secondo (dopo «stabile») lo trova fermo.
fn due_giri(h: &mut banco::Finestra) {
    banco::usa::<Osserva, _>(h, |s, f| s.giro(f));
    banco::usa::<Osserva, _>(h, |s, f| {
        s.adesso = Some(ORA + 100.0);
        s.giro(f);
    });
}

#[test]
fn propone_solo_i_nuovi_e_sposta_al_mio_ok() {
    let p = Prova::nuova();
    p.file("in/vecchio.pdf", "v");
    let mut h = banco::apri("Osserva");
    prepara(&p, &mut h);
    premi(&mut h, &t("Avvia / Ferma"));
    assert!(banco::sezione::<Osserva>(&mut h).attiva);
    p.file("in/nuovo.pdf", "n");
    due_giri(&mut h);
    let s = banco::sezione::<Osserva>(&mut h);
    assert_eq!(s.tab.len(), 1); // il file di prima dell'avvio non si tocca
    assert_eq!(s.tab.righe[0].valori[0], "nuovo.pdf");
    assert!(s.tab.righe[0].valori[1].ends_with("nuovo.pdf"));
    assert_eq!(banco::stato(&mut h).trim_end(), tf("Osserva: {0} file in attesa del tuo ok.", &[&1]));
    // un altro controllo non lo propone due volte
    banco::usa::<Osserva, _>(&mut h, |s, f| s.giro(f));
    assert_eq!(banco::sezione::<Osserva>(&mut h).tab.len(), 1);
    premi(&mut h, &t("Sposta gli spuntati"));
    aspetta(&mut h);
    assert!(p.d.join("fuori/PDF/nuovo.pdf").is_file());
    assert!(p.d.join("in/vecchio.pdf").is_file());
    assert!(banco::sezione::<Osserva>(&mut h).tab.is_empty());
    assert_eq!(banco::stato(&mut h).trim_end(), tf("Spostati {0}.", &[&1]));
    premi(&mut h, &t("Avvia / Ferma"));
    let s = banco::sezione::<Osserva>(&mut h);
    assert!(!s.attiva);
    assert_eq!(s.stato_testo, t("Spenta."));
}

#[test]
fn da_solo_chiede_prima_e_poi_sposta_senza_chiedere() {
    let p = Prova::nuova();
    p.file("in/.keep", "");
    let mut h = banco::apri("Osserva");
    prepara(&p, &mut h);
    let s = banco::sezione::<Osserva>(&mut h);
    s.campi.metti_indice("modo", 1);
    s.campi.metti_indice("regola", 1); // dalla A alla Z
    premi(&mut h, &t("Avvia / Ferma"));
    assert!(!banco::sezione::<Osserva>(&mut h).attiva); // prima la domanda
    banco::si(&mut h);
    assert!(banco::sezione::<Osserva>(&mut h).attiva);
    p.file("in/zeta.txt", "z");
    due_giri(&mut h);
    aspetta(&mut h);
    assert!(p.d.join("fuori/Z/zeta.txt").is_file());
    assert_eq!(banco::stato(&mut h).trim_end(), tf("Osserva: spostati {0}.", &[&1]));
}

#[test]
fn tempi_sbagliati_e_cartelle_mancanti() {
    let p = Prova::nuova();
    p.file("in/a.txt", "a");
    let mut h = banco::apri("Osserva");
    premi(&mut h, &t("Avvia / Ferma"));
    assert!(banco::messaggio(&mut h).is_some());
    banco::ok(&mut h);
    prepara(&p, &mut h);
    banco::sezione::<Osserva>(&mut h).campi.metti_testo("destinazione", "  ");
    premi(&mut h, &t("Avvia / Ferma"));
    assert!(banco::messaggio(&mut h).unwrap().contains(&t("Scegli la cartella da osservare e dove smistare.")));
    banco::ok(&mut h);
    prepara(&p, &mut h);
    banco::sezione::<Osserva>(&mut h).campi.metti_testo("ogni", "inf");
    premi(&mut h, &t("Avvia / Ferma"));
    assert!(banco::messaggio(&mut h).unwrap().contains(&t("I tempi sono numeri di secondi.")));
    banco::ok(&mut h);
    assert!(!banco::sezione::<Osserva>(&mut h).attiva);
}

#[test]
fn il_controllo_gira_anche_a_sezione_nascosta() {
    let p = Prova::nuova();
    p.file("in/.keep", "");
    let mut h = banco::apri("Osserva");
    prepara(&p, &mut h);
    banco::sezione::<Osserva>(&mut h).campi.metti_testo("ogni", "0"); // diventa 2 s
    premi(&mut h, &t("Avvia / Ferma"));
    p.file("in/b.pdf", "b");
    // un'altra sezione in vista: il tic della finestra fa lo stesso i controlli
    let app = h.state_mut().app();
    let i = app.indice_di("Spazio").unwrap();
    app.scegli(i);
    banco::usa::<Osserva, _>(&mut h, |s, _| s.adesso = Some(ORA + 100.0));
    let fine = Instant::now() + Duration::from_secs(10);
    while banco::sezione::<Osserva>(&mut h).tab.is_empty() && Instant::now() < fine {
        std::thread::sleep(Duration::from_millis(200));
        banco::usa::<Osserva, _>(&mut h, |s, _| s.adesso = s.adesso.map(|x| x + 100.0));
        h.step();
    }
    assert_eq!(banco::sezione::<Osserva>(&mut h).tab.len(), 1);
}
