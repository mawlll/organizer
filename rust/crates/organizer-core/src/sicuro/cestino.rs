// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Il Cestino: mai cancellazione definitiva. Ogni giro di cestino diventa un registro «cestino»
//! da cui la scheda Registro rimette i file dove erano.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{assoluto, nome_libero, percorso_storto, rinomina_esclusiva, sposta_file, tra_dischi};
use crate::ambiente;
use crate::base::testo;
use crate::lingua::{t, tf};

thread_local! {
    /// Le voci del giro di cestino in corso in questo thread (None = nessun giro).
    static GIRO: RefCell<Option<Vec<Value>>> = const { RefCell::new(None) };
}

/// True se il file sta su un disco dove Windows non ha il Cestino (rete, chiavette,
/// schede): li' "cestinare" vorrebbe dire cancellare per sempre. Nel dubbio True.
pub fn senza_cestino(percorso: &Path) -> bool {
    senza_cestino_esito(percorso).unwrap_or(true)
}

fn senza_cestino_esito(percorso: &Path) -> io::Result<bool> {
    if let Some(finto) = crate::innesto!("sicuro.senza_cestino", bool) {
        return Ok(finto);
    }
    if !ambiente::windows() {
        return Ok(false); // su Linux il Cestino si rifiuta da solo
    }
    #[cfg(windows)]
    {
        let Some(radice) = super::sistema::radice_volume(&assoluto(percorso)) else {
            return Ok(true); // non si sa: meglio non cancellare
        };
        let tipo = crate::innesto!("sicuro.GetDriveTypeW", u32).unwrap_or_else(|| super::sistema::tipo_disco(&radice));
        if tipo != 3 {
            // 3 = DRIVE_FIXED
            return Ok(true);
        }
        let Some(volume) = super::sistema::nome_volume(&radice) else {
            return Ok(false); // disco "subst" e simili: resta l'avviso di Windows
        };
        cestino_spento_o_piccolo(percorso, &volume)
    }
    #[cfg(not(windows))]
    {
        let _ = percorso;
        Ok(false)
    }
}

/// Il GUID dentro il nome del volume (`\\?\Volume{...}\` -> `{...}`).
pub(crate) fn guid_volume(volume: &str) -> String {
    match (volume.find('{'), volume.rfind('}')) {
        (Some(i), Some(j)) if i <= j => volume.get(i..=j).unwrap_or("").to_string(),
        _ => String::new(),
    }
}

/// Impostazioni del Cestino di quel disco (solo lettura): spento, o troppo piccolo per
/// quello che si vuole cestinare. Nei collaudi (`ORGANIZER_CESTINO_PROVA`) il registro di Windows
/// non si legge: il cestino e' una cartella di prova.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn cestino_spento_o_piccolo(percorso: &Path, volume: &str) -> io::Result<bool> {
    let valori: Option<HashMap<String, u64>> = match crate::innesto!("sicuro.bitbucket", Option<HashMap<String, u64>>) {
        Some(finti) => finti,
        None if ambiente::variabile_piena("ORGANIZER_CESTINO_PROVA").is_some() => None,
        None => leggi_bitbucket(&guid_volume(volume)),
    };
    let Some(valori) = valori else {
        return Ok(false); // mai cambiate: Cestino acceso
    };
    if valori.get("NukeOnDelete").is_some_and(|v| *v != 0) {
        return Ok(true);
    }
    let Some(massimo) = valori.get("MaxCapacity") else {
        return Ok(false);
    };
    let byte: u64 = if percorso.is_dir() {
        super::tutti(percorso, true, None)
            .filter_map(|f| fs::metadata(f).ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .fold(0u64, u64::saturating_add)
    } else {
        fs::metadata(percorso)?.len()
    };
    Ok(byte > massimo.saturating_mul(1024 * 1024))
}

#[cfg(windows)]
fn leggi_bitbucket(guid: &str) -> Option<HashMap<String, u64>> {
    super::sistema::valori_bitbucket(guid)
}

#[cfg(not(windows))]
fn leggi_bitbucket(_guid: &str) -> Option<HashMap<String, u64>> {
    None
}

