// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi di `raccolte` (tests/test_media.py::TestRaccolte e altri), niente rete.

use std::io::Write;
use std::path::Path;

use super::*;
use crate::media::esegui_riordino;
use crate::prova::Prova;

fn cbz(p: &Path, comicinfo: Option<&str>, pagine: usize) {
    let mut z = zip::ZipWriter::new(fs::File::create(p).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    for i in 0..pagine {
        z.start_file(format!("{i:03}.jpg"), o).unwrap();
        z.write_all(b"x").unwrap();
    }
    if let Some(ci) = comicinfo {
        z.start_file("ComicInfo.xml", o).unwrap();
        z.write_all(ci.as_bytes()).unwrap();
    }
    z.finish().unwrap();
}

// tests/test_media.py::TestRaccolte::test_libro_e_copertina
#[test]
fn test_libro_e_copertina() {
    let p = Prova::nuova();
    p.file("in/Frank Herbert - Dune.mobi", "x");
    p.file("in/cover.jpg", "x");
    esegui_riordino(&piano_riordino(&p.d, "libri", None, None, None), None, None).unwrap();
    assert!(p.d.join("Frank Herbert/Dune/Dune - Frank Herbert.mobi").exists());
    assert!(p.d.join("Frank Herbert/Dune/cover.jpg").exists());
}

// tests/test_media.py::TestRaccolte::test_musica_senza_tag_resta_ferma
#[test]
fn test_musica_senza_tag_resta_ferma() {
    let p = Prova::nuova();
    p.file("brano.mp3", "x");
    let piano = piano_riordino(&p.d, "musica", None, None, None);
    assert_eq!(piano[0].nota, "mancano i tag artista/album");
}

// tests/test_media.py::TestRaccolte::test_musica_con_tag
#[test]
fn test_musica_con_tag() {
    let p = Prova::nuova();
    let mut e = Elemento::nuovo(&p.d.join("x.flac"), "musica");
    (e.titolo, e.autore, e.album, e.anno, e.numero) =
        ("Something".into(), "The Beatles".into(), "Abbey Road".into(), "1969".into(), Some(2.0));
    let (a, _) = destinazione_di(&e, &p.d, false);
    assert_eq!(a.unwrap().strip_prefix(&p.d).unwrap(), Path::new("The Beatles/Abbey Road (1969)/02 - Something.flac"));
    let (a, _) = destinazione_di(&e, &p.d, true);
    assert_eq!(nome(&a.unwrap()), "1-02 - Something.flac");
}

// tests/test_media.py::TestRaccolte::test_fumetti
#[test]
fn test_fumetti() {
    let p = Prova::nuova();
    for n in ["Berserk v01.cbz", "Berserk_v03.cbz", "Saga #012 (2013).cbr"] {
        p.file(n, "x");
    }
    let c = controllo(&p.d, "fumetti", None, None);
    assert!(c.iter().any(|(dove, cosa)| dove.contains("Berserk - volume") && cosa == "mancano: 2"), "{c:?}");
    esegui_riordino(&piano_riordino(&p.d, "fumetti", None, None, None), None, None).unwrap();
    assert!(p.d.join("Berserk/Berserk v03.cbz").exists());
    assert!(p.d.join("Saga/Saga #012.cbr").exists());
}

// tests/test_media.py::TestRaccolte::test_foto_per_data
#[test]
fn test_foto_per_data() {
    let p = Prova::nuova();
    let f = p.file("IMG_1.jpg", "x");
    let quando = chrono::NaiveDate::from_ymd_opt(2024, 5, 10)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap()
        .and_local_timezone(chrono::Local)
        .unwrap();
    fs::File::options().write(true).open(&f).unwrap().set_modified(quando.into()).unwrap();
    let piano = piano_riordino(&p.d, "foto", None, None, None);
    assert_eq!(piano[0].a, p.d.join("2024").join("2024-05").join("IMG_1.jpg"));
    let c = controllo(&p.d, "foto", None, None);
    assert_eq!(c, [(testo(&f), "senza data di scatto: uso quella del file".to_string())]);
}

// tests/test_media.py::TestOnline::test_comicinfo_originale_al_cestino (parte che legge)
#[test]
fn test_comicinfo_vince_sul_nome() {
    let p = Prova::nuova();
    let f = p.d.join("qualcosa 7.cbz");
    cbz(
        &f,
        Some(
            "<?xml version=\"1.0\"?><ComicInfo><Series>Akira</Series><Volume>3</Volume><Year>1989</Year><Writer>Otomo</Writer></ComicInfo>",
        ),
        4,
    );
    let e = leggi(&f, "fumetti", None);
    assert_eq!((e.album.as_str(), e.anno.as_str(), e.autore.as_str()), ("Akira", "1989", "Otomo"));
    assert_eq!((e.numero, e.volume), (Some(3.0), true));
    assert_eq!(info_tecniche(&f, "fumetti"), "4 pagine");
    // ComicInfo con DOCTYPE: ignorato, conta il nome
    let g = p.d.join("Altro 7.cbz");
    cbz(&g, Some("<!DOCTYPE x [<!ENTITY a \"b\">]><ComicInfo><Series>No</Series></ComicInfo>"), 1);
    let e = leggi(&g, "fumetti", None);
    assert_eq!((e.album.as_str(), e.numero, e.volume), ("Altro", Some(7.0), false));
    assert!(comicinfo(&g).is_empty());
}

// nuovo: numeri dei fumetti, capitoli con decimali, serie dalla cartella
#[test]
fn test_nomi_dei_fumetti() {
    let p = Prova::nuova();
    let casi = [
        ("One Piece ch. 1001.5.cbz", "One Piece", Some(1001.5), false, "One Piece #1001.5.cbz"),
        ("Dylan Dog - Tomo 3.cbr", "Dylan Dog", Some(3.0), true, "Dylan Dog v03.cbr"),
        ("Tex [scan] (1999).cbz", "Tex", None, false, "Tex.cbz"),
    ];
    for (n, serie, numero, volume, dest) in casi {
        let e = leggi(&p.d.join(n), "fumetti", None);
        assert_eq!((e.album.as_str(), e.numero, e.volume), (serie, numero, volume), "{n}");
        let (a, _) = destinazione_di(&e, &p.d, false);
        assert_eq!(nome(&a.unwrap()), dest, "{n}");
    }
    let e = leggi(&p.d.join("Naruto").join("v01.cbz"), "fumetti", None);
    assert_eq!((e.album.as_str(), e.numero), ("Naruto", Some(1.0)));
}

// nuovo: audiolibri in Autore/Titolo e destinazione occupata
#[test]
fn test_audiolibri_e_destinazione_occupata() {
    let p = Prova::nuova();
    p.file("Le Guin/La mano sinistra del buio/01.mp3", "x");
    p.file("Le Guin/La mano sinistra del buio/cover.jpg", "x");
    let e = leggi(&p.d.join("Le Guin/La mano sinistra del buio/01.mp3"), "audiolibri", Some(&p.d));
    assert_eq!((e.autore.as_str(), e.album.as_str()), ("Le Guin", "La mano sinistra del buio"));
    // gia' al suo posto: niente da fare
    assert!(piano_riordino(&p.d, "audiolibri", None, None, None).is_empty());
    let dest = p.t.join("altrove");
    let occupato = dest.join("Le Guin/La mano sinistra del buio");
    fs::create_dir_all(&occupato).unwrap();
    fs::write(occupato.join("01.mp3"), "y").unwrap();
    let piano = piano_riordino(&p.d, "audiolibri", Some(&dest), None, None);
    assert_eq!(piano.len(), 1);
    assert_eq!(piano[0].nota, "destinazione già occupata");
    assert_eq!(piano[0].extra.len(), 1, "la copertina segue il libro");
}

// nuovo: controllo dei libri e dei doppioni
#[test]
fn test_controllo_libri() {
    let p = Prova::nuova();
    p.file("Herbert - Dune.epub", "x");
    p.file("a/Herbert - Dune.epub", "x");
    p.file("b/Senza autore.mobi", "x");
    p.file("b/cover.jpg", "x");
    p.file("b/metadata.opf", "<package/>");
    let c = controllo(&p.d, "libri", None, None);
    let cosa = |f: &str| c.iter().find(|(d, _)| d.ends_with(f)).map(|(_, x)| x.clone());
    assert_eq!(cosa("Senza autore.mobi").as_deref(), Some("manca: autore"));
    assert_eq!(
        cosa(&format!("a{}Herbert - Dune.epub", std::path::MAIN_SEPARATOR)).as_deref(),
        Some("manca: metadati .opf, copertina")
    );
    assert!(c.iter().any(|(d, x)| d.contains(" | ") && x == "stesso contenuto due volte"), "{c:?}");
}

// nuovo: opf di Calibre accanto al libro
#[test]
fn test_libro_con_opf_accanto() {
    let p = Prova::nuova();
    let f = p.file("x.pdf", "%PDF rotto");
    p.file(
        "x.opf",
        concat!(
            r#"<package xmlns="http://www.idpf.org/2007/opf"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
            "<dc:title>Fondazione</dc:title><dc:creator>Asimov</dc:creator></metadata></package>"
        ),
    );
    let e = leggi(&f, "libri", None);
    assert_eq!((e.titolo.as_str(), e.autore.as_str()), ("Fondazione", "Asimov"));
    assert_eq!(info_tecniche(&f, "libri"), "PDF non leggibile");
}

#[test]
fn test_info_tecniche_immagine_e_rotti() {
    let p = Prova::nuova();
    let f = p.d.join("a.png");
    image::RgbImage::new(3, 2).save(&f).unwrap();
    assert_eq!(info_tecniche(&f, "foto"), "3x2 PNG");
    assert!(info_tecniche(&p.file("b.jpg", "x"), "foto").starts_with("non leggibile ("));
    assert!(info_tecniche(&p.file("c.mp3", "x"), "musica").starts_with("non leggibile ("));
    assert_eq!(info_tecniche(&p.file("d.cbr", "x"), "fumetti"), "CBR");
    assert_eq!(info_tecniche(&p.file("e.mobi", "x"), "libri"), "MOBI");
}

#[test]
fn test_numeri_con_decimali() {
    assert_eq!((num(2.0, 2), num(2.5, 3), num(12.0, 3)), ("02".to_string(), "002.5".to_string(), "012".to_string()));
    assert_eq!(intero(" 7/12"), Some(7));
    assert_eq!(intero("x7"), None);
}

// file solo cloud: fuori dall'elenco (tag e ComicInfo si leggono dal file), contati; niente riordino
#[test]
fn solo_cloud_non_si_legge_e_si_conta() {
    let p = Prova::nuova();
    let nube = p.d.join("nube.cbz");
    cbz(&nube, Some("<ComicInfo><Series>S</Series></ComicInfo>"), 1);
    let qui = p.d.join("qui.cbz");
    cbz(&qui, None, 1);
    p.innesta("nuvola.solo_cloud", vec![nube.clone()]);
    crate::nuvola::azzera_saltati();
    assert_eq!(elenco(&p.d, "fumetti", true), vec![qui.clone()]);
    assert_eq!(crate::nuvola::saltati(), 1);
    assert!(comicinfo(&nube).is_empty());
    assert_eq!(info_tecniche(&nube, "fumetti"), "");
    p.innesta("nuvola.saltare", false);
    assert_eq!(elenco(&p.d, "fumetti", true).len(), 2);
    assert!(!comicinfo(&nube).is_empty());
}
