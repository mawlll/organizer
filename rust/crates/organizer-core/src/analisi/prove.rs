// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
use super::*;
use crate::prova::{Prova, giunzione, togli_giunzione};

// tests/test_core.py::TestStrumenti
#[test]
fn test_analisi() {
    let p = Prova::nuova();
    p.file("a.pdf", "12345");
    p.file("b.pdf", "1");
    let r = analizza(&p.d, None, None, 50);
    assert_eq!((r.file, r.byte), (2, 6));
    assert_eq!((r.estensioni[0].0.as_str(), r.estensioni[0].1), (".pdf", 2));
    let csv = p.t.join("r.csv");
    esporta_csv(&r, &csv).unwrap();
    assert!(std::fs::metadata(&csv).unwrap().len() > 0);
}

// tests/test_debug_052.py::Giunzioni
#[test]
fn test_analisi_conta_una_volta() {
    let p = Prova::nuova();
    let radice = p.d.join("radice");
    std::fs::create_dir_all(radice.join("A")).unwrap();
    std::fs::write(radice.join("A").join("x.pdf"), b"unico".repeat(1000)).unwrap();
    let fuori = p.t.join("fuori");
    std::fs::create_dir_all(&fuori).unwrap();
    std::fs::write(fuori.join("importante.txt"), "non toccare").unwrap();
    let link = [radice.join("verso_A"), radice.join("verso_fuori"), radice.join("A").join("ciclo")];
    if !(giunzione(&link[0], &radice.join("A")) && giunzione(&link[1], &fuori) && giunzione(&link[2], &radice)) {
        eprintln!("giunzioni non disponibili: collaudo saltato");
        return;
    }
    assert_eq!(analizza(&radice, None, None, 50).file, 1);
    for l in &link {
        togli_giunzione(l);
    }
    assert!(fuori.join("importante.txt").exists());
}

#[test]
fn misura_come_python() {
    assert_eq!(misura(0.0), "0 B");
    assert_eq!(misura(1023.0), "1023 B");
    assert_eq!(misura(1024.0), "1.0 KB");
    assert_eq!(misura(1536.0), "1.5 KB");
    assert_eq!(misura(5.0 * 1024.0 * 1024.0), "5.0 MB");
    assert_eq!(misura(3.0 * 1024f64.powi(5)), "3072.0 TB");
}

#[test]
fn estensioni_e_grandi_in_ordine() {
    let p = Prova::nuova();
    p.file("a.TXT", "xx");
    p.file("sotto/b.txt", "x");
    p.file("senza", "xxxxxx");
    p.file("c.jpg", "xxxx");
    let r = analizza(&p.d, None, None, 2);
    let est: Vec<_> = r.estensioni.iter().map(|e| (e.0.as_str(), e.1, e.2)).collect();
    assert_eq!(est, vec![("(nessuna)", 1, 6), (".jpg", 1, 4), (".txt", 2, 3)]);
    assert_eq!(r.grandi.iter().map(|g| g.0).collect::<Vec<_>>(), vec![6, 4]);
    let f = Ferma::nuovo();
    f.ferma();
    assert_eq!(analizza(&p.d, Some(&f), None, 2).file, 0);
}

#[test]
fn csv_con_righe_e_intestazioni() {
    let p = Prova::nuova();
    p.file("a.pdf", "12345");
    let r = analizza(&p.d, None, None, 50);
    let csv = p.t.join("r.csv");
    esporta_csv(&r, &csv).unwrap();
    let testo = std::fs::read_to_string(&csv).unwrap();
    assert!(testo.starts_with("\u{feff}estensione;file;byte\r\n.pdf;1;5\r\n\r\nfile più grandi;byte\r\n"));
}
