// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi di `sicuro`. Tutto in cartelle temporanee; il "cestino" e' una cartella di prova
//! (ORGANIZER_CESTINO_PROVA), il registro pure (ORGANIZER_DATI): niente tocca file veri.

#[cfg(windows)]
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::*;
use crate::ambiente::Sistema;
use crate::base::nome;
use crate::prova::Prova;

// --- attrezzi ------------------------------------------------------------------------------------

/// I registri «cestino» scritti nel collaudo, in ordine.
fn registri(p: &Prova) -> Vec<PathBuf> {
    let mut r: Vec<PathBuf> = fs::read_dir(p.dati.join("registro"))
        .map(|v| v.flatten().map(|x| x.path()).filter(|x| nome(x).contains("_cestino_")).collect())
        .unwrap_or_default();
    r.sort();
    r
}

fn leggi(f: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(f).unwrap()).unwrap()
}

fn leggi_mappa(f: &Path) -> serde_json::Map<String, Value> {
    match leggi(f) {
        Value::Object(m) => m,
        altro => panic!("non e' un oggetto: {altro}"),
    }
}

/// `pulizia.al_cestino` (il modulo pulizia e' di un altro gruppo): un giro, ogni file al Cestino.
fn al_cestino(percorsi: &[PathBuf]) -> (usize, Vec<String>) {
    giro_cestino("Pulizia", || {
        let mut fatti = 0;
        let mut errori = Vec::new();
        for p in percorsi {
            match cestino(p, true) {
                Ok(()) => fatti += 1,
                Err(e) => errori.push(format!("{}: {e}", p.display())),
            }
        }
        (fatti, errori)
    })
}

/// `sposta_a_due_fasi` + `scrivi_registro("prova", ...)` (TestAnnullaERipristino._fai).
fn fai(mosse: &[(PathBuf, PathBuf)]) -> PathBuf {
    let fatte = sposta_a_due_fasi(mosse, None, None).unwrap();
    scrivi_registro("prova", &fatte, "").unwrap().unwrap()
}

fn testo_di(p: &Path) -> String {
    fs::read_to_string(p).unwrap()
}

fn mossa(a: &Path, b: &Path) -> (PathBuf, PathBuf) {
    (a.to_path_buf(), b.to_path_buf())
}

/// La «sola lettura» di un file.
fn sola_lettura(p: &Path, si: bool) {
    let mut perm = fs::metadata(p).unwrap().permissions();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        perm.set_mode(if si { 0o444 } else { 0o644 });
    }
    #[cfg(not(unix))]
    perm.set_readonly(si);
    fs::set_permissions(p, perm).unwrap();
}

fn in_sola_lettura(p: &Path) -> bool {
    fs::metadata(p).unwrap().permissions().readonly()
}

/// Collegamento a una cartella: giunzione su Windows (non chiede permessi), symlink altrove.
fn collega_cartella(link: &Path, bersaglio: &Path) -> bool {
    #[cfg(windows)]
    {
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(bersaglio)
            .output()
            .is_ok_and(|o| o.status.success())
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(bersaglio, link).is_ok()
    }
}

fn togli_collegamento(link: &Path) {
    if fs::remove_dir(link).is_err() {
        let _ = fs::remove_file(link);
    }
}

/// Lo scenario di tests/test_sicuro_dischi.py::Dischi: film.mkv da 100 000 byte e la cartella «altro».
struct Dischi {
    p: Prova,
    da: PathBuf,
    a: PathBuf,
}

impl Dischi {
    fn nuovi() -> Self {
        let p = Prova::nuova();
        let da = p.d.join("film.mkv");
        fs::write(&da, vec![b'x'; 100_000]).unwrap();
        let a = p.d.join("altro").join("film.mkv");
        fs::create_dir_all(a.parent().unwrap()).unwrap();
        Dischi { p, da, a }
    }

    fn altro_disco(&self) {
        self.p.innesta("sicuro.stesso_disco", false);
    }

    fn avanzi(&self) -> Vec<PathBuf> {
        fs::read_dir(self.a.parent().unwrap()).unwrap().flatten().map(|v| v.path()).collect()
    }
}

impl Drop for Dischi {
    fn drop(&mut self) {
        // niente «sola lettura» rimasta: la cartella temporanea si deve poter togliere
        for f in tutti(&self.p.t, true, None) {
            if f.is_file() {
                sola_lettura(&f, false);
            }
        }
    }
}

// --- tests/test_core.py::TestSicuro ----------------------------------------------------------------

// tests/test_core.py::TestSicuro
#[test]
fn test_cestino_mai_definitivo() {
    let p = Prova::nuova();
    let f = p.file("a.txt", "x");
    cestino(&f, true).unwrap();
    assert!(!f.exists());
    assert!(p.cestino.join("a.txt").exists());
}

// tests/test_core.py::TestSicuro
#[test]
fn test_nome_libero() {
    let p = Prova::nuova();
    p.file("a.pdf", "x");
    let mut occ = HashSet::new();
    assert_eq!(nome(&nome_libero(&p.d.join("a.pdf"), Some(&mut occ))), "a (2).pdf");
    assert_eq!(nome(&nome_libero(&p.d.join("a.pdf"), Some(&mut occ))), "a (3).pdf");
}

// tests/test_core.py::TestSicuro
#[test]
fn test_problema_nome() {
    let _p = Prova::nuova();
    assert_eq!(problema_nome("ok.txt"), None);
    for cattivo in ["a?b", "CON.txt", "fine.", "", "a:b"] {
        assert!(problema_nome(cattivo).is_some(), "{cattivo}");
    }
    // i motivi, con i testi di Python
    assert_eq!(problema_nome("..").as_deref(), Some("nome vuoto"));
    assert_eq!(problema_nome("a\u{1}b").as_deref(), Some("carattere non ammesso"));
    assert_eq!(problema_nome("a ").as_deref(), Some("finisce con spazio o punto"));
    assert_eq!(problema_nome("lpt9 .txt").as_deref(), Some("nome riservato di Windows"));
    assert_eq!(problema_nome("com10.txt"), None);
    assert_eq!(problema_nome(&"è".repeat(241)).as_deref(), Some("nome troppo lungo"));
    assert_eq!(problema_nome(&"è".repeat(240)), None);
}

