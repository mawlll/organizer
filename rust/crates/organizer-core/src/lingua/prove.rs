// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi delle lingue: scelta, cataloghi, segnaposto.
use std::sync::Arc;

use super::*;
use crate::ambiente::Sistema;
use crate::processo::{EseguiFinto, Uscita};
use crate::prova::Prova;

#[test]
fn ventisette_lingue_e_ventisei_cataloghi() {
    assert_eq!(LINGUE.len(), 27);
    assert_eq!(CATALOGHI.len(), 26);
    for (codice, _) in LINGUE.iter().filter(|(c, _)| *c != "it") {
        let c = leggi_catalogo(codice);
        assert!(c.len() > 900, "catalogo {codice}: {} voci", c.len());
    }
    assert!(catalogo_grezzo("it").is_none());
    assert_eq!(nome_lingua("de"), Some("Deutsch"));
    assert_eq!(nome_lingua("xx"), None);
}

#[test]
fn test_codice_valido() {
    assert_eq!(codice_valido("pt_BR"), Some("pt"));
    assert_eq!(codice_valido("zh-CN"), Some("zh"));
    assert_eq!(codice_valido("nb_NO.UTF-8"), Some("no"));
    assert_eq!(codice_valido("nn"), Some("no"));
    assert_eq!(codice_valido(" IT "), Some("it"));
    assert_eq!(codice_valido("C.UTF-8"), None);
    assert_eq!(codice_valido("xx_YY"), None);
    assert_eq!(codice_valido(""), None);
}

#[test]
fn test_da_apple() {
    assert_eq!(da_apple("(\n    \"it-IT\",\n    \"en-US\"\n)"), Some("it"));
    assert_eq!(da_apple("(\n    \"ja-JP\",\n    \"de-DE\"\n)"), Some("de"));
    assert_eq!(da_apple("(\n)"), None);
    assert_eq!(da_apple(""), None);
}

#[test]
fn traduce_e_ripiega_su_inglese_poi_italiano() {
    let p = Prova::nuova();
    assert_eq!(t("Annulla"), "Annulla");
    let inglese = leggi_catalogo("en");
    let (chiave, valore) = inglese.iter().find(|(k, v)| k != v).unwrap();
    p.lingua("en");
    assert_eq!(attuale(), "en");
    assert_eq!(&t(chiave), valore);
    assert_eq!(t("testo che nessun catalogo ha 7f3a"), "testo che nessun catalogo ha 7f3a");
    p.lingua("de");
    let tedesco = leggi_catalogo("de");
    assert_eq!(t(chiave), tedesco.get(chiave).cloned().unwrap_or_else(|| valore.clone()));
}

