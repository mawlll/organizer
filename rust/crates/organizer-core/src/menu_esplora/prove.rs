// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi di menu_esplora (tests/test_nuove_010.py::TestMenuEsplora,
//! tests/test_revisione_d.py). Il registro e' sempre quello finto in memoria: il registro vero
//! di Windows non si tocca mai (Python usava una chiave di prova nel registro vero).

use std::sync::Arc;

use super::*;
use crate::ambiente::Sistema;
use crate::prova::Prova;

const BASE_PROVA: &str = r"Software\OrganizerCollaudo_1234abcd";

/// Collaudo con il registro finto innestato e il sistema forzato a Windows.
fn prepara(p: &Prova) -> Arc<RegistroFinto> {
    p.sistema(Sistema::Windows);
    let reg = Arc::new(RegistroFinto::nuovo());
    let come_registro: Arc<dyn Registro> = reg.clone();
    p.innesta("menu_esplora.registro", come_registro);
    reg
}

// tests/test_nuove_010.py::TestMenuEsplora
#[test]
fn test_mette_e_toglie_solo_le_sue_chiavi() {
    let p = Prova::nuova();
    let reg = prepara(&p);
    reg.crea(r"Software\Altro\Programma"); // una chiave d'altri: deve restare
    assert!(!attivo(BASE_PROVA));
    metti(&[r"C:\Programmi con spazi\Organizer.exe"], "", BASE_PROVA).unwrap();
    assert!(attivo(BASE_PROVA));
    assert_eq!(
        reg.leggi(&format!(r"{BASE_PROVA}\Directory\shell\Organizer\command")).unwrap(),
        r#""C:\Programmi con spazi\Organizer.exe" apri "%1""#
    );
    togli(BASE_PROVA).unwrap();
    assert!(!attivo(BASE_PROVA));
    togli(BASE_PROVA).unwrap(); // due volte: nessun errore
    assert!(matches!(comando(&["C:\\a\"b.exe"], "%1"), Err(Errore::Valore(_))));
    // restano solo le chiavi «sopra» (vuote, come in Python) e quella d'altri
    let base = BASE_PROVA.to_lowercase();
    assert_eq!(
        reg.chiavi(),
        [
            "software".to_string(),
            r"software\altro".to_string(),
            r"software\altro\programma".to_string(),
            base.clone(),
            format!(r"{base}\directory"),
            format!(r"{base}\directory\background"),
            format!(r"{base}\directory\background\shell"),
            format!(r"{base}\directory\shell"),
        ]
    );
}

// tests/test_revisione_d.py
#[test]
fn test_cartella_dal_menu_di_esplora() {
    let p = Prova::nuova();
    let d = crate::base::testo(&p.d);
    assert_eq!(cartella_da_argomenti(&[d.as_str()]).as_deref(), Some(d.as_str()));
    assert_eq!(cartella_da_argomenti(&[format!("\"{d}\"")]).as_deref(), Some(d.as_str()));
    let manca = crate::base::testo(&p.d.join("non_esiste"));
    assert_eq!(cartella_da_argomenti(&[manca]), None);
    assert_eq!(cartella_da_argomenti::<&str>(&[]), None);
    if cfg!(windows) {
        let disco: String = d.chars().take(2).collect(); // «C:»
        assert_eq!(cartella_da_argomenti(&[format!("{disco}\"")]), Some(format!("{disco}\\")));
    }
}

// tests/test_revisione_d.py
#[test]
fn test_la_voce_del_menu_segue_la_lingua() {
    let p = Prova::nuova();
    let reg = prepara(&p);
    assert!(!aggiorna_testo(BASE_PROVA).unwrap()); // non attiva: non scrive niente
    assert!(!attivo(BASE_PROVA));
    assert!(reg.chiavi().is_empty());
    metti(&[r"C:\Organizer.exe"], "", BASE_PROVA).unwrap();
    assert!(!aggiorna_testo(BASE_PROVA).unwrap()); // stessa lingua
    p.lingua("en");
    assert!(aggiorna_testo(BASE_PROVA).unwrap());
    assert!(!aggiorna_testo(BASE_PROVA).unwrap());
    for voce in VOCI {
        assert_eq!(reg.leggi(&format!(r"{BASE_PROVA}\{voce}")).unwrap(), "Open with Master Organizer");
    }
    togli(BASE_PROVA).unwrap();
}

// --- collaudi nuovi (Rust) ---