// --- tests/test_storico.py::TestStorico ------------------------------------------------------------

// tests/test_storico.py::TestStorico
#[test]
fn test_un_giro_un_registro() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "AA"), p.file("sotto/b.txt", "BBB"));
    assert_eq!(al_cestino(&[a, b]), (2, vec![]));
    let r = registri(&p);
    assert_eq!(r.len(), 1);
    let d = leggi(&r[0]);
    assert_eq!(
        (d["tipo"].as_str(), d["voci"].as_array().unwrap().len(), d["annullato"].as_bool()),
        (Some("cestino"), 2, Some(false))
    );
    let nomi: HashSet<String> =
        d["voci"].as_array().unwrap().iter().map(|v| nome(Path::new(v[0].as_str().unwrap()))).collect();
    assert_eq!(nomi, HashSet::from(["a.txt".to_string(), "b.txt".to_string()]));
}

// tests/test_storico.py::TestStorico
#[test]
fn test_annulla_rimette_tutto_dov_era() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "AA"), p.file("sotto/b.txt", "BBB"));
    al_cestino(&[a.clone(), b.clone()]);
    assert_eq!(annulla_registro(&registri(&p)[0]).unwrap(), (2, vec![]));
    assert_eq!(testo_di(&a), "AA");
    assert_eq!(testo_di(&b), "BBB");
    assert_eq!(leggi(&registri(&p)[0])["annullato"], json!(true));
}

// tests/test_storico.py::TestStorico
#[test]
fn test_solo_alcuni_e_poi_il_resto() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "x"), p.file("b.txt", "x"));
    al_cestino(&[a.clone(), b.clone()]);
    let f = registri(&p)[0].clone();
    let mut d = leggi_mappa(&f);
    let (n, _prob) = annulla_cestino(&f, &mut d, Some(&[0])).unwrap();
    assert_eq!(n, 1);
    assert!(a.exists() && !b.exists());
    let d = leggi(&f);
    assert_eq!(d["annullato"], json!(false));
    assert_eq!(d["voci"].as_array().unwrap().len(), 1);
    let (n, _prob) = annulla_registro(&f).unwrap();
    assert_eq!(n, 1);
    assert!(b.exists());
}

// tests/test_storico.py::TestStorico
#[test]
fn test_non_sovrascrive_un_file_nuovo() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "vecchio");
    al_cestino(std::slice::from_ref(&a));
    fs::write(&a, "nuovo").unwrap(); // intanto e' stato ricreato
    let (n, prob) = annulla_registro(&registri(&p)[0]).unwrap();
    assert_eq!(n, 0);
    assert!(prob[0].contains("posto occupato"));
    assert_eq!(testo_di(&a), "nuovo");
    assert_eq!(leggi(&registri(&p)[0])["annullato"], json!(false)); // si puo' riprovare
}

// tests/test_storico.py::TestStorico
#[test]
fn test_cartella_ripristinata() {
    let p = Prova::nuova();
    fs::create_dir_all(p.d.join("cart").join("dentro")).unwrap(); // la Pulizia manda solo cartelle vuote
    al_cestino(&[p.d.join("cart")]);
    assert!(!p.d.join("cart").exists());
    assert_eq!(annulla_registro(&registri(&p)[0]).unwrap(), (1, vec![]));
    assert!(p.d.join("cart").join("dentro").is_dir());
}

// tests/test_storico.py::TestStorico
#[test]
fn test_svuotato_dal_cestino_e_detto() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "x");
    al_cestino(&[a]);
    for f in fs::read_dir(&p.cestino).unwrap().flatten() {
        fs::remove_file(f.path()).unwrap(); // il Cestino viene svuotato
    }
    let (n, prob) = annulla_registro(&registri(&p)[0]).unwrap();
    assert_eq!(n, 0);
    assert!(prob[0].contains("non è più nel Cestino"));
}

// tests/test_storico.py::TestStorico
#[test]
fn test_sostituzione_in_posto_non_registrata() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "x");
    giro_cestino("prova", || cestino(&a, false)).unwrap();
    assert!(registri(&p).is_empty());
}

// tests/test_storico.py::TestStorico
#[test]
fn test_cestino_fuori_da_un_giro_non_scrive() {
    let p = Prova::nuova();
    cestino(&p.file("a.txt", "x"), true).unwrap();
    assert!(registri(&p).is_empty());
}

// --- tests/test_sicuro_dischi.py::Dischi ----------------------------------------------------------

// tests/test_sicuro_dischi.py::Dischi
#[test]
fn test_senza_cestino_non_cancella() {
    let s = Dischi::nuovi();
    s.p.innesta("sicuro.senza_cestino", true);
    assert!(cestino(&s.da, true).is_err());
    assert!(s.da.exists());
    assert!(!s.p.cestino.exists());
}

// tests/test_sicuro_dischi.py::Dischi (solo Windows)
#[cfg(windows)]
#[test]
fn test_tipo_di_disco() {
    let s = Dischi::nuovi();
    // il registro di Windows vero non si legge nei collaudi: chiave «mai cambiata»
    s.p.innesta("sicuro.bitbucket", None::<HashMap<String, u64>>);
    assert!(!senza_cestino(&s.da));
    s.p.innesta("sicuro.GetDriveTypeW", 4u32);
    assert!(senza_cestino(&s.da));
}

// tests/test_sicuro_dischi.py::Dischi
#[test]
fn test_sposta_fra_dischi() {
    let s = Dischi::nuovi();
    s.altro_disco();
    sposta_file(&s.da, &s.a, false).unwrap();
    assert!(!s.da.exists());
    assert_eq!(fs::metadata(&s.a).unwrap().len(), 100_000);
    assert_eq!(s.avanzi(), vec![s.a.clone()]);
}

