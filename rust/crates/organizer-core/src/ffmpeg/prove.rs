// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi di ffmpeg gestito: nessuna rete vera (`rete.scarica` finto), nessun comando vero.

use std::io::{Cursor, Write};
use std::sync::{Arc, Mutex};

use serde_json::json;
use zip::write::SimpleFileOptions;

use super::*;
use crate::ambiente::Sistema;
use crate::processo::{EseguiFinto, Opzioni, RigheFinto, Uscita};
use crate::prova::Prova;
use crate::rete::ScaricaFinto;

const BASE: &str = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/";
const WIN80: &str = "ffmpeg-n8.0-latest-win64-gpl-8.0.zip";
const WIN71: &str = "ffmpeg-n7.1-latest-win64-gpl-7.1.zip";
const LIN80: &str = "ffmpeg-n8.0-latest-linux64-gpl-8.0.tar.xz";

fn sha(dati: &[u8]) -> String {
    Sha256::digest(dati).iter().map(|b| format!("{b:02x}")).collect()
}

fn zip_con(voci: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (nome, dati) in voci {
        z.start_file(*nome, SimpleFileOptions::default()).unwrap();
        z.write_all(dati).unwrap();
    }
    z.finish().unwrap().into_inner()
}

fn archivio_buono() -> Vec<u8> {
    zip_con(&[
        ("ffmpeg-n8.0-latest-win64-gpl-8.0/bin/ffmpeg.exe", b"FFMPEG-FINTO"),
        ("ffmpeg-n8.0-latest-win64-gpl-8.0/bin/ffprobe.exe", b"FFPROBE-FINTO"),
        ("ffmpeg-n8.0-latest-win64-gpl-8.0/bin/ffplay.exe", b"non serve"),
        ("ffmpeg-n8.0-latest-win64-gpl-8.0/doc/ffmpeg.exe", b"non in bin"),
        ("ffmpeg-n8.0-latest-win64-gpl-8.0/LICENSE.txt", b"GPL"),
    ])
}

fn asset(nome: &str, data: &str) -> Value {
    json!({"name": nome, "browser_download_url": format!("{BASE}{nome}"), "size": 1234, "updated_at": format!("{data}T12:00:00Z")})
}

fn release(data: &str) -> Value {
    json!({
        "tag_name": "latest",
        "published_at": format!("{data}T13:00:00Z"),
        "assets": [
            asset(WIN71, data),
            asset(WIN80, data),
            asset(LIN80, data),
            asset("ffmpeg-n8.0-latest-win64-gpl-shared-8.0.zip", data),
            asset("ffmpeg-master-latest-win64-gpl.zip", data),
            asset("ffmpeg-n8.0-latest-winarm64-gpl-8.0.zip", data),
            {"name": "ffmpeg-n9.9-latest-win64-gpl-9.9.zip", "browser_download_url": "https://altro.example/x.zip", "updated_at": "2026-12-10T00:00:00Z"},
            asset("checksums.sha256", data),
        ]
    })
}

/// Rete finta: API, impronte e archivio. `somme` = testo di checksums.sha256.
fn rete_finta(p: &Prova, rel: Value, somme: String, archivio: Vec<u8>) -> Arc<Mutex<Vec<String>>> {
    let chiesti = Arc::new(Mutex::new(Vec::new()));
    let c = chiesti.clone();
    let finto: ScaricaFinto = Arc::new(move |r| {
        c.lock().unwrap().push(r.url.clone());
        if r.url == API {
            Ok(serde_json::to_vec(&rel).unwrap())
        } else if r.url.ends_with("/checksums.sha256") {
            Ok(somme.clone().into_bytes())
        } else if r.url.ends_with(WIN80) {
            Ok(archivio.clone())
        } else {
            Err(ErroreRete::Http(404))
        }
    });
    p.innesta("rete.scarica", finto);
    chiesti
}

