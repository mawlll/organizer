// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Lingue dell'interfaccia. I testi nel codice sono in italiano: `t("testo")` li cerca nel
//! catalogo della lingua scelta (`rust/lingue/<codice>.json`, {italiano: tradotto}, dentro il
//! programma); se manca prova l'inglese, poi lascia l'italiano. Mai un errore per una traduzione
//! che manca.
//!
//! Scelta della lingua, in ordine: variabile ORGANIZER_LINGUA, impostazioni salvate, lingua del
//! sistema; una lingua che non abbiamo = inglese. Cambiare lingua vale dal prossimo avvio.
//!
//! I segnaposto sono quelli di `str.format` di Python ({0}, {nome}, {0!r}, {0:>8}, {{ }}), perche'
//! i cataloghi sono gli stessi: `tf("{0} file", &[&n])`, `tn("ciao {nome}", &[("nome", &x)])`.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Display;
use std::sync::{LazyLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::{ambiente, processo};

include!(concat!(env!("OUT_DIR"), "/cataloghi.rs"));

/// (codice, nome della lingua nella lingua stessa), nell'ordine in cui si mostrano.
pub const LINGUE: &[(&str, &str)] = &[
    ("it", "Italiano"),
    ("en", "English"),
    ("fr", "Français"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("pt", "Português"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("ro", "Română"),
    ("cs", "Čeština"),
    ("sk", "Slovenčina"),
    ("hu", "Magyar"),
    ("sv", "Svenska"),
    ("da", "Dansk"),
    ("no", "Norsk"),
    ("fi", "Suomi"),
    ("el", "Ελληνικά"),
    ("bg", "Български"),
    ("hr", "Hrvatski"),
    ("sr", "Српски"),
    ("sl", "Slovenščina"),
    ("lt", "Lietuvių"),
    ("lv", "Latviešu"),
    ("et", "Eesti"),
    ("ru", "Русский"),
    ("uk", "Українська"),
    ("zh", "简体中文"),
];

/// Norvegese: due codici di sistema, un catalogo.
pub const PARENTI: &[(&str, &str)] = &[("nb", "no"), ("nn", "no")];

struct Stato {
    attuale: &'static str,
    catalogo: HashMap<String, String>,
    riserva: HashMap<String, String>,
    /// Collaudi: se c'e', `t` ci scrive ogni testo chiesto.
    registro: Option<BTreeSet<String>>,
}

static STATO: LazyLock<RwLock<Stato>> = LazyLock::new(|| {
    RwLock::new(Stato { attuale: "it", catalogo: HashMap::new(), riserva: HashMap::new(), registro: None })
});

fn leggi_stato() -> RwLockReadGuard<'static, Stato> {
    STATO.read().unwrap_or_else(|e| e.into_inner())
}

fn scrivi_stato() -> RwLockWriteGuard<'static, Stato> {
    STATO.write().unwrap_or_else(|e| e.into_inner())
}

/// Il nome di una lingua nella lingua stessa ("Italiano", "Deutsch").
pub fn nome_lingua(codice: &str) -> Option<&'static str> {
    LINGUE.iter().find(|(c, _)| *c == codice).map(|(_, n)| *n)
}

/// Il catalogo di una lingua cosi' com'e' nel programma (testo JSON); l'italiano non ne ha.
pub fn catalogo_grezzo(codice: &str) -> Option<&'static str> {
    CATALOGHI.iter().find(|(c, _)| *c == codice).map(|(_, testo)| *testo)
}

/// Il catalogo di una lingua: {italiano: tradotto}, senza le voci vuote. Vuoto se manca o e' rotto.
pub fn leggi_catalogo(codice: &str) -> HashMap<String, String> {
    let Some(testo) = catalogo_grezzo(codice) else {
        return HashMap::new();
    };
    match serde_json::from_str::<serde_json::Value>(testo) {
        Ok(serde_json::Value::Object(voci)) => voci
            .into_iter()
            .filter_map(|(k, v)| match v {
                serde_json::Value::String(s) if !s.is_empty() => Some((k, s)),
                _ => None,
            })
            .collect(),
        _ => HashMap::new(),
    }
}