// tests/test_sicuro_dischi.py::Dischi (in Python passa da sposta.esegui, qui direttamente)
#[test]
fn test_copia_interrotta() {
    let s = Dischi::nuovi();
    s.altro_disco();
    let a_meta: CopiaFinta = Arc::new(|_da, tmp| {
        fs::write(tmp, vec![b'x'; 10])?;
        Err(io::Error::other("disco pieno"))
    });
    s.p.innesta("sicuro.copy2", a_meta);
    assert!(sposta_file(&s.da, &s.a, false).is_err());
    assert_eq!(fs::metadata(&s.da).unwrap().len(), 100_000);
    assert!(s.avanzi().is_empty());
}

// tests/test_sicuro_dischi.py::Dischi
#[test]
fn test_copia_corta() {
    let s = Dischi::nuovi();
    s.altro_disco();
    let corta: CopiaFinta = Arc::new(|_da, tmp| fs::write(tmp, "x"));
    s.p.innesta("sicuro.copy2", corta);
    let e = sposta_file(&s.da, &s.a, false).unwrap_err();
    assert_eq!(e.to_string(), "copia incompleta");
    assert!(s.da.exists());
    assert!(s.avanzi().is_empty());
}

// tests/test_sicuro_dischi.py::Dischi
#[test]
fn test_originale_non_cancellabile() {
    let s = Dischi::nuovi();
    sola_lettura(&s.da, true);
    s.altro_disco();
    let da = s.da.clone();
    let rifiuta: CancellaFinta =
        Arc::new(move |p| (p == da.as_path()).then(|| io::Error::new(io::ErrorKind::PermissionDenied, "in uso")));
    s.p.innesta("sicuro.unlink", rifiuta);
    let e = sposta_file(&s.da, &s.a, false).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
    assert!(s.da.exists());
    assert!(s.avanzi().is_empty());
}

// tests/test_sicuro_dischi.py::Dischi
#[test]
fn test_sola_lettura_va_sul_disco() {
    let s = Dischi::nuovi();
    sola_lettura(&s.da, true);
    s.altro_disco();
    let chiamate = Arc::new(AtomicUsize::new(0));
    let c2 = chiamate.clone();
    let fsync: Osserva = Arc::new(move |_| {
        c2.fetch_add(1, Ordering::SeqCst);
    });
    s.p.innesta("sicuro.fsync", fsync);
    sposta_file(&s.da, &s.a, true).unwrap();
    assert_eq!(chiamate.load(Ordering::SeqCst), 1);
    assert!(in_sola_lettura(&s.a)); // os.access mente a root
}

// tests/test_sicuro_dischi.py::Dischi (solo Windows)
#[cfg(windows)]
#[test]
fn test_cestino_spento_o_piccolo() {
    let s = Dischi::nuovi();
    let casi: [(&[(&str, u64)], bool); 3] = [
        (&[("NukeOnDelete", 1)], true),
        (&[("MaxCapacity", 0)], true),
        (&[("MaxCapacity", 10), ("NukeOnDelete", 0)], false),
    ];
    for (valori, atteso) in casi {
        let mappa: HashMap<String, u64> = valori.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        s.p.innesta("sicuro.bitbucket", Some(mappa));
        assert_eq!(senza_cestino(&s.da), atteso, "{valori:?}");
    }
}

// tests/test_sicuro_dischi.py::Dischi
#[test]
fn test_mai_sopra() {
    let s = Dischi::nuovi();
    fs::write(&s.a, "mio").unwrap();
    for altro in [true, false] {
        s.p.innesta("sicuro.stesso_disco", !altro);
        let e = sposta_file(&s.da, &s.a, false).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
    }
    assert_eq!(testo_di(&s.a), "mio");
    assert!(s.da.exists());
}

// --- tests/test_correzioni.py::TestAnnullaERipristino -------------------------------------------

// tests/test_correzioni.py::TestAnnullaERipristino
#[test]
fn test_annulla_scambio_e_catena() {
    let p = Prova::nuova();
    let (a, b, c) = (p.file("a.txt", "A"), p.file("b.txt", "B"), p.d.join("c.txt"));
    let reg = fai(&[mossa(&a, &b), mossa(&b, &a)]); // scambio
    assert_eq!(testo_di(&a), "B");
    assert_eq!(annulla_registro(&reg).unwrap(), (2, vec![]));
    assert_eq!(testo_di(&a), "A");
    let reg = fai(&[mossa(&b, &c), mossa(&a, &b)]); // catena a->b->c
    assert_eq!(annulla_registro(&reg).unwrap(), (2, vec![]));
    assert_eq!((testo_di(&a), testo_di(&b)), ("A".to_string(), "B".to_string()));
    assert_eq!(leggi(&reg)["annullato"], json!(true));
}

// tests/test_correzioni.py::TestAnnullaERipristino
#[test]
fn test_annullamento_parziale_si_riprova() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "A"), p.file("b.txt", "B"));
    let reg = fai(&[mossa(&a, &p.d.join("a2.txt")), mossa(&b, &p.d.join("b2.txt"))]);
    fs::rename(p.d.join("b2.txt"), p.d.join("via.txt")).unwrap(); // uno sparito
    let (n, _prob) = annulla_registro(&reg).unwrap();
    assert_eq!(n, 1);
    let d = leggi(&reg);
    assert_eq!(d["annullato"], json!(false));
    assert_eq!(d["mosse"].as_array().unwrap().len(), 1);
    fs::rename(p.d.join("via.txt"), p.d.join("b2.txt")).unwrap(); // torna: si riprova
    assert_eq!(annulla_registro(&reg).unwrap(), (1, vec![]));
    assert_eq!(p.nomi(None), vec!["a.txt", "b.txt"]);
}