fn windows(p: &Prova) {
    p.sistema(Sistema::Windows);
    p.innesta("ffmpeg.arch", "x86_64");
    let versione: EseguiFinto = Arc::new(|c, _| {
        let out = if c.iter().any(|a| a == "-version") { "ffmpeg version n8.0-finto Copyright (c) 2000-2026\n" } else { "" };
        Ok(Uscita { codice: Some(0), out: out.to_string(), err: String::new() })
    });
    p.innesta("processo.esegui", versione);
    p.innesta("processo.trova", Arc::new(|_: &str| None) as processo::TrovaFinto);
}

#[test]
fn sceglie_il_ramo_stabile_piu_alto_per_il_sistema() {
    let r = release("2026-12-10");
    let b = scegli_build(&r, "win64").unwrap();
    assert_eq!(b.ramo, "8.0");
    assert_eq!(b.nome_file, WIN80);
    assert_eq!(b.data, "2026-12-10");
    assert!(b.sha256.is_empty());
    let l = scegli_build(&r, "linux64").unwrap();
    assert_eq!(l.nome_file, LIN80);
    assert_eq!(scegli_build(&r, "winarm64").unwrap().ramo, "8.0");
    // niente build per questa piattaforma, nemmeno dall'indirizzo di un altro sito (9.9)
    assert!(scegli_build(&r, "linuxarm64").is_none());
    assert!(scegli_build(&json!({}), "win64").is_none());
}

#[test]
fn impronta_di_github_se_c_e() {
    let mut r = release("2026-12-10");
    let s = "a".repeat(64);
    r["assets"][1]["digest"] = json!(format!("sha256:{s}"));
    assert_eq!(scegli_build(&r, "win64").unwrap().sha256, s);
    r["assets"][1]["digest"] = json!("sha256:corta");
    assert!(scegli_build(&r, "win64").unwrap().sha256.is_empty());
}

#[test]
fn piattaforme() {
    assert_eq!(piattaforma_per(Sistema::Windows, "x86_64"), Some("win64"));
    assert_eq!(piattaforma_per(Sistema::Windows, "aarch64"), Some("winarm64"));
    assert_eq!(piattaforma_per(Sistema::Linux, "x86_64"), Some("linux64"));
    assert_eq!(piattaforma_per(Sistema::Linux, "aarch64"), Some("linuxarm64"));
    assert_eq!(piattaforma_per(Sistema::Mac, "aarch64"), None);
    assert_eq!(piattaforma_per(Sistema::Linux, "riscv64"), None);
}

#[test]
fn impronte_dal_file_della_release() {
    let s = "0123456789abcdef".repeat(4);
    let testo = format!("{s}  {WIN80}\n{}  {LIN80}\n", "f".repeat(64));
    assert_eq!(impronta_da_somme(&testo, WIN80), Some(s.clone()));
    assert_eq!(impronta_da_somme(&format!("{} *{WIN80}", s.to_uppercase()), WIN80), Some(s));
    assert_eq!(impronta_da_somme(&testo, "altro.zip"), None);
    assert_eq!(impronta_da_somme("corta  x.zip", "x.zip"), None);
}

#[test]
fn quando_proporre_un_aggiornamento() {
    let i = Installata { ramo: "8.0".into(), data: "2026-12-01".into(), sha256: "a".repeat(64), nome_file: WIN80.into() };
    let b = |ramo: &str, data: &str, s: char| Build {
        ramo: ramo.into(),
        nome_file: WIN80.into(),
        url: format!("{BASE}{WIN80}"),
        sha256: s.to_string().repeat(64),
        data: data.into(),
        byte: 0,
    };
    assert!(!da_aggiornare(&i, &b("8.0", "2026-12-01", 'a')));
    assert!(!da_aggiornare(&i, &b("8.0", "2026-12-07", 'b'))); // ricostruita da 6 giorni: no
    assert!(da_aggiornare(&i, &b("8.0", "2026-12-08", 'b')));
    assert!(!da_aggiornare(&i, &b("8.0", "2026-12-30", 'a'))); // stessa build
    assert!(da_aggiornare(&i, &b("8.1", "2026-12-02", 'b')));
    assert!(da_aggiornare(&i, &b("10.0", "2026-12-02", 'b'))); // 10 > 8 come numeri
    assert!(!da_aggiornare(&i, &b("7.1", "2027-01-30", 'b'))); // ramo piu' vecchio: mai
    assert_eq!(giorni("1970-01-01"), Some(0));
    assert_eq!(giorni("2026-03-01").unwrap() - giorni("2026-02-28").unwrap(), 1);
    assert_eq!(giorni("2024-03-01").unwrap() - giorni("2024-02-28").unwrap(), 2);
    assert_eq!(giorni("2026-13-01"), None);
}

