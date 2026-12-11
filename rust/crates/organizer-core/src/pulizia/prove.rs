// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
use std::fs;
use std::time::{Duration, UNIX_EPOCH};

use super::*;
use crate::prova::{Prova, giunzione, togli_giunzione};

fn data(a: i32, m: u32, g: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, g).unwrap()
}

fn nomi(v: &[PathBuf]) -> Vec<String> {
    v.iter().map(|p| crate::base::nome(p)).collect()
}

// tests/test_core.py::TestPulizia
#[test]
fn test_tieni_solo() {
    let p = Prova::nuova();
    for f in ["a.pdf", "b.EPUB", "c.txt", "s/d.jpg"] {
        p.file(f, "x");
    }
    let lista = piano_tieni_solo(&p.d, &["pdf", ".epub"], true).unwrap();
    let mut n = nomi(&lista);
    n.sort();
    assert_eq!(n, vec!["c.txt", "d.jpg"]);
    al_cestino(&lista, None, None, None);
    assert_eq!(p.nomi(None), vec!["a.pdf", "b.EPUB"]);
    let vuoto: [&str; 0] = [];
    assert!(matches!(piano_tieni_solo(&p.d, &vuoto, true), Err(Errore::Valore(_))));
    assert!(matches!(piano_tieni_solo(&p.d, &[""], true), Err(Errore::Valore(_))));
}

// tests/test_core.py::TestPulizia
#[test]
fn test_per_data_e_vuote() {
    let p = Prova::nuova();
    let vecchio = p.file("v.pdf", "x");
    fs::File::options()
        .write(true)
        .open(&vecchio)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(946_684_800 + 12 * 3600))
        .unwrap();
    p.file("n.pdf", "x");
    fs::create_dir_all(p.d.join("vuota").join("dentro")).unwrap();
    let lista = piano_per_data(&p.d, data(2000, 1, 1), data(2000, 1, 31), &["pdf"], true).unwrap();
    assert_eq!(nomi(&lista), vec!["v.pdf"]);
    let oggi = chrono::Local::now().date_naive();
    let nessuna: [&str; 0] = [];
    let ieri = oggi - chrono::Days::new(1);
    let domani = oggi + chrono::Days::new(1);
    assert_eq!(piano_per_data(&p.d, ieri, domani, &nessuna, true).unwrap().len(), 1);
    assert_eq!(nomi(&piano_cartelle_vuote(&p.d)), vec!["vuota"]);
    assert!(matches!(piano_per_data(&p.d, domani, ieri, &nessuna, true), Err(Errore::Valore(_))));
}

// tests/test_correzioni.py::TestPuliziaPdf
#[test]
fn test_cartella_non_piu_vuota_saltata() {
    let p = Prova::nuova();
    fs::create_dir(p.d.join("v")).unwrap();
    let piano = piano_cartelle_vuote(&p.d);
    p.file("v/nuovo.txt", "x");
    let (n, err) = al_cestino(&piano, None, None, None);
    assert_eq!(n, 0);
    assert!(p.d.join("v").join("nuovo.txt").exists());
    assert!(err[0].contains("non è più vuota"));
}

// tests/test_cli.py::TestCli
#[test]
fn test_ramo_vuoto_va_al_cestino_ma_non_se_ha_un_file() {
    let p = Prova::nuova();
    fs::create_dir_all(p.d.join("v").join("w")).unwrap();
    fs::create_dir_all(p.d.join("m").join("n")).unwrap();
    p.file("m/n/nuovo.txt", "x"); // arrivato dopo l'anteprima
    let (fatti, errori) = al_cestino(&[p.d.join("v"), p.d.join("m")], None, None, None);
    assert_eq!(fatti, 1);
    assert_eq!(errori.len(), 1);
    assert!(!p.d.join("v").exists());
    assert!(p.d.join("m").join("n").join("nuovo.txt").exists());
}