#[test]
fn metti_scrive_testo_icona_e_comandi() {
    let p = Prova::nuova();
    let reg = prepara(&p);
    metti(&[r"C:\Py\python.exe", r"C:\Organizer\organizer.py"], r"C:\Organizer\icona.ico", BASE_PROVA).unwrap();
    for (voce, segnaposto) in VOCI.iter().zip(["%1", "%V"]) {
        let chiave = format!(r"{BASE_PROVA}\{voce}");
        assert_eq!(reg.valore(&chiave, None).as_deref(), Some("Apri con Master Organizer"));
        assert_eq!(reg.valore(&chiave, Some("Icon")).as_deref(), Some(r"C:\Organizer\icona.ico"));
        assert_eq!(
            reg.valore(&format!(r"{chiave}\command"), None),
            Some(format!(r#""C:\Py\python.exe" "C:\Organizer\organizer.py" apri "{segnaposto}""#))
        );
    }
    // senza icona: nessun valore Icon
    let altra = r"Software\OrganizerCollaudo_senza_icona";
    metti(&[r"C:\Organizer.exe"], "", altra).unwrap();
    assert_eq!(reg.valore(&format!(r"{altra}\{}", VOCI[0]), Some("Icon")), None);
}

#[test]
fn virgolette_nel_percorso_non_scrivono_niente() {
    let p = Prova::nuova();
    let reg = prepara(&p);
    let e = metti(&["C:\\a\"b.exe"], "", BASE_PROVA).unwrap_err();
    assert_eq!(e.to_string(), "percorso del programma con virgolette");
    // Python a questo punto aveva gia' scritto la prima chiave: qui nessuna
    assert!(reg.chiavi().is_empty());
    assert!(!attivo(BASE_PROVA));
}

#[test]
fn fuori_da_windows_mai_attivo() {
    let p = Prova::nuova();
    let reg = prepara(&p);
    metti(&[r"C:\Organizer.exe"], "", BASE_PROVA).unwrap();
    p.sistema(Sistema::Linux);
    assert!(!disponibile());
    assert!(!attivo(BASE_PROVA));
    assert!(!aggiorna_testo(BASE_PROVA).unwrap());
    p.sistema(Sistema::Windows);
    assert!(attivo(BASE_PROVA));
    assert!(reg.esiste(&format!(r"{BASE_PROVA}\{}\command", VOCI[1])));
}

#[test]
fn togli_si_ferma_su_un_errore_vero() {
    let p = Prova::nuova();
    let reg = prepara(&p);
    metti(&[r"C:\Organizer.exe"], "", BASE_PROVA).unwrap();
    // qualcuno ha messo una sottochiave dentro la voce: non si cancella alla cieca
    reg.crea(&format!(r"{BASE_PROVA}\{}\altro", VOCI[0]));
    let e = togli(BASE_PROVA).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
    assert!(reg.esiste(&format!(r"{BASE_PROVA}\{}\altro", VOCI[0])));
}

#[test]
fn aggiorna_testo_senza_valore_predefinito() {
    let p = Prova::nuova();
    let reg = prepara(&p);
    // la prima voce c'e' (con command), la seconda no: si aggiorna solo quella che c'e'
    reg.scrivi(&format!(r"{BASE_PROVA}\{}\command", VOCI[0]), None, "x").unwrap();
    reg.scrivi(&format!(r"{BASE_PROVA}\{}", VOCI[0]), None, "Vecchio").unwrap();
    assert!(aggiorna_testo(BASE_PROVA).unwrap());
    assert_eq!(reg.valore(&format!(r"{BASE_PROVA}\{}", VOCI[0]), None).as_deref(), Some("Apri con Master Organizer"));
    assert!(!reg.esiste(&format!(r"{BASE_PROVA}\{}", VOCI[1])));
}

#[test]
fn comando_tra_virgolette() {
    let _p = Prova::nuova();
    assert_eq!(comando(&[r"C:\Organizer.exe"], "%V").unwrap(), r#""C:\Organizer.exe" apri "%V""#);
    assert_eq!(comando::<&str>(&[], "%1").unwrap(), r#" apri "%1""#);
}

#[test]
fn argomenti_strani() {
    let p = Prova::nuova();
    let d = crate::base::testo(&p.d);
    // spazi e virgolette intorno, piu' pezzi uniti con uno spazio
    std::fs::create_dir_all(p.d.join("con spazi")).unwrap();
    let con_spazi = crate::base::testo(&p.d.join("con spazi"));
    let (prima, dopo) = con_spazi.rsplit_once(' ').unwrap();
    assert_eq!(cartella_da_argomenti(&[format!("  \"{prima}"), format!("{dopo}\"  ")]), Some(con_spazi.clone()));
    assert_eq!(cartella_da_argomenti(&[" \"\" "]), None);
    // un file non e' una cartella
    let f = crate::base::testo(&p.file("a.txt", "x"));
    assert_eq!(cartella_da_argomenti(&[f]), None);
    assert_eq!(cartella_da_argomenti(&[format!("\t{d}\n")]), Some(d));
}