#[test]
fn versione_dalla_prima_riga() {
    assert_eq!(leggi_versione("ffmpeg version n8.0.1-3-gabc Copyright (c)\nbuilt with"), "n8.0.1-3-gabc");
    assert_eq!(leggi_versione("ffmpeg version 7.1 Copyright"), "7.1");
    assert_eq!(leggi_versione("altro programma"), "");
    assert_eq!(leggi_versione(""), "");
}

#[test]
fn installa_verifica_ed_estrae_solo_ffmpeg_e_ffprobe() {
    let p = Prova::nuova();
    windows(&p);
    assert_eq!(stato(), Stato::Mancante);
    assert!(programmi().is_none());
    let a = archivio_buono();
    let chiesti = rete_finta(&p, release("2026-12-10"), format!("{}  {WIN80}\n", sha(&a)), a);
    let avanzamenti = Mutex::new(Vec::new());
    let r = installa(&Ferma::nuovo(), &|f, t| avanzamenti.lock().unwrap().push((f, t))).unwrap();
    assert_eq!(r, "8.0 del 2026-12-10");
    let c = cartella();
    assert_eq!(fs::read(c.join("ffmpeg.exe")).unwrap(), b"FFMPEG-FINTO");
    assert_eq!(fs::read(c.join("ffprobe.exe")).unwrap(), b"FFPROBE-FINTO");
    let mut nomi: Vec<String> = fs::read_dir(&c).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    nomi.sort();
    assert_eq!(nomi, ["ffmpeg.exe", "ffprobe.exe", "stato.json"]); // niente ffplay, niente archivio
    assert!(!avanzamenti.lock().unwrap().is_empty());
    assert_eq!(chiesti.lock().unwrap().len(), 3);
    match stato() {
        Stato::Gestito { versione, installata } => {
            assert_eq!(versione, "n8.0-finto");
            assert_eq!(installata.ramo, "8.0");
            assert_eq!(installata.data, "2026-12-10");
        }
        s => panic!("stato {s:?}"),
    }
    assert_eq!(programmi().unwrap(), (c.join("ffmpeg.exe"), Some(c.join("ffprobe.exe"))));
    // stessa build: aggiornato; una build di 8 giorni dopo: nuova
    assert_eq!(controlla(), Ok(Controllo::Aggiornato));
    let a2 = zip_con(&[("x/bin/ffmpeg.exe", b"NUOVO")]);
    rete_finta(&p, release("2026-12-18"), format!("{}  {WIN80}\n", sha(&a2)), a2);
    assert_eq!(controlla(), Ok(Controllo::Nuova("8.0 del 2026-12-18".into())));
    installa(&Ferma::nuovo(), &|_, _| {}).unwrap();
    assert_eq!(fs::read(c.join("ffmpeg.exe")).unwrap(), b"NUOVO");
    togli(&Ferma::nuovo()).unwrap();
    assert!(!c.exists());
    assert_eq!(stato(), Stato::Mancante);
}

#[test]
fn impronta_sbagliata_non_installa_niente() {
    let p = Prova::nuova();
    windows(&p);
    let a = archivio_buono();
    rete_finta(&p, release("2026-12-10"), format!("{}  {WIN80}\n", "0".repeat(64)), a);
    let e = installa(&Ferma::nuovo(), &|_, _| {}).unwrap_err();
    assert_eq!(e, t("il file scaricato non corrisponde all'impronta: non installato"));
    let c = cartella();
    assert!(!c.join("ffmpeg.exe").exists());
    assert!(!c.join(".scaricando.zip").exists());
    assert!(leggi_installata().is_none());
    // impronte diverse fra GitHub e il file della release: niente
    let a = archivio_buono();
    let mut r = release("2026-12-10");
    r["assets"][1]["digest"] = json!(format!("sha256:{}", "b".repeat(64)));
    rete_finta(&p, r, format!("{}  {WIN80}\n", sha(&a)), a);
    assert_eq!(installa(&Ferma::nuovo(), &|_, _| {}).unwrap_err(), t("le impronte della build non coincidono"));
    // nessun file delle impronte per la build
    let a = archivio_buono();
    rete_finta(&p, release("2026-12-10"), format!("{}  altro.zip\n", sha(&a)), a);
    assert_eq!(installa(&Ferma::nuovo(), &|_, _| {}).unwrap_err(), t("impronta della build non trovata"));
}