#[test]
fn elimina_per_sempre_toglie_senza_cestino_e_salta_cio_che_non_e_vuoto() {
    let p = Prova::nuova();
    p.file("a.txt", "x");
    p.file("s/b.txt", "x");
    p.file("sola.txt", "x");
    let mut permessi = fs::metadata(p.d.join("sola.txt")).unwrap().permissions();
    permessi.set_readonly(true);
    fs::set_permissions(p.d.join("sola.txt"), permessi).unwrap();
    fs::create_dir_all(p.d.join("v").join("w")).unwrap(); // ramo vuoto
    fs::create_dir_all(p.d.join("m")).unwrap();
    p.file("m/dentro.txt", "x"); // cartella non vuota: si salta
    let lista = vec![
        p.d.join("a.txt"),
        p.d.join("s/b.txt"),
        p.d.join("sola.txt"),
        p.d.join("v"),
        p.d.join("m"),
        p.d.join("gia_sparito.txt"),
    ];
    let visti = std::sync::Mutex::new(Vec::new());
    let (fatti, errori) = elimina_per_sempre(&lista, None, Some(&|i, n| visti.lock().unwrap().push((i, n))));
    assert_eq!(fatti, 4); // a, b, sola, il ramo vuoto
    assert_eq!(errori.len(), 1);
    assert!(errori[0].contains("m"), "{errori:?}");
    assert!(!p.d.join("a.txt").exists() && !p.d.join("s/b.txt").exists());
    assert!(!p.d.join("sola.txt").exists() && !p.d.join("v").exists());
    assert!(p.d.join("m").join("dentro.txt").exists());
    assert_eq!(visti.lock().unwrap().last(), Some(&(6, 6)));
}

#[test]
fn elimina_per_sempre_si_ferma_a_richiesta() {
    let p = Prova::nuova();
    p.file("a.txt", "x");
    let ferma = Ferma::nuovo();
    ferma.ferma();
    let (fatti, errori) = elimina_per_sempre(&[p.d.join("a.txt")], Some(&ferma), None);
    assert_eq!((fatti, errori.len()), (0, 0));
    assert!(p.d.join("a.txt").exists());
}

#[cfg(unix)]
#[test]
fn elimina_per_sempre_non_segue_i_collegamenti() {
    let p = Prova::nuova();
    p.file("vero/tieni.txt", "x");
    std::os::unix::fs::symlink(p.d.join("vero"), p.d.join("link")).unwrap();
    let (fatti, errori) = elimina_per_sempre(&[p.d.join("link")], None, None);
    assert_eq!((fatti, errori.len()), (1, 0));
    assert!(!p.d.join("link").exists());
    assert!(p.d.join("vero").join("tieni.txt").exists()); // il contenuto a cui puntava resta
}

// tests/test_debug_052.py::Altri
#[test]
fn test_data_impossibile() {
    let p = Prova::nuova();
    p.file("vecchio.jpg", "x");
    p.innesta("sicuro.data_impossibile", true);
    let nessuna: [&str; 0] = [];
    assert!(piano_per_data(&p.d, data(1900, 1, 1), data(2100, 1, 1), &nessuna, true).unwrap().is_empty());
}

fn giunzioni(p: &Prova) -> Option<(PathBuf, PathBuf, Vec<PathBuf>)> {
    let radice = p.d.join("radice");
    fs::create_dir_all(radice.join("A")).unwrap();
    fs::write(radice.join("A").join("x.pdf"), b"unico".repeat(1000)).unwrap();
    let fuori = p.t.join("fuori");
    fs::create_dir_all(&fuori).unwrap();
    fs::write(fuori.join("importante.txt"), "non toccare").unwrap();
    let link = vec![radice.join("verso_A"), radice.join("verso_fuori"), radice.join("A").join("ciclo")];
    let ok = giunzione(&link[0], &radice.join("A")) && giunzione(&link[1], &fuori) && giunzione(&link[2], &radice);
    if !ok {
        eprintln!("giunzioni non disponibili: collaudo saltato");
        return None;
    }
    Some((radice, fuori, link))
}

