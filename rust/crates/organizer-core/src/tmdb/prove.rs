// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
use std::sync::Arc;

use super::*;
use crate::media::analizza;
use crate::prova::Prova;

const CHIAVE_FINTA: &str = "00000000000000000000000000000000";

fn rete_finta(p: &Prova, risposte: Vec<(&'static str, Result<Vec<u8>, ErroreRete>)>, viste: Arc<Mutex<Vec<String>>>) {
    let finto: rete::ScaricaFinto = Arc::new(move |r: &Richiesta| {
        viste.lock().unwrap().push(r.url.clone());
        for (pezzo, risposta) in &risposte {
            if r.url.contains(pezzo) {
                return risposta.clone();
            }
        }
        Err(ErroreRete::Http(404))
    });
    p.innesta("rete.scarica", finto);
}

// tests/test_media.py::TestTmdb
#[test]
fn test_nfo_e_chiave_mai_negli_errori() {
    let p = Prova::nuova();
    let v = p.file("Dune (2021).mkv", "");
    let dettagli = r#"{"title": "Dune", "release_date": "2021-09-15", "id": 1, "overview": "x\u0001<y>",
                       "poster_path": "/../cattivo.jpg", "vote_average": 7.0}"#;
    let viste = Arc::new(Mutex::new(Vec::new()));
    rete_finta(&p, vec![("/movie/1?", Ok(dettagli.as_bytes().to_vec()))], viste.clone());
    let api = Tmdb::nuovo(CHIAVE_FINTA, "it-IT").unwrap();
    assert_eq!(scarica_dati(&api, &analizza(&v), 1).unwrap(), ["Dune (2021).nfo"]);
    assert_eq!(crate::media::info_con_nfo(&v).titolo, "Dune");
    let nfo = fs::read_to_string(p.d.join("Dune (2021).nfo")).unwrap();
    assert!(nfo.starts_with("<?xml version='1.0' encoding='utf-8'?>\n<movie>\n  <title>Dune</title>\n"), "{nfo}");
    assert!(nfo.contains("<plot>x&lt;y&gt;</plot>") && nfo.contains("<rating>7.0</rating>"), "{nfo}");
    assert_eq!(viste.lock().unwrap().len(), 1); // l'immagine col percorso cattivo non si scarica
    rete_finta(&p, vec![("/search/movie", Err(ErroreRete::Http(401)))], Arc::new(Mutex::new(Vec::new())));
    let e = Tmdb::nuovo(CHIAVE_FINTA, "it-IT").unwrap().chiedi("/search/movie", &[("query", "x".into())]).unwrap_err();
    assert!(!e.to_string().contains(CHIAVE_FINTA));
    assert_eq!(e.to_string(), "chiave TMDB non valida");
    assert!(Tmdb::nuovo("corta", "it-IT").is_err());
    assert!(!format!("{:?}", Tmdb::nuovo(CHIAVE_FINTA, "it-IT").unwrap()).contains(CHIAVE_FINTA));
}

// nuovo: la chiave lunga (v4) va nell'intestazione, non nell'indirizzo; risposte in memoria
#[test]
fn test_chiave_lunga_nell_intestazione_e_cache() {
    let p = Prova::nuova();
    let lunga = "a".repeat(120);
    let viste = Arc::new(Mutex::new(Vec::new()));
    let copia = viste.clone();
    let attesa = format!("Bearer {lunga}");
    let finto: rete::ScaricaFinto = Arc::new(move |r: &Richiesta| {
        assert_eq!(r.valore("Authorization"), Some(attesa.as_str()));
        copia.lock().unwrap().push(r.url.clone());
        Ok(br#"{"results": [{"id": 5, "name": "Dark", "first_air_date": "2017-12-01"}, {"name": "senza id"}]}"#
            .to_vec())
    });
    p.innesta("rete.scarica", finto);
    let api = Tmdb::nuovo(&lunga, "it-IT").unwrap();
    let i = analizza(Path::new("Dark.S01E01.mkv"));
    let c = api.cerca(&i).unwrap();
    assert_eq!(c, [Candidato { id: 5, titolo: "Dark".into(), anno: "2017".into() }]);
    api.cerca(&i).unwrap();
    let viste = viste.lock().unwrap();
    assert_eq!(viste.len(), 1);
    assert!(!viste[0].contains(&lunga) && viste[0].contains("query=Dark") && viste[0].contains("language=it-IT"));
}

// nuovo: serie con cartella giusta: tvshow.nfo, episodio e miniatura; nomi esistenti non toccati
#[test]
fn test_serie_e_immagini() {
    let p = Prova::nuova();
    let v = p.file("Dark/Season 01/Dark - S01E02.mkv", "");
    p.file("Dark/poster.jpg", "vecchio");
    let viste = Arc::new(Mutex::new(Vec::new()));
    rete_finta(
        &p,
        vec![
            ("/tv/7/season/1", Ok(br#"{"episodes": [{"episode_number": 2, "name": "Bugie", "still_path": "/s.jpg"}]}"#.to_vec())),
            ("/tv/7?", Ok(br#"{"name": "Dark", "first_air_date": "2017-12-01", "poster_path": "/p.jpg", "genres": [{"name": "Giallo"}]}"#.to_vec())),
            ("/s.jpg", Ok(b"immagine".to_vec())),
        ],
        viste.clone(),
    );
    let api = Tmdb::nuovo(CHIAVE_FINTA, "it-IT").unwrap();
    let mut nuovi = scarica_dati(&api, &analizza(&v), 7).unwrap();
    nuovi.sort();
    assert_eq!(nuovi, ["Dark - S01E02-thumb.jpg", "Dark - S01E02.nfo", "tvshow.nfo"]);
    assert_eq!(fs::read_to_string(p.d.join("Dark").join("poster.jpg")).unwrap(), "vecchio");
    let ep = fs::read_to_string(p.d.join("Dark").join("Season 01").join("Dark - S01E02.nfo")).unwrap();
    assert!(ep.contains("<season>1</season>") && ep.contains("<showtitle>Dark</showtitle>"), "{ep}");
    assert!(fs::read_to_string(p.d.join("Dark").join("tvshow.nfo")).unwrap().contains("<genre>Giallo</genre>"));
    // cartella con un altro nome: niente tvshow.nfo
    let altro = p.file("Mucchio/Dark - S01E02.mkv", "");
    assert!(cartella_serie(&analizza(&altro)).is_none());
}
