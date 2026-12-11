// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi di `pdf_cbz`: Ghostscript sempre finto (innesto `processo.esegui`), niente rete.

use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use lopdf::{Document, Object, Stream, dictionary};

use super::*;
use crate::processo::{EseguiFinto, Uscita};
use crate::prova::Prova;

/// Un PDF con `n` pagine vuote e `riempi` byte in piu' (un flusso che nessuno usa).
fn pdf(p: &Path, n: usize, riempi: usize) {
    let mut doc = Document::with_version("1.5");
    let pagine = doc.new_object_id();
    let mut figli: Vec<Object> = Vec::new();
    for _ in 0..n {
        let pg = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pagine, "MediaBox" => vec![0.into(), 0.into(), 72.into(), 72.into()],
        });
        figli.push(pg.into());
    }
    doc.objects
        .insert(pagine, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => figli, "Count" => n as i64 }));
    if riempi > 0 {
        doc.add_object(Stream::new(dictionary! {}, vec![b'x'; riempi]));
    }
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pagine });
    doc.trailer.set("Root", cat);
    doc.save(p).unwrap();
}

/// Il file d'uscita scritto nel comando di Ghostscript.
fn uscita(cmd: &[String]) -> String {
    cmd.iter().find_map(|a| a.strip_prefix("-sOutputFile=")).unwrap().replace("%%", "%")
}

fn gs_finto(p: &Prova, scrivi: impl Fn(&Path) + Send + Sync + 'static) {
    let finto: EseguiFinto = Arc::new(move |cmd, _| {
        scrivi(Path::new(&uscita(cmd)));
        Ok(Uscita { codice: Some(0), out: String::new(), err: String::new() })
    });
    p.innesta("processo.esegui", finto);
}

fn comprimi(p: &Path, modo: Modo) -> Esito<(Messaggio, u64, u64)> {
    comprimi_uno(Path::new("gs"), p, "ebook", modo, ATTESA)
}

// tests/test_core.py::TestCbzAnalisi::test_cbz
#[test]
fn test_cbz() {
    let p = Prova::nuova();
    p.file("Vol1/01.jpg", "a");
    p.file("Vol1/02.jpg", "b");
    fs::create_dir(p.d.join("Vuota")).unwrap();
    let lista = piano_cbz(&p.d);
    assert_eq!(lista.iter().map(|x| nome(x)).collect::<Vec<_>>(), ["Vol1"]);
    let (esito, dest) = crea_cbz(&lista[0], true).unwrap();
    assert_eq!((nome(&dest), esito.testo.as_str(), esito.avviso), ("Vol1.cbz".to_string(), "2 file", false));
    let z = zip::ZipArchive::new(fs::File::open(&dest).unwrap()).unwrap();
    assert_eq!(z.file_names().map(|n| n.unwrap().to_string()).collect::<Vec<_>>(), ["01.jpg", "02.jpg"]);
    assert!(!p.d.join("Vol1").exists());
}

// tests/test_correzioni.py::test_guardie_modo_sbagliato
#[test]
fn test_guardie_modo_sbagliato() {
    let p = Prova::nuova();
    let f = p.file("a.pdf", "x");
    assert!(matches!(crea_cbz(&f, false), Err(Errore::Valore(_))));
    fs::create_dir(p.d.join("cartella")).unwrap();
    assert!(matches!(comprimi(&p.d.join("cartella"), Modo::Affianca), Err(Errore::Valore(_))));
    assert!(matches!(comprimi(&p.file("b.txt", "x"), Modo::Affianca), Err(Errore::Valore(_))));
}

// tests/test_correzioni.py::test_pagine_pdf_rotto
#[test]
fn test_pagine_pdf_rotto() {
    let p = Prova::nuova();
    assert_eq!(pagine(&p.file("rotto.pdf", "non e' un pdf")), None);
    pdf(&p.d.join("buono.pdf"), 3, 0);
    assert_eq!(pagine(&p.d.join("buono.pdf")), Some(3));
}

// tests/test_correzioni.py::test_compresso_rotto_non_tenuto
#[test]
fn test_compresso_rotto_non_tenuto() {
    let p = Prova::nuova();
    let f = p.file("doc.pdf", &"x".repeat(5000));
    gs_finto(&p, |out| fs::write(out, b"rotto").unwrap());
    let (esito, _, _) = comprimi(&f, Modo::Sostituisci).unwrap();
    assert!(esito.testo.contains("non valido"), "{esito}");
    assert_eq!(fs::read_to_string(&f).unwrap(), "x".repeat(5000));
    assert_eq!(p.nomi(None), ["doc.pdf"]); // niente temporanei rimasti
}

