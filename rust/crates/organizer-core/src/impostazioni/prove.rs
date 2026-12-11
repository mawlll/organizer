// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)

use serde_json::json;

use super::*;
use crate::prova::Prova;

fn valori(v: Value) -> Valori {
    match v {
        Value::Object(m) => m,
        _ => Valori::new(),
    }
}

fn file_impostazioni() -> PathBuf {
    ambiente::cartella_dati().join("impostazioni.json")
}

// tests/test_nuove_010.py::TestImpostazioni
#[test]
fn test_generali_e_valori_sbagliati() {
    let _p = Prova::nuova();
    assert!(generale_si_no("ricorda"));
    metti_generale("ricorda", json!(false)).unwrap();
    assert!(!generale_si_no("ricorda"));
    assert!(matches!(metti_generale("ricorda", json!("si")), Err(Errore::Valore(_))));
    assert!(matches!(metti_generale("inventata", json!(true)), Err(Errore::Valore(_))));
    metti("avviso_versione", json!("testo messo a mano")).unwrap();
    assert!(generale_si_no("avviso_versione")); // forma sbagliata = valore di fabbrica
    let f = file_impostazioni();
    fs::write(&f, "{ rotto").unwrap();
    assert_eq!(leggi(), Valori::new());
    metti_generale("ricorda", json!(false)).unwrap(); // riparte, e tiene la copia del rotto
    assert!(f.with_extension("rotto").exists());
    assert_eq!(fs::read_to_string(f.with_extension("rotto")).unwrap(), "{ rotto");
}

// tests/test_nuove_010.py::TestImpostazioni
#[test]
fn test_non_tocca_tema_e_chiave() {
    let _p = Prova::nuova();
    salva_valore_in(&ambiente::cartella_dati(), "tmdb", "chiave-finta").unwrap();
    salva_preimpostata("Rinomina", "vacanze", &valori(json!({"pre": "2026_"}))).unwrap();
    assert_eq!(leggi_valore_in(&ambiente::cartella_dati(), "tmdb"), "chiave-finta");
    assert_eq!(leggi_valore("tmdb"), "chiave-finta");
}

// tests/test_nuove_010.py::TestImpostazioni
#[test]
fn test_preimpostate_per_sezione_e_profili() {
    let _p = Prova::nuova();
    // la chiave numerica (5: "no") di Python qui non si puo' scrivere: le chiavi sono sempre testo
    salva_preimpostata(
        "Rinomina",
        "  vacanze   2026 ",
        &valori(json!({"pre": "x", "sotto": true, "caso": 2, "strano": [1, 2], "decimale": 1.5})),
    )
    .unwrap();
    assert_eq!(
        preimpostate("Rinomina"),
        vec![("vacanze 2026".to_string(), valori(json!({"pre": "x", "sotto": true, "caso": 2})))]
    );
    assert_eq!(preimpostate("Duplicati"), Sezioni::new());
    let lungo = "x".repeat(41);
    for cattivo in ["", "   ", lungo.as_str(), "a\u{7}b"] {
        assert!(matches!(salva_preimpostata("Rinomina", cattivo, &Valori::new()), Err(Errore::Valore(_))), "{cattivo}");
    }
    togli_preimpostata("Rinomina", "vacanze 2026").unwrap();
    assert_eq!(preimpostate("Rinomina"), Sezioni::new());
    salva_profilo(
        "lavoro",
        &[
            ("Rinomina".to_string(), valori(json!({"pre": "a"}))),
            ("Sposta".to_string(), valori(json!({"copia": true}))),
        ],
    )
    .unwrap();
    salva_ultime(&[("Sposta".to_string(), valori(json!({"copia": false})))]).unwrap();
    let profili_ = profili();
    let lavoro = &profili_.iter().find(|(n, _)| n == "lavoro").unwrap().1;
    assert_eq!(lavoro.iter().find(|(s, _)| s == "Sposta").unwrap().1, valori(json!({"copia": true})));
    assert_eq!(ultime(), vec![("Sposta".to_string(), valori(json!({"copia": false})))]);
    togli_profilo("lavoro").unwrap();
    assert_eq!(profili(), Vec::new());
}