// tests/test_correzioni.py::TestAnnullaERipristino
#[test]
fn test_rinomina_esclusiva_mai_sopra() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "A"), p.file("b.txt", "B"));
    let e = rinomina_esclusiva(&a, &b).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(testo_di(&b), "B");
    assert_eq!(nome(&metti_senza_sovrascrivere(&a, &b).unwrap()), "b (2).txt");
}

// tests/test_correzioni.py::TestAnnullaERipristino
#[test]
fn test_errore_torna_tutto_com_era() {
    let p = Prova::nuova();
    let (a, b, x) = (p.file("a.txt", "A"), p.file("b.txt", "B"), p.file("x.txt", "X"));
    let e = sposta_a_due_fasi(&[mossa(&a, &p.d.join("a2.txt")), mossa(&b, &x)], None, None).unwrap_err(); // x occupato
    assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(p.nomi(None), vec!["a.txt", "b.txt", "x.txt"]);
}

// tests/test_correzioni.py::TestAnnullaERipristino
#[test]
fn test_ripristino_fallito_lascia_registro_di_recupero() {
    let p = Prova::nuova();
    let (a, b, x) = (p.file("a.txt", "A"), p.file("b.txt", "B"), p.file("x.txt", "X"));
    let a2 = a.clone();
    // il ritorno di a.txt fallisce
    let rotta: RinominaFinta = Arc::new(move |da, verso| {
        (verso == a2.as_path() && nome(da).contains(".orgtmp_"))
            .then(|| io::Error::new(io::ErrorKind::PermissionDenied, "bloccato"))
    });
    p.innesta("sicuro.rinomina_esclusiva", rotta);
    let e = sposta_a_due_fasi(&[mossa(&a, &p.d.join("a2.txt")), mossa(&b, &x)], None, None).unwrap_err();
    let r = ripristino_incompleto(&e).expect("RipristinoIncompleto");
    assert_eq!(r.rimasti, 1);
    p.togli_innesto("sicuro.rinomina_esclusiva");
    assert!(!a.exists());
    let reg: Vec<_> = elenco_registri().into_iter().filter(|r| r["tipo"] == "recupero").collect();
    assert_eq!(reg.len(), 1);
    let file = PathBuf::from(reg[0]["file"].as_str().unwrap());
    assert_eq!(annulla_registro(&file).unwrap(), (1, vec![]));
    assert_eq!(p.nomi(None), vec!["a.txt", "b.txt", "x.txt"]);
}

// --- tests/test_debug_091.py ----------------------------------------------------------------------

// tests/test_debug_091.py::TestNomiStorti (solo Windows: il punto finale confonde solo Windows)
#[cfg(windows)]
#[test]
fn test_cestino_e_spostamento_rifiutano_il_nome() {
    let p = Prova::nuova();
    let storto = format!(r"\\?\{}", testo(&p.d.join("b.")));
    fs::write(&storto, "z").unwrap();
    assert!(cestino(&p.d.join("b."), true).is_err());
    assert!(sposta_file(&p.d.join("b."), &p.d.join("c"), false).is_err());
    assert!(Path::new(&storto).exists());
    fs::remove_file(&storto).unwrap();
}

// tests/test_debug_091.py::TestCorrezioni091
#[test]
fn test_spostamento_fra_dischi_di_un_file_in_sola_lettura() {
    let p = Prova::nuova();
    let f = p.file("ro.txt", "solo lettura");
    sola_lettura(&f, true);
    let dest = p.d.join("altro").join("ro.txt");
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    p.innesta("sicuro.stesso_disco", false);
    sposta_file(&f, &dest, false).unwrap();
    assert!(!f.exists());
    assert_eq!(testo_di(&dest), "solo lettura");
    sola_lettura(&dest, false);
}

// tests/test_debug_091.py::TestCorrezioni091
#[test]
fn test_cestino_registra_l_ora() {
    let p = Prova::nuova();
    let f = p.file("x.txt", "x");
    giro_cestino("prova", || cestino(&f, true)).unwrap();
    let voce = &leggi(&registri(&p)[0])["voci"][0];
    assert!(voce[4].is_f64());
}

// tests/test_debug_091.py::TestCorrezioni091
#[test]
fn test_annulla_catena_con_un_anello_bloccato_non_alza() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "A"), p.file("b.txt", "B"));
    let c = p.d.join("c.txt");
    fs::rename(&b, &c).unwrap();
    fs::rename(&a, &b).unwrap();
    let reg = scrivi_registro("rinomina", &[mossa(&b, &c), mossa(&a, &b)], "").unwrap().unwrap();
    p.file("a.txt", "NUOVO"); // l'utente ricrea a.txt
    let (n, problemi) = annulla_registro(&reg).unwrap();
    assert_eq!(n, 0);
    assert_eq!(problemi.len(), 2);
    assert_eq!((testo_di(&a), testo_di(&b), testo_di(&c)), ("NUOVO".into(), "A".into(), "B".into()));
}

// --- tests/test_mac.py ----------------------------------------------------------------------------

// tests/test_mac.py::TestFileDiSistema
#[test]
fn test_di_sistema() {
    for n in [".DS_Store", "._IMG_1.jpg", "Thumbs.db", "desktop.ini", ".localized"] {
        assert!(di_sistema(n), "{n}");
    }
    for n in ["foto.jpg", ".bashrc", "DS_Store.txt", "_x"] {
        assert!(!di_sistema(n), "{n}");
    }
}

// tests/test_mac.py::TestCartellaEVersione
#[test]
fn test_dati_in_application_support() {
    let p = Prova::nuova();
    p.ambiente("ORGANIZER_DATI", Some(""));
    p.sistema(Sistema::Mac);
    p.casa(&p.t.join("casa")); // al posto di patch(Path.mkdir): niente cartelle vere
    assert_eq!(cartella_dati(), p.t.join("casa").join("Library").join("Application Support").join("organizer"));
}

