// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Tema chiaro e scuro della finestra, con la stessa palette del sito (organizer.multiutility.space):
//! accento menta come i neon del sito. Porta di `strumenti/tema.py`.
//!
//! Scelta del tema come in Python: l'impostazione salvata «tema» («chiaro»/«scuro» in
//! `impostazioni.json`), altrimenti quello del sistema (registro su Windows, aspetto del Mac,
//! GNOME/GTK su Linux); nel dubbio chiaro.

use std::path::Path;
use std::time::Duration;

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle};
use organizer_core::{ambiente, processo};

/// I due temi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tema {
    Chiaro,
    Scuro,
}

impl Tema {
    /// Il nome salvato nelle impostazioni («chiaro», «scuro»).
    pub fn nome(self) -> &'static str {
        match self {
            Tema::Chiaro => "chiaro",
            Tema::Scuro => "scuro",
        }
    }

    /// Il tema da un nome salvato; `None` se non e' uno dei due (`t in PALETTE`).
    pub fn da_nome(nome: &str) -> Option<Tema> {
        match nome {
            "chiaro" => Some(Tema::Chiaro),
            "scuro" => Some(Tema::Scuro),
            _ => None,
        }
    }

    /// L'altro tema (pulsante «Tema chiaro» / «Tema scuro»).
    pub fn altro(self) -> Tema {
        match self {
            Tema::Chiaro => Tema::Scuro,
            Tema::Scuro => Tema::Chiaro,
        }
    }

    pub fn palette(self) -> &'static Palette {
        match self {
            Tema::Chiaro => &CHIARO,
            Tema::Scuro => &SCURO,
        }
    }
}

/// I colori di un tema: stessi nomi e stessi valori di `PALETTE` in tema.py.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub fondo: Color32,
    pub carta: Color32,
    pub campo: Color32,
    pub testo: Color32,
    pub tenue: Color32,
    pub muto: Color32,
    pub linea: Color32,
    pub accento: Color32,
    pub accento_testo: Color32,
    pub accento_su: Color32,
    pub selezione: Color32,
    pub premuto: Color32,
    pub errore: Color32,
    pub ok: Color32,
    // contrasto: bordi dei campi, cursori delle barre, pulsanti, intestazioni
    pub bordo: Color32,
    pub barra: Color32,
    pub barra_su: Color32,
    pub pulsante: Color32,
    pub testata: Color32,
    pub fascia: Color32,
}