#[test]
fn archivio_senza_ffmpeg_in_bin_e_fermato() {
    let p = Prova::nuova();
    windows(&p);
    let a = zip_con(&[("x/doc/ffmpeg.exe", b"no"), ("x/bin/../ffmpeg.exe", b"no")]);
    rete_finta(&p, release("2026-12-10"), format!("{}  {WIN80}\n", sha(&a)), a);
    assert_eq!(installa(&Ferma::nuovo(), &|_, _| {}).unwrap_err(), t("l'archivio non contiene ffmpeg"));
    assert!(fs::read_dir(cartella()).unwrap().next().is_none());
    let a = archivio_buono();
    rete_finta(&p, release("2026-12-10"), format!("{}  {WIN80}\n", sha(&a)), a);
    let f = Ferma::nuovo();
    f.ferma();
    assert_eq!(installa(&f, &|_, _| {}).unwrap_err(), t("fermato dall'utente"));
    assert!(leggi_installata().is_none());
}

#[test]
fn senza_rete_non_ho_potuto_controllare() {
    let p = Prova::nuova();
    windows(&p);
    assert_eq!(controlla(), Err(t("GitHub non raggiungibile: controlla la connessione")));
    assert!(installa(&Ferma::nuovo(), &|_, _| {}).is_err());
    // l'ora del controllo e' segnata: il prossimo automatico fra un giorno
    assert!(!da_controllare());
    impostazioni::metti("ffmpeg_ultimo_controllo", json!(0)).unwrap();
    assert!(da_controllare());
    impostazioni::metti("ffmpeg_controllo_automatico", json!(false)).unwrap();
    assert!(!da_controllare());
}

#[test]
fn tar_di_linux_solo_bin() {
    let _p = Prova::nuova();
    let mut b = tar::Builder::new(Vec::new());
    for (nome, dati) in [
        ("ffmpeg-n8.0-latest-linux64-gpl-8.0/bin/ffmpeg", &b"F"[..]),
        ("ffmpeg-n8.0-latest-linux64-gpl-8.0/bin/ffprobe", b"P"),
        ("ffmpeg-n8.0-latest-linux64-gpl-8.0/man/ffmpeg", b"no"),
    ] {
        let mut h = tar::Header::new_gnu();
        h.set_size(dati.len() as u64);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, nome, dati).unwrap();
    }
    let dati = b.into_inner().unwrap();
    let dest = _p.d.join("out");
    fs::create_dir_all(&dest).unwrap();
    let voluti = ["ffmpeg".to_string(), "ffprobe".to_string()];
    let trovati = estrai_tar(&dati[..], &dest, &voluti).unwrap();
    assert_eq!(trovati, ["ffmpeg", "ffprobe"]);
    assert_eq!(fs::read(dest.join("ffmpeg.nuovo")).unwrap(), b"F");
}

#[test]
fn programma_del_sistema_si_usa_ma_non_si_toglie() {
    let p = Prova::nuova();
    windows(&p);
    let vero = p.file("bin/ffmpeg.exe", "x");
    let v = vero.clone();
    p.innesta("processo.trova", Arc::new(move |n: &str| (n == "ffmpeg").then(|| v.clone())) as processo::TrovaFinto);
    assert_eq!(stato(), Stato::Sistema { percorso: vero.clone(), versione: "n8.0-finto".into() });
    assert_eq!(programmi().unwrap(), (vero.clone(), None));
    togli(&Ferma::nuovo()).unwrap();
    assert!(vero.exists());
}