// --- tests/test_revisione_d.py --------------------------------------------------------------------

// tests/test_revisione_d.py::TestNomiStorti (solo Windows)
#[cfg(windows)]
#[test]
fn test_cestino_e_spostamento_rifiutano_un_percorso_storto() {
    let p = Prova::nuova();
    assert!(percorso_storto(Path::new(r"C:\a\dir.\x.txt")));
    assert!(percorso_storto(Path::new("C:/a/dir /x.txt")));
    assert!(!percorso_storto(Path::new(r"C:\a\..\dir\x.txt")));
    let buono = p.file("cart/x.txt", "x");
    assert!(cestino(Path::new(&format!(r"{}.\x.txt", testo(&p.d.join("cart")))), true).is_err());
    assert!(sposta_file(&buono, Path::new(&format!(r"{}.\x.txt", testo(&p.d.join("altra")))), false).is_err());
    assert!(buono.exists());
}

// tests/test_revisione_d.py::TestNomiStorti (solo la parte di sicuro: archivi e pdf_cbz sono di altri)
#[test]
fn test_nome_libero_vede_un_collegamento_rotto() {
    let p = Prova::nuova();
    let (link, bersaglio) = (p.d.join("x.zip"), p.t.join("bersaglio"));
    fs::create_dir(&bersaglio).unwrap();
    if !collega_cartella(&link, &bersaglio) {
        eprintln!("qui non si possono creare collegamenti");
        return;
    }
    fs::remove_dir(&bersaglio).unwrap(); // ora il collegamento non porta a niente
    assert!(occupato(&link) && !link.exists());
    assert_eq!(nome(&nome_libero(&link, None)), "x (2).zip");
    togli_collegamento(&link);
}

// tests/test_revisione_d.py::TestRegistro
#[test]
fn test_annulla_con_un_file_bloccato_rimette_gli_altri() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "A"), p.file("b.txt", "B"));
    let (a2, b2) = (p.d.join("a2.txt"), p.d.join("b2.txt"));
    fs::rename(&a, &a2).unwrap();
    fs::rename(&b, &b2).unwrap();
    let reg = scrivi_registro("rinomina", &[mossa(&a, &a2), mossa(&b, &b2)], "prova").unwrap().unwrap();
    let bloccata: RinominaFinta = Arc::new(|da, _a| {
        (nome(da) == "b2.txt").then(|| io::Error::new(io::ErrorKind::PermissionDenied, "aperto da un altro programma"))
    });
    p.innesta("sicuro.rinomina_esclusiva", bloccata);
    let (n, problemi) = annulla_registro(&reg).unwrap();
    assert_eq!(n, 1);
    assert_eq!(problemi.len(), 1);
    let mut nomi: Vec<String> = fs::read_dir(&p.d).unwrap().flatten().map(|v| nome(&v.path())).collect();
    nomi.sort();
    assert_eq!(nomi, vec!["a.txt", "b2.txt"]);
    let d = leggi(&reg);
    assert_eq!(d["annullato"], json!(false));
    let rimaste: Vec<String> =
        d["mosse"].as_array().unwrap().iter().map(|m| nome(Path::new(m[1].as_str().unwrap()))).collect();
    assert_eq!(rimaste, vec!["b2.txt"]);
    p.togli_innesto("sicuro.rinomina_esclusiva");
    assert_eq!(annulla_registro(&reg).unwrap(), (1, vec![])); // sbloccato: si riprova
    assert_eq!(p.nomi(None), vec!["a.txt", "b.txt"]);
}

// tests/test_revisione_d.py::TestRegistro (solo Windows: il «sola lettura» blocca la cancellazione solo li')
#[cfg(windows)]
#[test]
fn test_spostamento_fallito_lascia_il_sola_lettura() {
    let p = Prova::nuova();
    let f = p.file("ro.txt", "solo lettura");
    sola_lettura(&f, true);
    let dest = p.d.join("altro").join("ro.txt");
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    p.innesta("sicuro.stesso_disco", false);
    let volte = Arc::new(AtomicUsize::new(0));
    let v2 = volte.clone();
    let prima_no: CancellaFinta = Arc::new(move |_p| {
        (v2.fetch_add(1, Ordering::SeqCst) == 0).then(|| io::Error::new(io::ErrorKind::PermissionDenied, "in uso"))
    });
    p.innesta("sicuro.unlink", prima_no);
    let e = sposta_file(&f, &dest, false).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
    assert!(in_sola_lettura(&f));
    sola_lettura(&f, false);
}

// tests/test_revisione_d.py::TestRegistro (fuori da Windows i permessi non si toccano)
#[cfg(not(windows))]
#[test]
fn test_fuori_da_windows_lo_spostamento_non_cambia_i_permessi() {
    let p = Prova::nuova();
    let f = p.file("ro.txt", "solo lettura");
    sola_lettura(&f, true);
    let dest = p.d.join("altro").join("ro.txt");
    fs::create_dir_all(dest.parent().unwrap()).unwrap();
    p.innesta("sicuro.stesso_disco", false);
    let toccati: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let t2 = toccati.clone();
    let chmod: Osserva = Arc::new(move |q| t2.lock().unwrap().push(q.to_path_buf()));
    p.innesta("sicuro.chmod", chmod);
    sposta_file(&f, &dest, false).unwrap();
    assert!(!toccati.lock().unwrap().contains(&f));
    assert_eq!(testo_di(&dest), "solo lettura");
}

// --- nuovi: mai sopra, corse, giri, registro --------------------------------------------------------

