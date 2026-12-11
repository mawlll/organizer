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
    assert_eq!(Tema::Scuro.palette().accento, esa("#2ee6a6"));
}

#[test]
fn tema_salvato_poi_quello_del_sistema() {
    let p = Prova::nuova();
    p.sistema(Sistema::Windows);
    p.innesta("tema.registro", Some(0u32)); // sistema scuro
    assert_eq!(leggi_scelta(&p.d), Tema::Scuro); // niente impostazioni: quello del sistema
    salva_scelta(&p.d, Tema::Chiaro).unwrap();
    assert_eq!(leggi_scelta(&p.d), Tema::Chiaro);
    std::fs::write(p.d.join("impostazioni.json"), r#"{"tema": "viola"}"#).unwrap();
    assert_eq!(leggi_scelta(&p.d), Tema::Scuro); // nome sconosciuto: sistema
    std::fs::write(p.d.join("impostazioni.json"), "[1, 2]").unwrap();
    assert_eq!(leggi_scelta(&p.d), Tema::Scuro); // non e' un dizionario (in Python: errore all'avvio)
    std::fs::write(p.d.join("impostazioni.json"), "{rotto").unwrap();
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
    let f = p.d.join("impostazioni.json");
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
    assert!(p.d.join("impostazioni.rotto").exists());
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
        serde_json::from_str(&std::fs::read_to_string(p.dati.join("impostazioni.json")).unwrap()).unwrap();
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
    std::fs::write(p.d.join("impostazioni.json"), r#"{"a": true, "b": false, "c": 0, "d": 5, "e": null, "f": ""}"#)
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
