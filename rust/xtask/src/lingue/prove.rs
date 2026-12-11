// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi dell'attrezzo delle lingue (tests/test_lingue.py, parte sugli attrezzi) e del suo
//! analizzatore lessicale.
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::formato::{bordi, json_elenco, json_oggetto, segnaposto};
use super::lessico::{Trovato, testi_di};
use super::*;

/// Un progetto finto in una cartella temporanea: `crates/<crate>/src/...` e `lingue/`.
struct Finto {
    _tmp: tempfile::TempDir,
    p: Progetto,
}

impl Finto {
    fn nuovo() -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let p = Progetto { radice: tmp.path().to_path_buf() };
        fs::create_dir_all(p.lingue()).unwrap();
        Finto { _tmp: tmp, p }
    }

    fn file(&self, rel: &str, testo: &str) -> PathBuf {
        let f = self.p.radice.join(rel);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, testo).unwrap();
        f
    }

    fn catalogo(&self, codice: &str, voci: serde_json::Value) {
        fs::write(self.p.catalogo(codice), serde_json::to_string(&voci).unwrap()).unwrap();
    }

    fn leggi(&self, rel: &str) -> String {
        fs::read_to_string(self.p.radice.join(rel)).unwrap()
    }
}

fn soli(sorgente: &str) -> Vec<String> {
    testi_di(sorgente).unwrap().into_iter().map(|t| t.testo).collect()
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn vera_radice() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

// --- analizzatore lessicale ---------------------------------------------------------------------

#[test]
fn trova_le_quattro_funzioni() {
    let src = r#"
fn f() {
    let a = t("Annulla");
    let b = tf("{0} file", &[&n]);
    let c = lingua::tn("ciao {nome}", &[("nome", &x)]);
    const V: &[&str] = &[segna("Uno"), segna("Due")];
    crate::lingua::t("Tre");
}
"#;
    assert_eq!(soli(src), s(&["Annulla", "{0} file", "ciao {nome}", "Uno", "Due", "Tre"]));
}

#[test]
fn righe_dei_testi() {
    let src = "fn f() {\n    t(\"a\");\n\n    tf(\n        \"b {0}\",\n        &[&1],\n    );\n}\n";
    assert_eq!(
        testi_di(src).unwrap(),
        vec![Trovato { testo: "a".into(), riga: 2 }, Trovato { testo: "b {0}".into(), riga: 5 }]
    );
}

#[test]
fn sequenze_di_escape() {
    let src = r#"t("a\nb\tc\\d\"e\'f\0g\x41\u{e8}\u{20_2e}");"#;
    let atteso = format!("a\nb\tc\\d\"e'f\0gA\u{e8}{}", char::from_u32(0x202e).unwrap());
    assert_eq!(soli(src), vec![atteso]);
}

#[test]
fn a_capo_con_la_barra_e_su_piu_righe() {
    let src = "t(\"prima \\\n        dopo\");\nt(\"riga1\nriga2\");\nt(\"fine\");";
    assert_eq!(
        testi_di(src).unwrap(),
        vec![
            Trovato { testo: "prima dopo".into(), riga: 1 },
            Trovato { testo: "riga1\nriga2".into(), riga: 3 },
            Trovato { testo: "fine".into(), riga: 5 },
        ]
    );
}

#[test]
fn letterali_grezzi() {
    let src = r####"t(r"C:\cartella\{0}"); t(r#"con "virgolette""#); t(r##"a "# b"##);"####;
    assert_eq!(soli(src), s(&[r"C:\cartella\{0}", r#"con "virgolette""#, r##"a "# b"##]));
}

#[test]
fn crlf_come_rustc() {
    let src = "t(\"a\r\nb\");\r\nt(r\"c\r\nd\");\r\nt(\"e \\\r\n   f\");";
    assert_eq!(soli(src), s(&["a\nb", "c\nd", "e f"]));
}

#[test]
fn commenti_saltati() {
    let src = r#"
// t("riga di commento")
/// t("documentazione")
//! t("documentazione del modulo")
/* t("blocco") /* annidato t("dentro") */ t("ancora fuori dal primo") */
let x = t(/* in mezzo */ "vero"); // t("dopo")
let y = t // a capo
    ("anche questo");
"#;
    assert_eq!(soli(src), s(&["vero", "anche questo"]));
}

#[test]
fn stringhe_e_caratteri_non_confondono() {
    let src = r##"
let a = "t(\"dentro una stringa\")";
let b = b"t(\"byte \xff\")";
let c = '"'; let d = '\''; let e = '\\'; let f = b'"';
fn g<'a>(x: &'a str) -> &'a str { x }
let h = t("dopo i caratteri");
let i = c"t(\"c\")";
let j = br#"t("grezzo byte")"#;
let r#type = 1;
let k = t("ultimo");
"##;
    assert_eq!(soli(src), s(&["dopo i caratteri", "ultimo"]));
}

#[test]
fn metodi_definizioni_e_altri_nomi_no() {
    let src = r#"
fn t(testo: &str) -> String { testo.into() }
let a = p.t("campo di un attrezzo");
let b = st("altro nome");
let c = t!("macro");
let d = t(variabile);
let e = t(&format!("x {}", 1));
let f = tf("si'", &[]);
"#;
    assert_eq!(soli(src), s(&["si'"]));
}

#[test]
fn errori_del_sorgente_con_la_riga() {
    assert!(testi_di("t(\"aperto\n\n").unwrap_err().starts_with("riga 1:"));
    assert!(testi_di("x\n/* mai chiuso").unwrap_err().starts_with("riga 2:"));
    assert!(testi_di("t(r#\"aperto\"").is_err());
    assert!(testi_di(r#"t("\q");"#).is_err());
    assert!(testi_di(r#"t("\x80");"#).is_err());
    assert!(testi_di(r#"t("\u{d800}");"#).is_err());
    assert!(testi_di("").unwrap().is_empty());
}

#[test]
fn unicode_nel_sorgente() {
    let src = "let città = 1; t(\"«perché» 简体 €\"); let ü = 'é';";
    assert_eq!(soli(src), s(&["«perché» 简体 €"]));
}

// --- segnaposto, bordi, JSON come Python ---------------------------------------------------------

#[test]
fn segnaposto_come_string_formatter() {
    // risultati presi da Python 3.14 (string.Formatter().parse), vedi lingue_strumento.segnaposto
    let casi: &[(&str, Option<&[&str]>)] = &[
        ("File: {0}", Some(&["0!:"])),
        ("{}", Some(&["!:"])),
        ("{} e {}", Some(&["!:", "!:"])),
        ("{0:>8} {1!r}", Some(&["0!:>8", "1!r:"])),
        ("{nome}", Some(&["nome!:"])),
        ("{{x}}", Some(&[])),
        ("{0[1]}", Some(&["0[1]!:"])),
        ("{a.b}", Some(&["a.b!:"])),
        ("{0:{1}}", Some(&["0!:{1}"])),
        ("{0!r:>3}", Some(&["0!r:>3"])),
        ("{0[}]}", Some(&["0[}]!:"])),
        ("{:}", Some(&["!:"])),
        ("{!r}", Some(&["!r:"])),
        ("x {{ {0} }}", Some(&["0!:"])),
        ("{ 0 }", Some(&[" 0 !:"])),
        ("{0:%Y-%m-%d}", Some(&["0!:%Y-%m-%d"])),
        ("{0[a:b]}", Some(&["0[a:b]!:"])),
        ("", Some(&[])),
        ("{", None),
        ("}", None),
        ("a } b", None),
        ("{0", None),
        ("{0!", None),
        ("{0!r", None),
        ("{0!rx}", None),
        ("{0:", None),
        ("{0:{", None),
        ("{a{b}", None),
        ("{0!}", None),
    ];
    for (testo, atteso) in casi {
        let r = segnaposto(testo).ok();
        let atteso = atteso.map(s);
        assert_eq!(r, atteso, "{testo:?}");
    }
}

#[test]
fn bordi_come_python() {
    assert_eq!(bordi(" in coda "), (" ", " "));
    assert_eq!(bordi("\n\nFatto.\n"), ("\n\n", "\n"));
    assert_eq!(bordi("niente"), ("", ""));
    assert_eq!(bordi("   "), ("   ", "   "));
    // da Python: '\x1c a\x1f' -> ('\x1c ', '\x1f'); '\xa0x\u3000' -> ('\xa0', '\u3000'); '\u200bx' -> ('', '')
    assert_eq!(bordi("\u{1c} a\u{1f}"), ("\u{1c} ", "\u{1f}"));
    assert_eq!(bordi("\u{a0}x\u{3000}"), ("\u{a0}", "\u{3000}"));
    assert_eq!(bordi("\u{200b}x"), ("", ""));
    assert_eq!(bordi("\u{85}x"), ("\u{85}", ""));
}

#[test]
fn json_come_python() {
    let mut m = serde_json::Map::new();
    m.insert("a\"b\\c\nd\te\u{1}\u{8}\u{c}\r".into(), json!("città «x» \u{7f}"));
    m.insert("z".into(), json!("ok"));
    // json.dumps(d, ensure_ascii=False, indent=0) + "\n"
    assert_eq!(
        json_oggetto(&m, "\n"),
        "{\n\"a\\\"b\\\\c\\nd\\te\\u0001\\b\\f\\r\": \"città «x» \u{7f}\",\n\"z\": \"ok\"\n}\n"
    );
    assert_eq!(json_oggetto(&serde_json::Map::new(), "\n"), "{}\n");
    assert_eq!(json_elenco(&s(&["a", "b"]), "\r\n"), "[\r\n\"a\",\r\n\"b\"\r\n]\r\n");
    assert_eq!(json_elenco(&[], "\n"), "[]\n");
}

#[test]
fn i_cataloghi_veri_si_riscrivono_identici() {
    // il formato di `aggiungi` e' quello dei cataloghi scritti da Python: nessuna differenza spuria
    let p = Progetto { radice: vera_radice() };
    let mut visti = 0;
    for codice in lingue_attese() {
        let f = p.catalogo(&codice);
        let originale = fs::read_to_string(&f).unwrap();
        let voci = leggi_oggetto(&f).unwrap().unwrap();
        assert_eq!(json_oggetto(&voci, a_capo_di(&f)), originale, "{codice}");
        visti += 1;
    }
    assert_eq!(visti, 26);
}

// --- tests/test_lingue.py::TestCataloghi ---------------------------------------------------------

// tests/test_lingue.py::TestCataloghi
#[test]
fn test_controllo_vede_gli_errori() {
    let f = Finto::nuovo();
    let attese = s(&["File: {0}", "Fatto.\n", " in coda "]);
    let buono = json!({"File: {0}": "File: {0}", "Fatto.\n": "Done.\n", " in coda ": " at the end "});
    f.catalogo("xx", buono.clone());
    assert_eq!(f.p.esamina("xx", &attese), Esame::default());
    let invisibile = format!("File: {{0}}{}", char::from_u32(0x202e).unwrap());
    let casi = [
        ("segnaposto", "File: {0}", "File: {1}".to_string()),
        ("bordi", " in coda ", "in coda".to_string()),
        ("a-capo", "Fatto.\n", "Fatto.".to_string()),
        ("vuoto", "File: {0}", " ".to_string()),
        ("invisibile", "File: {0}", invisibile),
    ];
    for (nome, chiave, valore) in casi {
        let mut d = buono.clone();
        d[chiave] = json!(valore);
        f.catalogo("xx", d);
        assert!(!f.p.esamina("xx", &attese).errori.is_empty(), "{nome}");
    }
    f.catalogo("xx", json!({"File: {0}": "File: {0}"}));
    let e = f.p.esamina("xx", &attese);
    assert_eq!(e.errori, s(&["xx: mancano 2 testi, il primo: 'Fatto.\\n'"])); // ne mancano due; il primo nell'ordine dato
}

#[test]
fn messaggi_come_python() {
    let f = Finto::nuovo();
    let attese = s(&["Una frase lunga abbastanza", "Graffe {0}", "Brevissimo", "Altro testo {0}"]);
    f.catalogo(
        "xx",
        json!({"Una frase lunga abbastanza": "x", "Graffe {0}": "Graffe {0", "Brevissimo": 3,
               "Altro testo {0}": "Other {0}", "Vecchio": "Old"}),
    );
    let e = f.p.esamina("xx", &attese);
    assert_eq!(
        e.errori,
        s(&[
            "xx: lunghezza sospetta: 'Una frase lunga abbastanza' -> 'x'",
            "xx: graffe sbagliate: 'Graffe {0}' -> 'Graffe {0'",
            "xx: vuoto: 'Brevissimo'",
        ])
    );
    // una voce che il codice non usa piu' e' nell'elenco, non fra gli errori
    assert_eq!(e.inutili, s(&["Vecchio"]));
    // il cinese ha altre misure
    f.catalogo("zh", json!({"Una frase lunga abbastanza": "一句话很长了"}));
    assert_eq!(f.p.esamina("zh", &s(&["Una frase lunga abbastanza"])), Esame::default());
    f.catalogo("xx", json!({"Una frase lunga abbastanza": "一句话很长了"}));
    assert_eq!(f.p.esamina("xx", &s(&["Una frase lunga abbastanza"])).errori.len(), 1);
}

#[test]
fn catalogo_rotto_o_mancante() {
    let f = Finto::nuovo();
    let attese = s(&["Annulla"]);
    assert!(f.p.esamina("xx", &attese).errori[0].starts_with("xx: non si legge ("));
    f.file("lingue/xx.json", "{ rotto");
    assert!(f.p.esamina("xx", &attese).errori[0].starts_with("xx: non si legge ("));
    f.file("lingue/xx.json", "[\"Annulla\"]");
    assert_eq!(f.p.esamina("xx", &attese).errori, s(&["xx: non e' un dizionario"]));
    f.file("lingue/xx.json", "\u{feff}{\"Annulla\": \"Cancel\"}"); // il BOM: come Python, non si legge
    assert!(f.p.esamina("xx", &attese).errori[0].starts_with("xx: non si legge ("));
}

#[test]
fn sorgenti_del_progetto() {
    let f = Finto::nuovo();
    f.file("crates/organizer-core/src/lib.rs", "pub fn a() { t(\"Uno\"); }");
    f.file("crates/organizer-core/src/sposta/mod.rs", "fn b() { tf(\"Due {0}\", &[&1]); t(\"Uno\"); }");
    f.file("crates/organizer-core/src/sposta/prove.rs", "fn c() { t(\"Solo nei collaudi\"); }");
    f.file("crates/organizer/src/main.rs", "fn main() { t(\"Tre\"); }");
    f.file("crates/organizer/src/note.txt", "t(\"non e' Rust\")");
    f.file("crates/organizer/build.rs", "fn main() { t(\"fuori da src\"); }");
    f.file("xtask/src/main.rs", "fn main() { t(\"attrezzo\"); }");
    let testi = f.p.testi();
    assert!(testi.errori.is_empty());
    assert_eq!(testi.file, 3);
    assert_eq!(testi.attese(), s(&["Due {0}", "Tre", "Uno"]));
    assert_eq!(
        testi.chiavi["Uno"],
        vec![
            ("crates/organizer-core/src/lib.rs".to_string(), 1),
            ("crates/organizer-core/src/sposta/mod.rs".into(), 1)
        ]
    );
    // un sorgente rotto e' un errore col suo nome, gli altri si leggono lo stesso
    f.file("crates/organizer/src/rotto.rs", "fn x() {\n t(\"mai chiuso);\n}\n");
    let testi = f.p.testi();
    assert_eq!(testi.errori, s(&["crates/organizer/src/rotto.rs: riga 2: letterale non chiuso"]));
    assert_eq!(testi.attese().len(), 3);
}

#[test]
fn nessun_sorgente_e_un_errore() {
    let f = Finto::nuovo();
    assert!(!f.p.testi().errori.is_empty());
    assert_eq!(controlla(&f.p, &s(&["xx"]), false), 1);
}

#[test]
fn controlla_codice_di_uscita() {
    let f = Finto::nuovo();
    f.file("crates/c/src/lib.rs", "fn a() { t(\"Annulla\"); tf(\"{0} file\", &[&1]); }");
    f.catalogo("xx", json!({"Annulla": "Cancel", "{0} file": "{0} files", "Vecchio": "Old"}));
    f.catalogo("yy", json!({"Annulla": "Annuler"}));
    assert_eq!(controlla(&f.p, &s(&["xx"]), false), 0); // la voce in piu' non e' un errore
    assert_eq!(controlla(&f.p, &s(&["xx", "yy"]), true), 1); // a yy manca un testo
    assert_eq!(main(&f.p.radice, &s(&["controlla", "xx"])), 0);
    assert_eq!(main(&f.p.radice, &s(&["controlla", "xx", "yy", "--elenco"])), 1);
    // un errore di un sorgente blocca anche con i cataloghi giusti
    f.file("crates/c/src/rotto.rs", "/* aperto");
    assert_eq!(controlla(&f.p, &s(&["xx"]), false), 1);
}

#[test]
fn comando_sconosciuto() {
    let f = Finto::nuovo();
    assert_eq!(main(&f.p.radice, &[]), 2);
    assert_eq!(main(&f.p.radice, &s(&["boh"])), 2);
    assert_eq!(main(&f.p.radice, &s(&["aggiungi"])), 2);
    assert_eq!(main(&f.p.radice, &s(&["estrai", "di", "piu'"])), 2);
}

#[test]
fn estrai_scrive_le_chiavi() {
    let f = Finto::nuovo();
    f.file("crates/c/src/lib.rs", "fn a() { t(\"Zeta\"); t(\"Alfa\"); t(\"\u{e8} accentata\"); t(\"Alfa\"); }");
    assert_eq!(main(&f.p.radice, &s(&["estrai"])), 0);
    let testo = f.leggi("lingue/_chiavi.json");
    let a_capo = if cfg!(windows) { "\r\n" } else { "\n" };
    assert_eq!(testo, json_elenco(&s(&["Alfa", "Zeta", "\u{e8} accentata"]), a_capo));
    // riletto da JSON e' l'elenco ordinato come sorted() di Python
    let letto: Vec<String> = serde_json::from_str(&testo).unwrap();
    assert_eq!(letto, f.p.testi().attese());
    // un file che c'e' gia' tiene il suo a-capo
    f.file("lingue/_chiavi.json", "[\n]\n");
    assert_eq!(estrai(&f.p), 0);
    assert_eq!(f.leggi("lingue/_chiavi.json"), json_elenco(&s(&["Alfa", "Zeta", "\u{e8} accentata"]), "\n"));
}

#[test]
fn aggiungi_unisce_il_delta() {
    let f = Finto::nuovo();
    f.file("crates/c/src/lib.rs", "fn a() { t(\"Annulla\"); t(\"Cartella\"); t(\"Nuovo {0}\"); }");
    // en: un codice vero (aggiungi accetta solo le lingue del programma)
    f.file("lingue/en.json", "{\r\n\"Cartella\": \"Folder\",\r\n\"Vecchio\": \"Old\"\r\n}\r\n");
    f.file("lingue/_delta_en.json", "{\"Nuovo {0}\": \"New {0}\", \"Annulla\": \"Cancel\", \"Cartella\": \"Dir\"}");
    assert_eq!(main(&f.p.radice, &s(&["aggiungi", "en"])), 0);
    // in ordine di testo, a-capo del file, la voce vecchia resta, il delta vince
    assert_eq!(
        f.leggi("lingue/en.json"),
        "{\r\n\"Annulla\": \"Cancel\",\r\n\"Cartella\": \"Dir\",\r\n\"Nuovo {0}\": \"New {0}\",\r\n\"Vecchio\": \"Old\"\r\n}\r\n"
    );
    // --pota: restano solo i testi del codice (cosi' fa Python)
    f.file("lingue/_delta_en.json", "{}");
    assert_eq!(main(&f.p.radice, &s(&["aggiungi", "en", "--pota"])), 0);
    assert_eq!(
        f.leggi("lingue/en.json"),
        "{\r\n\"Annulla\": \"Cancel\",\r\n\"Cartella\": \"Dir\",\r\n\"Nuovo {0}\": \"New {0}\"\r\n}\r\n"
    );
    // a-capo di Linux resta di Linux
    f.file("lingue/en.json", "{\n\"Annulla\": \"Cancel\"\n}\n");
    f.file("lingue/_delta_en.json", "{\"Cartella\": \"Folder\", \"Nuovo {0}\": \"New {0}\"}");
    assert_eq!(aggiungi(&f.p, "en", false), 0);
    assert_eq!(
        f.leggi("lingue/en.json"),
        "{\n\"Annulla\": \"Cancel\",\n\"Cartella\": \"Folder\",\n\"Nuovo {0}\": \"New {0}\"\n}\n"
    );
    // nessun file temporaneo lasciato
    let mut nomi: Vec<String> =
        fs::read_dir(f.p.lingue()).unwrap().map(|v| v.unwrap().file_name().to_string_lossy().to_string()).collect();
    nomi.sort();
    assert_eq!(nomi, s(&["_delta_en.json", "en.json"]));
}

#[test]
fn aggiungi_controlla_e_non_rovina() {
    let f = Finto::nuovo();
    f.file("crates/c/src/lib.rs", "fn a() { t(\"Nuovo {0}\"); }");
    f.file("lingue/en.json", "{\n\"Nuovo {0}\": \"New {0}\"\n}\n");
    // traduzione sbagliata: si scrive (come Python) ma il controllo esce con 1
    f.file("lingue/_delta_en.json", "{\"Nuovo {0}\": \"New {1}\"}");
    assert_eq!(aggiungi(&f.p, "en", false), 1);
    assert_eq!(f.leggi("lingue/en.json"), "{\n\"Nuovo {0}\": \"New {1}\"\n}\n");
    // delta che manca o rotto, catalogo rotto: niente scritto
    f.file("lingue/en.json", "{\n\"Nuovo {0}\": \"New {0}\"\n}\n");
    fs::remove_file(f.p.lingue().join("_delta_en.json")).unwrap();
    assert_eq!(aggiungi(&f.p, "en", false), 1);
    f.file("lingue/_delta_en.json", "{ rotto");
    assert_eq!(aggiungi(&f.p, "en", false), 1);
    f.file("lingue/_delta_en.json", "[1]");
    assert_eq!(aggiungi(&f.p, "en", false), 1);
    assert_eq!(f.leggi("lingue/en.json"), "{\n\"Nuovo {0}\": \"New {0}\"\n}\n");
    f.file("lingue/en.json", "{ rotto");
    f.file("lingue/_delta_en.json", "{}");
    assert_eq!(aggiungi(&f.p, "en", false), 1);
    assert_eq!(f.leggi("lingue/en.json"), "{ rotto");
    // lingue che il programma non ha (o l'italiano, che non ha catalogo)
    assert_eq!(aggiungi(&f.p, "it", false), 2);
    assert_eq!(aggiungi(&f.p, "../en", false), 2);
}

#[test]
fn lingue_attese_sono_quelle_del_programma() {
    let l = lingue_attese();
    assert_eq!(l.len(), 26);
    assert!(!l.contains(&"it".to_string()));
    let p = Progetto { radice: vera_radice() };
    for c in &l {
        assert!(p.catalogo(c).is_file(), "{c}");
    }
}

#[test]
fn i_sorgenti_veri_si_leggono() {
    // oggi i sorgenti sono a meta' (altri moduli in scrittura): devono comunque leggersi senza errori
    let p = Progetto { radice: vera_radice() };
    let testi = p.testi();
    assert!(testi.file > 0);
    assert_eq!(testi.errori, Vec::<String>::new());
    assert!(p.sorgenti().iter().all(|f| f.file_name().unwrap() != "prove.rs"));
}

// --- cancelli del rilascio: i sorgenti e i cataloghi veri ----------------------------------------
// Ignorati finche' la riscrittura non e' finita (i moduli sono ancora in scrittura). Prima del
// rilascio: `cargo test -p xtask -- --ignored` (o `cargo run -p xtask -- lingue controlla`).

// tests/test_lingue.py::TestCataloghi
#[test]
#[ignore = "cancello del rilascio: lancia `cargo run -p xtask -- lingue estrai` dopo un cambio di testi"]
fn test_chiavi_estratte_aggiornate() {
    // un testo nuovo nel codice senza `lingue estrai` = chi traduce non lo vede
    let p = Progetto { radice: vera_radice() };
    let salvate: Vec<String> =
        serde_json::from_str(&fs::read_to_string(p.lingue().join("_chiavi.json")).unwrap()).unwrap();
    assert_eq!(p.testi().attese(), salvate);
}

// tests/test_lingue.py::TestCataloghi
#[test]
#[ignore = "cancello del rilascio: ogni testo del codice tradotto in ogni lingua"]
fn test_ogni_lingua_ha_un_catalogo_senza_errori() {
    let p = Progetto { radice: vera_radice() };
    let testi = p.testi();
    assert_eq!(testi.errori, Vec::<String>::new());
    let attese = testi.attese();
    for codice in lingue_attese() {
        assert_eq!(p.esamina(&codice, &attese).errori, Vec::<String>::new(), "{codice}");
    }
}
