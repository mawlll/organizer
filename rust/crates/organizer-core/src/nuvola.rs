// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! File «solo cloud»: OneDrive «file su richiesta», iCloud Drive, segnaposto di Dropbox e Google
//! Drive. Sul disco c'e' solo il nome, la dimensione e la data: leggerne il contenuto lo SCARICA
//! (a volte gigabyte, a volte su una linea a consumo), quindi dove il programma legge il
//! contenuto (impronte, integrita', anteprime, EXIF, tag audio, copertine, archivi...) un file
//! solo cloud si salta e si conta. Dove servono solo nome, dimensione e data (Analisi, Spazio,
//! Rinomina, Sposta, Pulizia) non cambia niente: `symlink_metadata` non scarica.
//!
//! Il filtro sta nei punti BASSI che aprono davvero il file ([`permetti_lettura`]): cosi' nessun
//! percorso, nemmeno uno dimenticato in un elenco, puo' scaricare per sbaglio. Il conteggio dei
//! saltati e' per filo (il nucleo non apre fili suoi): chi lancia un lavoro in un filo lo azzera
//! con [`azzera_saltati`], lo esegue, e legge [`saltati`] nello stesso filo. Ogni file conta una
//! volta sola anche se lo si incontra piu' volte.
//!
//! - Windows: attributi `RECALL_ON_DATA_ACCESS`, `RECALL_ON_OPEN`, `OFFLINE`.
//! - macOS: flag `SF_DATALESS` e segnaposto `.<nome>.icloud` (il file nascosto che rappresenta `<nome>`).
//! - Linux: nessuno (i placeholder dei client FUSE non hanno un attributo comune).
//!
//! L'impostazione generale `salta_cloud` (si'/no, di fabbrica si') la spegne: allora si legge tutto.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Innesto dei collaudi (`nuvola.solo_cloud`): i percorsi che devono risultare solo cloud.
pub type PercorsiFinti = Vec<PathBuf>;

#[cfg(windows)]
const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
#[cfg(windows)]
const RECALL_ON_OPEN: u32 = 0x0004_0000;
#[cfg(windows)]
const OFFLINE: u32 = 0x0000_1000;
#[cfg(target_os = "macos")]
const SF_DATALESS: u32 = 0x4000_0000;

/// Il file descritto da questi metadati e' solo cloud (contenuto non sul disco)?
#[allow(unused_variables)]
pub fn solo_cloud(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & (RECALL_ON_DATA_ACCESS | RECALL_ON_OPEN | OFFLINE) != 0
    }
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        meta.st_flags() & SF_DATALESS != 0
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        false
    }
}

/// `.foto.jpg.icloud`: il segnaposto che iCloud Drive lascia al posto di `foto.jpg`.
pub fn segnaposto_icloud(nome: &str) -> bool {
    nome.len() > ".x.icloud".len() - 1 && nome.starts_with('.') && nome.ends_with(".icloud")
}

/// Il file ha l'aria di un segnaposto iCloud (solo su macOS: altrove un nome cosi' e' un nome).
fn segnaposto(p: &Path) -> bool {
    cfg!(target_os = "macos") && p.file_name().is_some_and(|n| segnaposto_icloud(&n.to_string_lossy()))
}

/// Il file in questo percorso e' solo cloud? Non segue i collegamenti e non scarica niente.
/// Un percorso che non si legge (sparito, permessi) non e' solo cloud: ci pensera' chi lo apre.
pub fn solo_cloud_percorso(p: &Path) -> bool {
    if let Some(finti) = crate::innesto!("nuvola.solo_cloud", PercorsiFinti) {
        return finti.iter().any(|f| f == p);
    }
    segnaposto(p) || fs::symlink_metadata(p).is_ok_and(|m| solo_cloud(&m))
}

/// Si saltano i file solo cloud? Impostazione generale `salta_cloud` (di fabbrica si');
/// senza il modulo delle impostazioni, sempre si'.
pub fn saltare() -> bool {
    if let Some(finto) = crate::innesto!("nuvola.saltare", bool) {
        return finto;
    }
    #[cfg(feature = "impostazioni")]
    {
        crate::impostazioni::generale_si_no("salta_cloud")
    }
    #[cfg(not(feature = "impostazioni"))]
    {
        true
    }
}

thread_local! {
    static SALTATI: RefCell<BTreeSet<PathBuf>> = const { RefCell::new(BTreeSet::new()) };
}

