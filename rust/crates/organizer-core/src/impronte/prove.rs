// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
use std::time::SystemTime;

use super::*;
use crate::prova::Prova;

fn rimetti_data(p: &Path, quando: SystemTime) {
    fs::File::options().write(true).open(p).unwrap().set_modified(quando).unwrap();
}

// tests/test_nuove_010.py::TestImpronte
#[test]
fn test_crea_verifica_e_scopre_il_file_rovinato() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "contenuto a");
    let b = p.file("sub/b.txt", "contenuto b");
    let r = crea(&p.d, true, None, None).unwrap();
    assert_eq!((r.file, r.nuovi), (2, 2));
    assert_eq!(verifica(&p.d, None, None).unwrap().controllati, 2);
    let quando = fs::metadata(&a).unwrap().modified().unwrap();
    fs::write(&a, "contenuto X").unwrap(); // stessa lunghezza
    rimetti_data(&a, quando); // e stessa data: guasto del disco
    fs::write(&b, "cambiato da me, piu' lungo").unwrap();
    p.file("nuovo.txt", "x");
    let r = verifica(&p.d, None, None).unwrap();
    assert_eq!(
        (r.rovinati, r.modificati, r.nuovi, r.mancanti),
        (vec!["a.txt".to_string()], vec!["sub/b.txt".to_string()], vec!["nuovo.txt".to_string()], vec![])
    );
}

// tests/test_nuove_010.py::TestImpronte
#[test]
fn test_aggiornare_non_benedice_il_file_rovinato() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "contenuto a");
    crea(&p.d, true, None, None).unwrap();
    let quando = fs::metadata(&a).unwrap().modified().unwrap();
    fs::write(&a, "contenuto X").unwrap();
    rimetti_data(&a, quando);
    p.file("altro.txt", "x");
    let r = crea(&p.d, true, None, None).unwrap();
    assert_eq!(r.nuovi, 1); // solo altro.txt riletto
    assert_eq!(verifica(&p.d, None, None).unwrap().rovinati, vec!["a.txt"]);
}

// tests/test_nuove_010.py::TestImpronte
#[test]
fn test_mancante_e_senza_impronte() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "x");
    assert!(matches!(verifica(&p.d, None, None), Err(Errore::Valore(_))));
    crea(&p.d, true, None, None).unwrap();
    fs::remove_file(&a).unwrap();
    assert_eq!(verifica(&p.d, None, None).unwrap().mancanti, vec!["a.txt"]);
}

#[test]
fn file_scritto_da_python_si_verifica() {
    // il formato di Python 0.10 (json.dumps indent=0): sha256("x") e i numeri del file vero
    let p = Prova::nuova();
    let a = p.file("a.txt", "x");
    let m = fs::metadata(&a).unwrap();
    let ns = mtime_ns(&m).unwrap();
    let testo = format!(
        "{{\n\"versione\": 1,\n\"creato\": \"2026-12-10 10:00:00\",\n\"sottocartelle\": true,\n\"file\": {{\n\"a.txt\": [\n\"2d711642b726b04401627ca9fbac32f5c8530fb1903cc4db02258717921a4881\",\n1,\n{ns}\n]\n}}\n}}"
    );
    fs::write(p.d.join(NOME), testo).unwrap();
    let r = verifica(&p.d, None, None).unwrap();
    assert_eq!((r.controllati, r.rovinati.len()), (1, 0));
}

#[test]
fn formato_come_python() {
    let p = Prova::nuova();
    p.file("a.txt", "x");
    crea(&p.d, false, None, None).unwrap();
    let testo = fs::read_to_string(p.d.join(NOME)).unwrap();
    assert!(testo.starts_with("{\n\"versione\": 1,\n\"creato\": \""));
    assert!(testo.contains("\"sottocartelle\": false,\n\"file\": {\n\"a.txt\": [\n\"2d711642"));
    assert!(!p.d.join(format!("{NOME}.tmp")).exists());
    // senza sottocartelle: la verifica non guarda dentro
    p.file("sub/b.txt", "y");
    assert!(verifica(&p.d, None, None).unwrap().nuovi.is_empty());
}

