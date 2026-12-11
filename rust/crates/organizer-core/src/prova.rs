// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! L'attrezzo dei collaudi: la classe `Base` dei collaudi Python (tests/test_core.py).
//!
//! Tutto in una cartella temporanea: il «cestino» e' una cartella di prova
//! (`ORGANIZER_CESTINO_PROVA`), il registro pure (`ORGANIZER_DATI`), la lingua e' l'italiano, la
//! rete e' vietata. Niente tocca file veri, il Cestino vero o le impostazioni di chi collauda.
//!
//! Ambiente e lingua sono del processo intero: `Prova::nuova()` tiene un lucchetto finche' vive,
//! cosi' i collaudi che la usano girano uno alla volta. OGNI collaudo che tocca file, variabili,
//! lingua o testi tradotti comincia con `let p = Prova::nuova();`.

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use crate::ambiente::{self, Sistema};
use crate::lingua;

static LUCCHETTO: Mutex<()> = Mutex::new(());

pub struct Prova {
    /// La cartella temporanea del collaudo (`self.t`).
    pub t: PathBuf,
    /// La cartella che fa da cestino (`self.cestino`): esiste solo dopo il primo file buttato.
    pub cestino: PathBuf,
    /// La cartella dei dati di Organizer (`_dati`).
    pub dati: PathBuf,
    /// La cartella di lavoro, gia' creata (`self.d`).
    pub d: PathBuf,
    _tmp: tempfile::TempDir,
    _lucchetto: MutexGuard<'static, ()>,
}

impl Prova {
    #[allow(clippy::panic)]
    pub fn nuova() -> Self {
        let lucchetto = LUCCHETTO.lock().unwrap_or_else(|e| e.into_inner());
        ambiente::azzera();
        let tmp = match tempfile::tempdir() {
            Ok(t) => t,
            Err(e) => panic!("cartella temporanea del collaudo: {e}"),
        };
        // percorso vero (su macOS /var e' un collegamento a /private/var), senza il prefisso \\?\ di Windows
        let t = pulisci(std::fs::canonicalize(tmp.path()).unwrap_or_else(|_| tmp.path().to_path_buf()));
        let cestino = t.join("_cestino");
        let dati = t.join("_dati");
        let d = t.join("lavoro");
        if let Err(e) = std::fs::create_dir_all(&d) {
            panic!("cartella di lavoro del collaudo: {e}");
        }
        ambiente::forza_variabile("ORGANIZER_CESTINO_PROVA", Some(&cestino.to_string_lossy()));
        ambiente::forza_variabile("ORGANIZER_DATI", Some(&dati.to_string_lossy()));
        ambiente::forza_variabile("ORGANIZER_LINGUA", Some("it"));
        ambiente::forza_variabile("ORGANIZER_SENZA_RETE", Some("1"));
        lingua::imposta(Some("it"));
        Prova { t, cestino, dati, d, _tmp: tmp, _lucchetto: lucchetto }
    }

    /// Scrive un file di testo dentro la cartella di lavoro (`self.file(rel, testo)`); crea le cartelle.
    pub fn file(&self, rel: &str, testo: &str) -> PathBuf {
        self.file_byte(rel, testo.as_bytes())
    }

    /// Come [`file`](Self::file) con dei byte.
    #[allow(clippy::panic)]
    pub fn file_byte(&self, rel: &str, dati: &[u8]) -> PathBuf {
        let p = self.d.join(rel);
        if let Some(sopra) = p.parent()
            && let Err(e) = std::fs::create_dir_all(sopra)
        {
            panic!("{}: {e}", sopra.display());
        }
        if let Err(e) = std::fs::write(&p, dati) {
            panic!("{}: {e}", p.display());
        }
        p
    }