/// Riparte da zero col conteggio dei saltati di questo filo.
pub fn azzera_saltati() {
    SALTATI.with(|s| s.borrow_mut().clear());
}

/// Quanti file solo cloud sono stati saltati in questo filo dall'ultimo [`azzera_saltati`].
pub fn saltati() -> usize {
    SALTATI.with(|s| s.borrow().len())
}

/// Va saltato (non letto)? Se si', lo conta. Prima si guarda il file (poco costoso) e solo se e'
/// solo cloud si legge l'impostazione, che sta su disco.
pub fn da_saltare(p: &Path) -> bool {
    if !solo_cloud_percorso(p) || !saltare() {
        return false;
    }
    SALTATI.with(|s| s.borrow_mut().insert(p.to_path_buf()));
    true
}

/// Da chiamare PRIMA di aprire un file per leggerne il contenuto: `Err` se e' solo cloud e va
/// saltato (e lo ha contato). Chi apre il file propaga l'errore come per un file che non si
/// apre: nei punti dove un file illeggibile non e' mai «rotto» ne' «uguale», e' la scelta giusta.
pub fn permetti_lettura(p: &Path) -> io::Result<()> {
    if da_saltare(p) { Err(io::Error::from(io::ErrorKind::Unsupported)) } else { Ok(()) }
}

/// Toglie dall'elenco i file da saltare (li conta); per chi decide a monte quali file entrano.
pub fn senza_cloud(lista: Vec<PathBuf>) -> Vec<PathBuf> {
    lista.into_iter().filter(|p| !da_saltare(p)).collect()
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::prova::Prova;

    #[test]
    fn file_normale_non_e_solo_cloud() {
        let p = Prova::nuova();
        let f = p.file("a.txt", "ciao");
        assert!(!solo_cloud_percorso(&f));
        assert!(!solo_cloud(&fs::symlink_metadata(&f).unwrap()));
        assert!(!da_saltare(&f));
        assert!(permetti_lettura(&f).is_ok());
        assert!(!solo_cloud_percorso(&p.d.join("non_esiste.txt")));
    }

    #[cfg(windows)]
    #[test]
    fn attributi_di_windows_di_un_file_normale() {
        use std::os::windows::fs::MetadataExt;
        let p = Prova::nuova();
        let f = p.file("a.txt", "ciao");
        let a = fs::metadata(&f).unwrap().file_attributes();
        assert_eq!(a & (RECALL_ON_DATA_ACCESS | RECALL_ON_OPEN | OFFLINE), 0);
    }

    #[test]
    fn segnaposto_di_icloud() {
        assert!(segnaposto_icloud(".foto.jpg.icloud"));
        assert!(segnaposto_icloud(".a.icloud"));
        assert!(!segnaposto_icloud("foto.jpg.icloud")); // non nascosto
        assert!(!segnaposto_icloud(".icloud"));
        assert!(!segnaposto_icloud(".foto.jpg"));
    }

    #[test]
    fn innesto_conta_e_si_spegne_con_l_impostazione() {
        let p = Prova::nuova();
        let f = p.file("a.txt", "ciao");
        let g = p.file("b.txt", "ciao");
        p.innesta("nuvola.solo_cloud", vec![f.clone()]);
        azzera_saltati();
        assert!(da_saltare(&f));
        assert!(da_saltare(&f)); // lo stesso file conta una volta sola
        assert!(!da_saltare(&g));
        assert!(permetti_lettura(&f).is_err());
        assert!(permetti_lettura(&g).is_ok());
        assert_eq!(saltati(), 1);
        assert_eq!(senza_cloud(vec![f.clone(), g.clone()]), vec![g.clone()]);
        azzera_saltati();
        assert_eq!(saltati(), 0);
        // impostazione spenta: si legge tutto
        p.innesta("nuvola.saltare", false);
        assert!(!da_saltare(&f));
        assert_eq!(saltati(), 0);
    }

    #[cfg(feature = "impostazioni")]
    #[test]
    fn impostazione_generale_di_fabbrica_e_spenta_a_mano() {
        let p = Prova::nuova();
        let f = p.file("a.txt", "ciao");
        p.innesta("nuvola.solo_cloud", vec![f.clone()]);
        assert!(saltare());
        crate::impostazioni::metti_generale("salta_cloud", serde_json::Value::Bool(false)).unwrap();
        assert!(!saltare());
        azzera_saltati();
        assert!(!da_saltare(&f));
        assert_eq!(saltati(), 0);
    }
}