// tests/test_nuove_010.py::TestImpostazioni
#[test]
fn test_file_modificato_a_mano() {
    let _p = Prova::nuova();
    metti("preimpostate", json!({"Rinomina": "non un dizionario", "Sposta": {"a": "non valori"}})).unwrap();
    metti("profili", json!(["lista"])).unwrap();
    metti("ultime", json!({"Sposta": {"copia": {"dentro": 1}, "est": "x".repeat(5000)}})).unwrap();
    assert_eq!(preimpostate("Rinomina"), Sezioni::new());
    assert_eq!(preimpostate("Sposta"), vec![("a".to_string(), Valori::new())]);
    assert_eq!(profili(), Vec::new());
    assert_eq!(ultime(), vec![("Sposta".to_string(), valori(json!({"est": "x".repeat(2000)})))]);
}

// tests/test_revisione_d.py::TestFileRovinati
#[test]
fn test_impostazioni_con_mille_parentesi_non_fermano_il_programma() {
    let _p = Prova::nuova();
    let f = file_impostazioni();
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(&f, "[".repeat(200_000)).unwrap();
    assert_eq!(leggi(), Valori::new());
    metti("tema", json!("scuro")).unwrap();
    assert_eq!(leggi(), valori(json!({"tema": "scuro"})));
}