    /// I nomi dei file (non delle cartelle) in `cartella`, in ordine (`self.nomi()`);
    /// `None` = la cartella di lavoro.
    pub fn nomi(&self, cartella: Option<&Path>) -> Vec<String> {
        let mut nomi: Vec<String> = std::fs::read_dir(cartella.unwrap_or(&self.d))
            .map(|voci| {
                voci.flatten()
                    .filter(|v| v.path().is_file())
                    .map(|v| v.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        nomi.sort();
        nomi
    }

    /// Forza una variabile d'ambiente per questo collaudo (`patch.dict(os.environ, ...)`);
    /// `None` = come se non ci fosse.
    pub fn ambiente(&self, nome: &str, valore: Option<&str>) {
        ambiente::forza_variabile(nome, valore);
    }

    /// Fa credere al codice di girare su un altro sistema (`patch.object(sys, "platform", ...)`).
    pub fn sistema(&self, s: Sistema) {
        ambiente::forza_sistema(Some(s));
    }

    /// Cambia la cartella di casa (`patch.object(Path, "home", ...)`).
    pub fn casa(&self, p: &Path) {
        ambiente::forza_casa(Some(p));
    }

    /// Mette un pezzo finto al posto di uno vero (`mock.patch`): il codice lo chiede con `innesto!`.
    pub fn innesta<T: Any + Send + Sync>(&self, nome: &str, valore: T) {
        ambiente::innesti::metti(nome, valore);
    }

    /// Toglie un pezzo finto.
    pub fn togli_innesto(&self, nome: &str) {
        ambiente::innesti::togli(nome);
    }

    /// Cambia la lingua dell'interfaccia per questo collaudo.
    pub fn lingua(&self, codice: &str) {
        ambiente::forza_variabile("ORGANIZER_LINGUA", Some(codice));
        lingua::imposta(Some(codice));
    }
}

impl Drop for Prova {
    fn drop(&mut self) {
        ambiente::azzera();
        lingua::azzera();
    }
}

/// Collegamento a una cartella per i collaudi: giunzione su Windows (non chiede permessi),
/// symlink altrove. False se il sistema non lo permette (il collaudo allora si salta).
pub fn giunzione(link: &Path, bersaglio: &Path) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(bersaglio)
            .output()
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(bersaglio, link).is_ok()
    }
}

/// Toglie un collegamento fatto da [`giunzione`] senza toccare la cartella a cui punta.
pub fn togli_giunzione(link: &Path) {
    if std::fs::remove_dir(link).is_err() {
        let _ = std::fs::remove_file(link);
    }
}

/// Toglie il prefisso `\\?\` che `canonicalize` mette su Windows.
fn pulisci(p: PathBuf) -> PathBuf {
    let testo = p.to_string_lossy();
    match testo.strip_prefix(r"\\?\") {
        Some(resto) if !resto.starts_with("UNC\\") => PathBuf::from(resto.to_string()),
        _ => p,
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn cartelle_di_prova_e_ambiente() {
        let p = Prova::nuova();
        assert!(p.d.is_dir());
        assert_eq!(ambiente::cartella_dati(), p.dati);
        assert!(p.dati.join("registro").is_dir());
        assert!(ambiente::senza_rete());
        assert_eq!(lingua::attuale(), "it");
        let f = p.file("sotto/a.txt", "x");
        assert!(f.is_file());
        p.file("b.txt", "y");
        assert_eq!(p.nomi(None), vec!["b.txt"]);
        assert_eq!(p.nomi(Some(&p.d.join("sotto"))), vec!["a.txt"]);
    }

    #[test]
    fn le_forzature_finiscono_col_collaudo() {
        {
            let p = Prova::nuova();
            p.ambiente("ORGANIZER_PROVA_X", Some("1"));
            p.sistema(Sistema::Mac);
            p.innesta("prova.numero", 7_i32);
            assert_eq!(ambiente::variabile("ORGANIZER_PROVA_X").as_deref(), Some("1"));
            assert!(ambiente::mac());
            assert_eq!(crate::innesto!("prova.numero", i32), Some(7));
        }
        let _p = Prova::nuova();
        assert_eq!(ambiente::variabile("ORGANIZER_PROVA_X"), None);
        assert_eq!(ambiente::sistema(), Sistema::VERO);
        assert_eq!(crate::innesto!("prova.numero", i32), None);
    }
}