#[test]
fn ordine_della_scelta() {
    let p = Prova::nuova();
    // 1. la variabile
    p.ambiente("ORGANIZER_LINGUA", Some("fr_FR"));
    assert_eq!(scegli(), "fr");
    // 2. le impostazioni salvate
    p.ambiente("ORGANIZER_LINGUA", None);
    std::fs::create_dir_all(&p.dati).unwrap();
    std::fs::write(p.dati.join("impostazioni.json"), r#"{"lingua": "es"}"#).unwrap();
    assert_eq!(scegli(), "es");
    // 3. il sistema (Linux: LC_ALL, LC_MESSAGES, LANG)
    std::fs::write(p.dati.join("impostazioni.json"), "{rotto").unwrap();
    p.sistema(Sistema::Linux);
    p.ambiente("LC_ALL", None);
    p.ambiente("LC_MESSAGES", Some("pl_PL.UTF-8"));
    p.ambiente("LANG", Some("de_DE.UTF-8"));
    assert_eq!(scegli(), "pl");
    // 4. una lingua che non abbiamo = inglese
    p.ambiente("LC_MESSAGES", None);
    p.ambiente("LANG", Some("ja_JP.UTF-8"));
    assert_eq!(scegli(), "en");
    assert_eq!(imposta(Some("xx")), "en");
}

#[test]
fn sul_mac_vale_la_lingua_del_mac() {
    let p = Prova::nuova();
    p.ambiente("ORGANIZER_LINGUA", None);
    p.sistema(Sistema::Mac);
    // i Mac di GitHub hanno LC_ALL impostata: vincerebbe su LANG
    p.ambiente("LC_ALL", None);
    p.ambiente("LC_MESSAGES", None);
    p.ambiente("LANG", Some("de_DE.UTF-8"));
    let finto: EseguiFinto = Arc::new(|comando, _| {
        assert_eq!(comando, ["defaults", "read", "-g", "AppleLanguages"]);
        Ok(Uscita { codice: Some(0), out: "(\n    \"sv-SE\",\n    \"en-US\"\n)\n".to_string(), err: String::new() })
    });
    p.innesta("processo.esegui", finto);
    assert_eq!(del_sistema(), Some("sv"));
    // comando che fallisce: restano le variabili
    let rotto: EseguiFinto = Arc::new(|_, _| Err(std::io::Error::from(std::io::ErrorKind::NotFound)));
    p.innesta("processo.esegui", rotto);
    assert_eq!(del_sistema(), Some("de"));
}

#[test]
fn su_windows_vale_la_lingua_dell_interfaccia() {
    let p = Prova::nuova();
    p.sistema(Sistema::Windows);
    p.ambiente("LANG", Some("de_DE.UTF-8"));
    p.innesta("lingua.di_windows", "nb-NO".to_string());
    assert_eq!(del_sistema(), Some("no"));
    p.innesta("lingua.di_windows", "ja-JP".to_string());
    assert_eq!(del_sistema(), None); // su Windows le variabili LANG non contano
}

#[cfg(windows)]
#[test]
fn windows_vero_risponde_senza_errori() {
    let _p = Prova::nuova();
    let _ = del_sistema(); // qualunque lingua abbia il PC: non deve fermarsi
}

#[test]
fn registro_dei_testi_chiesti() {
    let _p = Prova::nuova();
    inizia_registro();
    let _ = t("uno");
    let _ = tf("due {0}", &[&1]);
    let chiesti = chiudi_registro();
    assert!(chiesti.contains("uno") && chiesti.contains("due {0}"));
    let _ = t("tre");
    assert!(chiudi_registro().is_empty());
}

#[test]
fn segnaposto_come_python() {
    let _p = Prova::nuova();
    assert_eq!(formatta("{0} file in {1}", &[&3, &"a"], &[]), "3 file in a");
    assert_eq!(formatta("{} e {}", &[&"x", &"y"], &[]), "x e y");
    assert_eq!(formatta("{1}{0}{1}", &[&"a", &"b"], &[]), "bab");
    assert_eq!(formatta("ciao {nome}!", &[], &[("nome", &"Ada")]), "ciao Ada!");
    assert_eq!(formatta("{{data}} e {0}", &[&1], &[]), "{data} e 1");
    assert_eq!(
        formatta("  {0:<12} {1:>8} file  {2:>10}", &[&"foto", &12, &"3,4 MB"], &[]),
        "  foto               12 file      3,4 MB"
    );
    assert_eq!(formatta("[{0:^7}]", &[&"ab"], &[]), "[  ab   ]");
    assert_eq!(formatta("[{0:*>6}]", &[&"ab"], &[]), "[****ab]");
    assert_eq!(formatta("[{0:5}]", &[&"ab"], &[]), "[ab   ]");
    assert_eq!(formatta("[{0:5}]", &[&42], &[]), "[   42]");
    assert_eq!(formatta("[{0:03}]", &[&7], &[]), "[007]");
    assert_eq!(formatta("[{0:.3}]", &[&"abcdef"], &[]), "[abc]");
    assert_eq!(
        formatta("data non valida: {0!r} (usa gg/mm/aaaa)", &[&"3-4"], &[]),
        "data non valida: '3-4' (usa gg/mm/aaaa)"
    );
    // segnaposto senza argomento o con una forma sconosciuta: restano scritti, nessun errore
    assert_eq!(formatta("{0} {1}", &[&"a"], &[]), "a {1}");
    assert_eq!(formatta("{nome} {data:%Y-%m-%d}", &[], &[("nome", &"x")]), "x {data:%Y-%m-%d}");
    assert_eq!(formatta("{0:%Y}", &[&"x"], &[]), "{0:%Y}");
    assert_eq!(formatta("aperta { senza chiusa", &[], &[]), "aperta { senza chiusa");
    assert_eq!(formatta("chiusa } sola", &[], &[]), "chiusa } sola");
    assert_eq!(formatta("", &[], &[]), "");
    assert_eq!(tf("{0} di {1}", &[&1, &2]), "1 di 2");
    assert_eq!(tn("{a}-{b}", &[("a", &1), ("b", &2)]), "1-2");
}

#[test]
fn repr_come_python() {
    assert_eq!(come_repr("ciao"), "'ciao'");
    assert_eq!(come_repr("l'ora"), "\"l'ora\"");
    assert_eq!(come_repr("l'ora \"x\""), "'l\\'ora \"x\"'");
    assert_eq!(come_repr("a\nb\tc\\"), "'a\\nb\\tc\\\\'");
    assert_eq!(come_repr("a\u{1b}b"), "'a\\x1bb'");
    // i caratteri che invertono la direzione del testo non passano mai in chiaro
    let invertito = format!("a{}b", char::from_u32(0x202e).unwrap());
    assert_eq!(come_repr(&invertito), "'a\\u202eb'");
    assert_eq!(come_repr("città"), "'città'");
}

#[test]
fn i_segnaposto_delle_traduzioni_sono_quelli_dell_italiano() {
    // ogni catalogo deve avere, per ogni testo, gli stessi segnaposto dell'italiano
    let segnaposto = |s: &str| -> Vec<String> {
        let mut trovati = Vec::new();
        let c: Vec<char> = s.chars().collect();
        let mut i = 0;
        while i < c.len() {
            if c[i] == '{' && c.get(i + 1) == Some(&'{') {
                i += 2;
            } else if c[i] == '{' {
                match c[i + 1..].iter().position(|&x| x == '}') {
                    Some(fine) => {
                        trovati.push(c[i + 1..i + 1 + fine].iter().collect());
                        i += fine + 2;
                    }
                    None => i += 1,
                }
            } else {
                i += 1;
            }
        }
        trovati.sort();
        trovati
    };
    for (codice, _) in LINGUE.iter().filter(|(c, _)| *c != "it") {
        for (italiano, tradotto) in leggi_catalogo(codice) {
            assert_eq!(segnaposto(&italiano), segnaposto(&tradotto), "{codice}: {italiano}");
        }
    }
}

// --- tests/test_lingue.py (parte del nucleo) -----------------------------------------------------

// tests/test_lingue.py::TestScelta
#[test]
fn test_codici_di_sistema() {
    // i casi `None` e `7` di Python non esistono in Rust (il tipo e' sempre un testo)
    for (testo, atteso) in [
        ("pt_BR", Some("pt")),
        ("zh-CN", Some("zh")),
        ("nb_NO.UTF-8", Some("no")),
        ("nn", Some("no")),
        ("IT", Some("it")),
        ("xx", None),
        ("", None),
        ("../en", None),
    ] {
        assert_eq!(codice_valido(testo), atteso, "{testo}");
    }
}

// tests/test_lingue.py::TestScelta
#[test]
fn test_ordine_ambiente_poi_impostazioni() {
    let p = Prova::nuova();
    // impostazioni.metti_generale("lingua", "de"): la chiave «lingua» in cima a impostazioni.json
    std::fs::create_dir_all(&p.dati).unwrap();
    std::fs::write(p.dati.join("impostazioni.json"), r#"{"tema": "scuro", "lingua": "de"}"#).unwrap();
    p.ambiente("ORGANIZER_LINGUA", Some("fr"));
    assert_eq!(scegli(), "fr");
    p.ambiente("ORGANIZER_LINGUA", Some(""));
    assert_eq!(scegli(), "de");
}

// tests/test_lingue.py::TestScelta
#[test]
fn test_testo_mancante_torna_inglese_poi_italiano() {
    // Python sostituisce la cartella dei cataloghi con tre file finti; in Rust i cataloghi sono
    // dentro il programma, quindi si prova coi cataloghi veri: tradotto, mancante, di nuovo italiano.
    // (le voci vuote e il catalogo rotto: vedi `cataloghi_vuoti_o_rotti_non_fermano`)
    let p = Prova::nuova();
    let francese = leggi_catalogo("fr");
    let annulla = francese.get("Annulla").cloned().unwrap();
    assert_ne!(annulla, "Annulla");
    p.lingua("fr");
    assert_eq!(t("Annulla"), annulla);
    assert_eq!(t("Mai tradotto"), "Mai tradotto"); // da nessuna parte: italiano
    // un testo che il francese non ha ma l'inglese si': si legge in inglese
    let inglese = leggi_catalogo("en");
    if let Some((k, v)) = inglese.iter().find(|(k, _)| !francese.contains_key(*k)) {
        assert_eq!(&t(k), v);
    }
    imposta(Some("it"));
    assert_eq!(t("Annulla"), "Annulla");
}

#[test]
fn cataloghi_vuoti_o_rotti_non_fermano() {
    // leggi_catalogo: le voci vuote non contano (si ripiega sull'inglese), un catalogo che non e'
    // un oggetto JSON vale vuoto; nessuna lingua del programma ha voci vuote o non testuali
    for (codice, _) in LINGUE.iter().filter(|(c, _)| *c != "it") {
        let grezzo: serde_json::Value = serde_json::from_str(catalogo_grezzo(codice).unwrap()).unwrap();
        let voci = grezzo.as_object().unwrap();
        assert_eq!(voci.len(), leggi_catalogo(codice).len(), "{codice}: voci vuote o non testuali");
    }
    assert!(leggi_catalogo("xx").is_empty());
}

// tests/test_lingue.py::TestCataloghi::test_ogni_lingua_ha_un_catalogo_senza_errori (parte del nucleo)
#[test]
fn ogni_lingua_ha_lo_stesso_insieme_di_testi() {
    // i cataloghi dentro il programma hanno tutti le stesse chiavi dell'inglese; il controllo
    // completo (testi del codice, bordi, lunghezze) e' `cargo run -p xtask -- lingue controlla`
    let inglese: BTreeSet<String> = leggi_catalogo("en").into_keys().collect();
    for (codice, _) in LINGUE.iter().filter(|(c, _)| *c != "it" && *c != "en") {
        let altre: BTreeSet<String> = leggi_catalogo(codice).into_keys().collect();
        assert_eq!(altre, inglese, "{codice}");
    }
}
