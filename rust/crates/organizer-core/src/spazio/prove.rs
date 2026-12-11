// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
use super::*;
use crate::prova::Prova;

// tests/test_confronti_spazio.py::TestSpazio
#[test]
fn test_pesi_per_cartella_e_grandi() {
    let p = Prova::nuova();
    p.file("a/1.bin", &"x".repeat(1000));
    p.file("a/s/2.bin", &"x".repeat(500));
    p.file("b/3.bin", &"x".repeat(100));
    p.file("radice.txt", &"x".repeat(10));
    let r = cartelle(&p.d, None, None, 100);
    let voci: Vec<_> = r.voci.iter().map(|(n, b, q)| (n.as_str(), *b, *q)).collect();
    assert_eq!(voci, vec![("a", 1500, 2), ("b", 100, 1), ("(file qui)", 10, 1)]);
    assert_eq!(r.byte, 1610);
    assert_eq!(r.grandi[0].0, 1000);
}

// tests/test_confronti_spazio.py::TestSpazio
#[test]
fn test_treemap_riempie_senza_sovrapporre() {
    let pesi = [500.0, 300.0, 120.0, 60.0, 20.0];
    let r = treemap(&pesi, 400.0, 200.0);
    let mut indici: Vec<usize> = r.iter().map(|q| q.indice).collect();
    indici.sort();
    assert_eq!(indici, vec![0, 1, 2, 3, 4]);
    let area: f64 = r.iter().map(|q| q.w * q.h).sum();
    assert!((area - 400.0 * 200.0).abs() < 1e-3);
    for q in &r {
        assert!(q.x >= -1e-9 && q.y >= -1e-9 && q.x + q.w <= 400.0 + 1e-6 && q.y + q.h <= 200.0 + 1e-6);
    }
    for (i, a) in r.iter().enumerate() {
        for b in &r[i + 1..] {
            let sovrapposti =
                a.x + 1e-6 < b.x + b.w && b.x + 1e-6 < a.x + a.w && a.y + 1e-6 < b.y + b.h && b.y + 1e-6 < a.y + a.h;
            assert!(!sovrapposti);
        }
    }
    assert!(treemap(&[], 10.0, 10.0).is_empty());
}

#[test]
fn treemap_casi_limite() {
    assert!(treemap(&[0.0, -1.0], 10.0, 10.0).is_empty());
    assert!(treemap(&[1.0], 0.0, 10.0).is_empty());
    assert!(treemap(&[f64::NAN, 2.0], 10.0, 10.0).iter().all(|q| q.indice == 1));
    let uno = treemap(&[7.0], 30.0, 20.0);
    assert_eq!(uno.len(), 1);
    assert!((uno[0].w - 30.0).abs() < 1e-9 && (uno[0].h - 20.0).abs() < 1e-9);
}

#[test]
fn voce_dei_file_nella_radice_tradotta() {
    let p = Prova::nuova();
    p.file("x.txt", "1");
    p.lingua("en");
    let r = cartelle(&p.d, None, None, 10);
    assert_eq!(r.voci[0].0, t("(file qui)"));
    assert_ne!(r.voci[0].0, "(file qui)");
}