/// Manda al Cestino di Windows; un percorso troppo lungo passa dal suo nome corto.
#[cfg(windows)]
fn cestino_windows(percorso: &str) -> io::Result<()> {
    let mut percorso = percorso.to_string();
    if percorso.encode_utf16().count() >= 259 {
        // la funzione di Windows vuole il nome corto
        let lungo = match percorso.strip_prefix(r"\\") {
            Some(resto) => format!(r"\\?\UNC\{resto}"),
            None => format!(r"\\?\{percorso}"),
        };
        if let Some(corto) = super::sistema::nome_corto(&lungo) {
            percorso = corto.replacen(r"\\?\UNC", r"\", 1);
            if let Some(resto) = percorso.strip_prefix(r"\\?\") {
                percorso = resto.to_string();
            }
        }
        if percorso.encode_utf16().count() >= 259 {
            return Err(io::Error::other(t("percorso troppo lungo per il Cestino")));
        }
    }
    super::sistema::sh_cestino(&percorso).map_err(|r| io::Error::other(tf("cestino rifiutato (codice {0})", &[&r])))
}

/// Un giro di cestino: tutto cio' che va al Cestino finche' la guardia vive finisce in UN
/// registro «cestino» (scritto quando la guardia muore, anche dopo un errore). Dalla scheda
/// Registro lo si rimette dove era. Giri annidati = un giro solo. Vale per il thread che la crea.
pub struct GiroCestino {
    esterno: bool,
    descrizione: String,
    _solo_questo_thread: PhantomData<*const ()>,
}

impl GiroCestino {
    pub fn nuovo(descrizione: &str) -> Self {
        let esterno = GIRO.with(|g| {
            let mut g = g.borrow_mut();
            if g.is_some() {
                true
            } else {
                *g = Some(Vec::new());
                false
            }
        });
        GiroCestino { esterno, descrizione: descrizione.to_string(), _solo_questo_thread: PhantomData }
    }
}

impl Drop for GiroCestino {
    fn drop(&mut self) {
        if self.esterno {
            return;
        }
        let voci = GIRO.with(|g| g.borrow_mut().take()).unwrap_or_default();
        if !voci.is_empty() {
            // il registro e' una comodita': i file sono gia' al sicuro
            let _ = scrivi_registro_cestino(&voci, &self.descrizione);
        }
    }
}

/// `with giro_cestino(descrizione): ...` di Python: esegue `lavoro` dentro un giro di cestino.
pub fn giro_cestino<T>(descrizione: &str, lavoro: impl FnOnce() -> T) -> T {
    let _giro = GiroCestino::nuovo(descrizione);
    lavoro()
}

fn giro_attivo() -> bool {
    GIRO.with(|g| g.borrow().is_some())
}

/// Scrive il registro «cestino» di un giro (`voci` = `[percorso, byte, e_cartella, dove, ora]`).
pub fn scrivi_registro_cestino(voci: &[Value], descrizione: &str) -> io::Result<PathBuf> {
    let descrizione = if descrizione.is_empty() { tf("{0} elementi", &[&voci.len()]) } else { descrizione.to_string() };
    let d = json!({
        "quando": super::registro::adesso("%Y-%m-%d %H:%M:%S"),
        "tipo": "cestino",
        "descrizione": descrizione,
        "annullato": false,
        "voci": voci,
    });
    super::registro::scrivi_nuovo("cestino", &d)
}

/// Sposta file o cartella nel Cestino. Mai la cancellazione definitiva sui file dell'utente.
/// `ORGANIZER_CESTINO_PROVA=<cartella>`: i collaudi spostano li' invece che nel Cestino vero.
/// `ripristinabile = false`: non va nel registro (il file e' stato sostituito sullo stesso percorso).
pub fn cestino(percorso: &Path, ripristinabile: bool) -> io::Result<()> {
    if percorso_storto(percorso) {
        return Err(io::Error::other(tf(
            "nome con punto o spazio in fondo, Windows lo confonderebbe con un altro: {0}",
            &[&percorso.display()],
        )));
    }
    let Ok(md) = fs::metadata(percorso) else {
        return Err(io::Error::new(io::ErrorKind::NotFound, testo(percorso)));
    };
    let registra = ripristinabile && giro_attivo();
    let mut voce: Option<Vec<Value>> = if registra {
        let byte: i64 = if md.is_dir() { -1 } else { i64::try_from(md.len()).unwrap_or(i64::MAX) };
        Some(vec![json!(testo(&assoluto(percorso))), json!(byte), json!(md.is_dir()), json!("")])
    } else {
        None
    };
    cestino_interno(percorso, voce.as_mut())?;
    if let Some(mut v) = voce {
        // ora del cestino: al ripristino si sceglie la voce giusta
        v.push(json!(super::registro::ora_secondi()));
        GIRO.with(|g| {
            if let Some(l) = g.borrow_mut().as_mut() {
                l.push(Value::Array(v));
            }
        });
    }
    Ok(())
}

fn metti_dove(voce: Option<&mut Vec<Value>>, dove: &str) {
    if let Some(v) = voce
        && let Some(x) = v.get_mut(3)
    {
        *x = json!(dove);
    }
}

fn cestino_interno(p: &Path, voce: Option<&mut Vec<Value>>) -> io::Result<()> {
    if senza_cestino_esito(p)? {
        return Err(io::Error::other(t(
            "qui il Cestino non c'è (rete, chiavetta, Cestino spento o troppo piccolo): non cancello niente",
        )));
    }
    if let Some(prova) = ambiente::variabile_piena("ORGANIZER_CESTINO_PROVA") {
        let prova = PathBuf::from(prova);
        fs::create_dir_all(&prova)?;
        let dove = nome_libero(&prova.join(p.file_name().unwrap_or_default()), None);
        // shutil.move: prima la rinomina, fra dischi diversi la copia
        match rinomina_esclusiva(p, &dove) {
            Ok(()) => {}
            Err(e) if tra_dischi(&e) && !p.is_dir() => sposta_file(p, &dove, false)?,
            Err(e) => return Err(e),
        }
        metti_dove(voce, &testo(&dove));
        return Ok(());
    }
    // abspath e non canonicalize: un collegamento va al Cestino lui, non il file a cui punta
    let assoluto = assoluto(p);
    #[cfg(windows)]
    {
        let _ = &voce;
        cestino_windows(&testo(&assoluto))
    }
    #[cfg(target_os = "macos")]
    {
        // si annota dove e' finito il file, cosi' il ripristino lo rimette a posto anche se il
        // Finder l'ha rinominato
        let dove = super::sistema::cestino_mac(&assoluto)
            .map_err(|codice| io::Error::other(tf("cestino rifiutato (codice {0})", &[&codice])))?;
        if let Some(d) = dove {
            metti_dove(voce, &d);
        }
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = &voce;
        trash::delete(&assoluto).map_err(|e| io::Error::other(e.to_string()))
    }
    #[cfg(not(any(windows, unix)))]
    {
        let _ = (&voce, &assoluto);
        Err(io::Error::other(t("cestino non disponibile: manca send2trash")))
    }
}