/// «pt_BR», «zh-CN», «nb_NO.UTF-8» = pt, zh, no; `None` se non e' una lingua che abbiamo.
pub fn codice_valido(testo: &str) -> Option<&'static str> {
    let normale = testo.trim().replace('-', "_");
    let c = normale.split('_').next().unwrap_or("").split('.').next().unwrap_or("").to_lowercase();
    let c = PARENTI.iter().find(|(da, _)| *da == c).map(|(_, a)| a.to_string()).unwrap_or(c);
    LINGUE.iter().find(|(codice, _)| *codice == c).map(|(codice, _)| *codice)
}

/// Uscita di `defaults read -g AppleLanguages` («(\n "it-IT",\n "en-US"\n)»): la prima lingua
/// dell'elenco che abbiamo.
pub fn da_apple(testo: &str) -> Option<&'static str> {
    testo.lines().find_map(|r| codice_valido(r.trim().trim_matches(',').trim().trim_matches('"')))
}

/// La lingua del sistema, se e' una di quelle che abbiamo.
pub fn del_sistema() -> Option<&'static str> {
    if ambiente::mac() {
        // un'app aperta dal Finder non ha LANG: vale la lingua del Mac
        let comando = ["defaults", "read", "-g", "AppleLanguages"];
        if let Ok(u) = processo::esegui(&comando, Some(std::time::Duration::from_secs(5)))
            && let Some(c) = da_apple(&u.out)
        {
            return Some(c);
        }
    }
    if ambiente::windows() {
        return lingua_di_windows();
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|var| ambiente::variabile(var).as_deref().and_then(codice_valido))
}

#[cfg(windows)]
fn lingua_di_windows() -> Option<&'static str> {
    use windows_sys::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    if let Some(finta) = crate::innesto!("lingua.di_windows", String) {
        return codice_valido(&finta);
    }
    // SAFETY: chiamata senza argomenti.
    let lingua = unsafe { GetUserDefaultUILanguage() };
    let mut nome = [0u16; 85]; // LOCALE_NAME_MAX_LENGTH
    // SAFETY: `nome` e' valido per 85 posti, la lunghezza passata.
    let scritti = unsafe { LCIDToLocaleName(u32::from(lingua), nome.as_mut_ptr(), 85, 0) };
    let lunghezza = usize::try_from(scritti).ok()?.checked_sub(1)?; // conta anche lo zero finale
    codice_valido(&String::from_utf16_lossy(nome.get(..lunghezza)?))
}

#[cfg(not(windows))]
fn lingua_di_windows() -> Option<&'static str> {
    crate::innesto!("lingua.di_windows", String).as_deref().and_then(codice_valido)
}

/// La lingua salvata nelle impostazioni (`impostazioni.json`, chiave «lingua»).
fn dalle_impostazioni() -> Option<&'static str> {
    let testo = std::fs::read_to_string(ambiente::cartella_dati().join("impostazioni.json")).ok()?;
    let d: serde_json::Value = serde_json::from_str(&testo).ok()?;
    codice_valido(d.get("lingua")?.as_str()?)
}

/// La lingua da usare: ORGANIZER_LINGUA, poi le impostazioni, poi il sistema, poi l'inglese.
pub fn scegli() -> &'static str {
    if let Some(c) = ambiente::variabile("ORGANIZER_LINGUA").as_deref().and_then(codice_valido) {
        return c;
    }
    dalle_impostazioni().or_else(del_sistema).unwrap_or("en")
}

/// Carica il catalogo. Senza codice (o con uno che non abbiamo) sceglie da ambiente, impostazioni,
/// sistema. Restituisce la lingua attuale.
pub fn imposta(codice: Option<&str>) -> &'static str {
    let attuale = codice.and_then(codice_valido).unwrap_or_else(scegli);
    let catalogo = if attuale == "it" { HashMap::new() } else { leggi_catalogo(attuale) };
    let riserva = if attuale == "it" || attuale == "en" { HashMap::new() } else { leggi_catalogo("en") };
    let mut stato = scrivi_stato();
    stato.attuale = attuale;
    stato.catalogo = catalogo;
    stato.riserva = riserva;
    attuale
}

/// Torna all'italiano senza cataloghi e senza registro (fine di un collaudo).
pub fn azzera() {
    let mut stato = scrivi_stato();
    stato.attuale = "it";
    stato.catalogo = HashMap::new();
    stato.riserva = HashMap::new();
    stato.registro = None;
}

/// Il codice della lingua attuale.
pub fn attuale() -> &'static str {
    leggi_stato().attuale
}

