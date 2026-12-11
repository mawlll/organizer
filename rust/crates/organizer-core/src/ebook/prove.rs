// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
use std::collections::HashSet;
use std::sync::Arc;

use super::*;
use crate::duplicati::togli;
use crate::integrita::IlleggibileFinto;
use crate::integrita::prove::{epub_bytes, mobi_bytes};
use crate::prova::Prova;

const NESSUNO: &[&str] = &[];

fn tutti_i_libri(d: &Path) -> Vec<Gruppo> {
    per_titolo(d, true, NESSUNO, true, false, None, None).unwrap()
}

fn insieme(el: &[PathBuf]) -> HashSet<PathBuf> {
    el.iter().cloned().collect()
}

// tests/test_integrita_ebook.py::TestEbook
#[test]
fn test_titolo_normalizzato() {
    let tt = |s: &str| titolo(Path::new(s));
    assert_eq!(tt("Dune (1).epub"), tt("DUNE.mobi"));
    assert_eq!(tt("Dune_compressed.pdf"), "dune");
    assert_eq!(tt("Citt\u{e0}, di: vetro!.epub"), tt("citta di vetro.azw"));
    assert_ne!(tt("Dune (1984).epub"), tt("Dune.epub")); // un anno non e' una copia
    assert_eq!(tt("Stra\u{df}e.epub"), "strasse");
}

#[test]
fn test_tiene_il_formato_preferito() {
    let p = Prova::nuova();
    let e = p.file_byte("L/Dune.epub", &epub_bytes(b""));
    let m = p.file_byte("L/Dune.mobi", &mobi_bytes(false));
    let a = p.file_byte("L/Dune (1).azw", &mobi_bytes(false));
    p.file_byte("L/Altro.epub", &epub_bytes(b"")); // un solo formato: non e' un gruppo
    let g = tutti_i_libri(&p.d);
    assert_eq!(g.len(), 1);
    assert_eq!(g[0].tieni, e);
    assert_eq!(insieme(&g[0].da_togliere()), insieme(&[m.clone(), a.clone()]));
    assert_eq!(togli(&g, &HashSet::new(), None, None), (2, vec![]));
    assert!(e.exists() && !m.exists() && !a.exists());
}

#[test]
fn test_ordine_scelto_dall_utente() {
    let p = Prova::nuova();
    p.file_byte("Dune.epub", &epub_bytes(b""));
    let m = p.file_byte("Dune.mobi", &mobi_bytes(false));
    let g = per_titolo(&p.d, true, &["mobi", "epub"], true, false, None, None).unwrap();
    assert_eq!(g[0].tieni, m);
    assert!(matches!(per_titolo(&p.d, true, &[""], true, false, None, None), Err(Errore::Valore(_))));
}

#[test]
fn test_mai_tenere_un_file_rotto() {
    let p = Prova::nuova();
    let e = p.file_byte("Dune.epub", &epub_bytes(b"")[..100]); // preferito ma troncato
    let m = p.file_byte("Dune.mobi", &mobi_bytes(false));
    let g = tutti_i_libri(&p.d).remove(0);
    assert_eq!(g.tieni, m);
    assert!(g.da_togliere().contains(&e));
    assert!(g.note.get(&e).is_some_and(|n| n.contains("rotto")));
}

#[test]
fn test_nessun_file_integro_nessun_gruppo() {
    let p = Prova::nuova();
    p.file_byte("Dune.epub", &epub_bytes(b"")[..100]);
    p.file_byte("Dune.mobi", &mobi_bytes(true));
    assert!(tutti_i_libri(&p.d).is_empty());
}

#[test]
fn test_stesso_formato_del_tenuto_non_si_tocca() {
    let p = Prova::nuova();
    let a = p.file_byte("Dune.epub", &epub_bytes(b""));
    let b = p.file_byte("Dune (1).epub", &epub_bytes(b"altro testo")); // altra edizione dello stesso formato
    let m = p.file_byte("Dune.mobi", &mobi_bytes(false));
    let g = tutti_i_libri(&p.d).remove(0);
    let mut attesi = insieme(&[a.clone(), b.clone()]);
    attesi.remove(&g.tieni);
    assert_eq!(g.diversi, attesi);
    let esclusi = g.diversi.clone();
    let (n, _) = togli(&[g], &esclusi, None, None);
    assert_eq!(n, 1);
    assert!(a.exists() && b.exists());
    assert!(!m.exists());
}

#[test]
fn test_cartelle_diverse_solo_se_richiesto() {
    let p = Prova::nuova();
    p.file_byte("A/Dune.epub", &epub_bytes(b""));
    p.file_byte("B/Dune.mobi", &mobi_bytes(false));
    assert!(tutti_i_libri(&p.d).is_empty());
    assert_eq!(per_titolo(&p.d, true, NESSUNO, false, false, None, None).unwrap().len(), 1);
}

#[test]
fn test_ricontrollo_prima_del_cestino() {
    let p = Prova::nuova();
    let e = p.file_byte("Dune.epub", &epub_bytes(b""));
    let m = p.file_byte("Dune.mobi", &mobi_bytes(false));
    let g = tutti_i_libri(&p.d);
    fs::write(&e, &epub_bytes(b"")[..50]).unwrap(); // il tenuto si rovina dopo l'anteprima
    let (n, err) = togli(&g, &HashSet::new(), None, None);
    assert_eq!(n, 0);
    assert!(err[0].contains("non è più integro"), "{err:?}");
    assert!(m.exists());
}

// tests/test_revisione_d.py::TestEbook
#[test]
fn test_un_file_che_non_si_apre_non_e_la_copia_buona() {
    let p = Prova::nuova();
    let epub = p.file_byte("Il nome della rosa.epub", &epub_bytes(b""));
    p.file_byte("Il nome della rosa.mobi", &mobi_bytes(false));
    assert_eq!(tutti_i_libri(&p.d).len(), 1);
    let finto: IlleggibileFinto = Arc::new(move |q: &Path| q == epub);
    p.innesta("integrita.illeggibile", finto);
    assert!(tutti_i_libri(&p.d).is_empty());
}

#[test]
fn test_all_esecuzione_il_tenuto_illeggibile_ferma_la_mossa() {
    let p = Prova::nuova();
    let epub = p.file_byte("Il nome della rosa.epub", &epub_bytes(b""));
    let mobi = p.file_byte("Il nome della rosa.mobi", &mobi_bytes(false));
    let g = tutti_i_libri(&p.d);
    let tieni = g[0].tieni.clone();
    let finto: IlleggibileFinto = Arc::new(move |q: &Path| q == tieni);
    p.innesta("integrita.illeggibile", finto);
    let (n, errori) = togli(&g, &HashSet::new(), None, None);
    assert_eq!((n, errori.len()), (0, 1));
    assert!(epub.exists() && mobi.exists());
}