#[test]
fn mac_con_homebrew() {
    let p = Prova::nuova();
    p.sistema(Sistema::Mac);
    p.innesta("pacchetti_linux.brew", Some("/opt/homebrew/bin/brew".to_string()));
    p.innesta("processo.trova", Arc::new(|_: &str| None) as processo::TrovaFinto);
    let installato = Arc::new(Mutex::new(false));
    let i = installato.clone();
    let esegui: EseguiFinto = Arc::new(move |c: &[String], _: &Opzioni| {
        let out = match c.get(1).map(String::as_str) {
            Some("list") if *i.lock().unwrap() => "ffmpeg 8.0_1\n",
            Some("outdated") => "ffmpeg (8.0_1) < 8.0.1\n",
            _ => "",
        };
        let codice = if c.get(1).map(String::as_str) == Some("list") && !*i.lock().unwrap() { 1 } else { 0 };
        Ok(Uscita { codice: Some(codice), out: out.into(), err: String::new() })
    });
    p.innesta("processo.esegui", esegui);
    let lanciati = Arc::new(Mutex::new(Vec::new()));
    let (l, i) = (lanciati.clone(), installato.clone());
    let righe: RigheFinto = Arc::new(move |c| {
        l.lock().unwrap().push(c.join(" "));
        *i.lock().unwrap() = c.get(1).map(String::as_str) != Some("uninstall");
        Ok((vec!["==> Pouring ffmpeg".into()], Uscita { codice: Some(0), ..Default::default() }))
    });
    p.innesta("processo.righe", righe);
    assert_eq!(stato(), Stato::Mancante);
    assert_eq!(installa(&Ferma::nuovo(), &|_, _| {}), Ok("8.0_1".into()));
    assert_eq!(stato(), Stato::Brew { versione: "8.0_1".into() });
    assert_eq!(controlla(), Ok(Controllo::Nuova("8.0.1".into())));
    installa(&Ferma::nuovo(), &|_, _| {}).unwrap();
    togli(&Ferma::nuovo()).unwrap();
    assert_eq!(
        *lanciati.lock().unwrap(),
        [
            "/opt/homebrew/bin/brew install ffmpeg",
            "/opt/homebrew/bin/brew upgrade ffmpeg",
            "/opt/homebrew/bin/brew uninstall ffmpeg"
        ]
    );
    // brew che fallisce: l'ultima riga del suo errore
    p.innesta(
        "processo.righe",
        Arc::new(|_: &[String]| {
            Ok((vec![], Uscita { codice: Some(1), out: String::new(), err: "Error: niente rete\n\n".into() }))
        }) as RigheFinto,
    );
    assert_eq!(installa(&Ferma::nuovo(), &|_, _| {}), Err("Homebrew: Error: niente rete".into()));
    p.innesta("pacchetti_linux.brew", None::<String>);
    assert_eq!(controlla(), Err(t("Serve Homebrew (brew.sh).")));
}

#[test]
fn mac_ffmpeg_di_homebrew_messo_a_mano_non_si_toglie() {
    let p = Prova::nuova();
    p.sistema(Sistema::Mac);
    p.innesta("pacchetti_linux.brew", Some("/opt/homebrew/bin/brew".to_string()));
    p.innesta("processo.trova", Arc::new(|_: &str| None) as processo::TrovaFinto);
    // c'era gia' prima di Organizer
    let esegui: EseguiFinto = Arc::new(|_: &[String], _: &Opzioni| {
        Ok(Uscita { codice: Some(0), out: "ffmpeg 8.0_1\n".into(), err: String::new() })
    });
    p.innesta("processo.esegui", esegui);
    let lanciati = Arc::new(Mutex::new(Vec::new()));
    let l = lanciati.clone();
    p.innesta(
        "processo.righe",
        Arc::new(move |c: &[String]| {
            l.lock().unwrap().push(c.join(" "));
            Ok((vec![], Uscita { codice: Some(0), ..Default::default() }))
        }) as RigheFinto,
    );
    assert_eq!(stato(), Stato::Sistema { percorso: PathBuf::from("ffmpeg"), versione: "8.0_1".into() });
    assert_eq!(togli(&Ferma::nuovo()), Err(t("Questo FFmpeg non l'ha installato Master Organizer: non lo tocco.")));
    // aggiornarlo si puo', ma resta di chi l'ha messo
    installa(&Ferma::nuovo(), &|_, _| {}).unwrap();
    assert!(matches!(stato(), Stato::Sistema { .. }));
    assert!(togli(&Ferma::nuovo()).is_err());
    assert_eq!(*lanciati.lock().unwrap(), ["/opt/homebrew/bin/brew upgrade ffmpeg"]);
}