/// Il testo nella lingua scelta. I segnaposto {0}, {1} restano dove li mette la traduzione.
pub fn t(testo: &str) -> String {
    {
        let stato = leggi_stato();
        if stato.registro.is_none() {
            return stato
                .catalogo
                .get(testo)
                .or_else(|| stato.riserva.get(testo))
                .cloned()
                .unwrap_or_else(|| testo.to_string());
        }
    }
    let mut stato = scrivi_stato();
    if let Some(registro) = stato.registro.as_mut() {
        registro.insert(testo.to_string());
    }
    stato.catalogo.get(testo).or_else(|| stato.riserva.get(testo)).cloned().unwrap_or_else(|| testo.to_string())
}

/// Testo tradotto con segnaposto per posizione: `tf("{0} file in {1}", &[&n, &cartella])`
/// (`T("...").format(n, cartella)` di Python).
pub fn tf(testo: &str, argomenti: &[&dyn Display]) -> String {
    formatta(&t(testo), argomenti, &[])
}

/// Testo tradotto con segnaposto per nome: `tn("ciao {nome}", &[("nome", &x)])`
/// (`T("...").format(nome=x)` di Python).
pub fn tn(testo: &str, argomenti: &[(&str, &dyn Display)]) -> String {
    formatta(&t(testo), &[], argomenti)
}

