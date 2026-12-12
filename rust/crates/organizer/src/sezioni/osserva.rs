// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Osserva (`SchedaOsserva`): guarda una cartella e smista i file nuovi appena sono fermi.
//! I file già presenti all'avvio non si toccano. Due modi: propone e aspetta l'ok, oppure
//! sposta da solo (si annulla dal Registro). Il controllo gira anche a sezione nascosta.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{RichText, Ui};
use organizer_core::analisi;
use organizer_core::osserva::{self, Stato};
use organizer_core::sposta::{self, Esiti, Mossa};
use organizer_core::{t, tf};

use crate::campi::{Campi, lista_est};
use crate::scheda::{Finestra, Scheda};
use crate::tabella::{Come, Tabella};

/// Le scelte del menu «Come» e la regola del nucleo per ognuna.
pub const REGOLE: [(&str, &str); 4] = [
    ("per estensione", "estensione"),
    ("dalla A alla Z", "az"),
    ("tutti in una cartella", "raccogli"),
    ("per data di scatto", "data"),
];
pub const MODI: [&str; 2] = ["avvisami e aspetto il mio ok", "sposta da solo (si annulla dal Registro)"];

/// Le opzioni con cui la sorveglianza e' stata accesa.
#[derive(Clone)]
struct Cfg {
    cartella: PathBuf,
    destinazione: PathBuf,
    regola: &'static str,
    est: Vec<String>,
    ogni: f64,
    stabile: f64,
    auto: bool,
}

pub struct Osserva {
    pub campi: Campi,
    pub tab: Tabella<Mossa>,
    pub attiva: bool,
    pub stato_testo: String,
    /// Per i collaudi: l'ora (in secondi) da usare nei controlli al posto di quella vera.
    pub adesso: Option<f64>,
    visti: Stato,
    cfg: Option<Cfg>,
    prossimo: Option<Instant>,
    /// Riaccesa da sola all'avvio del computer: la domanda «sposto senza chiedere?» l'utente
    /// l'aveva gia' avuta quando l'ha accesa.
    senza_domanda: bool,
}

impl Default for Osserva {
    fn default() -> Self {
        let regole: Vec<&str> = REGOLE.iter().map(|r| r.0).collect();
        Osserva {
            campi: Campi::nuovi()
                .con_testo("cartella", "")
                .con_testo("destinazione", "")
                .con_scelta("regola", &regole)
                .con_testo("est", "")
                .con_scelta("modo", &MODI)
                .con_testo("ogni", "10")
                .con_testo("stabile", "10"),
            tab: Tabella::new(&["file", "verso", "dimensione"], &[360.0, 360.0, 100.0]),
            attiva: false,
            stato_testo: t("Spenta. I file già presenti all'avvio non si toccano."),
            adesso: None,
            visti: Stato::new(),
            cfg: None,
            prossimo: None,
            senza_domanda: false,
        }
    }
}

/// Il file dove si ricorda che la sorveglianza e' accesa (e con quali campi): all'avvio del
/// computer il programma riparte da qui. Mai nei collaudi senza una cartella dati di prova.
fn file_acceso() -> Option<PathBuf> {
    let vero = !cfg!(test) || organizer_core::ambiente::variabile_piena("ORGANIZER_DATI").is_some();
    vero.then(|| organizer_core::ambiente::cartella_dati().join("autostart_watch.json"))
}