#[test]
fn corsa_la_destinazione_compare_all_ultimo_momento() {
    let p = Prova::nuova();
    let tmp = p.file("tmp.txt", "nostro");
    let dest = p.d.join("dest.txt");
    // il file di un altro compare un attimo prima della rinomina vera
    let d2 = dest.clone();
    let corsa: RinominaFinta = Arc::new(move |_da, a| {
        if a == d2.as_path() && !a.exists() {
            fs::write(a, "suo").unwrap();
        }
        None
    });
    p.innesta("sicuro.rinomina_esclusiva", corsa);
    let e = rinomina_esclusiva(&tmp, &dest).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(testo_di(&dest), "suo");
    assert_eq!(testo_di(&tmp), "nostro");
    fs::remove_file(&dest).unwrap();
    // metti_senza_sovrascrivere passa al nome dopo
    let finale = metti_senza_sovrascrivere(&tmp, &dest).unwrap();
    assert_eq!(nome(&finale), "dest (2).txt");
    assert_eq!((testo_di(&dest), testo_di(&finale)), ("suo".into(), "nostro".into()));
    assert!(!tmp.exists());
}

#[test]
fn corsa_durante_la_copia_fra_dischi() {
    let s = Dischi::nuovi();
    s.altro_disco();
    let a = s.a.clone();
    let lenta: CopiaFinta = Arc::new(move |da, tmp| {
        fs::write(tmp, fs::read(da)?)?;
        fs::write(&a, "arrivato prima")?; // qualcuno scrive la destinazione intanto
        Ok(())
    });
    s.p.innesta("sicuro.copy2", lenta);
    let e = sposta_file(&s.da, &s.a, false).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(testo_di(&s.a), "arrivato prima");
    assert_eq!(fs::metadata(&s.da).unwrap().len(), 100_000);
    assert_eq!(s.avanzi(), vec![s.a.clone()]); // nessun temporaneo rimasto
}

#[test]
fn rinomina_esclusiva_di_cartelle_mai_sopra() {
    let p = Prova::nuova();
    let a = p.d.join("a");
    let b = p.d.join("b");
    p.file("a/1.txt", "1");
    p.file("b/2.txt", "2");
    assert!(rinomina_esclusiva(&a, &b).is_err());
    fs::create_dir(p.d.join("vuota")).unwrap();
    assert!(rinomina_esclusiva(&a, &p.d.join("vuota")).is_err());
    assert!(a.join("1.txt").exists() && b.join("2.txt").exists());
    rinomina_esclusiva(&a, &p.d.join("c")).unwrap();
    assert!(p.d.join("c").join("1.txt").exists());
    // un file sopra una cartella, e una cartella sopra un file: mai
    let f = p.file("f.txt", "f");
    assert!(rinomina_esclusiva(&f, &b).is_err());
    assert!(rinomina_esclusiva(&b, &f).is_err());
    assert_eq!(testo_di(&f), "f");
}

#[test]
fn solo_maiuscole_e_scambi_a_due_fasi() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "A");
    let fatte = sposta_a_due_fasi(&[mossa(&a, &p.d.join("A.txt"))], None, None).unwrap();
    assert_eq!(fatte.len(), 1);
    assert_eq!(p.nomi(None), vec!["A.txt"]);
}

#[test]
fn due_fasi_fermate_e_avanzamento() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "A"), p.file("b.txt", "B"));
    let ferma = crate::Ferma::nuovo();
    ferma.ferma();
    let e = sposta_a_due_fasi(&[mossa(&a, &p.d.join("x.txt"))], Some(&ferma), None).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::Interrupted);
    assert_eq!(e.to_string(), "fermato dall'utente");
    let visti = Mutex::new(Vec::new());
    let av = |f: usize, t: usize| visti.lock().unwrap().push((f, t));
    sposta_a_due_fasi(&[mossa(&a, &p.d.join("c/x.txt")), mossa(&b, &p.d.join("y.txt"))], None, Some(&av)).unwrap();
    assert_eq!(*visti.lock().unwrap(), vec![(1, 4), (2, 4), (3, 4), (4, 4)]);
    assert!(p.d.join("c").join("x.txt").exists() && p.d.join("y.txt").exists());
}

#[test]
fn due_fasi_rimettono_a_posto_anche_dopo_un_arresto() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "A"), p.file("b.txt", "B"));
    let av = |f: usize, _t: usize| {
        if f == 3 {
            panic!("arresto nell'avanzamento");
        }
    };
    let mosse = [mossa(&a, &p.d.join("x.txt")), mossa(&b, &p.d.join("y.txt"))];
    let esito = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| sposta_a_due_fasi(&mosse, None, Some(&av))));
    assert!(esito.is_err());
    assert_eq!(p.nomi(None), vec!["a.txt", "b.txt"]);
}

#[test]
fn giri_annidati_un_registro_solo_anche_dopo_un_errore() {
    let p = Prova::nuova();
    let (a, b) = (p.file("a.txt", "x"), p.file("b.txt", "x"));
    let esito = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        giro_cestino("fuori", || {
            cestino(&a, true).unwrap();
            giro_cestino("dentro", || cestino(&b, true).unwrap());
            panic!("errore a meta'");
        })
    }));
    assert!(esito.is_err());
    let r = registri(&p);
    assert_eq!(r.len(), 1);
    let d = leggi(&r[0]);
    assert_eq!(d["descrizione"], json!("fuori"));
    assert_eq!(d["voci"].as_array().unwrap().len(), 2);
    // dopo il giro non si registra piu' niente
    cestino(&p.file("c.txt", "x"), true).unwrap();
    assert_eq!(registri(&p).len(), 1);
}

#[test]
fn registro_nel_formato_di_python() {
    let p = Prova::nuova();
    let f = scrivi_registro("rinomina", &[mossa(&p.d.join("a"), &p.d.join("b"))], "descr").unwrap().unwrap();
    let modello = regex::Regex::new(r"^\d{8}_\d{6}_rinomina_[0-9a-f]{6}\.json$").unwrap();
    assert!(modello.is_match(&nome(&f)), "{}", nome(&f));
    let testo_file = fs::read_to_string(&f).unwrap();
    assert!(testo_file.starts_with("{\n \"quando\": \""), "{testo_file}");
    let chiavi: Vec<String> = leggi_mappa(&f).keys().cloned().collect();
    assert_eq!(chiavi, vec!["quando", "tipo", "descrizione", "annullato", "mosse"]);
    assert_eq!(scrivi_registro("rinomina", &[], "").unwrap(), None);
    // registro del cestino senza descrizione: «N elementi»
    let c = scrivi_registro_cestino(&[json!(["x", 1, false, "", 1.5])], "").unwrap();
    assert_eq!(leggi(&c)["descrizione"], json!("1 elementi"));
    assert!(modello.is_match(&nome(&f)));
}

