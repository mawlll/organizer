// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Impronte (`SchedaImpronte`): salva le impronte dei file nella cartella e scopre quelli
//! rovinati dal disco. Non cancella e non sposta niente.

use std::path::{Path, PathBuf};

use egui::{RichText, Ui};
use organizer_core::impronte::{self, Creato, Verifica};
use organizer_core::nuvola;
use organizer_core::{t, tf};

use super::con_cloud;
use crate::campi::Campi;
use crate::scheda::{Finestra, Scheda};
use crate::tabella::{Come, Tabella, Tag};

/// (stato in Italiano, colore della riga), nell'ordine di Python.
pub const STATI: [(&str, Tag); 5] = [
    ("ROVINATO: contenuto cambiato da solo", Tag::Problema),
    ("non si legge", Tag::Problema),
    ("manca", Tag::Spento),
    ("modificato da qualcuno", Tag::Nessuno),
    ("nuovo, senza impronta", Tag::Nessuno),
];

pub struct Impronte {
    pub campi: Campi,
    pub tab: Tabella<PathBuf>,
}

impl Default for Impronte {
    fn default() -> Self {
        Impronte {
            campi: Campi::nuovi().con_testo("cartella", "").con_spunta("sotto", true),
            tab: Tabella::new(&["file", "stato"], &[720.0, 300.0]),
        }
    }
}

impl Impronte {
    pub fn crea(&mut self, f: &mut Finestra) {
        let Some(c) = self.campi.cartella_valida("cartella", f, "cartella") else { return };
        let sotto = self.campi.spunta("sotto");
        f.in_fondo::<Impronte, (Creato, usize)>(
            &t("Impronte"),
            true,
            move |ferma, av| {
                let g = |fatto: usize, totale: usize, unita: &str| av.con_unita(fatto, totale, unita);
                impronte::crea(&c, sotto, Some(ferma), Some(&g)).map(|r| (r, nuvola::saltati()))
            },
            |s, (r, cloud), f| {
                s.tab.svuota(f, s.campi.firma());
                f.stato(con_cloud(
                    tf("Impronte di {0} file salvate ({1} lette ora, {2} tolte).", &[&r.file, &r.nuovi, &r.tolti]),
                    cloud,
                ));
            },
        );
    }

    pub fn verifica(&mut self, f: &mut Finestra) {
        let Some(c) = self.campi.cartella_valida("cartella", f, "cartella") else { return };
        let c2 = c.clone();
        f.in_fondo::<Impronte, (Verifica, usize)>(
            &t("Verifica impronte"),
            true,
            move |ferma, av| {
                let g = |fatto: usize, totale: usize, unita: &str| av.con_unita(fatto, totale, unita);
                impronte::verifica(&c2, Some(ferma), Some(&g)).map(|r| (r, nuvola::saltati()))
            },
            move |s, (r, cloud), f| {
                s.tab.svuota(f, s.campi.firma());
                let gruppi = [&r.rovinati, &r.illeggibili, &r.mancanti, &r.modificati, &r.nuovi];
                for (lista, (testo, tag)) in gruppi.into_iter().zip(STATI) {
                    let stato = t(testo);
                    for rel in lista {
                        s.tab.aggiungi(
                            c.join(rel),
                            vec![rel.clone(), stato.clone()],
                            Come::spenta().bloccato(true).tag(tag),
                        );
                    }
                }
                f.stato(con_cloud(
                    tf(
                        "{0} controllati: {1} rovinati, {2} modificati, {3} mancanti, {4} nuovi.",
                        &[&r.controllati, &r.rovinati.len(), &r.modificati.len(), &r.mancanti.len(), &r.nuovi.len()],
                    ),
                    cloud,
                ));
            },
        );
    }
}

impl Scheda for Impronte {
    fn titolo(&self) -> &'static str {
        "Impronte"
    }

    fn sezione(&self) -> &'static str {
        "Impronte"
    }

    fn apri_cartella(&mut self, cartella: &Path) {
        self.campi.metti_testo("cartella", &cartella.display().to_string());
    }

    crate::usa_campi!();

    fn disegna(&mut self, ui: &mut Ui, f: &mut Finestra) {
        let p = f.palette();
        self.campi.cartella(ui, p, "cartella", &t("Cartella"));
        ui.horizontal_wrapped(|ui| {
            ui.label(t("File"));
            self.campi.casella(ui, "sotto", &t("anche sottocartelle"));
            ui.label(
                RichText::new(t(
                    "Salva le impronte dei file nella cartella. La verifica scopre i file rovinati dal disco: non cancella e non sposta niente.",
                ))
                .color(p.muto),
            );
        });
        ui.add_space(6.0);
        match Tabella::<()>::pulsanti(ui, p, &["Crea o aggiorna le impronte", "Verifica"], true) {
            Some(0) => self.crea(f),
            Some(1) => self.verifica(f),
            _ => {}
        }
        self.tab.disegna(ui, p, f);
    }
}

#[cfg(test)]
#[path = "prove/impronte.rs"]
mod prove;
