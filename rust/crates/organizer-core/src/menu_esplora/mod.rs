// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Voce «Apri con Organizer» nel menu del tasto destro delle cartelle (solo Windows).
//! Scrive solo nel registro dell'utente (HKEY_CURRENT_USER), mai in quello del computer: niente
//! permessi da amministratore, e togliere la spunta cancella tutto quello che e' stato scritto.
//!
//! Il registro passa da [`Registro`]: nel programma e' quello vero di Windows (`winreg`), nei
//! collaudi uno finto in memoria ([`RegistroFinto`], innesto `menu_esplora.registro`), cosi' i
//! collaudi non toccano mai il registro vero.

use std::io;
use std::path::Path;
use std::sync::Arc;

use crate::base::{Errore, Esito};
use crate::{ambiente, t};

pub const BASE: &str = r"Software\Classes";
pub const VOCI: [&str; 2] = [r"Directory\shell\Organizer", r"Directory\Background\shell\Organizer"];

/// Le poche operazioni sul registro dell'utente (HKEY_CURRENT_USER) che servono qui.
/// `chiave` e' il percorso sotto HKEY_CURRENT_USER, con le barre di Windows.
pub trait Registro: Send + Sync {
    /// True se la chiave esiste e si apre (`OpenKey`).
    fn esiste(&self, chiave: &str) -> bool;
    /// Il valore predefinito della chiave (`QueryValueEx(k, None)`). `NotFound` se manca la chiave
    /// o il valore; un valore che non e' testo vale "" (diverso da ogni testo da scrivere).
    fn leggi(&self, chiave: &str) -> io::Result<String>;
    /// Crea la chiave (e quelle sopra) e scrive un valore di testo (`CreateKey` + `SetValueEx`);
    /// `nome` = `None` per il valore predefinito.
    fn scrivi(&self, chiave: &str, nome: Option<&str>, valore: &str) -> io::Result<()>;
    /// Cancella una chiave senza sottochiavi (`DeleteKey`); `NotFound` se non c'e'.
    fn cancella(&self, chiave: &str) -> io::Result<()>;
}

/// Il registro da usare: quello finto se un collaudo l'ha innestato, altrimenti quello vero.
fn registro() -> Arc<dyn Registro> {
    if let Some(finto) = crate::innesto!("menu_esplora.registro", Arc<dyn Registro>) {
        return finto;
    }
    Arc::new(RegistroVero)
}

/// Nella lingua di adesso: letta quando serve, non all'avvio.
pub fn testo() -> String {
    t("Apri con Master Organizer")
}

/// `str.strip()` di Python (spazi Unicode piu' i separatori \x1c-\x1f).
fn togli_spazi(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c))
}

/// La cartella passata da Esplora risorse dopo «apri», o `None` se non e' una cartella.
/// Sulla radice di un disco «"%V"» arriva come `C:"`: la barra finale si e' mangiata la
/// virgoletta. `C:` da solo sarebbe la cartella corrente di quel disco, non la radice.
pub fn cartella_da_argomenti<S: AsRef<str>>(argomenti: &[S]) -> Option<String> {
    let unito: Vec<&str> = argomenti.iter().map(AsRef::as_ref).collect();
    let unito = unito.join(" ");
    let mut c = togli_spazi(togli_spazi(&unito).trim_matches('"')).to_string();
    let lettere: Vec<char> = c.chars().collect();
    if let [disco, ':'] = lettere.as_slice()
        && disco.is_alphabetic()
    {
        c.push('\\');
    }
    (!c.is_empty() && Path::new(&c).is_dir()).then_some(c)
}

/// True se il menu del tasto destro c'e' su questo sistema (solo Windows).
pub fn disponibile() -> bool {
    ambiente::windows()
}

/// Riga di comando per il registro: ogni parte fra virgolette, la cartella come segnaposto.
pub fn comando<S: AsRef<str>>(avvio: &[S], segnaposto: &str) -> Esito<String> {
    if avvio.iter().any(|p| p.as_ref().contains('"')) {
        return Err(Errore::valore(t("percorso del programma con virgolette")));
    }
    let parti: Vec<String> = avvio.iter().map(|p| format!("\"{}\"", p.as_ref())).collect();
    Ok(format!("{} apri \"{segnaposto}\"", parti.join(" ")))
}