/// Segna un testo che verra' tradotto piu' tardi con `t(...)` (tabelle di costanti): non fa
/// niente, serve a chi controlla che ogni testo del codice sia nei cataloghi.
pub const fn segna(testo: &'static str) -> &'static str {
    testo
}

/// Collaudi: da qui in poi `t` annota ogni testo chiesto.
pub fn inizia_registro() {
    scrivi_stato().registro = Some(BTreeSet::new());
}

/// Collaudi: i testi chiesti da `inizia_registro` in poi; smette di annotare.
pub fn chiudi_registro() -> BTreeSet<String> {
    scrivi_stato().registro.take().unwrap_or_default()
}

// --- segnaposto come str.format -----------------------------------------------------------------

/// `modello.format(*posizionali, **nominati)` di Python, per la parte che usano i cataloghi:
/// `{}` `{0}` `{nome}`, conversione `!r` (testo fra apici, come `repr`), allineamento e larghezza
/// (`{0:<12}` `{1:>8}` `{2:^10}` `{0:*>6}`), precisione sui testi (`{0:.20}`), graffe doppie.
/// Un segnaposto senza il suo argomento, o con una forma che non conosciamo, resta scritto com'e':
/// mai un errore per un testo.
pub fn formatta(modello: &str, posizionali: &[&dyn Display], nominati: &[(&str, &dyn Display)]) -> String {
    let caratteri: Vec<char> = modello.chars().collect();
    let mut uscita = String::with_capacity(modello.len() + 16);
    let mut automatico = 0usize;
    let mut i = 0usize;
    while let Some(&c) = caratteri.get(i) {
        let prossimo = caratteri.get(i + 1).copied();
        if c == '{' && prossimo == Some('{') {
            uscita.push('{');
            i += 2;
        } else if c == '}' && prossimo == Some('}') {
            uscita.push('}');
            i += 2;
        } else if c == '{' {
            let resto = caratteri.get(i + 1..).unwrap_or(&[]);
            match resto.iter().position(|&x| x == '}') {
                Some(fine) => {
                    let campo: String = resto.iter().take(fine).collect();
                    match risolvi(&campo, posizionali, nominati, &mut automatico) {
                        Some(valore) => uscita.push_str(&valore),
                        None => {
                            uscita.push('{');
                            uscita.push_str(&campo);
                            uscita.push('}');
                        }
                    }
                    i += fine + 2;
                }
                None => {
                    uscita.push(c);
                    i += 1;
                }
            }
        } else {
            uscita.push(c);
            i += 1;
        }
    }
    uscita
}

fn risolvi(
    campo: &str,
    posizionali: &[&dyn Display],
    nominati: &[(&str, &dyn Display)],
    automatico: &mut usize,
) -> Option<String> {
    let (prima, forma) = match campo.split_once(':') {
        Some((p, f)) => (p, Some(f)),
        None => (campo, None),
    };
    let (nome, conversione) = match prima.split_once('!') {
        Some((n, c)) => (n, Some(c)),
        None => (prima, None),
    };
    let valore: &dyn Display = if nome.is_empty() {
        let v = posizionali.get(*automatico)?;
        *automatico += 1;
        *v
    } else if nome.chars().all(|c| c.is_ascii_digit()) {
        *posizionali.get(nome.parse::<usize>().ok()?)?
    } else {
        nominati.iter().find(|(n, _)| *n == nome).map(|(_, v)| *v)?
    };
    let mut testo = valore.to_string();
    match conversione {
        None | Some("s") => {}
        Some("r") | Some("a") => testo = come_repr(&testo),
        Some(_) => return None,
    }
    match forma {
        None => Some(testo),
        Some(f) => allinea(&testo, f),
    }
}

/// `[[riempimento]allineamento][0][larghezza][.precisione]`; `None` se la forma non e' di queste.
fn allinea(testo: &str, forma: &str) -> Option<String> {
    let c: Vec<char> = forma.chars().collect();
    let allineamenti = ['<', '>', '^', '='];
    let mut i = 0usize;
    let mut riempimento = ' ';
    let mut allineamento: Option<char> = None;
    match (c.first().copied(), c.get(1).copied()) {
        (Some(r), Some(a)) if allineamenti.contains(&a) => {
            riempimento = r;
            allineamento = Some(a);
            i = 2;
        }
        (Some(a), _) if allineamenti.contains(&a) => {
            allineamento = Some(a);
            i = 1;
        }
        _ => {}
    }
    if c.get(i) == Some(&'0') && allineamento.is_none() {
        riempimento = '0';
        allineamento = Some('>');
        i += 1;
    }
    let mut larghezza = String::new();
    while let Some(d) = c.get(i).filter(|d| d.is_ascii_digit()) {
        larghezza.push(*d);
        i += 1;
    }
    let mut precisione: Option<usize> = None;
    if c.get(i) == Some(&'.') {
        i += 1;
        let mut p = String::new();
        while let Some(d) = c.get(i).filter(|d| d.is_ascii_digit()) {
            p.push(*d);
            i += 1;
        }
        precisione = Some(p.parse().ok()?);
    }
    if c.get(i) == Some(&'s') {
        i += 1;
    }
    if i != c.len() {
        return None;
    }
    let numero = !testo.is_empty() && testo.parse::<f64>().is_ok();
    let mut testo: String = match precisione {
        Some(p) if !numero => testo.chars().take(p).collect(),
        _ => testo.to_string(),
    };
    let larghezza: usize = if larghezza.is_empty() { 0 } else { larghezza.parse().ok()? };
    let lunghezza = testo.chars().count();
    if larghezza > lunghezza {
        let manca = larghezza - lunghezza;
        let (sinistra, destra) = match allineamento.unwrap_or(if numero { '>' } else { '<' }) {
            '<' => (0, manca),
            '^' => (manca / 2, manca - manca / 2),
            _ => (manca, 0),
        };
        let riempi = |n: usize| std::iter::repeat_n(riempimento, n).collect::<String>();
        testo = format!("{}{}{}", riempi(sinistra), testo, riempi(destra));
    }
    Some(testo)
}

/// `repr(testo)` di Python: fra apici, con i caratteri di controllo e quelli invisibili
/// (direzione del testo, larghezza zero) scritti come sequenze.
pub fn come_repr(testo: &str) -> String {
    let apice = if testo.contains('\'') && !testo.contains('"') { '"' } else { '\'' };
    let mut uscita = String::with_capacity(testo.len() + 2);
    uscita.push(apice);
    for c in testo.chars() {
        match c {
            '\\' => uscita.push_str("\\\\"),
            '\n' => uscita.push_str("\\n"),
            '\r' => uscita.push_str("\\r"),
            '\t' => uscita.push_str("\\t"),
            c if c == apice => {
                uscita.push('\\');
                uscita.push(c);
            }
            c if (c as u32) < 0x20 || (0x7f..=0x9f).contains(&(c as u32)) => {
                uscita.push_str(&format!("\\x{:02x}", c as u32));
            }
            c if invisibile(c) => uscita.push_str(&format!("\\u{:04x}", c as u32)),
            c => uscita.push(c),
        }
    }
    uscita.push(apice);
    uscita
}

fn invisibile(c: char) -> bool {
    matches!(c as u32, 0xad | 0x61c | 0x200b..=0x200f | 0x2028..=0x202e | 0x2060..=0x2069 | 0xfeff)
}

#[cfg(test)]
mod prove;
