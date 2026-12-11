// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Caratteri della finestra: quelli del sistema, cercati fra i file (niente librerie C, niente
//! fontconfig), con ripiego su quelli inclusi in egui.
//!
//! - Il carattere principale e' quello del sistema come in Python (Segoe UI su Windows, il
//!   carattere di sistema del Mac, Noto/DejaVu su Linux); il grassetto (voce scelta del menu,
//!   titoli) e' una famiglia a parte, «forte».
//! - Le lingue che il principale non copre (il cinese semplificato; greco e cirillico se manca)
//!   arrivano da una «riserva»: un file del sistema letto solo quando serve il primo carattere che
//!   nessun altro ha (Microsoft YaHei e' 20 MB: non si legge se nessuno scrive in cinese).
//! - Un file che manca, che non si legge o che e' rotto si salta: mai un arresto per un carattere.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use egui::{FallbackRequest, FontData, FontDefinitions, FontFamily, FontInsert, FontPriority, InsertFontFamily};
use organizer_core::ambiente;
use skrifa::MetadataProvider as _;

/// Nome della famiglia in grassetto.
pub const FORTE: &str = "forte";

/// La famiglia in grassetto (voce scelta del menu, titolo «Organizer», titolo della sezione).
pub fn forte() -> FontFamily {
    FontFamily::Name(FORTE.into())
}

/// File di carattere piu' grande di cosi': non e' un carattere (o non vale la pena).
const TETTO_BYTE: u64 = 80 * 1024 * 1024;

/// Un file di carattere da cercare: nome del file (senza cartella) e quale faccia, nei .ttc.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Voce {
    pub file: &'static str,
    pub indice: u32,
}

const fn v(file: &'static str, indice: u32) -> Voce {
    Voce { file, indice }
}

/// Cosa cercare su ogni sistema: (principale, grassetto, riserve nell'ordine in cui si provano).
pub fn candidati(s: ambiente::Sistema) -> (&'static [Voce], &'static [Voce], &'static [Voce]) {
    match s {
        ambiente::Sistema::Windows => (
            const { &[v("segoeui.ttf", 0)] },
            const { &[v("segoeuib.ttf", 0), v("seguisb.ttf", 0)] },
            const {
                &[
                    v("msyh.ttc", 0), // Microsoft YaHei: cinese semplificato
                    v("msyh.ttf", 0),
                    v("simsun.ttc", 0),
                    v("seguisym.ttf", 0), // simboli (☑ ☐ delle tabelle)
                    v("arial.ttf", 0),
                    v("seguiemj.ttf", 0),
                ]
            },
        ),
        ambiente::Sistema::Mac => (
            const { &[v("SFNS.ttf", 0), v("Helvetica.ttc", 0)] },
            const { &[] },
            const {
                &[
                    v("Hiragino Sans GB.ttc", 0),
                    v("PingFang.ttc", 0),
                    v("STHeiti Light.ttc", 0),
                    v("Apple Symbols.ttf", 0),
                    v("Arial Unicode.ttf", 0),
                    v("Helvetica.ttc", 0),
                ]
            },
        ),
        ambiente::Sistema::Linux => (
            const {
                &[
                    v("NotoSans-Regular.ttf", 0),
                    v("DejaVuSans.ttf", 0),
                    v("Ubuntu-R.ttf", 0),
                    v("Cantarell-Regular.otf", 0),
                    v("LiberationSans-Regular.ttf", 0),
                ]
            },
            const {
                &[
                    v("NotoSans-Bold.ttf", 0),
                    v("DejaVuSans-Bold.ttf", 0),
                    v("Ubuntu-B.ttf", 0),
                    v("LiberationSans-Bold.ttf", 0),
                ]
            },
            const {
                &[
                    v("NotoSansCJK-Regular.ttc", 2), // JP, KR, SC, TC, HK: la terza e' il cinese semplificato
                    v("NotoSansCJKsc-Regular.otf", 0),
                    v("NotoSansSC-Regular.otf", 0),
                    v("NotoSansSC-Regular.ttf", 0),
                    v("SourceHanSansSC-Regular.otf", 0),
                    v("wqy-microhei.ttc", 0),
                    v("wqy-zenhei.ttc", 0),
                    v("DroidSansFallbackFull.ttf", 0),
                    v("DroidSansFallback.ttf", 0),
                    v("NotoSansSymbols2-Regular.ttf", 0),
                    v("DejaVuSans.ttf", 0),
                ]
            },
        ),
    }
}

