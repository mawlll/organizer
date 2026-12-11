// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi del tema: palette identica a tema.py, scelta salvata o del sistema, impostazioni.

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use organizer_core::ambiente::Sistema;
use organizer_core::processo::{EseguiFinto, Uscita};
use organizer_core::prova::Prova;

use super::*;

/// I comandi lanciati dal codice sotto collaudo, con una risposta finta per ognuno.
fn comandi_finti(
    p: &Prova,
    risposta: impl Fn(&[String]) -> io::Result<Uscita> + Send + Sync + 'static,
) -> Arc<Mutex<Vec<Vec<String>>>> {
    let visti = Arc::new(Mutex::new(Vec::new()));
    let copia = Arc::clone(&visti);
    let finto: EseguiFinto = Arc::new(move |comando, _| {
        copia.lock().unwrap().push(comando.to_vec());
        risposta(comando)
    });
    p.innesta("processo.esegui", finto);
    visti
}

fn uscita(codice: i32, out: &str) -> io::Result<Uscita> {
    Ok(Uscita { codice: Some(codice), out: out.to_string(), err: String::new() })
}

#[test]
fn palette_uguale_a_tema_py() {
    // i valori esadecimali di strumenti/tema.py, letti dal file: un colore cambiato la' va cambiato qui
    let py = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../strumenti/tema.py");
    let Ok(testo) = std::fs::read_to_string(&py) else {
        return; // sorgente Python assente (compilazione fuori dal progetto): niente da confrontare
    };
    let blocco = |nome: &str| -> String {
        let inizio = testo.find(&format!("\"{nome}\": dict(")).unwrap();
        let resto = &testo[inizio..];
        resto[..resto.find("),").unwrap_or(resto.len())].to_string()
    };
    for (nome, palette) in [("chiaro", &CHIARO), ("scuro", &SCURO)] {
        let b = blocco(nome);
        for (chiave, colore) in palette.voci() {
            let cerca = format!("{chiave}=\"#");
            let pos = b.find(&cerca).unwrap_or_else(|| panic!("{nome}.{chiave} manca in tema.py"));
            let esadecimale = &b[pos + cerca.len() - 1..pos + cerca.len() + 6];
            assert_eq!(esa(esadecimale), colore, "{nome}.{chiave}");
        }
        assert_eq!(b.matches("=\"#").count(), 20, "tema.py ha colori che qui mancano ({nome})");
    }
}

#[test]
fn esadecimali() {
    assert_eq!(esa("#0b7a5e"), Color32::from_rgb(0x0b, 0x7a, 0x5e));
    assert_eq!(esa("#FFFFFF"), Color32::WHITE);
    assert_eq!(esa("rotto"), Color32::MAGENTA);
    assert_eq!(Tema::da_nome("scuro"), Some(Tema::Scuro));
    assert_eq!(Tema::da_nome("blu"), None);
    assert_eq!(Tema::Chiaro.altro(), Tema::Scuro);
    assert_eq!(SCURO.accento, esa("#2ee6a6"));
}

