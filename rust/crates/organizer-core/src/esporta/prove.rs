// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)

use super::*;
use crate::prova::Prova;

/// Lettore CSV minimo (come `csv.reader(delimiter=";")`) per rileggere il file nei collaudi.
fn rileggi(testo: &str) -> Vec<Vec<String>> {
    let mut righe = Vec::new();
    let mut riga = Vec::new();
    let mut cella = String::new();
    let mut dentro = false;
    let mut caratteri = testo.chars().peekable();
    while let Some(c) = caratteri.next() {
        match (dentro, c) {
            (true, '"') if caratteri.peek() == Some(&'"') => {
                caratteri.next();
                cella.push('"');
            }
            (true, '"') => dentro = false,
            (true, c) => cella.push(c),
            (false, '"') => dentro = true,
            (false, ';') => riga.push(std::mem::take(&mut cella)),
            (false, '\r') => {}
            (false, '\n') => {
                riga.push(std::mem::take(&mut cella));
                righe.push(std::mem::take(&mut riga));
            }
            (false, c) => cella.push(c),
        }
    }
    righe
}

// tests/test_nuove_010.py::TestEsporta
#[test]
fn test_csv_e_formule() {
    let p = Prova::nuova();
    let f = p.d.join("elenco.csv");
    let n = scrivi_csv(
        &f,
        &["file", "peso"],
        [
            vec!["=cmd|' /C calc'!A0", "1 KB"],
            vec!["normale; con punto e virgola", "2"],
            vec!["-meno", ""], // None di Python = cella vuota
            vec!["@x", "+1"],
        ],
    )
    .unwrap();
    assert_eq!(n, 4);
    let testo = fs::read_to_string(&f).unwrap();
    let righe = rileggi(testo.strip_prefix('\u{feff}').unwrap());
    assert_eq!(righe[0], ["file", "peso"]);
    assert_eq!(righe[1][0], "'=cmd|' /C calc'!A0");
    assert_eq!(righe[2], ["normale; con punto e virgola", "2"]);
    assert_eq!(righe[3], ["'-meno", ""]);
    assert_eq!(righe[4], ["'@x", "'+1"]);
    assert_eq!(p.nomi(None), ["elenco.csv"]);
}

// --- in piu' per Rust ---------------------------------------------------------------------------

/// Byte per byte come Python (oracolo: le stesse righe date a `esporta.scrivi_csv`).
#[test]
fn byte_identici_a_python() {
    let p = Prova::nuova();
    let f = p.d.join("e.csv");
    let righe: Vec<Vec<&str>> = vec![
        vec!["=cmd|' /C calc'!A0", "1 KB"],
        vec!["normale; con punto e virgola", "2"],
        vec!["-meno", ""],
        vec!["@x", "+1"],
        vec![""],
        vec!["a\"b", "c\nd"],
        vec!["\tx", "\rx"],
        vec![" sp", "\u{e8}"],
    ];
    assert_eq!(scrivi_csv(&f, &["file", "peso"], righe).unwrap(), 8);
    let atteso: &[u8] = b"\xef\xbb\xbffile;peso\r\n'=cmd|' /C calc'!A0;1 KB\r\n\"normale; con punto e virgola\";2\r\n'-meno;\r\n'@x;'+1\r\n\"\"\r\n\"a\"\"b\";\"c\nd\"\r\n'\tx;\"'\rx\"\r\n sp;\xc3\xa8\r\n";
    assert_eq!(fs::read(&f).unwrap(), atteso);
}

/// Il nome l'ha scelto l'utente nella finestra «Salva»: un file che c'e' gia' si sostituisce
/// (come os.replace), e nessun file temporaneo resta.
#[test]
fn sostituisce_il_file_scelto_e_non_lascia_resti() {
    let p = Prova::nuova();
    let f = p.file("vecchio.csv", "vecchio");
    assert_eq!(scrivi_csv(&f, &["a"], Vec::<Vec<&str>>::new()).unwrap(), 0);
    assert_eq!(fs::read(&f).unwrap(), b"\xef\xbb\xbfa\r\n");
    assert_eq!(p.nomi(None), ["vecchio.csv"]);
}

/// Cartella che non c'e': errore, niente file a meta'.
#[test]
fn cartella_mancante_errore_pulito() {
    let p = Prova::nuova();
    let e = scrivi_csv(&p.d.join("manca").join("x.csv"), &["a"], [["b"]]).unwrap_err();
    assert_eq!(e.tipo_io(), Some(io::ErrorKind::NotFound));
    assert!(p.nomi(None).is_empty());
}

/// Al posto del file una cartella: la sostituzione fallisce e il temporaneo si toglie.
#[test]
fn destinazione_cartella_nessun_resto() {
    let p = Prova::nuova();
    let cartella = p.d.join("sono_cartella.csv");
    fs::create_dir(&cartella).unwrap();
    assert!(scrivi_csv(&cartella, &["a"], [["b"]]).is_err());
    assert!(cartella.is_dir());
    assert!(p.nomi(None).is_empty());
}

#[test]
fn celle_con_apostrofo() {
    for (v, atteso) in [("=1+1", "'=1+1"), ("+", "'+"), ("-1", "'-1"), ("@", "'@"), ("\tx", "'\tx"), ("\rx", "'\rx")] {
        assert_eq!(cella(v), atteso);
    }
    for v in ["", "a=b", " =x", "\nx", "1"] {
        assert_eq!(cella(v), v);
    }
}