/// Le cartelle dei caratteri del sistema, nell'ordine in cui si cercano.
/// Nei collaudi: `p.innesta("caratteri.cartelle", vec![...])`.
pub fn cartelle() -> Vec<PathBuf> {
    if let Some(finte) = organizer_core::innesto!("caratteri.cartelle", Vec<PathBuf>) {
        return finte;
    }
    let casa = ambiente::casa();
    match ambiente::sistema() {
        ambiente::Sistema::Windows => {
            let windows = ambiente::variabile_piena("WINDIR")
                .or_else(|| ambiente::variabile_piena("SystemRoot"))
                .unwrap_or_else(|| r"C:\Windows".to_string());
            let mut c = vec![Path::new(&windows).join("Fonts")];
            if let Some(locale) = ambiente::variabile_piena("LOCALAPPDATA") {
                c.push(Path::new(&locale).join("Microsoft").join("Windows").join("Fonts"));
            }
            c
        }
        ambiente::Sistema::Mac => vec![
            PathBuf::from("/System/Library/Fonts"),
            PathBuf::from("/System/Library/Fonts/Supplemental"),
            PathBuf::from("/Library/Fonts"),
            casa.join("Library").join("Fonts"),
        ],
        ambiente::Sistema::Linux => {
            let mut c = Vec::new();
            if let Some(dati) = ambiente::variabile_piena("XDG_DATA_HOME") {
                c.push(Path::new(&dati).join("fonts"));
            }
            c.push(casa.join(".local").join("share").join("fonts"));
            c.push(casa.join(".fonts"));
            c.push(PathBuf::from("/usr/local/share/fonts"));
            c.push(PathBuf::from("/usr/share/fonts"));
            c
        }
    }
}

/// Dove sta un file di carattere: diretto nella cartella (Windows, Mac) o in una sottocartella
/// (Linux: /usr/share/fonts/truetype/dejavu/...). Profondita' e numero di voci limitati.
pub fn trova(nome: &str, cartelle: &[PathBuf]) -> Option<PathBuf> {
    for c in cartelle {
        let diretto = c.join(nome);
        if diretto.is_file() {
            return Some(diretto);
        }
    }
    let mut viste = 0usize;
    for c in cartelle {
        if let Some(p) = cerca_sotto(c, nome, 5, &mut viste) {
            return Some(p);
        }
    }
    None
}

fn cerca_sotto(cartella: &Path, nome: &str, profondita: usize, viste: &mut usize) -> Option<PathBuf> {
    if profondita == 0 || *viste > 20_000 {
        return None;
    }
    let voci = std::fs::read_dir(cartella).ok()?;
    let mut sotto = Vec::new();
    for voce in voci.flatten() {
        *viste += 1;
        let Ok(tipo) = voce.file_type() else { continue };
        if tipo.is_file() && voce.file_name().to_string_lossy() == nome {
            return Some(voce.path());
        }
        if tipo.is_dir() {
            // i collegamenti non si seguono: `file_type` non li attraversa
            sotto.push(voce.path());
        }
    }
    sotto.sort();
    sotto.into_iter().find_map(|s| cerca_sotto(&s, nome, profondita - 1, viste))
}

/// Legge un file di carattere e controlla che sia un carattere vero (faccia `indice` leggibile,
/// con la tabella dei caratteri). `None` se manca, e' troppo grande o e' rotto.
pub fn leggi(percorso: &Path, indice: u32) -> Option<Arc<Vec<u8>>> {
    let dimensione = std::fs::metadata(percorso).ok()?.len();
    if dimensione == 0 || dimensione > TETTO_BYTE {
        return None;
    }
    let dati = std::fs::read(percorso).ok()?;
    let faccia = skrifa::FontRef::from_index(&dati, indice).ok()?;
    // un carattere senza nemmeno la «a» non e' un carattere da testo (o la tabella e' rotta)
    faccia.charmap().map('a')?;
    Some(Arc::new(dati))
}

/// True se il carattere in `dati` (faccia `indice`) sa disegnare `c`.
pub fn ha_il_carattere(dati: &[u8], indice: u32, c: char) -> bool {
    skrifa::FontRef::from_index(dati, indice).is_ok_and(|f| f.charmap().map(c).is_some())
}