#[test]
fn tema_salvato_poi_quello_del_sistema() {
    let p = Prova::nuova();
    p.sistema(Sistema::Windows);
    p.innesta("tema.registro", Some(0u32)); // sistema scuro
    assert_eq!(leggi_scelta(&p.d), Tema::Scuro); // niente impostazioni: quello del sistema
    salva_scelta(&p.d, Tema::Chiaro).unwrap();
    assert_eq!(leggi_scelta(&p.d), Tema::Chiaro);
    std::fs::write(p.d.join("settings.json"), r#"{"tema": "viola"}"#).unwrap();
    assert_eq!(leggi_scelta(&p.d), Tema::Scuro); // nome sconosciuto: sistema
    std::fs::write(p.d.join("settings.json"), "[1, 2]").unwrap();
    assert_eq!(leggi_scelta(&p.d), Tema::Scuro); // non e' un dizionario (in Python: errore all'avvio)
    std::fs::write(p.d.join("settings.json"), "{rotto").unwrap();
    assert_eq!(leggi_scelta(&p.d), Tema::Scuro);
}

#[test]
fn tema_di_windows_dal_registro() {
    let p = Prova::nuova();
    p.sistema(Sistema::Windows);
    p.innesta("tema.registro", Some(1u32));
    assert_eq!(tema_di_sistema(), Tema::Chiaro);
    p.innesta("tema.registro", Some(0u32));
    assert_eq!(tema_di_sistema(), Tema::Scuro);
    p.innesta("tema.registro", None::<u32>); // chiave che non c'e': chiaro
    assert_eq!(tema_di_sistema(), Tema::Chiaro);
}

#[test]
fn tema_del_mac() {
    let p = Prova::nuova();
    p.sistema(Sistema::Mac);
    let visti = comandi_finti(&p, |_| uscita(0, "Dark\n"));
    assert_eq!(tema_di_sistema(), Tema::Scuro);
    assert_eq!(visti.lock().unwrap()[0], ["defaults", "read", "-g", "AppleInterfaceStyle"]);
    comandi_finti(&p, |_| uscita(1, "")); // aspetto chiaro: la chiave non c'e'
    assert_eq!(tema_di_sistema(), Tema::Chiaro);
    comandi_finti(&p, |_| Err(io::Error::from(io::ErrorKind::NotFound)));
    assert_eq!(tema_di_sistema(), Tema::Chiaro);
}

#[test]
fn tema_di_linux() {
    let p = Prova::nuova();
    p.sistema(Sistema::Linux);
    p.ambiente("GTK_THEME", Some("Adwaita:dark"));
    let visti = comandi_finti(&p, |_| uscita(0, "'default'"));
    assert_eq!(tema_di_sistema(), Tema::Scuro);
    assert!(visti.lock().unwrap().is_empty()); // GTK_THEME basta
    p.ambiente("GTK_THEME", None);
    let visti = comandi_finti(&p, |c| uscita(0, if c[3] == "gtk-theme" { "'Yaru-dark'" } else { "'default'" }));
    assert_eq!(tema_di_sistema(), Tema::Scuro);
    assert_eq!(visti.lock().unwrap().len(), 2);
    comandi_finti(&p, |_| uscita(0, "'prefer-dark'\n"));
    assert_eq!(tema_di_sistema(), Tema::Scuro);
    comandi_finti(&p, |_| uscita(0, "'default'"));
    assert_eq!(tema_di_sistema(), Tema::Chiaro);
    let visti = comandi_finti(&p, |_| Err(io::Error::from(io::ErrorKind::NotFound)));
    assert_eq!(tema_di_sistema(), Tema::Chiaro);
    assert_eq!(visti.lock().unwrap().len(), 1); // gsettings che manca: non si riprova
}

// tests/test_debug_052.py::Revisione3
#[test]
fn test_impostazioni_occupate_non_si_perdono() {
    let p = Prova::nuova();
    let f = p.d.join("settings.json");
    std::fs::write(&f, r#"{"tmdb": "k", "tema": "chiaro"}"#).unwrap();
    p.innesta("tema.leggi_testo", io::ErrorKind::PermissionDenied);
    let e = salva_valore(&p.d, "tema", "scuro").unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
    p.togli_innesto("tema.leggi_testo");
    assert!(
        std::fs::read_to_string(&f).unwrap().contains(r#""tmdb":"k""#)
            || std::fs::read_to_string(&f).unwrap().contains(r#""tmdb": "k""#)
    );
    std::fs::write(&f, "{rotto").unwrap();
    salva_valore(&p.d, "tema", "scuro").unwrap();
    assert!(p.d.join("settings.broken").exists());
    assert_eq!(leggi_scelta(&p.d), Tema::Scuro);
}

// tests/test_nuove_010.py::TestImpostazioni (la parte del tema; le preimpostazioni sono di `impostazioni`)
#[test]
fn test_non_tocca_tema_e_chiave() {
    let p = Prova::nuova();
    std::fs::create_dir_all(&p.dati).unwrap(); // come cartella_dati() di Python
    salva_valore(&p.dati, "tmdb", "chiave-finta").unwrap();
    salva_scelta(&p.dati, Tema::Scuro).unwrap();
    assert_eq!(leggi_valore(&p.dati, "tmdb"), "chiave-finta");
    assert_eq!(leggi_valore(&p.dati, "tema"), "scuro");
    assert_eq!(leggi_valore(&p.dati, "manca"), "");
    // formato identico a quello di Python: un dizionario JSON, nessun file temporaneo lasciato
    let d: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(p.dati.join("settings.json")).unwrap()).unwrap();
    assert_eq!(d, serde_json::json!({"tmdb": "chiave-finta", "tema": "scuro"}));
    let avanzi: Vec<_> = std::fs::read_dir(&p.dati)
        .unwrap()
        .flatten()
        .filter(|v| v.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(avanzi.is_empty());
}

#[test]
fn valori_come_python() {
    let p = Prova::nuova();
    std::fs::write(p.d.join("settings.json"), r#"{"a": true, "b": false, "c": 0, "d": 5, "e": null, "f": ""}"#)
        .unwrap();
    assert_eq!(leggi_valore(&p.d, "a"), "True");
    assert_eq!(leggi_valore(&p.d, "b"), "");
    assert_eq!(leggi_valore(&p.d, "c"), "");
    assert_eq!(leggi_valore(&p.d, "d"), "5");
    assert_eq!(leggi_valore(&p.d, "e"), "");
    assert_eq!(leggi_valore(&p.d, "f"), "");
}

#[test]
fn stile_con_i_colori_della_palette() {
    let mut s = egui::Style::default();
    stile(&mut s, &SCURO, true);
    assert!(s.visuals.dark_mode);
    assert_eq!(s.visuals.panel_fill, SCURO.fondo);
    assert_eq!(s.visuals.selection.bg_fill, SCURO.selezione);
    assert_eq!(s.visuals.widgets.active.bg_stroke.color, SCURO.accento); // il fuoco si vede
    stile(&mut s, &CHIARO, false);
    assert!(!s.visuals.dark_mode);
    assert_eq!(s.visuals.window_fill, CHIARO.carta);
}

#[test]
fn aspetti_con_nome_e_etichetta_distinti() {
    let mut nomi: Vec<&str> = Aspetto::TUTTI.iter().map(|a| a.nome()).collect();
    let mut etichette: Vec<&str> = Aspetto::TUTTI.iter().map(|a| a.etichetta()).collect();
    nomi.sort_unstable();
    nomi.dedup();
    etichette.sort_unstable();
    etichette.dedup();
    assert_eq!((nomi.len(), etichette.len()), (7, 7));
    for a in Aspetto::TUTTI {
        assert_eq!(Aspetto::da_nome(a.nome()), Some(a));
    }
    assert_eq!(Aspetto::da_nome("neon"), None);
}

#[test]
fn aspetto_salvato_poi_il_vetro() {
    let p = Prova::nuova();
    assert_eq!(leggi_aspetto(&p.d), Aspetto::Vetro); // niente impostazioni
    salva_valore(&p.d, "aspetto", "oceano").unwrap();
    assert_eq!(leggi_aspetto(&p.d), Aspetto::Oceano);
    // il tema chiaro/scuro salvato non si perde
    salva_scelta(&p.d, Tema::Scuro).unwrap();
    assert_eq!(leggi_aspetto(&p.d), Aspetto::Oceano);
    assert_eq!(leggi_scelta(&p.d), Tema::Scuro);
    std::fs::write(p.d.join("settings.json"), r#"{"aspetto": "neon"}"#).unwrap();
    assert_eq!(leggi_aspetto(&p.d), Aspetto::Vetro); // nome sconosciuto
}

#[test]
fn colori_semitrasparenti_e_tinte_pienamente_leggibili() {
    // il vetro e' semitrasparente, gli altri aspetti no
    let (chiaro, scuro) = (&VETRO_CHIARO, &VETRO_SCURO);
    assert!(chiaro.carta.a() < 255 && scuro.carta.a() < 255);
    assert_eq!((chiaro.testo.a(), scuro.testo.a(), chiaro.accento.a()), (255, 255, 255));
    for p in [&CONTRASTO_CHIARO, &CONTRASTO_SCURO, &OCEANO_CHIARO, &OCEANO_SCURO, &TRAMONTO_CHIARO, &TRAMONTO_SCURO, &BOSCO_CHIARO, &BOSCO_SCURO, &LAVANDA_CHIARO, &LAVANDA_SCURO] {
        for (nome, c) in p.voci() {
            assert_eq!(c.a(), 255, "{nome} non e' opaco");
        }
    }
    // pieno sopra qualunque base resta se stesso; trasparente lascia la base
    let base = esa("#102030");
    assert_eq!(sopra(esa("#ffffff"), base), esa("#ffffff"));
    assert_eq!(sopra(Color32::TRANSPARENT, base), base);
    let meta = sopra(esa_a("#ffffff", 128), esa("#000000"));
    assert!((120..=135).contains(&meta.r()));
}

/// Il testo sul vetro, sopra la parte piu' chiara e piu' scura dello sfondo, resta leggibile.
#[test]
fn testo_leggibile_su_ogni_aspetto() {
    fn luce(c: Color32) -> f32 {
        let f = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b())
    }
    let rapporto = |a: Color32, b: Color32| {
        let (x, y) = (luce(a), luce(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    };
    let tutte: [(&str, &Palette); 14] = [
        ("contrasto chiaro", &CONTRASTO_CHIARO),
        ("contrasto scuro", &CONTRASTO_SCURO),
        ("classico chiaro", &CHIARO),
        ("classico scuro", &SCURO),
        ("vetro chiaro", &VETRO_CHIARO),
        ("vetro scuro", &VETRO_SCURO),
        ("oceano chiaro", &OCEANO_CHIARO),
        ("oceano scuro", &OCEANO_SCURO),
        ("tramonto chiaro", &TRAMONTO_CHIARO),
        ("tramonto scuro", &TRAMONTO_SCURO),
        ("bosco chiaro", &BOSCO_CHIARO),
        ("bosco scuro", &BOSCO_SCURO),
        ("lavanda chiaro", &LAVANDA_CHIARO),
        ("lavanda scuro", &LAVANDA_SCURO),
    ];
    for (nome, p) in tutte {
        let carta = sopra(p.carta, p.fondo);
        assert!(rapporto(p.testo, carta) >= 7.0, "{nome}: testo su carta");
        assert!(rapporto(p.tenue, carta) >= 4.5, "{nome}: testo tenue su carta");
        assert!(rapporto(p.accento_testo, p.accento) >= 4.5, "{nome}: testo sul pulsante accento");
        assert!(rapporto(p.accento, carta) >= 3.0, "{nome}: accento su carta");
    }
}

#[test]
fn scala_salvata_solo_fra_quelle_ammesse() {
    let p = Prova::nuova();
    assert_eq!(leggi_scala(&p.d), 1.0);
    salva_valore(&p.d, "scala", "1.25").unwrap();
    assert_eq!(leggi_scala(&p.d), 1.25);
    salva_valore(&p.d, "scala", "9").unwrap();
    assert_eq!(leggi_scala(&p.d), 1.0); // fuori elenco: 100%
    assert_eq!(testo_scala(1.25), "125%");
}