// tests/test_debug_052.py::Giunzioni
#[test]
fn test_pulizia_resta_dentro() {
    let p = Prova::nuova();
    let Some((radice, _fuori, link)) = giunzioni(&p) else { return };
    let piano = piano_tieni_solo(&radice, &["mkv"], true).unwrap();
    assert_eq!(piano, vec![radice.join("A").join("x.pdf")]);
    for l in &link {
        togli_giunzione(l);
    }
}

// tests/test_debug_052.py::Giunzioni
#[test]
fn test_cartella_con_solo_un_collegamento_non_e_vuota() {
    let p = Prova::nuova();
    let Some((radice, fuori, link)) = giunzioni(&p) else { return };
    fs::create_dir(radice.join("B")).unwrap();
    let l = radice.join("B").join("l");
    assert!(giunzione(&l, &fuori));
    assert!(!piano_cartelle_vuote(&radice).contains(&radice.join("B")));
    togli_giunzione(&l);
    for l in &link {
        togli_giunzione(l);
    }
    assert!(fuori.join("importante.txt").exists());
}

/// Scrive un file con un nome che Windows normalmente non permette («x.»), col prefisso \\?\.
#[cfg(windows)]
fn scrivi_vero(p: &Path, dati: &[u8]) {
    fs::write(format!(r"\\?\{}", testo(p)), dati).unwrap();
}

#[cfg(windows)]
fn leggi_vero(p: &Path) -> Vec<u8> {
    fs::read(format!(r"\\?\{}", testo(p))).unwrap()
}

// tests/test_debug_091.py::TestNomiStorti
#[cfg(windows)]
#[test]
fn test_pulizia_non_tocca_il_pdf_vero() {
    let p = Prova::nuova();
    scrivi_vero(&p.d.join("report.pdf"), b"VERO");
    scrivi_vero(&p.d.join("report.pdf."), b"altro");
    assert!(piano_tieni_solo(&p.d, &["pdf"], false).unwrap().is_empty());
    assert_eq!(leggi_vero(&p.d.join("report.pdf")), b"VERO");
    let _ = fs::remove_file(format!(r"\\?\{}", testo(&p.d.join("report.pdf."))));
}

// tests/test_debug_091.py::TestNomiStorti
#[cfg(windows)]
#[test]
fn test_cartella_con_nome_storto_non_e_vuota() {
    let p = Prova::nuova();
    let sub = p.d.join("vuota");
    fs::create_dir(&sub).unwrap();
    scrivi_vero(&sub.join("x."), b"z");
    assert!(!piano_cartelle_vuote(&p.d).contains(&sub));
    fs::remove_file(format!(r"\\?\{}", testo(&sub.join("x.")))).unwrap();
}

#[test]
fn estensioni_normalizzate() {
    let e = est(&["PDF", ".Epub", "", "txt"]);
    let mut v: Vec<_> = e.into_iter().collect();
    v.sort();
    assert_eq!(v, vec![".epub", ".pdf", ".txt"]);
}

#[test]
fn al_cestino_un_registro_solo_e_ferma() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "1");
    let b = p.file("b.txt", "2");
    let (fatti, errori) = al_cestino(&[a.clone(), b.clone()], None, None, Some("Prova"));
    assert_eq!((fatti, errori.len()), (2, 0));
    assert_eq!(crate::sicuro::elenco_registri().len(), 1);
    let c = p.file("c.txt", "3");
    let f = Ferma::nuovo();
    f.ferma();
    assert_eq!(al_cestino(std::slice::from_ref(&c), Some(&f), None, None).0, 0);
    assert!(c.exists());
    // un file che non c'è più: errore, nessun arresto
    let (fatti, errori) = al_cestino(&[p.d.join("sparito.txt")], None, None, None);
    assert_eq!((fatti, errori.len()), (0, 1));
}
