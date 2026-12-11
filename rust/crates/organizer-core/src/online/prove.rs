// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi di `online`: la rete e' sempre finta (innesto `rete.scarica`).

use std::io::Read;
use std::sync::Mutex;

use super::*;
use crate::prova::Prova;
use crate::raccolte;
use crate::rete::ScaricaFinto;

fn rete_finta(p: &Prova, risposte: Vec<(&'static str, Vec<u8>)>) -> Arc<Mutex<Vec<Richiesta>>> {
    let viste = Arc::new(Mutex::new(Vec::new()));
    let v = Arc::clone(&viste);
    let finto: ScaricaFinto = Arc::new(move |r: &Richiesta| {
        v.lock().unwrap().push(r.clone());
        risposte.iter().find(|(pezzo, _)| r.url.contains(pezzo)).map(|(_, d)| d.clone()).ok_or(ErroreRete::Http(404))
    });
    p.innesta("rete.scarica", finto);
    viste
}

// tests/test_media.py::TestOnline::test_host_consentiti
#[test]
fn test_host_consentiti() {
    let _p = Prova::nuova();
    for url in
        ["http://openlibrary.org/x", "https://openlibrary.org.evil.test/x", "file:///etc/passwd", "https://127.0.0.1/"]
    {
        assert!(matches!(scarica(url, None), Err(Errore::Valore(m)) if m == "indirizzo non consentito"), "{url}");
    }
    assert!(consentito("https://covers.openlibrary.org/b/id/1-L.jpg"));
    assert!(!consentito("https://xopenlibrary.org/"));
}

// tests/test_media.py::TestOnline::test_comicinfo_originale_al_cestino
#[test]
fn test_comicinfo_originale_al_cestino() {
    let p = Prova::nuova();
    let f = p.d.join("Berserk v01.cbz");
    {
        let mut z = zip::ZipWriter::new(File::create(&f).unwrap());
        z.start_file("1.jpg", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b"x").unwrap();
        z.finish().unwrap();
    }
    let e = raccolte::leggi(&f, "fumetti", None);
    let c = Candidato {
        titolo: "Berserk".into(),
        anno: "1989".into(),
        autore: "Miura".into(),
        trama: "a<b".into(),
        generi: vec!["Azione".into()],
        ..Candidato::default()
    };
    assert!(metti_comicinfo(&f, &comicinfo(&c, &e)).unwrap());
    let letto = raccolte::leggi(&f, "fumetti", None);
    assert_eq!(
        (letto.anno.as_str(), letto.autore.as_str(), letto.numero, letto.volume),
        ("1989", "Miura", Some(1.0), true)
    );
    assert_eq!(p.nomi(Some(&p.cestino)).len(), 1);
    assert!(!metti_comicinfo(&f, b"<ComicInfo/>").unwrap());
    let mut z = zip::ZipArchive::new(File::open(&f).unwrap()).unwrap();
    let mut ci = String::new();
    z.by_name("ComicInfo.xml").unwrap().read_to_string(&mut ci).unwrap();
    assert!(ci.contains("<Summary>a&lt;b</Summary>") && ci.contains("<Volume>1</Volume>"), "{ci}");
    assert_eq!(p.nomi(None), ["Berserk v01.cbz"]);
}

// nuovo: un cbz rotto non si tocca
#[test]
fn test_cbz_rotto() {
    let p = Prova::nuova();
    let f = p.file("x.cbz", "non e' uno zip");
    assert!(matches!(metti_comicinfo(&f, b"<ComicInfo/>"), Err(Errore::Valore(m)) if m.contains("archivio rotto")));
    assert_eq!(p.nomi(None), ["x.cbz"]);
}

// tests/test_media.py::TestOnline::test_libro_non_sovrascrive
#[test]
fn test_libro_non_sovrascrive() {
    let p = Prova::nuova();
    let f = p.file("Dune.epub", "x");
    p.file("metadata.opf", "mio");
    let mut e = Elemento::nuovo(&f, "libri");
    e.titolo = "Dune".into();
    rete_finta(&p, vec![("openlibrary.org/works", br#"{"description": "t"}"#.to_vec())]);
    let c = Candidato {
        id: "/works/OL1W".into(),
        titolo: "Dune".into(),
        autore: "H".into(),
        anno: "1965".into(),
        ..Candidato::default()
    };
    assert_eq!(scarica_dati(&e, &c, true).unwrap(), Vec::<String>::new());
    assert_eq!(fs::read_to_string(p.d.join("metadata.opf")).unwrap(), "mio");
}

// nuovo: libro con trama e copertina, accanto al file (cartella con piu' libri)
#[test]
fn test_libro_con_trama_e_copertina() {
    let p = Prova::nuova();
    let f = p.file("Dune.epub", "x");
    let mut e = Elemento::nuovo(&f, "libri");
    e.titolo = "Dune".into();
    let viste = rete_finta(
        &p,
        vec![
            ("openlibrary.org/works", br#"{"description": {"value": "Sabbia & spezia"}}"#.to_vec()),
            ("covers.openlibrary.org", b"\xff\xd8\xff copertina".to_vec()),
        ],
    );
    let c = Candidato {
        id: "/works/OL1W".into(),
        titolo: "Dune".into(),
        autore: "Frank Herbert".into(),
        anno: "1965".into(),
        generi: vec!["Fantascienza".into()],
        copertina: Immagine::Id(42),
        ..Candidato::default()
    };
    assert_eq!(scarica_dati(&e, &c, false).unwrap(), ["Dune.opf", "Dune.jpg"]);
    let opf = fs::read_to_string(p.d.join("Dune.opf")).unwrap();
    assert!(opf.contains("<dc:description>Sabbia &amp; spezia</dc:description>"), "{opf}");
    assert!(opf.contains("<dc:subject>Fantascienza</dc:subject>"));
    // l'opf scritto si rilegge come dati del libro
    let letto = raccolte::leggi(&f, "libri", None);
    assert_eq!((letto.titolo.as_str(), letto.autore.as_str()), ("Dune", "Frank Herbert"));
    let urls: Vec<String> = viste.lock().unwrap().iter().map(|r| r.url.clone()).collect();
    assert_eq!(urls, ["https://openlibrary.org/works/OL1W.json", "https://covers.openlibrary.org/b/id/42-L.jpg"]);
    assert!(viste.lock().unwrap().iter().all(|r| r.valore("User-Agent") == Some(AGENTE)));
}

// nuovo: un id strano non finisce in un indirizzo
#[test]
fn test_id_strani_non_vanno_in_rete() {
    let p = Prova::nuova();
    let f = p.file("a/b.mp3", "x");
    let viste = rete_finta(&p, vec![]);
    let e = Elemento::nuovo(&f, "musica");
    let c = Candidato { id: "../../etc".into(), titolo: "T".into(), ..Candidato::default() };
    assert_eq!(scarica_dati(&e, &c, true).unwrap(), ["album.nfo"]);
    assert!(viste.lock().unwrap().is_empty());
    let libro = Elemento::nuovo(&p.file("c/d.epub", "x"), "libri");
    let c = Candidato {
        id: "/works/../x".into(),
        titolo: "T".into(),
        copertina: Immagine::Nessuna,
        ..Candidato::default()
    };
    assert_eq!(scarica_dati(&libro, &c, true).unwrap(), ["metadata.opf"]);
    assert!(viste.lock().unwrap().is_empty());
}

// nuovo: le tre ricerche leggono le risposte vere delle fonti
#[test]
fn test_ricerche() {
    let p = Prova::nuova();
    let viste = rete_finta(
        &p,
        vec![
            (
                "musicbrainz.org",
                br#"{"release-groups":[{"id":"b84ee12a-09ef-421b-82de-0441a926375b","title":"Abbey Road","first-release-date":"1969-09-26","artist-credit":[{"name":"The Beatles"}],"primary-type":"Album"},{"title":"senza id"}]}"#.to_vec(),
            ),
            (
                "openlibrary.org/search",
                br#"{"docs":[{"key":"/works/OL1W","title":"Dune","author_name":["Frank Herbert"],"first_publish_year":1965,"cover_i":7,"subject":["a","b"]}]}"#.to_vec(),
            ),
            (
                "anilist",
                br#"{"data":{"Page":{"media":[{"id":30002,"title":{"romaji":"Berserk","english":null},"startDate":{"year":1989},"description":"Gatsu<br>e <i>Griffith</i>","genres":["Action"],"coverImage":{"extraLarge":"https://s4.anilist.co/x.jpg"},"staff":{"nodes":[{"name":{"full":"Kentaro Miura"}}]}}]}}}"#.to_vec(),
            ),
        ],
    );
    let mut e = Elemento::nuovo(Path::new("x.flac"), "musica");
    (e.album, e.autore) = ("Abbey \"Road\"".into(), "The Beatles".into());
    let r = cerca(&e).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!((r[0].titolo.as_str(), r[0].anno.as_str(), r[0].autore.as_str()), ("Abbey Road", "1969", "The Beatles"));
    assert!(
        viste.lock().unwrap()[0].url.contains("query=releasegroup%3A%22Abbey++Road+%22+AND+artist%3A%22The+Beatles%22")
    );
    let mut l = Elemento::nuovo(Path::new("x.epub"), "libri");
    l.titolo = "Dune".into();
    let r = cerca(&l).unwrap();
    assert_eq!((r[0].anno.as_str(), &r[0].copertina, r[0].generi.len()), ("1965", &Immagine::Id(7), 2));
    let mut f = Elemento::nuovo(Path::new("x.cbz"), "fumetti");
    f.album = "Berserk".into();
    let r = cerca(&f).unwrap();
    assert_eq!((r[0].id.as_str(), r[0].titolo.as_str(), r[0].anno.as_str()), ("30002", "Berserk", "1989"));
    assert_eq!((r[0].trama.as_str(), r[0].autore.as_str()), ("Gatsu\ne Griffith", "Kentaro Miura"));
    let ultima = viste.lock().unwrap().last().cloned().unwrap();
    assert!(ultima.corpo.is_some() && ultima.valore("Content-Type") == Some("application/json"));
    assert!(matches!(cerca(&Elemento::nuovo(Path::new("x.jpg"), "foto")), Err(Errore::Valore(_))));
    let mut niente = Elemento::nuovo(Path::new("x.epub"), "libri");
    niente.titolo = "zzz".into();
    p.innesta::<ScaricaFinto>("rete.scarica", Arc::new(|_| Err(ErroreRete::Http(503))));
    assert!(matches!(cerca(&niente), Err(Errore::Valore(m)) if m == "openlibrary.org ha risposto 503"));
    p.innesta::<ScaricaFinto>("rete.scarica", Arc::new(|_| Err(ErroreRete::NonRaggiungibile)));
    assert!(matches!(cerca(&niente), Err(Errore::Valore(m)) if m == "openlibrary.org non raggiungibile"));
}