#[test]
fn registro_scritto_da_python_si_annulla() {
    let p = Prova::nuova();
    let a2 = p.file("a2.txt", "A");
    let a = p.d.join("a.txt");
    // come lo scrive Python 0.10 (indent=1, ensure_ascii=False), con barre «sbagliate»
    let da_python = format!(
        "{{\n \"quando\": \"2026-12-01 10:00:00\",\n \"tipo\": \"rinomina\",\n \"descrizione\": \"è\",\n \"annullato\": false,\n \"mosse\": [\n  [\n   {},\n   {}\n  ]\n ]\n}}",
        json!(testo(&a).replace('\\', "/")),
        json!(testo(&a2))
    );
    let f = cartella_dati().join("registro").join("20261201_100000_rinomina_abcdef.json");
    fs::write(&f, da_python).unwrap();
    assert_eq!(annulla_registro(&f).unwrap(), (1, vec![]));
    assert_eq!(testo_di(&a), "A");
    let d = leggi_mappa(&f);
    assert_eq!(d["annullato"], json!(true));
    assert_eq!(d["descrizione"], json!("è"));
    assert_eq!(d["problemi_annullamento"], json!([]));
    assert_eq!(annulla_registro(&f).unwrap(), (0, vec!["già annullato".to_string()]));
}

