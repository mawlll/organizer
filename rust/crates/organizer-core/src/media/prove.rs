// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
use super::*;
use crate::prova::Prova;

fn file_sotto(p: &Prova) -> Vec<String> {
    let mut v: Vec<String> = tutti(&p.d, true, None)
        .filter(|x| x.is_file())
        .map(|x| x.strip_prefix(&p.d).unwrap().to_string_lossy().replace('\\', "/"))
        .collect();
    v.sort();
    v
}

// tests/test_media.py::TestVideo
#[test]
fn test_riconoscimento() {
    let p = Prova::nuova();
    let i = analizza(Path::new("Dune.Part.Two.2024.1080p.WEB-DL.x264.mkv"));
    assert_eq!((i.tipo, i.titolo.as_str(), i.anno.as_str()), (Tipo::Film, "Dune Part Two", "2024"));
    let i = analizza(Path::new("1917 (2019).mkv"));
    assert_eq!((i.titolo.as_str(), i.anno.as_str()), ("1917", "2019"));
    let i = analizza(Path::new("The_Office_S02E03E04_720p.mkv"));
    assert_eq!((i.tipo, i.titolo.as_str(), i.stagione, i.episodio, i.episodio2), (Tipo::Serie, "The Office", 2, 3, 4));
    let i = analizza(&p.d.join("Dark").join("Season 1").join("1x02.mkv"));
    assert_eq!((i.titolo.as_str(), i.stagione, i.episodio), ("Dark", 1, 2));
}

// nuovo: anno dentro un numero più lungo non conta; titolo dell'episodio e anno della serie
#[test]
fn test_riconoscimento_casi_limite() {
    let i = analizza(Path::new("Film 12019 copia.mkv"));
    assert_eq!(i.anno, "");
    let i = analizza(Path::new("Doctor Who (2005) S01E02 The End of the World.mkv"));
    assert_eq!(
        (i.titolo.as_str(), i.anno.as_str(), i.titolo_episodio.as_str()),
        ("Doctor Who", "2005", "The End of the World")
    );
    let i = analizza(Path::new("Serie.S01E02.1080p.WEB.mkv"));
    assert_eq!(i.titolo_episodio, "");
}

// tests/test_media.py::TestVideo
#[test]
fn test_riordino_con_sottotitoli_e_annulla() {
    let p = Prova::nuova();
    p.file("Dune.2021.1080p.mkv", "");
    p.file("Dune.2021.1080p.it.srt", "");
    p.file("Dark.S01E02.mkv", "");
    let piano = piano_riordino(&p.d, None, None, None);
    assert_eq!(esegui_riordino(&piano, None, None).unwrap(), 3);
    assert!(p.d.join("Dune (2021)").join("Dune (2021).it.srt").exists());
    assert!(p.d.join("Dark").join("Season 01").join("Dark - S01E02.mkv").exists());
    assert!(piano_riordino(&p.d, None, None, None).is_empty());
    let registri = sicuro::elenco_registri();
    let file = registri[0].get("file").and_then(|v| v.as_str()).unwrap().to_string();
    sicuro::annulla_registro(Path::new(&file)).unwrap();
    assert_eq!(p.nomi(None), ["Dark.S01E02.mkv", "Dune.2021.1080p.it.srt", "Dune.2021.1080p.mkv"]);
}

// tests/test_media.py::TestVideo
#[test]
fn test_doppione_non_si_sovrascrive() {
    let p = Prova::nuova();
    p.file("a/Dune.2021.mkv", "uno");
    p.file("b/Dune 2021 720p.mkv", "due");
    let piano = piano_riordino(&p.d, None, None, None);
    let mut note: Vec<bool> = piano.iter().map(|s| !s.nota.is_empty()).collect();
    note.sort();
    assert_eq!(note, [false, true]);
    assert_eq!(esegui_riordino(&piano, None, None).unwrap(), 1);
    assert_eq!(file_sotto(&p).iter().filter(|x| x.ends_with(".mkv")).count(), 2);
}