fn dati_egui(dati: &Arc<Vec<u8>>, indice: u32) -> FontData {
    let blob: egui::epaint::text::Blob = Arc::clone(dati) as _;
    FontData::from_blob(blob, indice)
}

/// Il primo dei candidati che c'e' ed e' valido: (nome, dati, indice).
fn primo(voci: &[Voce], cartelle: &[PathBuf]) -> Option<(String, Arc<Vec<u8>>, u32)> {
    voci.iter().find_map(|v| {
        let p = trova(v.file, cartelle)?;
        let dati = leggi(&p, v.indice)?;
        Some((format!("sistema:{}", v.file), dati, v.indice))
    })
}

/// I caratteri con cui parte la finestra: quelli di egui piu' il principale e il grassetto del
/// sistema davanti. Se il sistema non ne ha, restano quelli di egui (che coprono latino, greco e
/// cirillico).
pub fn definizioni(sistema: ambiente::Sistema, cartelle: &[PathBuf]) -> FontDefinitions {
    let (principali, forti, _) = candidati(sistema);
    let mut d = FontDefinitions::default();
    let mut proporzionale = d.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    if let Some((nome, dati, indice)) = primo(principali, cartelle) {
        d.font_data.insert(nome.clone(), Arc::new(dati_egui(&dati, indice)));
        proporzionale.insert(0, nome);
        d.families.insert(FontFamily::Proportional, proporzionale.clone());
    }
    let mut grassetto = proporzionale;
    if let Some((nome, dati, indice)) = primo(forti, cartelle) {
        d.font_data.insert(nome.clone(), Arc::new(dati_egui(&dati, indice)));
        grassetto.insert(0, nome);
    }
    d.families.insert(forte(), grassetto);
    d
}

/// Un file di riserva: letto la prima volta che serve, poi tenuto (anche quando non c'e').
struct Riserva {
    voce: Voce,
    cartelle: Arc<Vec<PathBuf>>,
    dati: OnceLock<Option<Arc<Vec<u8>>>>,
}

impl Riserva {
    fn dati(&self) -> Option<&Arc<Vec<u8>>> {
        self.dati
            .get_or_init(|| trova(self.voce.file, &self.cartelle).and_then(|p| leggi(&p, self.voce.indice)))
            .as_ref()
    }
}

/// Le riserve del sistema, provate in ordine per ogni carattere che nessun altro ha.
pub struct Riserve {
    voci: Vec<Riserva>,
}

impl Riserve {
    pub fn nuove(sistema: ambiente::Sistema, cartelle: Vec<PathBuf>) -> Self {
        let cartelle = Arc::new(cartelle);
        let (_, _, riserve) = candidati(sistema);
        Riserve {
            voci: riserve
                .iter()
                .map(|v| Riserva { voce: *v, cartelle: Arc::clone(&cartelle), dati: OnceLock::new() })
                .collect(),
        }
    }

    /// Il primo file di riserva che sa disegnare `c`.
    pub fn per(&self, c: char) -> Option<FontInsert> {
        self.voci.iter().find_map(|r| {
            let dati = r.dati()?;
            if !ha_il_carattere(dati, r.voce.indice, c) {
                return None;
            }
            let nome = format!("riserva:{}#{}", r.voce.file, r.voce.indice);
            let famiglie = vec![
                InsertFontFamily { family: FontFamily::Proportional, priority: FontPriority::Lowest },
                InsertFontFamily { family: forte(), priority: FontPriority::Lowest },
            ];
            Some(FontInsert::new(&nome, dati_egui(dati, r.voce.indice), famiglie))
        })
    }
}

impl egui::FontProvider for Riserve {
    fn font_for(&self, richiesta: &FallbackRequest<'_>) -> Option<FontInsert> {
        let c = richiesta.cluster.chars().next()?;
        self.per(c)
    }
}

/// Mette nella finestra i caratteri del sistema (da chiamare una volta, alla creazione).
pub fn installa(ctx: &egui::Context) {
    let sistema = ambiente::sistema();
    let cartelle = cartelle();
    ctx.set_fonts(definizioni(sistema, &cartelle));
    ctx.add_font_provider(Arc::new(Riserve::nuove(sistema, cartelle)));
}

#[cfg(test)]
#[path = "prove/caratteri.rs"]
mod prove;
