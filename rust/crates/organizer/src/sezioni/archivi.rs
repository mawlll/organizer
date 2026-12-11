// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Archivi (`SchedaArchivi`): estrae ogni archivio in una cartella col suo nome, oppure chiude
//! ogni sottocartella in uno zip. Anteprima prima, poi solo le righe spuntate.

use std::path::{Path, PathBuf};

use egui::{RichText, Ui};
use organizer_core::analisi::misura;
use organizer_core::archivi::{self, Esiti, Modo};
use organizer_core::lingua::segna;
use organizer_core::{ambiente, nuvola, sicuro, t, tf};

use super::con_cloud;
use crate::campi::Campi;
use crate::scheda::{Finestra, Scheda};
use crate::tabella::{Come, Tabella, Tag};

pub const MODI: [&str; 2] =
    ["estrai ogni archivio in una cartella col suo nome", "chiudi ogni sottocartella in uno zip"];

/// Il tipo mostrato: quelli aperti da 7-Zip (rar, cbr, 7z...) con la loro estensione, non «7z».
fn etichetta(p: &Path, tipo: archivi::Tipo) -> String {
    match tipo {
        archivi::Tipo::Sette => p
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|e| !e.is_empty() && e.len() <= 8)
            .unwrap_or_else(|| tipo.nome().to_string()),
        _ => tipo.nome().to_string(),
    }
}

/// Una riga dell'anteprima: (percorso, tipo, file dentro, byte, problema).
pub type Voce = (PathBuf, String, String, Option<u64>, String);

pub struct Archivi {
    pub campi: Campi,
    pub tab: Tabella<PathBuf>,
    /// 7-Zip trovato all'apertura, come in Python
    pub sette: bool,
    /// UnRAR o WinRAR trovato: apre i rar se manca 7-Zip
    pub rar: bool,
    /// Esito dell'ultima esecuzione: resta davanti allo stato dell'anteprima che la segue
    pub fatto: Option<String>,
}

impl Default for Archivi {
    fn default() -> Self {
        Archivi {
            campi: Campi::nuovi()
                .con_testo("cartella", "")
                .con_scelta("modo", &MODI)
                .con_spunta("sotto", true)
                .con_spunta("cestina", false),
            tab: Tabella::new(
                &["elemento", "tipo", "file dentro", "peso", "esito"],
                &[470.0, 70.0, 90.0, 100.0, 300.0],
            ),
            sette: archivi::sette_zip().is_some(),
            rar: archivi::unrar().is_some(),
            fatto: None,
        }
    }
}

/// Ordine di pathlib: su Windows senza maiuscole.
fn chiave(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    if ambiente::windows() { s.to_lowercase() } else { s }
}

/// Il lavoro dell'anteprima, fuori dalla finestra per le prove.
pub fn anteprima_di(
    c: &Path,
    estrae: bool,
    sotto: bool,
    ferma: Option<&organizer_core::base::Ferma>,
    av: &(dyn Fn(usize, usize) + Sync),
) -> Vec<Voce> {
    let mut out = Vec::new();
    if !estrae {
        // solo le sottocartelle dirette: una cartella = uno zip
        let mut cartelle: Vec<PathBuf> = sicuro::tutti(c, false, None).filter(|x| x.is_dir()).collect();
        cartelle.sort_by_key(|p| chiave(p));
        for p in cartelle {
            let quanti = sicuro::tutti(&p, true, None).filter(|x| x.is_file()).count();
            let problema = if quanti > 0 { String::new() } else { t("vuota: saltata") };
            out.push((p, t("cartella"), quanti.to_string(), None, problema));
        }
        return out;
    }
    let trovati = archivi::trova(c, sotto);
    for (i, p) in trovati.iter().enumerate() {
        if ferma.is_some_and(organizer_core::base::Ferma::richiesto) {
            break;
        }
        match archivi::controlla(p) {
            Ok(r) => out.push((p.clone(), etichetta(p, r.tipo), r.file.to_string(), Some(r.byte), String::new())),
            Err(e) => out.push((
                p.clone(),
                archivi::tipo(p).map(|x| etichetta(p, x)).unwrap_or_default(),
                String::new(),
                None,
                e.to_string(),
            )),
        }
        av(i + 1, trovati.len());
    }
    out
}