// tests/test_debug_052.py (TestTema: tema.salva_valore)
#[test]
fn test_impostazioni_occupate_non_si_perdono() {
    let p = Prova::nuova();
    let f = p.d.join("impostazioni.json");
    fs::write(&f, r#"{"tmdb": "k", "tema": "chiaro"}"#).unwrap();
    p.innesta("impostazioni.errore_lettura", io::ErrorKind::PermissionDenied);
    let e = salva_valore_in(&p.d, "tema", "scuro").unwrap_err();
    assert_eq!(e.tipo_io(), Some(io::ErrorKind::PermissionDenied));
    p.togli_innesto("impostazioni.errore_lettura");
    assert!(fs::read_to_string(&f).unwrap().contains(r#""tmdb": "k""#));
    fs::write(&f, "{rotto").unwrap();
    salva_valore_in(&p.d, "tema", "scuro").unwrap();
    assert!(p.d.join("impostazioni.rotto").exists());
    assert_eq!(leggi_valore_in(&p.d, "tema"), "scuro");
}

// tests/test_lingue.py::TestLingue (lingua.scegli legge la lingua scritta da metti_generale)
#[test]
fn test_ordine_ambiente_poi_impostazioni() {
    let p = Prova::nuova();
    metti_generale("lingua", json!("de")).unwrap();
    p.ambiente("ORGANIZER_LINGUA", Some("fr"));
    assert_eq!(crate::lingua::scegli(), "fr");
    p.ambiente("ORGANIZER_LINGUA", Some(""));
    assert_eq!(crate::lingua::scegli(), "de");
    assert_eq!(generale_testo("lingua"), "de");
}

// --- in piu' per Rust ---------------------------------------------------------------------------

/// Il file scritto e' identico a quello di Python 0.10 (oracolo: le stesse chiamate in Python).
#[test]
fn file_identico_a_python() {
    let _p = Prova::nuova();
    let d = ambiente::cartella_dati();
    salva_valore_in(&d, "tema", "scuro").unwrap();
    salva_valore_in(&d, "tmdb", "chiave \u{e8}").unwrap();
    salva_preimpostata("Rinomina", "Zeta", &valori(json!({"pre": "\u{e0}\"b", "n": 3, "s": true}))).unwrap();
    salva_preimpostata("Rinomina", "alfa", &Valori::new()).unwrap();
    salva_ultime(&[("Sposta".to_string(), valori(json!({"copia": false})))]).unwrap();
    metti("ultimo_controllo", json!(1_765_000_000)).unwrap();
    assert_eq!(
        fs::read_to_string(file_impostazioni()).unwrap(),
        "{\"tema\": \"scuro\", \"tmdb\": \"chiave \u{e8}\", \"preimpostate\": {\"Rinomina\": {\"Zeta\": {\"pre\": \
         \"\u{e0}\\\"b\", \"n\": 3, \"s\": true}, \"alfa\": {}}}, \"ultime\": {\"Sposta\": {\"copia\": false}}, \
         \"ultimo_controllo\": 1765000000}"
    );
    let nomi: Vec<String> = preimpostate("Rinomina").into_iter().map(|(n, _)| n).collect();
    assert_eq!(nomi, ["alfa", "Zeta"]); // alfabetico senza maiuscole
    // tema.py scrive con ensure_ascii (testi non ASCII come \u00e8)
    salva_valore_in(&d, "tema", "chiaro \u{e8}").unwrap();
    let testo = fs::read_to_string(file_impostazioni()).unwrap();
    assert!(testo.starts_with(r#"{"tema": "chiaro \u00e8", "tmdb": "chiave \u00e8", "preimpostate": {"Rinomina": {"Zeta": {"pre": "\u00e0\"b""#), "{testo}");
    assert_eq!(leggi_valore("tema"), "chiaro \u{e8}");
    // nessun file temporaneo resta indietro
    let resti: Vec<_> =
        fs::read_dir(&d).unwrap().flatten().filter(|v| v.file_name().to_string_lossy().ends_with(".tmp")).collect();
    assert!(resti.is_empty());
}

/// `str(d.get(chiave) or "")` di tema.leggi_valore (oracolo Python).
#[test]
fn leggi_valore_come_tema() {
    let _p = Prova::nuova();
    for (v, atteso) in [
        (json!(true), "True"),
        (json!(5), "5"),
        (json!(0), ""),
        (json!([]), ""),
        (json!([1]), "[1]"),
        (json!(1.5), "1.5"),
        (Value::Null, ""),
        (json!(false), ""),
        (json!(""), ""),
    ] {
        metti("x", v.clone()).unwrap();
        assert_eq!(leggi_valore("x"), atteso, "{v}");
    }
    assert_eq!(leggi_valore("manca"), "");
    fs::write(file_impostazioni(), "[1, 2]").unwrap(); // non un dizionario (in Python: errore non preso)
    assert_eq!(leggi_valore("x"), "");
    fs::write(file_impostazioni(), [0xff, 0xfe]).unwrap(); // non UTF-8
    assert_eq!(leggi_valore("x"), "");
}

#[test]
fn nome_valido_come_python() {
    let _p = Prova::nuova();
    assert_eq!(nome_valido("a\u{1c}b").unwrap(), "a b"); // str.split() li conta come spazi
    assert_eq!(nome_valido("\u{a0}x\u{3000}y\t").unwrap(), "x y");
    assert_eq!(nome_valido(&"\u{e8}".repeat(40)).unwrap().chars().count(), 40); // caratteri, non byte
    assert!(nome_valido(&"\u{e8}".repeat(41)).is_err());
    let e = nome_valido("").unwrap_err();
    assert_eq!(e.to_string(), "Nome: da 1 a 40 caratteri.");
}

#[test]
fn al_massimo_sessanta_voci() {
    let _p = Prova::nuova();
    let mut tutte = Map::new();
    let mut prof = Map::new();
    for i in 0..VOCI_MAX {
        tutte.insert(format!("n{i}"), json!({}));
        prof.insert(format!("p{i}"), json!({}));
    }
    metti("preimpostate", json!({"Rinomina": tutte})).unwrap();
    metti("profili", Value::Object(prof)).unwrap();
    let e = salva_preimpostata("Rinomina", "nuova", &Valori::new()).unwrap_err();
    assert_eq!(e.to_string(), "Troppe preimpostazioni in questa sezione (massimo 60): togline una.");
    salva_preimpostata("Rinomina", "n3", &valori(json!({"a": 1}))).unwrap(); // una che c'e' gia' si aggiorna
    salva_preimpostata("Duplicati", "nuova", &Valori::new()).unwrap(); // altra sezione
    let e = salva_profilo("nuovo", &[]).unwrap_err();
    assert_eq!(e.to_string(), "Troppi profili (massimo 60): toglierne uno.");
    salva_profilo("p7", &[]).unwrap();
    assert_eq!(preimpostate("Rinomina").len(), VOCI_MAX);
    assert_eq!(profili().len(), VOCI_MAX);
}

#[test]
fn togliere_una_voce_che_non_c_e_non_scrive() {
    let _p = Prova::nuova();
    togli_preimpostata("Rinomina", "niente").unwrap();
    togli_profilo("niente").unwrap();
    assert!(!file_impostazioni().exists());
    assert_eq!(generale("inventata"), Value::Null);
}

/// Due fili che scrivono insieme (controllo di versione e finestra) non si perdono le chiavi.
#[test]
fn scritture_insieme_non_perdono_chiavi() {
    let _p = Prova::nuova();
    let fili: Vec<_> = (0..8).map(|i| std::thread::spawn(move || metti(&format!("k{i}"), json!(i)).unwrap())).collect();
    for f in fili {
        f.join().unwrap();
    }
    assert_eq!(leggi().len(), 8);
}