impl Palette {
    /// I colori per nome, nell'ordine di tema.py (collaudi e sezioni che li scelgono per nome).
    pub fn voci(&self) -> [(&'static str, Color32); 20] {
        [
            ("fondo", self.fondo),
            ("carta", self.carta),
            ("campo", self.campo),
            ("testo", self.testo),
            ("tenue", self.tenue),
            ("muto", self.muto),
            ("linea", self.linea),
            ("accento", self.accento),
            ("accento_testo", self.accento_testo),
            ("accento_su", self.accento_su),
            ("selezione", self.selezione),
            ("premuto", self.premuto),
            ("errore", self.errore),
            ("ok", self.ok),
            ("bordo", self.bordo),
            ("barra", self.barra),
            ("barra_su", self.barra_su),
            ("pulsante", self.pulsante),
            ("testata", self.testata),
            ("fascia", self.fascia),
        ]
    }
}

/// Una cifra esadecimale (0 se non lo e': le costanti qui sotto sono tutte valide).
const fn cifra(c: u8) -> u8 {
    match c {
        b'0'..=b'9' => c - b'0',
        b'a'..=b'f' => c - b'a' + 10,
        b'A'..=b'F' => c - b'A' + 10,
        _ => 0,
    }
}

/// «#rrggbb» in un colore (anche nelle costanti, cosi' i valori restano scritti come in tema.py).
pub const fn esa(testo: &str) -> Color32 {
    let b = testo.as_bytes();
    if b.len() != 7 {
        return Color32::MAGENTA;
    }
    Color32::from_rgb(cifra(b[1]) * 16 + cifra(b[2]), cifra(b[3]) * 16 + cifra(b[4]), cifra(b[5]) * 16 + cifra(b[6]))
}

pub const CHIARO: Palette = Palette {
    fondo: esa("#f4f6f7"),
    carta: esa("#ffffff"),
    campo: esa("#ffffff"),
    testo: esa("#1b2025"),
    tenue: esa("#59636c"),
    muto: esa("#646d75"),
    linea: esa("#c6ced5"),
    accento: esa("#0b7a5e"),
    accento_testo: esa("#ffffff"),
    accento_su: esa("#08664f"),
    selezione: esa("#cdeee3"),
    premuto: esa("#d2d9df"),
    errore: esa("#b42318"),
    ok: esa("#0f7a5e"),
    bordo: esa("#8f99a3"),
    barra: esa("#9aa4ad"),
    barra_su: esa("#6f7a85"),
    pulsante: esa("#e2e7eb"),
    testata: esa("#e8ecef"),
    fascia: esa("#eef2f4"),
};

pub const SCURO: Palette = Palette {
    fondo: esa("#0e1114"),
    carta: esa("#161a1f"),
    campo: esa("#1b2026"),
    testo: esa("#e6eaed"),
    tenue: esa("#a1aab2"),
    muto: esa("#8a939b"),
    linea: esa("#363e47"),
    accento: esa("#2ee6a6"),
    accento_testo: esa("#06140f"),
    accento_su: esa("#62f0c0"),
    selezione: esa("#1b4a3c"),
    premuto: esa("#2c333b"),
    errore: esa("#ff7b72"),
    ok: esa("#2ee6a6"),
    bordo: esa("#56606b"),
    barra: esa("#4f5964"),
    barra_su: esa("#717c88"),
    pulsante: esa("#232a31"),
    testata: esa("#1e2329"),
    fascia: esa("#20262d"),
};

// --- tema del sistema -------------------------------------------------------------------------

/// Tema del sistema: registro su Windows, aspetto del Mac, GNOME/GTK su Linux. Nel dubbio chiaro.
pub fn tema_di_sistema() -> Tema {
    if ambiente::mac() {
        return tema_mac();
    }
    if !ambiente::windows() {
        return tema_linux();
    }
    match apps_use_light_theme() {
        Some(0) => Tema::Scuro,
        _ => Tema::Chiaro,
    }
}

/// `AppsUseLightTheme` di `HKCU\...\Themes\Personalize`; `None` se non si legge.
/// Nei collaudi: `p.innesta("tema.registro", Some(0u32))`, mai il registro vero.
fn apps_use_light_theme() -> Option<u32> {
    if let Some(finto) = organizer_core::innesto!("tema.registro", Option<u32>) {
        return finto;
    }
    if cfg!(test) {
        return None;
    }
    registro_vero()
}

#[cfg(windows)]
fn registro_vero() -> Option<u32> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let chiave = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .ok()?;
    chiave.get_value::<u32, _>("AppsUseLightTheme").ok()
}

#[cfg(not(windows))]
fn registro_vero() -> Option<u32> {
    None
}

/// AppleInterfaceStyle vale «Dark» solo con l'aspetto scuro; col chiaro la chiave non c'e'.
fn tema_mac() -> Tema {
    match processo::esegui(&["defaults", "read", "-g", "AppleInterfaceStyle"], Some(Duration::from_secs(5))) {
        Ok(u) if u.codice == Some(0) && u.out.trim().to_lowercase() == "dark" => Tema::Scuro,
        _ => Tema::Chiaro,
    }
}

fn tema_linux() -> Tema {
    if ambiente::variabile("GTK_THEME").unwrap_or_default().to_lowercase().contains("dark") {
        return Tema::Scuro;
    }
    for chiave in ["color-scheme", "gtk-theme"] {
        match processo::esegui(
            &["gsettings", "get", "org.gnome.desktop.interface", chiave],
            Some(Duration::from_secs(3)),
        ) {
            Ok(u) if u.out.to_lowercase().contains("dark") => return Tema::Scuro,
            Ok(_) => {}
            Err(_) => break, // gsettings che non c'e' o non risponde: inutile chiedere la seconda chiave
        }
    }
    Tema::Chiaro
}

// --- impostazioni.json --------------------------------------------------------------------------