impl Archivi {
    /// «Installa 7-Zip» / «Aggiorna 7-Zip».
    pub fn installa_sette_zip(&mut self, f: &mut Finestra) {
        crate::esterni_ui::installa::<Archivi>(
            f,
            &organizer_core::esterni::SETTE_ZIP,
            self.sette,
            archivi::sette_zip,
            |s| s.sette = archivi::sette_zip().is_some(),
        );
    }

    /// «Installa WinRAR» / «Aggiorna WinRAR»: alternativa a 7-Zip per i soli rar.
    pub fn installa_winrar(&mut self, f: &mut Finestra) {
        crate::esterni_ui::installa(
            f,
            &organizer_core::esterni::WINRAR,
            self.rar,
            archivi::unrar,
            |s: &mut Self| s.rar = archivi::unrar().is_some(),
        );
    }

    fn estrae(&self) -> bool {
        self.campi.indice("modo") == 0
    }

    pub fn anteprima(&mut self, f: &mut Finestra) {
        let Some(c) = self.campi.cartella_valida("cartella", f, "cartella") else { return };
        let (estrae, sotto) = (self.estrae(), self.campi.spunta("sotto"));
        let c2 = c.clone();
        f.in_fondo::<Archivi, (Vec<Voce>, usize)>(
            &t("Archivi"),
            true,
            move |ferma, av| {
                let g = av.come_fn();
                let righe = anteprima_di(&c2, estrae, sotto, Some(ferma), &g);
                Ok((righe, nuvola::saltati()))
            },
            move |s, (righe, cloud), f| {
                s.tab.svuota(f, s.campi.firma());
                let mut buoni = 0usize;
                for (p, tipo, quanti, peso, problema) in righe {
                    let rel = p.strip_prefix(&c).unwrap_or(&p).display().to_string();
                    let peso = peso.map(|b| misura(b as f64)).unwrap_or_default();
                    let come = if problema.is_empty() {
                        buoni += 1;
                        Come::default()
                    } else {
                        Come::spenta().bloccato(true).tag(Tag::Problema)
                    };
                    let esito = if problema.is_empty() { t("pronto") } else { problema };
                    s.tab.aggiungi(p, vec![rel, tipo, quanti, peso, esito], come);
                }
                let tutte = s.tab.len();
                let pronti = con_cloud(tf("{0} pronti, {1} da non toccare.", &[&buoni, &(tutte - buoni)]), cloud);
                // dopo «Esegui» l'anteprima si rifa': l'esito non deve sparire dalla barra
                f.stato(match s.fatto.take() {
                    Some(fatto) => format!("{fatto} {pronti}"),
                    None => pronti,
                });
            },
        );
    }