/// True se la voce e' nel menu (c'e' la chiave `command` della prima voce).
pub fn attivo(base: &str) -> bool {
    if !disponibile() {
        return false;
    }
    registro().esiste(&format!(r"{base}\{}\command", VOCI[0]))
}

/// Mette la voce nel menu. `avvio` = come lanciare il programma (l'exe, o python + script).
/// Le righe di comando si preparano tutte PRIMA di scrivere: un percorso non valido non lascia
/// mezza voce nel registro (Python scriveva la prima chiave e poi si fermava).
pub fn metti<S: AsRef<str>>(avvio: &[S], icona: &str, base: &str) -> Esito<()> {
    let segnaposti = ["%1", "%V"];
    let comandi = [comando(avvio, segnaposti[0])?, comando(avvio, segnaposti[1])?];
    let reg = registro();
    let nome = testo();
    for (voce, riga) in VOCI.iter().zip(comandi.iter()) {
        let chiave = format!(r"{base}\{voce}");
        reg.scrivi(&chiave, None, &nome)?;
        if !icona.is_empty() {
            reg.scrivi(&chiave, Some("Icon"), icona)?;
        }
        reg.scrivi(&format!(r"{chiave}\command"), None, riga)?;
    }
    Ok(())
}

/// Se la voce c'e' ed e' scritta in un'altra lingua, la riscrive. True se ha cambiato qualcosa.
pub fn aggiorna_testo(base: &str) -> io::Result<bool> {
    if !attivo(base) {
        return Ok(false);
    }
    let reg = registro();
    let nome = testo();
    let mut cambiato = false;
    for voce in VOCI {
        let chiave = format!(r"{base}\{voce}");
        match reg.leggi(&chiave) {
            Ok(attuale) => {
                if attuale != nome {
                    reg.scrivi(&chiave, None, &nome)?;
                    cambiato = true;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(cambiato)
}

/// Toglie la voce: solo le chiavi scritte da [`metti`], prima `command` e poi la voce.
/// Quelle che non ci sono si saltano (due volte di fila = nessun errore).
pub fn togli(base: &str) -> io::Result<()> {
    let reg = registro();
    for voce in VOCI {
        for chiave in [format!(r"{base}\{voce}\command"), format!(r"{base}\{voce}")] {
            match reg.cancella(&chiave) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

// --- il registro vero (Windows) --------------------------------------------------------------

/// Il registro di Windows, ramo HKEY_CURRENT_USER. Fuori da Windows ogni scrittura fallisce
/// con `Unsupported` (in Python `import winreg` fallirebbe).
pub struct RegistroVero;

#[cfg(windows)]
impl Registro for RegistroVero {
    fn esiste(&self, chiave: &str) -> bool {
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(chiave).is_ok()
    }

    fn leggi(&self, chiave: &str) -> io::Result<String> {
        use winreg::enums::{KEY_READ, RegType};
        let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey_with_flags(chiave, KEY_READ)?;
        let grezzo = k.get_raw_value("")?;
        if !matches!(grezzo.vtype, RegType::REG_SZ | RegType::REG_EXPAND_SZ) {
            return Ok(String::new());
        }
        let parole: Vec<u16> = grezzo.bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        let mut s = String::from_utf16_lossy(&parole);
        while s.ends_with('\u{0}') {
            s.pop();
        }
        Ok(s)
    }

    fn scrivi(&self, chiave: &str, nome: Option<&str>, valore: &str) -> io::Result<()> {
        let (k, _) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(chiave)?;
        k.set_value(nome.unwrap_or(""), &valore)
    }

    fn cancella(&self, chiave: &str) -> io::Result<()> {
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).delete_subkey(chiave)
    }
}

#[cfg(not(windows))]
impl Registro for RegistroVero {
    fn esiste(&self, _chiave: &str) -> bool {
        false
    }

    fn leggi(&self, _chiave: &str) -> io::Result<String> {
        Err(io::Error::from(io::ErrorKind::NotFound))
    }

    fn scrivi(&self, _chiave: &str, _nome: Option<&str>, _valore: &str) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }

    fn cancella(&self, _chiave: &str) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::NotFound))
    }
}

// --- il registro finto (collaudi) ------------------------------------------------------------

#[cfg(any(test, feature = "prova"))]
pub use finto::RegistroFinto;

#[cfg(any(test, feature = "prova"))]
mod finto {
    use std::collections::BTreeMap;
    use std::io;
    use std::sync::Mutex;

    use super::Registro;

    /// Un registro in memoria che si comporta come quello di Windows per le operazioni usate qui:
    /// nomi delle chiavi senza maiuscole/minuscole, `scrivi` crea anche le chiavi sopra, `cancella`
    /// rifiuta una chiave con sottochiavi (`PermissionDenied`, come `RegDeleteKey`).
    #[derive(Default)]
    pub struct RegistroFinto {
        /// chiave in minuscolo -> {nome del valore in minuscolo ("" = predefinito) -> valore}
        chiavi: Mutex<BTreeMap<String, BTreeMap<String, String>>>,
    }

    fn norma(chiave: &str) -> String {
        chiave.trim_matches('\\').to_lowercase()
    }

    impl RegistroFinto {
        pub fn nuovo() -> Self {
            Self::default()
        }

        /// Tutte le chiavi presenti (in minuscolo), in ordine.
        pub fn chiavi(&self) -> Vec<String> {
            self.chiavi.lock().unwrap_or_else(|e| e.into_inner()).keys().cloned().collect()
        }

        /// Un valore (`nome` = `None` per il predefinito), se c'e'.
        pub fn valore(&self, chiave: &str, nome: Option<&str>) -> Option<String> {
            let mappa = self.chiavi.lock().unwrap_or_else(|e| e.into_inner());
            mappa.get(&norma(chiave))?.get(&nome.unwrap_or("").to_lowercase()).cloned()
        }

        /// Crea una chiave vuota (con quelle sopra), come farebbe un altro programma.
        pub fn crea(&self, chiave: &str) {
            let mut mappa = self.chiavi.lock().unwrap_or_else(|e| e.into_inner());
            let chiave = norma(chiave);
            let mut fin_qui = String::new();
            for pezzo in chiave.split('\\') {
                if !fin_qui.is_empty() {
                    fin_qui.push('\\');
                }
                fin_qui.push_str(pezzo);
                mappa.entry(fin_qui.clone()).or_default();
            }
        }
    }

    impl Registro for RegistroFinto {
        fn esiste(&self, chiave: &str) -> bool {
            self.chiavi.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&norma(chiave))
        }

        fn leggi(&self, chiave: &str) -> io::Result<String> {
            let mappa = self.chiavi.lock().unwrap_or_else(|e| e.into_inner());
            let valori = mappa.get(&norma(chiave)).ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
            valori.get("").cloned().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
        }

        fn scrivi(&self, chiave: &str, nome: Option<&str>, valore: &str) -> io::Result<()> {
            self.crea(chiave);
            let mut mappa = self.chiavi.lock().unwrap_or_else(|e| e.into_inner());
            mappa.entry(norma(chiave)).or_default().insert(nome.unwrap_or("").to_lowercase(), valore.to_string());
            Ok(())
        }

        fn cancella(&self, chiave: &str) -> io::Result<()> {
            let mut mappa = self.chiavi.lock().unwrap_or_else(|e| e.into_inner());
            let chiave = norma(chiave);
            if !mappa.contains_key(&chiave) {
                return Err(io::Error::from(io::ErrorKind::NotFound));
            }
            let figli = format!("{chiave}\\");
            if mappa.keys().any(|k| k.starts_with(&figli)) {
                return Err(io::Error::from(io::ErrorKind::PermissionDenied));
            }
            mappa.remove(&chiave);
            Ok(())
        }
    }
}

#[cfg(test)]
mod prove;