/// Il testo di `impostazioni.json` (punto d'innesto dei collaudi: «file occupato»).
fn leggi_testo(f: &Path) -> std::io::Result<String> {
    if let Some(finto) = organizer_core::innesto!("tema.leggi_testo", std::io::ErrorKind) {
        return Err(std::io::Error::from(finto));
    }
    std::fs::read_to_string(f)
}

fn leggi_impostazioni(cartella: &Path) -> Option<serde_json::Value> {
    let testo = leggi_testo(&cartella.join("impostazioni.json")).ok()?;
    serde_json::from_str(&testo).ok()
}

/// Il tema scelto: quello salvato se e' valido, altrimenti quello del sistema.
pub fn leggi_scelta(cartella: &Path) -> Tema {
    leggi_impostazioni(cartella)
        .as_ref()
        .and_then(|d| d.get("tema"))
        .and_then(|t| t.as_str())
        .and_then(Tema::da_nome)
        .unwrap_or_else(tema_di_sistema)
}

/// Un valore delle impostazioni come testo ("" se manca, e' vuoto o il file non si legge),
/// come `str(... .get(chiave) or "")` di Python.
pub fn leggi_valore(cartella: &Path, chiave: &str) -> String {
    let Some(d) = leggi_impostazioni(cartella) else {
        return String::new();
    };
    match d.get(chiave) {
        None | Some(serde_json::Value::Null) | Some(serde_json::Value::Bool(false)) => String::new(),
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Bool(true)) => "True".to_string(),
        Some(serde_json::Value::Number(n)) if n.as_f64() == Some(0.0) => String::new(),
        Some(serde_json::Value::Array(a)) if a.is_empty() => String::new(),
        Some(serde_json::Value::Object(o)) if o.is_empty() => String::new(),
        Some(altro) => altro.to_string(),
    }
}

pub fn salva_scelta(cartella: &Path, tema: Tema) -> std::io::Result<()> {
    salva_valore(cartella, "tema", tema.nome())
}

/// Scrive una chiave in `impostazioni.json` senza perdere le altre (chiave TMDB e altro).
/// File rotto: se ne tiene una copia (`impostazioni.rotto`) e si riparte; file che non si legge
/// per altri motivi (occupato): errore, mai sovrascrivere. Scrittura atomica (file temporaneo +
/// sostituzione, come `os.replace`): un file nostro, mai uno di chi usa il programma.
pub fn salva_valore(cartella: &Path, chiave: &str, valore: &str) -> std::io::Result<()> {
    let f = cartella.join("impostazioni.json");
    let mut dati = match leggi_testo(&f) {
        Ok(testo) => match serde_json::from_str::<serde_json::Value>(&testo) {
            Ok(serde_json::Value::Object(d)) => d,
            Ok(_) => serde_json::Map::new(),
            Err(_) => {
                std::fs::rename(&f, f.with_extension("rotto"))?;
                serde_json::Map::new()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => serde_json::Map::new(),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            // non e' UTF-8: per Python e' un ValueError, quindi un file rotto
            std::fs::rename(&f, f.with_extension("rotto"))?;
            serde_json::Map::new()
        }
        Err(e) => return Err(e),
    };
    dati.insert(chiave.to_string(), serde_json::Value::String(valore.to_string()));
    let testo = serde_json::to_string(&serde_json::Value::Object(dati)).map_err(std::io::Error::other)?;
    let tmp = cartella.join(format!("impostazioni.{}.tmp", std::process::id()));
    std::fs::write(&tmp, testo)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // c'e' la chiave TMDB dell'utente
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, &f)
}

// --- aspetto della finestra ---------------------------------------------------------------------

/// Dimensione del testo normale in punti: Segoe UI 10 su Windows (13,3 px a 96 dpi), 13 sul Mac
/// («sul Mac 10 punti sono minuscoli»), 10 punti anche su Linux.
pub fn dimensione_testo() -> f32 {
    if ambiente::mac() { 13.0 } else { 13.5 }
}

/// Il titolo della sezione («Titolo.TLabel»: 15 punti in grassetto).
pub fn carattere_titolo() -> FontId {
    FontId::new(20.0, crate::caratteri::forte())
}