fn nome(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Un numero di secondi scritto a mano (`float()` di Python, ma solo numeri finiti).
fn secondi(testo: &str) -> Option<f64> {
    testo.trim().parse::<f64>().ok().filter(|x| x.is_finite())
}

impl Osserva {
    /// Scrive (o toglie) il ricordo «accesa». Un errore qui non ferma niente: al peggio non riparte.
    fn ricorda_accesa(&self, si: bool) {
        let Some(file) = file_acceso() else { return };
        if si {
            let dati = serde_json::Value::Object(self.campi.valori(false));
            if let Ok(testo) = serde_json::to_string(&dati) {
                let _ = std::fs::write(&file, testo);
            }
        } else {
            let _ = std::fs::remove_file(&file);
        }
    }

    /// All'avvio del computer: se la sorveglianza era accesa la riaccende con gli stessi campi.
    pub fn riaccendi(&mut self, f: &mut Finestra) {
        let Some(file) = file_acceso() else { return };
        let Ok(testo) = std::fs::read_to_string(&file) else { return };
        let Ok(serde_json::Value::Object(valori)) = serde_json::from_str::<serde_json::Value>(&testo) else { return };
        self.campi.metti_valori(&valori, false);
        self.senza_domanda = true;
        self.alterna(f);
        self.senza_domanda = false;
    }

    /// «Avvia / Ferma».
    pub fn alterna(&mut self, f: &mut Finestra) {
        if self.attiva {
            self.attiva = false;
            self.prossimo = None;
            self.stato_testo = t("Spenta.");
            self.ricorda_accesa(false);
            return;
        }
        let Some(c) = self.campi.cartella_valida("cartella", f, "cartella da osservare") else { return };
        let dest = self.campi.testo("destinazione");
        if dest.trim().is_empty() {
            f.attenzione("Master Organizer", t("Scegli la cartella da osservare e dove smistare."));
            return;
        }
        let (Some(ogni), Some(stabile)) = (secondi(&self.campi.testo("ogni")), secondi(&self.campi.testo("stabile")))
        else {
            f.attenzione("Master Organizer", t("I tempi sono numeri di secondi."));
            return;
        };
        let auto = self.campi.indice("modo") == 1;
        let regola = REGOLE.get(self.campi.indice("regola")).map_or("estensione", |r| r.1);
        let cfg = Cfg {
            cartella: c,
            destinazione: PathBuf::from(dest.trim().trim_matches('"')),
            regola,
            est: lista_est(&self.campi.testo("est")),
            ogni: ogni.max(2.0),
            stabile: stabile.max(0.0),
            auto,
        };
        if auto && !self.senza_domanda {
            f.chiedi::<Osserva>(
                &t("Osserva"),
                t("Ogni file nuovo e fermo verrà spostato senza chiedere.\nSi può annullare dal Registro. Avviare?"),
                move |s, f| s.accendi(cfg, f),
            );
        } else {
            self.accendi(cfg, f);
        }
    }

    fn accendi(&mut self, cfg: Cfg, f: &mut Finestra) {
        self.visti = Stato::new();
        self.tab.svuota(f, self.campi.firma());
        // i file che ci sono adesso sono «già presenti»: non si propongono mai
        osserva::passo(&cfg.cartella, &mut self.visti, self.adesso, cfg.stabile, true, &cfg.est[..]);
        self.prossimo = Some(Instant::now() + Duration::from_secs_f64(cfg.ogni));
        self.cfg = Some(cfg);
        self.attiva = true;
        self.ricorda_accesa(true);
        self.stato_testo = t("Accesa: guardo la cartella.");
        f.ctx().request_repaint();
    }

    /// Un controllo della cartella (`_tick` di Python). Mai un errore che ferma la finestra:
    /// diventa il testo accanto ai tempi.
    pub fn giro(&mut self, f: &mut Finestra) {
        let Some(cfg) = self.cfg.clone() else { return };
        if !self.attiva || f.occupato() {
            return;
        }
        let pronti = osserva::passo(&cfg.cartella, &mut self.visti, self.adesso, cfg.stabile, false, &cfg.est[..]);
        if pronti.is_empty() {
            return;
        }
        let primi = &pronti[..pronti.len().min(50)];
        let mosse = match osserva::piano(primi, cfg.regola, &cfg.destinazione) {
            Ok(m) => m,
            Err(e) => {
                self.stato_testo = tf("Errore: {0}", &[&e]);
                return;
            }
        };
        if mosse.is_empty() {
            return;
        }
        if cfg.auto {
            f.in_fondo::<Osserva, Esiti>(
                &t("Sposta (cartella osservata)"),
                true,
                move |ferma, av| {
                    let g = av.come_fn();
                    Ok(sposta::esegui(&mosse, false, None, Some(ferma), Some(&g)))
                },
                |_, r, f| {
                    let mut stato = tf("Osserva: spostati {0}.", &[&r.fatti]);
                    if !r.errori.is_empty() {
                        stato.push_str(&tf(" Errori {0}.", &[&r.errori.len()]));
                    }
                    f.stato(stato);
                },
            );
            return;
        }
        for (da, a) in mosse {
            if self.tab.righe.iter().any(|r| r.ogg.0 == da) {
                continue;
            }
            let Ok(md) = da.metadata() else { continue };
            let valori = vec![nome(&da), a.display().to_string(), analisi::misura(md.len() as f64)];
            self.tab.aggiungi((da, a), valori, Come::default());
        }
        f.stato(tf("Osserva: {0} file in attesa del tuo ok.", &[&self.tab.len()]));
    }

    /// «Sposta gli spuntati».
    pub fn esegui(&mut self, f: &mut Finestra) {
        // la lista si riempie da sola: vale con le opzioni di adesso
        self.tab.metti_firma(self.campi.firma());
        let firma = self.campi.firma();
        let mosse: Vec<Mossa> = self.tab.scelti(f, &firma).into_iter().filter(|m| m.0.exists()).cloned().collect();
        if mosse.is_empty() {
            return;
        }
        let fatte: Vec<PathBuf> = mosse.iter().map(|m| m.0.clone()).collect();
        f.in_fondo::<Osserva, Esiti>(
            &t("Sposta"),
            true,
            move |ferma, av| {
                let g = av.come_fn();
                Ok(sposta::esegui(&mosse, false, None, Some(ferma), Some(&g)))
            },
            move |s, r, f| {
                let mut stato = tf("Spostati {0}.", &[&r.fatti]);
                if !r.errori.is_empty() {
                    stato.push_str(&tf(" Errori {0}.", &[&r.errori.len()]));
                }
                f.stato(stato);
                if !r.errori.is_empty() {
                    let primi: Vec<&str> = r.errori.iter().take(20).map(String::as_str).collect();
                    f.attenzione(&t("Osserva"), primi.join("\n"));
                }
                s.tab.togli(|m| fatte.contains(&m.0));
            },
        );
    }
}

impl Scheda for Osserva {
    fn titolo(&self) -> &'static str {
        "Osserva"
    }

    fn sezione(&self) -> &'static str {
        "Osserva"
    }

    fn apri_cartella(&mut self, cartella: &Path) {
        self.campi.metti_testo("cartella", &cartella.display().to_string());
    }

    crate::usa_campi!();

    fn automazione_attiva(&self) -> bool {
        self.attiva
    }

    fn riaccendi_da_sistema(&mut self, f: &mut Finestra) {
        self.riaccendi(f);
    }

    fn tic(&mut self, f: &mut Finestra) {
        let (true, Some(quando), Some(cfg)) = (self.attiva, self.prossimo, self.cfg.as_ref()) else { return };
        let ogni = Duration::from_secs_f64(cfg.ogni);
        let ora = Instant::now();
        if ora < quando {
            f.ctx().request_repaint_after(quando - ora);
            return;
        }
        self.giro(f);
        self.prossimo = Some(ora + ogni);
        f.ctx().request_repaint_after(ogni);
    }

    fn disegna(&mut self, ui: &mut Ui, f: &mut Finestra) {
        let p = f.palette();
        self.campi.cartella(ui, p, "cartella", &t("Cartella da osservare"));
        self.campi.cartella(ui, p, "destinazione", &t("Smista in"));
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Come"));
            self.campi.tendina(ui, "regola", "", 170.0);
            self.campi.campo(ui, "est", &t("solo estensioni"), 110.0);
            self.campi.tendina(ui, "modo", "", 280.0);
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Tempi"));
            self.campi.campo(ui, "ogni", &t("controlla ogni (s)"), 40.0);
            self.campi.campo(ui, "stabile", &t("file fermo da (s)"), 40.0);
            ui.label(RichText::new(&self.stato_testo).color(p.tenue));
        });
        ui.add_space(6.0);
        match Tabella::<()>::pulsanti(ui, p, &["Avvia / Ferma", "Sposta gli spuntati"], true) {
            Some(0) => self.alterna(f),
            Some(1) => self.esegui(f),
            _ => {}
        }
        self.tab.disegna(ui, p, f);
    }
}

#[cfg(test)]
#[path = "prove/osserva.rs"]
mod prove;
