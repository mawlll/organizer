// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! L'ambiente in cui gira il programma: sistema operativo, variabili, cartella di casa e dei dati.
//!
//! Regola: il codice legge variabili, sistema e casa SOLO da qui (mai `std::env` direttamente).
//! Cosi' i collaudi li forzano senza toccare il processo (`prova::Prova`), e gli «innesti»
//! sostituiscono un pezzo vero (un comando esterno, la rete, un controllo del disco) con uno finto:
//! sono il `mock.patch` della versione Python.
#![allow(clippy::disallowed_methods)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// I tre sistemi su cui gira Organizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sistema {
    Windows,
    Linux,
    Mac,
}

impl Sistema {
    /// Il sistema per cui e' compilato il programma.
    pub const VERO: Sistema = if cfg!(windows) {
        Sistema::Windows
    } else if cfg!(target_os = "macos") {
        Sistema::Mac
    } else {
        Sistema::Linux
    };
}

#[derive(Default)]
struct Forzature {
    variabili: HashMap<String, Option<String>>,
    sistema: Option<Sistema>,
    casa: Option<PathBuf>,
}

static FORZATURE: LazyLock<RwLock<Forzature>> = LazyLock::new(|| RwLock::new(Forzature::default()));

fn leggi() -> RwLockReadGuard<'static, Forzature> {
    FORZATURE.read().unwrap_or_else(|e| e.into_inner())
}

fn scrivi() -> RwLockWriteGuard<'static, Forzature> {
    FORZATURE.write().unwrap_or_else(|e| e.into_inner())
}

/// Il sistema su cui si lavora (nei collaudi puo' essere forzato: e' il `patch(sys.platform)` di Python).
/// Le chiamate al sistema restano dietro `#[cfg(...)]`: questo sceglie solo i rami di logica.
pub fn sistema() -> Sistema {
    leggi().sistema.unwrap_or(Sistema::VERO)
}

pub fn windows() -> bool {
    sistema() == Sistema::Windows
}

pub fn mac() -> bool {
    sistema() == Sistema::Mac
}

pub fn linux() -> bool {
    sistema() == Sistema::Linux
}

/// Una variabile d'ambiente, com'e' (`os.environ.get(nome)`): `Some("")` se c'e' ma e' vuota.
pub fn variabile(nome: &str) -> Option<String> {
    if let Some(forzata) = leggi().variabili.get(nome) {
        return forzata.clone();
    }
    std::env::var_os(nome).map(|v| v.to_string_lossy().into_owned())
}

/// Una variabile d'ambiente solo se ha un valore (`os.environ.get(nome) or ...`).
pub fn variabile_piena(nome: &str) -> Option<String> {
    variabile(nome).filter(|v| !v.is_empty())
}

/// La cartella di casa (`Path.home()`).
pub fn casa() -> PathBuf {
    if let Some(p) = leggi().casa.clone() {
        return p;
    }
    let nome = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    if let Some(v) = variabile_piena(nome) {
        return PathBuf::from(v);
    }
    std::env::home_dir().unwrap_or_else(|| PathBuf::from("."))
}

