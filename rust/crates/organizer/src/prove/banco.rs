// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Il banco di prova delle sezioni: la finestra intera (kittest) con tutte le sezioni vere,
//! aperta su quella da provare, e gli aiuti per premere, aspettare e rispondere.

use std::any::Any;
use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use organizer_core::t;

use crate::app::App;
use crate::scheda::Scheda;
use crate::sezioni;

pub struct Banco {
    pub app: Option<App>,
    schede: Option<Vec<Box<dyn Scheda>>>,
}

impl Banco {
    pub fn app(&mut self) -> &mut App {
        self.app.as_mut().unwrap()
    }
}

pub type Finestra = Harness<'static, Banco>;

/// La finestra con tutte le sezioni, aperta sulla sezione `sezione` (nome di salvataggio).
pub fn apri(sezione: &str) -> Finestra {
    let banco = Banco { app: None, schede: Some(sezioni::tutte()) };
    let mut h = Harness::builder().with_size(egui::vec2(1200.0, 760.0)).build_ui_state(
        |ui, b: &mut Banco| {
            if b.app.is_none() {
                let schede = b.schede.take().unwrap_or_default();
                b.app = Some(App::nuova(ui.ctx(), schede, None));
            }
            b.app().disegna(ui);
        },
        banco,
    );
    h.run_ok();
    let app = h.state_mut().app();
    let i = app.indice_di(sezione).unwrap();
    app.scegli(i);
    h.run_ok();
    h
}

/// La sezione di tipo `S` nella finestra.
pub fn sezione<S: Scheda>(h: &mut Finestra) -> &mut S {
    let app = h.state_mut().app();
    let s = app.schede.iter_mut().find_map(|s| {
        let s: &mut dyn Any = s.as_mut();
        s.downcast_mut::<S>()
    });
    s.unwrap()
}

/// Chiama `fun(sezione, finestra)` sulla sezione di tipo `S` (quella aperta), come un clic.
pub fn usa<S: Scheda, R>(h: &mut Finestra, fun: impl FnOnce(&mut S, &mut crate::scheda::Finestra) -> R) -> R {
    let app = h.state_mut().app();
    let s = app
        .schede
        .iter_mut()
        .find_map(|s| {
            let s: &mut dyn Any = s.as_mut();
            s.downcast_mut::<S>()
        })
        .unwrap();
    let r = fun(s, &mut app.finestra);
    h.run_ok();
    r
}

/// Aspetta che finisca il lavoro in corso (e che la fine sia arrivata alla sezione).
pub fn aspetta(h: &mut Finestra) {
    let inizio = Instant::now();
    h.step();
    while h.state_mut().app().finestra.occupato() {
        assert!(inizio.elapsed() < Duration::from_secs(60), "il lavoro non finisce");
        h.step();
        std::thread::sleep(Duration::from_millis(5));
    }
    h.run_ok();
}

/// Preme il pulsante con questa scritta (gia' tradotta).
pub fn premi(h: &mut Finestra, testo: &str) {
    h.get_by_role_and_label(egui::Role::Button, testo).scroll_to_me();
    h.run_ok();
    h.get_by_role_and_label(egui::Role::Button, testo).click();
    h.run_ok();
}

/// Il testo del messaggio in cima, se c'e'.
pub fn messaggio(h: &mut Finestra) -> Option<String> {
    h.state_mut().app().finestra.dialogo().map(|d| d.testo.clone())
}

/// Risponde «Sì» (o «OK») al messaggio in cima.
pub fn si(h: &mut Finestra) {
    premi(h, &t("Sì"));
    h.run_ok();
}

/// Scrive `testo` nel dialogo con la casella (nome di profilo o preimpostazione) e preme «OK».
pub fn scrivi(h: &mut Finestra, testo: &str) {
    let r = h.state_mut().app().finestra.risposta_mut().expect("nessun dialogo aperto");
    testo.clone_into(r);
    h.run_ok();
    ok(h);
}

/// Chiude il messaggio in cima con «OK».
pub fn ok(h: &mut Finestra) {
    premi(h, &t("OK"));
    h.run_ok();
}

pub fn stato(h: &mut Finestra) -> String {
    h.state_mut().app().finestra.testo_stato().to_string()
}
