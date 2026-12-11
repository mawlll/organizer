// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Il posto di una sezione non ancora portata in Rust: ha titolo, nome e voce nel menu, dentro e'
//! vuota. Sparisce quando la sezione vera prende il suo posto in `sezioni::tutte()`.

use std::path::{Path, PathBuf};

use egui::Ui;

use crate::scheda::{Finestra, Scheda};

pub struct Segnaposto {
    titolo: &'static str,
    sezione: &'static str,
    /// «Apri con Organizer»: tenuta per quando arriva la sezione vera (e per i collaudi).
    pub cartella: Option<PathBuf>,
}

impl Segnaposto {
    pub fn new(titolo: &'static str, sezione: &'static str) -> Self {
        Segnaposto { titolo, sezione, cartella: None }
    }
}

impl Scheda for Segnaposto {
    fn titolo(&self) -> &'static str {
        self.titolo
    }

    fn sezione(&self) -> &'static str {
        self.sezione
    }

    fn disegna(&mut self, _ui: &mut Ui, _f: &mut Finestra) {}

    fn apri_cartella(&mut self, cartella: &Path) {
        self.cartella = Some(cartella.to_path_buf());
    }
}