#[test]
fn aggiornamento_a_meta_rimette_i_vecchi() {
    let p = Prova::nuova();
    windows(&p);
    let a = archivio_buono();
    rete_finta(&p, release("2026-12-10"), format!("{}  {WIN80}\n", sha(&a)), a);
    installa(&Ferma::nuovo(), &|_, _| {}).unwrap();
    let c = cartella();
    // ffprobe non si puo' spostare (al suo posto di riserva c'e' una cartella piena)
    fs::create_dir_all(c.join("ffprobe.exe.vecchio").join("dentro")).unwrap();
    let a2 = zip_con(&[("x/bin/ffmpeg.exe", b"NUOVO"), ("x/bin/ffprobe.exe", b"PROBE-NUOVO")]);
    rete_finta(&p, release("2026-12-18"), format!("{}  {WIN80}\n", sha(&a2)), a2);
    assert!(installa(&Ferma::nuovo(), &|_, _| {}).is_err());
    // mai un ffmpeg nuovo con un ffprobe vecchio: tutti e due i vecchi, nessun .nuovo
    assert_eq!(fs::read(c.join("ffmpeg.exe")).unwrap(), b"FFMPEG-FINTO");
    assert_eq!(fs::read(c.join("ffprobe.exe")).unwrap(), b"FFPROBE-FINTO");
    assert!(!c.join("ffmpeg.exe.nuovo").exists() && !c.join("ffprobe.exe.nuovo").exists());
    assert!(!c.join("ffmpeg.exe.vecchio").exists());
    assert_eq!(leggi_installata().unwrap().data, "2026-12-10");
}

#[test]
fn estrazione_rotta_non_lascia_file_a_meta() {
    let p = Prova::nuova();
    windows(&p);
    // ffprobe rotto (CRC sbagliato) dopo ffmpeg: ffmpeg.exe.nuovo era gia' scritto, deve sparire
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let senza = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    for (nome, dati) in [("x/bin/ffmpeg.exe", &b"FFMPEG-BUONO"[..]), ("x/bin/ffprobe.exe", b"PROBE-ROTTO")] {
        z.start_file(nome, senza).unwrap();
        z.write_all(dati).unwrap();
    }
    let mut dati = z.finish().unwrap().into_inner();
    let i = dati.windows(11).position(|w| w == b"PROBE-ROTTO").unwrap();
    dati[i] = b'X';
    let dest = p.d.join("out");
    fs::create_dir_all(&dest).unwrap();
    let archivio = p.d.join("a.zip");
    fs::write(&archivio, dati).unwrap();
    assert!(estrai(&archivio, &dest, true).is_err());
    assert!(fs::read_dir(&dest).unwrap().next().is_none(), "restano file a meta'");
}

#[test]
fn togli_con_ffmpeg_in_uso_resta_gestito() {
    let p = Prova::nuova();
    windows(&p);
    let a = archivio_buono();
    rete_finta(&p, release("2026-12-10"), format!("{}  {WIN80}\n", sha(&a)), a);
    installa(&Ferma::nuovo(), &|_, _| {}).unwrap();
    let c = cartella();
    // ffmpeg.exe non si cancella (qui: e' una cartella, come un file bloccato)
    fs::remove_file(c.join("ffmpeg.exe")).unwrap();
    fs::create_dir_all(c.join("ffmpeg.exe").join("x")).unwrap();
    assert!(togli(&Ferma::nuovo()).is_err());
    // lo stato resta: «Togli» si puo' riprovare, niente programma orfano invisibile
    assert!(leggi_installata().is_some());
    assert!(c.join("ffprobe.exe").is_file());
}