    pub fn esegui(&mut self, f: &mut Finestra) {
        let firma = self.campi.firma();
        let scelti: Vec<PathBuf> = self.tab.scelti(f, &firma).into_iter().cloned().collect();
        if scelti.is_empty() {
            return;
        }
        let (estrae, cestina) = (self.estrae(), self.campi.spunta("cestina"));
        let mut domanda = match (estrae, scelti.len()) {
            (true, 1) => t("Estrarre l'archivio in una cartella col suo nome?"),
            (true, n) => tf("Estrarre {0} archivi, ognuno in una cartella col suo nome?", &[&n]),
            (false, 1) => t("Chiudere la cartella in uno zip accanto?"),
            (false, n) => tf("Chiudere {0} cartelle, ognuna in uno zip accanto?", &[&n]),
        };
        domanda.push_str(&if cestina {
            t("\n\nGli originali riusciti vanno nel Cestino.")
        } else {
            t("\n\nGli originali restano dove sono.")
        });
        let modo = if estrae { Modo::Estrai } else { Modo::Comprimi };
        f.chiedi::<Archivi>(&t("Archivi"), domanda, move |_, f| {
            f.in_fondo::<Archivi, (Esiti, usize)>(
                &t("Archivi"),
                true,
                move |ferma, av| {
                    let g = av.come_fn();
                    let esiti = archivi::esegui(&scelti, modo, cestina, Some(ferma), Some(&g));
                    Ok((esiti, nuvola::saltati()))
                },
                |s, (r, cloud), f| {
                    let mut stato =
                        tf("Archivi: {0} fatti, {1} originali nel Cestino.", &[&r.fatti.len(), &r.cestinati]);
                    if !r.errori.is_empty() {
                        stato.push_str(&tf(" Errori {0}.", &[&r.errori.len()]));
                        let primi: Vec<&str> = r.errori.iter().take(20).map(String::as_str).collect();
                        f.attenzione(&t("Archivi"), primi.join("\n"));
                    }
                    s.fatto = Some(con_cloud(stato, cloud));
                    s.anteprima(f);
                },
            );
        });
    }
}

impl Scheda for Archivi {
    fn titolo(&self) -> &'static str {
        "Archivi"
    }

    fn sezione(&self) -> &'static str {
        "Archivi"
    }

    fn apri_cartella(&mut self, cartella: &Path) {
        self.campi.metti_testo("cartella", &cartella.display().to_string());
    }

    crate::usa_campi!();

    fn disegna(&mut self, ui: &mut Ui, f: &mut Finestra) {
        let p = f.palette();
        self.campi.cartella(ui, p, "cartella", &t("Cartella"));
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Modo"));
            self.campi.tendina(ui, "modo", "", 340.0);
            self.campi.casella(ui, "sotto", &t("anche sottocartelle"));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Dopo"));
            self.campi.casella(ui, "cestina", &t("originale nel Cestino, solo se riuscito"));
            let trovato = if self.sette { t(" (trovato)") } else { t(" (non trovato)") };
            ui.label(RichText::new(t("zip e tar sempre; 7z e rar con 7-Zip") + &trovato).color(p.muto));
            if !self.sette && self.rar {
                ui.label(RichText::new(t("rar con WinRAR")).color(p.muto));
            }
        });
        // installa o aggiorna con il gestore di pacchetti del sistema (winget, Homebrew, apt, pacman)
        let voce = if self.sette { segna("Aggiorna 7-Zip") } else { segna("Installa 7-Zip") };
        let rar = if self.rar { segna("Aggiorna WinRAR") } else { segna("Installa WinRAR") };
        // l'ultimo pulsante e' quello in evidenza: 7-Zip, il consigliato. Su Linux niente WinRAR:
        // il 7-Zip delle distribuzioni apre gia' i rar, e unrar su Debian sta fuori dai pacchetti
        // di base (non-free), quindi il pulsante fallirebbe
        if organizer_core::ambiente::linux() {
            if Tabella::<()>::pulsanti(ui, p, &[voce], !f.occupato()).is_some() {
                self.installa_sette_zip(f);
            }
        } else {
            match Tabella::<()>::pulsanti(ui, p, &[rar, voce], !f.occupato()) {
                Some(0) => self.installa_winrar(f),
                Some(1) => self.installa_sette_zip(f),
                _ => {}
            }
        }
        ui.add_space(6.0);
        match Tabella::<()>::pulsanti(ui, p, &["Anteprima", "Esegui sugli spuntati"], true) {
            Some(0) => self.anteprima(f),
            Some(1) => self.esegui(f),
            _ => {}
        }
        self.tab.disegna(ui, p, f);
    }
}

#[cfg(test)]
#[path = "prove/archivi.rs"]
mod prove;