/// La versione portatile: la cartella dei dati accanto all'eseguibile (`usa_cartella_portatile`).
static PORTATILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Versione portatile: da qui in poi i dati stanno in `cartella` (di solito `data` accanto
/// all'exe). Si prova a crearla e a scriverci: se non si puo' (chiavetta protetta, cartella di
/// sola lettura) si resta sulla cartella dell'utente e si restituisce false.
pub fn usa_cartella_portatile(cartella: &Path) -> bool {
    let prova = cartella.join(".scrivibile");
    let ok = std::fs::create_dir_all(cartella).is_ok() && std::fs::write(&prova, b"ok").is_ok();
    let _ = std::fs::remove_file(&prova);
    ok && PORTATILE.set(cartella.to_path_buf()).is_ok()
}

/// True se gira la versione portatile con la sua cartella dei dati.
pub fn portatile() -> bool {
    PORTATILE.get().is_some()
}

/// La cartella dei dati di Organizer (registro, impostazioni); la crea con dentro `registro`.
/// `ORGANIZER_DATI` la sposta (collaudi, copie portatili).
/// Windows `%LOCALAPPDATA%\organizer`, Linux `~/.local/share/organizer`,
/// macOS `~/Library/Application Support/organizer`.
pub fn cartella_dati() -> PathBuf {
    let p = match variabile_piena("ORGANIZER_DATI") {
        Some(base) => PathBuf::from(base),
        None if PORTATILE.get().is_some() => PORTATILE.get().cloned().unwrap_or_default(),
        None => {
            let radice = match sistema() {
                Sistema::Mac => casa().join("Library").join("Application Support"),
                Sistema::Windows => variabile_piena("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(casa),
                Sistema::Linux => variabile_piena("XDG_DATA_HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| casa().join(".local").join("share")),
            };
            radice.join("organizer")
        }
    };
    migra_nomi(&p);
    // se non si riesce a crearla lo dira' chi ci scrive, con il suo errore
    let _ = std::fs::create_dir_all(p.join("history"));
    p
}

/// Fino alla 0.13 i file dei dati avevano nomi italiani; da ora sono inglesi (il programma e' per
/// tutti). Chi aggiorna non perde niente: il file vecchio si rinomina, solo se il nuovo non c'e'.
pub fn migra_nomi(cartella: &Path) {
    for (vecchio, nuovo) in [
        ("impostazioni.json", "settings.json"),
        ("impostazioni.rotto", "settings.broken"),
        ("programmi_linux.json", "programs_linux.json"),
        ("registro", "history"),
        ("pianificazioni.json", "schedules.json"),
        ("foto_cache.json", "photo_cache.json"),
        ("anteprime", "previews"),
        ("ffmpeg/stato.json", "ffmpeg/state.json"),
    ] {
        let (v, n) = (cartella.join(vecchio), cartella.join(nuovo));
        if v.exists() && !n.exists() {
            let _ = std::fs::rename(&v, &n);
        }
    }
    // un file per cartella osservata: osserva_<impronta>.json diventa watch_<impronta>.json
    if let Ok(voci) = std::fs::read_dir(cartella) {
        for voce in voci.flatten() {
            let nome = voce.file_name().to_string_lossy().into_owned();
            if let Some(resto) = nome.strip_prefix("osserva_") {
                let n = cartella.join(format!("watch_{resto}"));
                if !n.exists() {
                    let _ = std::fs::rename(voce.path(), n);
                }
            }
        }
    }
}

/// True se la rete e' vietata (`ORGANIZER_SENZA_RETE` con un valore): collaudi e compilazione.
pub fn senza_rete() -> bool {
    variabile_piena("ORGANIZER_SENZA_RETE").is_some()
}

// --- forzature (collaudi) ---------------------------------------------------------------------

/// Forza una variabile: `Some(valore)` la imposta, `None` la fa risultare assente.
pub fn forza_variabile(nome: &str, valore: Option<&str>) {
    scrivi().variabili.insert(nome.to_string(), valore.map(str::to_string));
}

/// Toglie la forzatura di una variabile: torna a valere quella vera del processo.
pub fn libera_variabile(nome: &str) {
    scrivi().variabili.remove(nome);
}

pub fn forza_sistema(s: Option<Sistema>) {
    scrivi().sistema = s;
}

pub fn forza_casa(p: Option<&Path>) {
    scrivi().casa = p.map(Path::to_path_buf);
}

/// Toglie tutte le forzature e tutti gli innesti.
pub fn azzera() {
    *scrivi() = Forzature::default();
    innesti::azzera();
}

/// Pezzi finti al posto di quelli veri, per nome. Li mette `prova::Prova::innesta`; il codice li
/// chiede con la macro [`innesto!`](crate::innesto), che fuori dai collaudi non costa niente.
pub mod innesti {
    use std::any::Any;
    use std::collections::HashMap;
    use std::sync::{Arc, LazyLock, RwLock};

    type Valore = Arc<dyn Any + Send + Sync>;
    static INNESTI: LazyLock<RwLock<HashMap<String, Valore>>> = LazyLock::new(|| RwLock::new(HashMap::new()));

    pub fn metti<T: Any + Send + Sync>(nome: &str, valore: T) {
        INNESTI.write().unwrap_or_else(|e| e.into_inner()).insert(nome.to_string(), Arc::new(valore));
    }

    /// Il valore innestato con quel nome, se c'e' ed e' del tipo chiesto.
    pub fn prendi<T: Any + Clone>(nome: &str) -> Option<T> {
        let mappa = INNESTI.read().unwrap_or_else(|e| e.into_inner());
        mappa.get(nome).and_then(|v| v.downcast_ref::<T>()).cloned()
    }

    pub fn togli(nome: &str) {
        INNESTI.write().unwrap_or_else(|e| e.into_inner()).remove(nome);
    }

    pub fn azzera() {
        INNESTI.write().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// `innesto!("modulo.nome", Tipo)` = `Some(valore)` se un collaudo ha innestato un pezzo finto con
/// quel nome, altrimenti `None`. Nel programma vero (senza `test` ne' il feature `prova`) e' sempre
/// `None` e non costa niente.
///
/// ```ignore
/// pub fn stesso_disco(a: &Path, b: &Path) -> bool {
///     if let Some(finto) = innesto!("sicuro.stesso_disco", bool) {
///         return finto;
///     }
///     ...
/// }
/// ```
#[macro_export]
macro_rules! innesto {
    ($nome:expr, $tipo:ty) => {{
        #[cfg(any(test, feature = "prova"))]
        {
            $crate::ambiente::innesti::prendi::<$tipo>($nome)
        }
        #[cfg(not(any(test, feature = "prova")))]
        {
            None::<$tipo>
        }
    }};
}

#[cfg(test)]
mod prove_nomi {
    use super::*;
    use crate::prova::Prova;

    #[test]
    fn i_file_con_il_nome_italiano_diventano_inglesi_senza_perdere_niente() {
        let p = Prova::nuova();
        let d = p.d.join("dati_vecchi");
        std::fs::create_dir_all(d.join("registro")).unwrap();
        std::fs::write(d.join("registro").join("giro.json"), "r").unwrap();
        std::fs::write(d.join("impostazioni.json"), "{\"lingua\":\"it\"}").unwrap();
        std::fs::write(d.join("programmi_linux.json"), "p").unwrap();
        migra_nomi(&d);
        assert_eq!(std::fs::read_to_string(d.join("settings.json")).unwrap(), "{\"lingua\":\"it\"}");
        assert!(d.join("history").join("giro.json").is_file());
        assert!(d.join("programs_linux.json").is_file());
        assert!(!d.join("impostazioni.json").exists() && !d.join("registro").exists());
        // un file nuovo gia' presente non si sovrascrive mai
        std::fs::write(d.join("impostazioni.json"), "vecchio").unwrap();
        migra_nomi(&d);
        assert_eq!(std::fs::read_to_string(d.join("settings.json")).unwrap(), "{\"lingua\":\"it\"}");
        assert!(d.join("impostazioni.json").exists());
    }
}