#[test]
fn fermato_non_scrive_niente() {
    let p = Prova::nuova();
    p.file("a.txt", "x");
    let f = Ferma::nuovo();
    f.ferma();
    assert!(matches!(crea(&p.d, true, Some(&f), None), Err(Errore::Annullato)));
    assert!(!p.d.join(NOME).exists());
    crea(&p.d, true, None, None).unwrap();
    assert!(matches!(verifica(&p.d, Some(&f), None), Err(Errore::Annullato)));
}

#[test]
fn impronte_rotte_o_di_altra_versione() {
    let p = Prova::nuova();
    fs::write(p.d.join(NOME), "{rotto").unwrap();
    assert!(leggi(&p.d).is_none());
    fs::write(p.d.join(NOME), r#"{"versione": 2, "file": {}}"#).unwrap();
    assert!(leggi(&p.d).is_none());
    fs::write(p.d.join(NOME), r#"{"versione": 1, "file": {"a": [1, 2], "b": ["x", 1, 2]}}"#).unwrap();
    assert_eq!(leggi(&p.d).unwrap().keys().collect::<Vec<_>>(), vec!["b"]);
    let tolti = crea(&p.d, true, None, None).unwrap().tolti;
    assert_eq!(tolti, 1);
}

#[test]
fn avanzamento_in_mb() {
    let p = Prova::nuova();
    p.file_byte("grande.bin", &vec![7u8; 3 * PEZZO]);
    let chiamate = std::sync::Mutex::new(Vec::new());
    let av = |f: usize, t: usize, u: &str| chiamate.lock().unwrap().push((f, t, u.to_string()));
    crea(&p.d, true, None, Some(&av)).unwrap();
    let c = chiamate.lock().unwrap();
    assert_eq!(c.last().unwrap(), &(3, 3, "MB".to_string()));
}

// file solo cloud: mai letti (leggerli li scaricherebbe), contati, ne' rovinati ne' illeggibili
#[test]
fn solo_cloud_non_si_legge_e_si_conta() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "contenuto a");
    let b = p.file("b.txt", "contenuto b");
    let r = crea(&p.d, true, None, None).unwrap();
    assert_eq!((r.file, r.nuovi), (2, 2));
    // b sembra uguale (stessa dimensione e data) ma il contenuto e' cambiato: se si leggesse, sarebbe rovinato
    let quando = fs::metadata(&b).unwrap().modified().unwrap();
    fs::write(&b, "contenuto X").unwrap();
    rimetti_data(&b, quando);
    p.innesta("nuvola.solo_cloud", vec![b.clone()]);
    crate::nuvola::azzera_saltati();
    let v = verifica(&p.d, None, None).unwrap();
    assert_eq!((v.controllati, v.rovinati.len(), v.illeggibili.len()), (1, 0, 0));
    assert_eq!(crate::nuvola::saltati(), 1);
    // con l'impostazione spenta si legge: b e' rovinato
    p.innesta("nuvola.saltare", false);
    crate::nuvola::azzera_saltati();
    let v = verifica(&p.d, None, None).unwrap();
    assert_eq!((v.controllati, v.rovinati), (2, vec!["b.txt".to_string()]));
    assert_eq!(crate::nuvola::saltati(), 0);
    // crea: un file nuovo solo cloud non riceve impronta
    p.togli_innesto("nuvola.saltare");
    let c = p.file("c.txt", "contenuto c");
    p.innesta("nuvola.solo_cloud", vec![c.clone()]);
    crate::nuvola::azzera_saltati();
    let r = crea(&p.d, true, None, None).unwrap();
    assert_eq!((r.file, r.nuovi), (2, 0));
    assert_eq!(crate::nuvola::saltati(), 1);
    assert!(!leggi(&p.d).unwrap().contains_key("c.txt"));
    assert!(leggi(&p.d).unwrap().contains_key(&nome(&a)));
}