// tests/test_media.py::TestVideo
#[test]
fn test_titolo_ostile_resta_dentro() {
    for cattivo in ["..", "../../x", "CON", "a/b\\c:d", "", "con.txt", " . "] {
        let n = nome_sicuro(cattivo);
        assert!(!n.contains('/') && !n.contains('\\'), "{n}");
        assert!(!["", ".", "..", "CON"].contains(&n.as_str()), "{n}");
        assert!(sicuro::problema_nome(&n).is_none(), "{cattivo} -> {n}");
    }
}

// tests/test_media.py::TestVideo
#[test]
fn test_controllo() {
    let p = Prova::nuova();
    p.file("Dark.S01E01.mkv", "");
    p.file("Dark.S01E03.mkv", "");
    let r = controllo(&p.d, None, None);
    assert!(r.iter().any(|(_, x)| x == "episodi mancanti: 2"), "{r:?}");
}

// nuovo: doppioni e cose mancanti
#[test]
fn test_controllo_doppioni_e_mancanti() {
    let p = Prova::nuova();
    p.file("a/Dune (2021).mkv", "");
    p.file("a/poster.jpg", "");
    p.file("a/Dune (2021).nfo", "<movie><title>Dune</title><year>2021</year></movie>");
    p.file("a/Dune (2021).it.srt", "");
    p.file("b/Dune.2021.mkv", "");
    let r = controllo(&p.d, None, None);
    let doppioni: Vec<_> = r.iter().filter(|(_, x)| x == "stesso film o episodio due volte").collect();
    assert_eq!(doppioni.len(), 1, "{r:?}");
    let mancanti: Vec<_> = r.iter().filter(|(_, x)| x.starts_with("manca: ")).collect();
    assert_eq!(mancanti.len(), 1, "{r:?}");
    assert_eq!(mancanti[0].1, "manca: nfo, locandina, sottotitoli esterni");
}

// tests/test_media.py::TestVideo
#[test]
fn test_csv_senza_formule() {
    let p = Prova::nuova();
    let f = esporta_csv(&[vec!["=1+1", "ok"]], &["a", "b"], &p.d.join("x.csv")).unwrap();
    assert!(fs::read_to_string(f).unwrap().contains("'=1+1"));
}

// nuovo: il .nfo vince sul nome; .nfo rovinato o pericoloso ignorato
#[test]
fn test_nfo_vince_sul_nome() {
    let p = Prova::nuova();
    let v = p.file("x.2001.mkv", "");
    p.file("x.2001.nfo", "\u{feff}<movie><title>Odissea &amp; spazio</title><year>1968</year></movie>");
    let i = info_con_nfo(&v);
    assert_eq!((i.titolo.as_str(), i.anno.as_str()), ("Odissea & spazio", "1968"));
    p.file("x.2001.nfo", "<!DOCTYPE x [<!ENTITY a \"b\">]><movie><title>&a;</title></movie>");
    assert_eq!(info_con_nfo(&v).titolo, "x");
    p.file("x.2001.nfo", "<movie><title>rotto</movie>");
    assert_eq!(info_con_nfo(&v).titolo, "x");
    let e = p.file("Dark.S01E02.mkv", "");
    p.file("Dark.S01E02.nfo", "<episodedetails><title>Bugie</title><showtitle>Dark</showtitle></episodedetails>");
    let i = info_con_nfo(&e);
    assert_eq!((i.titolo.as_str(), i.titolo_episodio.as_str()), ("Dark", "Bugie"));
}

// nuovo: i sottotitoli di «Film.cd2» non seguono «Film»; sample e file nascosti esclusi
#[test]
fn test_accompagnatori_e_video() {
    let p = Prova::nuova();
    let v = p.file("Film.mkv", "");
    p.file("Film.cd2.mkv", "");
    p.file("Film.cd2.srt", "");
    p.file("Film.it.srt", "");
    p.file("Film-poster.jpg", "");
    p.file("Filmone.srt", "");
    p.file("Film.sample.mkv", "");
    p.file(".nascosto.mkv", "");
    let a: Vec<String> = accompagnatori(&v).into_iter().map(|(_, r)| r).collect();
    assert_eq!(a, ["-poster.jpg", ".it.srt"]);
    let nomi_video: Vec<String> = video(&p.d, true).iter().map(|x| nome(x)).collect();
    assert_eq!(nomi_video, ["Film.cd2.mkv", "Film.mkv"]);
}