/// Applica il tema a egui (il `ttk.Style` di Python): colori, bordi, fuoco visibile.
pub fn applica(ctx: &egui::Context, tema: Tema) {
    let p = tema.palette();
    let egui_tema = match tema {
        Tema::Chiaro => egui::Theme::Light,
        Tema::Scuro => egui::Theme::Dark,
    };
    ctx.set_theme(egui_tema);
    ctx.style_mut_of(egui_tema, |s| stile(s, p, tema == Tema::Scuro));
}

/// Lo stile di egui con i colori della palette.
pub fn stile(s: &mut egui::Style, p: &Palette, scuro: bool) {
    let corpo = dimensione_testo();
    s.text_styles = [
        (TextStyle::Small, FontId::new(corpo - 1.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(corpo, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(corpo, FontFamily::Proportional)),
        (TextStyle::Heading, carattere_titolo()),
        (TextStyle::Monospace, FontId::new(corpo - 0.5, FontFamily::Monospace)),
    ]
    .into();
    s.spacing.button_padding = egui::vec2(12.0, 4.0);
    s.spacing.item_spacing = egui::vec2(8.0, 6.0);
    s.spacing.interact_size.y = corpo + 12.0;

    let v = &mut s.visuals;
    v.dark_mode = scuro;
    v.override_text_color = None;
    v.weak_text_color = Some(p.tenue);
    v.hyperlink_color = p.accento;
    v.faint_bg_color = p.fascia;
    v.extreme_bg_color = p.campo;
    v.text_edit_bg_color = Some(p.campo);
    v.error_fg_color = p.errore;
    v.warn_fg_color = p.errore;
    v.panel_fill = p.fondo;
    v.window_fill = p.carta;
    v.window_stroke = Stroke::new(1.0, p.linea);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.selection.bg_fill = p.selezione;
    v.selection.stroke = Stroke::new(1.5, p.accento); // campo col fuoco: bordo accento
    v.text_cursor.stroke = Stroke::new(1.5, p.testo);

    let raggio = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.fondo;
    w.noninteractive.weak_bg_fill = p.fondo;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.linea);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.testo);
    w.noninteractive.corner_radius = raggio;

    w.inactive.bg_fill = p.campo;
    w.inactive.weak_bg_fill = p.pulsante;
    w.inactive.bg_stroke = Stroke::new(1.0, p.bordo);
    w.inactive.fg_stroke = Stroke::new(1.0, p.testo);
    w.inactive.corner_radius = raggio;

    w.hovered.bg_fill = p.premuto;
    w.hovered.weak_bg_fill = p.premuto;
    w.hovered.bg_stroke = Stroke::new(1.0, p.tenue);
    w.hovered.fg_stroke = Stroke::new(1.0, p.testo);
    w.hovered.corner_radius = raggio;
    w.hovered.expansion = 0.0;

    // egui usa «active» anche per il widget che ha il fuoco: bordo accento, il fuoco si vede
    w.active.bg_fill = p.premuto;
    w.active.weak_bg_fill = p.premuto;
    w.active.bg_stroke = Stroke::new(1.5, p.accento);
    w.active.fg_stroke = Stroke::new(1.0, p.testo);
    w.active.corner_radius = raggio;
    w.active.expansion = 0.0;

    w.open.bg_fill = p.carta;
    w.open.weak_bg_fill = p.premuto;
    w.open.bg_stroke = Stroke::new(1.0, p.accento);
    w.open.fg_stroke = Stroke::new(1.0, p.testo);
    w.open.corner_radius = raggio;
}

/// Barra del titolo di Windows 10/11 scura o chiara: winit lo fa con
/// DWMWA_USE_IMMERSIVE_DARK_MODE. Su Linux la barra la disegna il gestore delle finestre e
/// Python non la tocca nemmeno sul Mac: niente da fare.
pub fn barra_titolo(ctx: &egui::Context, tema: Tema) {
    if !ambiente::windows() {
        return;
    }
    let sistema = match tema {
        Tema::Chiaro => egui::SystemTheme::Light,
        Tema::Scuro => egui::SystemTheme::Dark,
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(sistema));
}

#[cfg(test)]
#[path = "prove/tema.rs"]
mod prove;