// nuovo: il caso buono, nei due modi
#[test]
fn test_compresso_tenuto_accanto_o_al_posto() {
    let p = Prova::nuova();
    let f = p.d.join("doc.pdf");
    pdf(&f, 2, 20_000);
    gs_finto(&p, |out| pdf(out, 2, 0));
    let (esito, prima, dopo) = comprimi(&f, Modo::Affianca).unwrap();
    assert_eq!(esito.testo, "compresso");
    assert!(dopo > 0 && dopo < prima);
    assert_eq!(p.nomi(None), ["doc.pdf", "doc_compressed.pdf"]);
    assert_eq!(piano_pdf(&p.d, true), std::slice::from_ref(&f)); // il compresso non si ricomprime
    let (esito, _, _) = comprimi(&f, Modo::Sostituisci).unwrap();
    assert_eq!(esito.testo, "compresso");
    assert_eq!(fs::metadata(&f).unwrap().len(), dopo);
    assert_eq!(p.nomi(Some(&p.cestino)), ["doc.pdf"]);
}

// nuovo: pagine diverse o piu' grande = resta l'originale
#[test]
fn test_compresso_con_pagine_diverse_o_piu_grande_non_tenuto() {
    let p = Prova::nuova();
    let f = p.d.join("doc.pdf");
    pdf(&f, 2, 20_000);
    gs_finto(&p, |out| pdf(out, 1, 0));
    let (esito, _, _) = comprimi(&f, Modo::Sostituisci).unwrap();
    assert!(esito.testo.contains("1 pagine su 2"), "{esito}");
    gs_finto(&p, |out| pdf(out, 2, 40_000));
    let (esito, _, _) = comprimi(&f, Modo::Sostituisci).unwrap();
    assert_eq!(esito.testo, "non conviene (resta l'originale)");
    assert_eq!(p.nomi(None), ["doc.pdf"]);
}

// tests/test_debug_091.py::test_ghostscript_percento_raddoppiato
#[test]
fn test_ghostscript_percento_raddoppiato() {
    let p = Prova::nuova();
    let f = p.file_byte("100% manga/x.pdf", b"%PDF-1.4\n%%EOF\n");
    let visto = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let v = Arc::clone(&visto);
    let finto: EseguiFinto = Arc::new(move |cmd, _| {
        *v.lock().unwrap() = cmd.to_vec();
        Err(io::Error::other("finto"))
    });
    p.innesta("processo.esegui", finto);
    assert!(matches!(comprimi(&f, Modo::Affianca), Err(Errore::Io(_))));
    let cmd = visto.lock().unwrap().clone();
    let out = cmd.iter().find(|a| a.starts_with("-sOutputFile=")).unwrap();
    assert!(out.contains("100%% manga"), "{out}");
}

// tests/test_revisione_d.py::test_l_avviso_del_pdf_e_un_tipo_non_una_parola
#[test]
fn test_l_avviso_e_un_tipo_non_una_parola() {
    let p = Prova::nuova();
    let f = p.file_byte("x.pdf", b"%PDF-1.4\n%%EOF\n");
    let rotto: EseguiFinto =
        Arc::new(|_, _| Ok(Uscita { codice: Some(1), out: String::new(), err: "rotto".to_string() }));
    p.innesta("processo.esegui", rotto);
    let (esito, _, _) = comprimi(&f, Modo::Affianca).unwrap();
    assert!(esito.avviso);
    assert_eq!(esito.testo, "errore Ghostscript: rotto");
    let lento: EseguiFinto = Arc::new(|_, _| Err(io::Error::from(io::ErrorKind::TimedOut)));
    p.innesta("processo.esegui", lento);
    let (esito, _, _) = comprimi(&f, Modo::Affianca).unwrap();
    assert_eq!((esito.testo.as_str(), esito.avviso), ("troppo lento, saltato", false));
    p.file("Vol/p1.jpg", "x");
    let (esito, _) = crea_cbz(&p.d.join("Vol"), false).unwrap();
    assert!(!esito.avviso);
    let conta = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&conta);
    let finto: StatoFinto = Arc::new(move |_| {
        let n = c.fetch_add(1, Ordering::SeqCst);
        vec![(if n == 0 { "prima" } else { "dopo" }.to_string(), true, 0, 0)]
    });
    p.innesta("pdf_cbz.stato_cartella", finto);
    let (esito, _) = crea_cbz(&p.d.join("Vol"), true).unwrap();
    assert!(esito.avviso);
    assert!(p.d.join("Vol").is_dir());
}

