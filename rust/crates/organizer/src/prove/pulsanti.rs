// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi dei pulsanti: colori dei tre stili, mouse, tastiera, pulsante spento.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;

use super::*;
use crate::tema::{CHIARO, SCURO};

#[derive(Default)]
struct Stato {
    premuti: Vec<&'static str>,
}

fn harness() -> Harness<'static, Stato> {
    Harness::new_ui_state(
        |ui, s: &mut Stato| {
            if ui.add(Pulsante::new("Uno", &CHIARO)).clicked() {
                s.premuti.push("uno");
            }
            if ui.add(Pulsante::new("Due", &CHIARO).stile(Stile::Accento)).clicked() {
                s.premuti.push("due");
            }
            if ui.add(Pulsante::new("Spento", &CHIARO).attivo(false)).clicked() {
                s.premuti.push("spento");
            }
            if ui.add(Pulsante::new("Via", &SCURO).stile(Stile::Pericolo)).clicked() {
                s.premuti.push("via");
            }
        },
        Stato::default(),
    )
}

#[test]
fn mouse_e_pulsante_spento() {
    let mut h = harness();
    h.get_by_label("Uno").click();
    h.run();
    h.get_by_label("Spento").click();
    h.run();
    h.get_by_label("Via").click();
    h.run();
    assert_eq!(h.state().premuti, ["uno", "via"]);
}

#[test]
fn tastiera_invio_e_spazio() {
    let mut h = harness();
    h.get_by_label("Due").focus();
    h.run();
    assert!(h.get_by_label("Due").is_focused());
    h.key_press(egui::Key::Enter);
    h.run();
    h.key_press(egui::Key::Space);
    h.run();
    assert_eq!(h.state().premuti, ["due", "due"]);
}

#[test]
fn colori_come_interfaccia_py() {
    let p = &CHIARO;
    assert_eq!(colori(p, Stile::Normale, true, false, false), (p.pulsante, p.bordo, p.testo));
    assert_eq!(colori(p, Stile::Normale, true, true, false).0, p.premuto);
    assert_eq!(colori(p, Stile::Accento, true, false, false), (p.accento, p.accento, p.accento_testo));
    assert_eq!(colori(p, Stile::Accento, true, true, false).0, p.accento_su);
    assert_eq!(colori(p, Stile::Pericolo, true, false, false), (p.fondo, p.errore, p.errore));
    assert_eq!(colori(p, Stile::Pericolo, false, true, false), (p.pulsante, p.linea, p.muto));
}

#[test]
fn stile_nella_barra_come_tabella() {
    assert_eq!(stile_in_barra("Anteprima", 0, 2), Stile::Normale);
    assert_eq!(stile_in_barra("Esegui", 1, 2), Stile::Accento);
    assert_eq!(stile_in_barra("Esegui", 0, 1), Stile::Normale); // un pulsante solo: niente accento
    assert_eq!(stile_in_barra("Cestina gli spuntati", 1, 2), Stile::Pericolo);
}