#[test]
fn elenco_registri_dal_piu_recente_salta_i_rotti() {
    let p = Prova::nuova();
    let r = cartella_dati().join("registro");
    assert!(r.starts_with(&p.dati));
    fs::write(r.join("20260101_000000_x_aaaaaa.json"), r#"{"tipo": "vecchio"}"#).unwrap();
    fs::write(r.join("20270101_000000_x_aaaaaa.json"), r#"{"tipo": "nuovo"}"#).unwrap();
    fs::write(r.join("20260601_000000_x_aaaaaa.json"), "{rotto").unwrap();
    fs::write(r.join("20260701_000000_x_aaaaaa.json"), "[1, 2]").unwrap();
    fs::write(r.join("altro.txt"), "{}").unwrap();
    let e = elenco_registri();
    let tipi: Vec<&str> = e.iter().map(|d| d["tipo"].as_str().unwrap()).collect();
    assert_eq!(tipi, vec!["nuovo", "vecchio"]);
    assert!(e[0]["file"].as_str().unwrap().ends_with("20270101_000000_x_aaaaaa.json"));
}

#[test]
fn registri_rovinati_danno_un_errore_non_un_arresto() {
    let p = Prova::nuova();
    let r = cartella_dati().join("registro");
    assert!(r.starts_with(&p.dati));
    for (n, contenuto) in
        [("a", "{rotto"), ("b", "[]"), ("c", r#"{"tipo": "rinomina"}"#), ("d", r#"{"mosse": [["solo"]]}"#)]
    {
        let f = r.join(format!("{n}.json"));
        fs::write(&f, contenuto).unwrap();
        assert!(annulla_registro(&f).is_err(), "{n}");
    }
    assert!(annulla_registro(&r.join("non_c_e.json")).is_err());
    // i registri dei tag senza il modulo tag: errore pulito
    #[cfg(not(feature = "tag"))]
    {
        let f = r.join("t.json");
        fs::write(&f, r#"{"tipo": "tag", "annullato": false}"#).unwrap();
        assert!(matches!(annulla_registro(&f), Err(crate::Errore::Esecuzione(_))));
    }
}

#[test]
fn nomi_storti_solo_su_windows() {
    let p = Prova::nuova();
    p.sistema(Sistema::Linux);
    assert!(!nome_storto("a."));
    assert!(!percorso_storto(Path::new("dir./x")));
    p.sistema(Sistema::Windows);
    assert!(nome_storto("a.") && nome_storto("a ") && !nome_storto("a") && !nome_storto(""));
    assert!(percorso_storto(Path::new("dir./x")));
    assert!(!percorso_storto(Path::new("./../x")));
}

#[test]
fn annuncia_storti_conta_e_azzera() {
    let p = Prova::nuova();
    azzera_storti();
    assert_eq!(annuncia_storti(), "");
    segna_storto(&p.d.join("a."));
    assert!(annuncia_storti().contains("1 nome con punto o spazio in fondo"));
    assert_eq!(annuncia_storti(), "");
    segna_storto(&p.d.join("a."));
    segna_storto(&p.d.join("b "));
    segna_storto(&p.d.join("b "));
    assert_eq!(quanti_storti(), 2);
    assert!(annuncia_storti().starts_with("2 nomi con punto"));
}

#[test]
fn tutti_in_ordine_senza_collegamenti() {
    let p = Prova::nuova();
    p.file("b.txt", "x");
    p.file("a/2.txt", "x");
    p.file("a/1.txt", "x");
    p.file("c/z/9.txt", "x");
    let fuori = p.t.join("fuori");
    fs::create_dir(&fuori).unwrap();
    fs::write(fuori.join("importante.txt"), "non toccare").unwrap();
    let link = collega_cartella(&p.d.join("verso_fuori"), &fuori);
    let ciclo = collega_cartella(&p.d.join("a").join("ciclo"), &p.d);
    let rel = |x: &PathBuf| testo(x.strip_prefix(&p.d).unwrap()).replace('\\', "/");
    let visti: Vec<String> = tutti(&p.d, true, None).map(|x| rel(&x)).collect();
    assert_eq!(visti, vec!["a", "b.txt", "c", "c/z", "c/z/9.txt", "a/1.txt", "a/2.txt"]);
    let primo: Vec<String> = tutti(&p.d, false, None).map(|x| rel(&x)).collect();
    assert_eq!(primo, vec!["a", "b.txt", "c"]);
    // cartella illeggibile: annotata
    let mut errori = Vec::new();
    assert_eq!(tutti(&p.d.join("non_c_e"), true, Some(&mut errori)).count(), 0);
    assert_eq!(errori.len(), 1);
    if link {
        togli_collegamento(&p.d.join("verso_fuori"));
    }
    if ciclo {
        togli_collegamento(&p.d.join("a").join("ciclo"));
    }
}

#[test]
fn cammina_conta_i_collegamenti_e_va_dal_fondo() {
    let p = Prova::nuova();
    p.file("a/1.txt", "x");
    fs::create_dir_all(p.d.join("b").join("c")).unwrap();
    let fuori = p.t.join("fuori");
    fs::create_dir(&fuori).unwrap();
    let link = collega_cartella(&p.d.join("b").join("l"), &fuori);
    let passi: Vec<Passo> = cammina(&p.d, false, None).collect();
    assert_eq!(passi[0].cartella, p.d);
    assert_eq!(passi.len(), 4);
    let b = passi.iter().find(|x| x.cartella == p.d.join("b")).unwrap();
    if link {
        assert_eq!(b.collegamenti, vec![OsString::from("l")]);
        assert_eq!(b.cartelle, vec![OsString::from("c")]);
    }
    let a = passi.iter().find(|x| x.cartella == p.d.join("a")).unwrap();
    assert_eq!(a.file, vec![OsString::from("1.txt")]);
    // dal fondo: ogni cartella prima di quella che la contiene
    let fondo: Vec<PathBuf> = cammina(&p.d, true, None).map(|x| x.cartella).collect();
    let mut attesi: Vec<PathBuf> = passi.iter().map(|x| x.cartella.clone()).collect();
    attesi.reverse();
    assert_eq!(fondo, attesi);
    assert_eq!(fondo.last(), Some(&p.d));
    let mut errori = Vec::new();
    assert_eq!(cammina(&p.d.join("non_c_e"), false, Some(&mut errori)).count(), 0);
    assert_eq!(errori, vec![testo(&p.d.join("non_c_e"))]);
    if link {
        togli_collegamento(&p.d.join("b").join("l"));
    }
}

#[test]
fn data_di_modifica() {
    let p = Prova::nuova();
    let f = p.file("x.txt", "x");
    let quando = std::time::UNIX_EPOCH + std::time::Duration::from_secs(946_684_800 + 12 * 3600); // 2000-01-01 12:00 UTC
    fs::File::options().write(true).open(&f).unwrap().set_modified(quando).unwrap();
    let d = data_modifica(&f).unwrap();
    assert_eq!(chrono::Datelike::year(&d), 2000);
    assert_eq!(data_modifica(&p.d.join("non_c_e")), None);
}

#[test]
fn stesso_disco_anche_per_una_destinazione_che_non_c_e() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "x");
    assert!(stesso_disco(&a, &p.d.join("x").join("y").join("z.txt")));
    assert!(!stesso_disco(&p.d.join("non_c_e"), &p.d));
}

#[test]
fn sposta_file_stesso_disco_e_copia() {
    let p = Prova::nuova();
    let a = p.file("a.txt", "A");
    sposta_file(&a, &p.d.join("b.txt"), false).unwrap();
    assert_eq!(p.nomi(None), vec!["b.txt"]);
    sposta_file(&p.d.join("b.txt"), &p.d.join("c.txt"), true).unwrap();
    assert_eq!(p.nomi(None), vec!["b.txt", "c.txt"]);
}

#[test]
fn cestino_di_prova_mai_sopra_e_dove_annotato() {
    let p = Prova::nuova();
    let (a1, a2) = (p.file("uno/a.txt", "1"), p.file("due/a.txt", "2"));
    giro_cestino("", || {
        cestino(&a1, true).unwrap();
        cestino(&a2, true).unwrap();
    });
    assert_eq!(p.nomi(Some(&p.cestino)), vec!["a (2).txt", "a.txt"]);
    let d = leggi(&registri(&p)[0]);
    assert_eq!(d["descrizione"], json!("2 elementi"));
    let dove: Vec<String> =
        d["voci"].as_array().unwrap().iter().map(|v| nome(Path::new(v[3].as_str().unwrap()))).collect();
    assert_eq!(dove, vec!["a.txt", "a (2).txt"]);
    let e = cestino(&p.d.join("non_c_e"), true).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::NotFound);
}

// tests/test_debug_091.py::TestNomiStorti, la parte di sicuro (cartella con nome storto non vuota,
// nomi annunciati): solo Windows
#[cfg(windows)]
#[test]
fn nomi_storti_saltati_e_contati_come_collegamenti() {
    let p = Prova::nuova();
    azzera_storti();
    fs::create_dir(p.d.join("vuota")).unwrap();
    let storto = format!(r"\\?\{}", testo(&p.d.join("vuota").join("x.")));
    fs::write(&storto, "z").unwrap();
    let passi: Vec<Passo> = cammina(&p.d, false, None).collect();
    let vuota = passi.iter().find(|x| x.cartella == p.d.join("vuota")).unwrap();
    assert_eq!(vuota.collegamenti, vec![OsString::from("x.")]);
    assert!(vuota.file.is_empty());
    assert!(annuncia_storti().contains("1 nome con punto o spazio in fondo"));
    let mut errori = Vec::new();
    let visti: Vec<PathBuf> = tutti(&p.d, true, Some(&mut errori)).collect();
    assert_eq!(visti, vec![p.d.join("vuota")]);
    assert_eq!(errori.len(), 1);
    assert_eq!(quanti_storti(), 1);
    azzera_storti();
    fs::remove_file(&storto).unwrap();
}