// tests/test_correzioni.py::test_cbz_non_sovrascrive
#[test]
fn test_cbz_non_sovrascrive() {
    let p = Prova::nuova();
    p.file("Vol/1.jpg", "x");
    p.file("Vol.cbz", "vecchio");
    let (_, dest) = crea_cbz(&p.d.join("Vol"), false).unwrap();
    assert_eq!(nome(&dest), "Vol (2).cbz");
    assert_eq!(fs::read_to_string(p.d.join("Vol.cbz")).unwrap(), "vecchio");
}

// tests/test_revisione_d.py::test_cbz_con_un_collegamento_non_si_crea_e_data_vecchia_si
#[test]
fn test_cbz_con_un_collegamento_non_si_crea_e_data_vecchia_si() {
    let p = Prova::nuova();
    let f = p.file("Vol/p1.jpg", "uno");
    let antica = std::time::UNIX_EPOCH + std::time::Duration::from_secs(86_400 * 365); // 1971
    fs::File::options().write(true).open(&f).unwrap().set_modified(antica).unwrap();
    let (_, dest) = crea_cbz(&p.d.join("Vol"), false).unwrap();
    let mut z = zip::ZipArchive::new(fs::File::open(&dest).unwrap()).unwrap();
    let mut dentro = String::new();
    z.by_name("p1.jpg").unwrap().read_to_string(&mut dentro).unwrap();
    assert_eq!(dentro, "uno");
    drop(z);
    fs::remove_file(&dest).unwrap();
    let altrove = p.t.join("altrove");
    fs::create_dir(&altrove).unwrap();
    fs::write(altrove.join("p2.jpg"), "due").unwrap();
    let link = p.d.join("Vol").join("extra");
    if !crate::prova::giunzione(&link, &altrove) {
        return; // qui non si possono creare collegamenti
    }
    let esito = crea_cbz(&p.d.join("Vol"), true);
    crate::prova::togli_giunzione(&link);
    assert!(matches!(esito, Err(Errore::Io(_))));
    assert!(f.exists());
    assert!(!dest.exists());
    assert_eq!(p.nomi(None), Vec::<String>::new());
}

// nuovo: Ghostscript trovato nelle cartelle dell'installatore, il piu' recente
#[test]
fn test_ghostscript_installato_il_piu_recente() {
    let p = Prova::nuova();
    for v in ["gs9.56.1", "gs10.03.0"] {
        p.file(&format!("Program Files/gs/{v}/bin/gswin64c.exe"), "x");
        p.file(&format!("Program Files/gs/{v}/bin/gswin64.exe"), "x");
    }
    let trovato = cerca_installato(&p.d).unwrap();
    assert!(testo(&trovato).contains("gs10.03.0") && nome(&trovato) == "gswin64c.exe", "{trovato:?}");
    assert_eq!(cerca_installato(&p.t.join("niente")), None);
}

// file solo cloud: un PDF non si comprime (Ghostscript lo leggerebbe tutto) e un fumetto non si
// archivia a meta'; contati
#[test]
fn solo_cloud_non_si_legge_e_si_conta() {
    let p = Prova::nuova();
    let nube = p.d.join("nube.pdf");
    pdf(&nube, 1, 0);
    let qui = p.d.join("qui.pdf");
    pdf(&qui, 1, 0);
    p.innesta("nuvola.solo_cloud", vec![nube.clone()]);
    crate::nuvola::azzera_saltati();
    assert_eq!(piano_pdf(&p.d, false), vec![qui.clone()]);
    assert_eq!(crate::nuvola::saltati(), 1);
    assert!(pagine(&nube).is_none());
    assert_eq!(pagine(&qui), Some(1));
    // fumetto con una pagina solo cloud: niente CBZ
    let pagina = p.file("Vol1/01.jpg", "a");
    p.file("Vol1/02.jpg", "b");
    p.innesta("nuvola.solo_cloud", vec![pagina.clone()]);
    crate::nuvola::azzera_saltati();
    assert!(crea_cbz(&p.d.join("Vol1"), false).is_err());
    assert_eq!(crate::nuvola::saltati(), 1);
    assert!(!p.d.join("Vol1.cbz").exists());
    p.innesta("nuvola.saltare", false);
    assert!(crea_cbz(&p.d.join("Vol1"), false).is_ok());
}
